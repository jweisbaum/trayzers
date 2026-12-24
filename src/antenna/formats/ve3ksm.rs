//! VE3KSM Antenna Studio saves (`.json`).
//!
//! The app's Save button writes the design part of its store as JSON:
//! `{ "version": 1, "wires": [...], "source": {...}, "loads": [...],
//! "transmissionLines": [...], "referenceImpedance": 50, "ground": {...},
//! "frequency": {...} }` with the `id` fields stripped (`antenna-design.json`
//! by default). Every length is in metres, z up, and `segmentIndex` is
//! 0-based: the default 21-segment dipole is fed at index 10, its middle
//! segment.
//!
//! Read into the model: wires (`x1..z2`, `radius`, `segments`, `material`:
//! copper, aluminum, brass, steel, stainless, silver and gold become a
//! conductivity, '' is lossless); the `source` object or a `sources` array
//! (`wireIndex`, `segmentIndex`, `voltage`, an optional `phase`) as voltage
//! sources at the segment centre; `loads` (`series_rlc` / `parallel_rlc`
//! with `r`, `l` in henries, `c` in farads); `transmissionLines` (`a` and
//! `b` as wire/segment, −1 a shorted and −2 an open stub end; `z0`,
//! `length`, `velocityFactor`); `ground` (`free_space`, `perfect`, `real`
//! with `permittivity` and `conductivity`); `frequency.frequencyMhz`.
//! Missing fields take the app's own defaults, and that is said in the notes.
//!
//! Noted and left out: wire coatings, tapered wires (`radiusStart` /
//! `radiusEnd`, replaced by their mean), line loss, steel's permeability, a
//! sweep range (the single frequency is used). The reference impedance and
//! solver settings do not describe the antenna and are ignored.
//!
//! Shape from `frontend/src/types/index.ts` and the Save handler in
//! `frontend/src/components/layout/Header.tsx` of VE3KSM Antenna Studio
//! (github.com/Sergio-Slobodrian/VE3KSM-Antenna-Studio, Apache-2.0).

use serde_json::Value;

use super::super::model::{
    AntennaModel, Ground, LineEnd, Load, LoadKind, Place, Source, SourceKind, TransmissionLine,
    Wire,
};

/// The app's default frequency and segment count.
const DEFAULT_MHZ: f64 = 14.0;
const DEFAULT_SEGMENTS: usize = 11;

/// True for a JSON object with a `wires` array.
pub fn looks_like(data: &[u8]) -> bool {
    if data.iter().find(|b| !b.is_ascii_whitespace()) != Some(&b'{') {
        return false;
    }
    serde_json::from_slice::<Value>(data)
        .ok()
        .and_then(|v| v.get("wires").map(Value::is_array))
        .unwrap_or(false)
}

fn num(v: &Value, key: &str) -> Option<f64> {
    v.get(key).and_then(Value::as_f64).filter(|x| x.is_finite())
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key)
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f.round() as i64)))
}

fn text<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

/// Bulk conductivity of an Antenna Studio material, S/m; None is lossless.
/// `Err` names a material the app does not know.
fn conductivity_of(material: &str) -> Result<Option<f64>, String> {
    Ok(match material.trim().to_ascii_lowercase().as_str() {
        "" | "perfect" | "pec" | "lossless" => None,
        "copper" => Some(5.8e7),
        "aluminum" | "aluminium" => Some(3.5e7),
        "brass" => Some(1.5e7),
        "steel" => Some(7.0e6),
        "stainless" => Some(1.4e6),
        "silver" => Some(6.3e7),
        "gold" => Some(4.1e7),
        other => return Err(other.to_string()),
    })
}

/// `{ wireIndex, segmentIndex }` as a place on the model's wires.
fn place_of(
    v: &Value,
    wires: &[Wire],
    what: &str,
    notes: &mut Vec<String>,
) -> Result<Place, String> {
    let wi = int(v, "wireIndex").unwrap_or(0);
    if wi < 0 || wi as usize >= wires.len() {
        return Err(format!(
            "{what} refers to wire index {wi}, but the save has {} wire{}",
            wires.len(),
            if wires.len() == 1 { "" } else { "s" }
        ));
    }
    let n = wires[wi as usize].segments;
    let si = int(v, "segmentIndex").unwrap_or(0);
    let seg = if si < 0 || si as usize >= n {
        notes.push(format!(
            "{what} names segment index {si} on a wire of {n} segments; it is moved to the nearest segment."
        ));
        si.clamp(0, n as i64 - 1) as usize + 1
    } else {
        si as usize + 1
    };
    Ok(Place::segment_centre(wi as usize, seg, n))
}

/// Read an Antenna Studio save into a model. `name` is used in error messages.
pub fn import(name: &str, data: &[u8]) -> Result<AntennaModel, String> {
    let v: Value =
        serde_json::from_slice(data).map_err(|e| format!("{name}: not valid JSON ({e})"))?;
    if !v.is_object() {
        return Err(format!(
            "{name}: the JSON is not an object, so not a VE3KSM Antenna Studio save"
        ));
    }
    let wires_json = v
        .get("wires")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .ok_or_else(|| format!("{name}: no wires found, so not a VE3KSM Antenna Studio save"))?;
    let mut notes: Vec<String> = Vec::new();

    // Wires.
    let mut wires: Vec<Wire> = Vec::with_capacity(wires_json.len());
    let mut conductivities: Vec<Option<f64>> = Vec::with_capacity(wires_json.len());
    let mut coated = 0usize;
    let mut tapered: Vec<String> = Vec::new();
    let mut steel = false;
    let mut unknown_materials: Vec<String> = Vec::new();
    for (i, w) in wires_json.iter().enumerate() {
        let coord = |k: &str| num(w, k).unwrap_or(0.0);
        let a = [coord("x1"), coord("y1"), coord("z1")];
        let b = [coord("x2"), coord("y2"), coord("z2")];
        let (rs, re) = (
            num(w, "radiusStart").unwrap_or(0.0),
            num(w, "radiusEnd").unwrap_or(0.0),
        );
        let mut radius_m = num(w, "radius").unwrap_or(0.0);
        if rs > 0.0 && re > 0.0 {
            radius_m = (rs + re) / 2.0;
            tapered.push(format!("wire {} ({rs} to {re} m)", i + 1));
        }
        if radius_m <= 0.0 {
            return Err(format!("{name}: wire {} has radius {radius_m} m", i + 1));
        }
        let segments = match int(w, "segments") {
            Some(n) if n >= 1 => n as usize,
            _ => {
                notes.push(format!(
                    "Wire {} has no segment count; the app's default of {DEFAULT_SEGMENTS} is used.",
                    i + 1
                ));
                DEFAULT_SEGMENTS
            }
        };
        let material = text(w, "material").unwrap_or("");
        let conductivity = match conductivity_of(material) {
            Ok(c) => {
                steel |= material.eq_ignore_ascii_case("steel");
                c
            }
            Err(other) => {
                if !unknown_materials.contains(&other) {
                    unknown_materials.push(other);
                }
                None
            }
        };
        if num(w, "coatingThickness").unwrap_or(0.0) > 0.0
            && num(w, "coatingEpsR").unwrap_or(1.0) > 1.0
        {
            coated += 1;
        }
        wires.push(Wire {
            a,
            b,
            radius_m,
            segments,
            conductivity: None,
        });
        conductivities.push(conductivity);
    }
    if conductivities.windows(2).all(|p| p[0] == p[1]) {
        // One material throughout: the model-wide value.
    } else {
        for (w, c) in wires.iter_mut().zip(&conductivities) {
            w.conductivity = *c;
        }
    }
    let conductivity = if wires.iter().all(|w| w.conductivity.is_none()) {
        conductivities[0]
    } else {
        None
    };
    if steel {
        notes.push("Steel wires have a relative permeability near 1000, which the model cannot hold; only a conductivity of 7e6 S/m is kept.".into());
    }
    if !unknown_materials.is_empty() {
        notes.push(format!(
            "Material{} {} not in Antenna Studio's list; such wires are read as lossless.",
            if unknown_materials.len() == 1 {
                ""
            } else {
                "s"
            },
            unknown_materials.join(", ")
        ));
    }
    if coated > 0 {
        notes.push(format!(
            "{coated} wire{} a dielectric coating, which the model cannot hold; {} read as bare.",
            if coated == 1 { " carries" } else { "s carry" },
            if coated == 1 { "it is" } else { "they are" }
        ));
    }
    if !tapered.is_empty() {
        notes.push(format!(
            "Tapered wires take the mean of their end radii: {}.",
            tapered.join("; ")
        ));
    }

    // Sources: a `sources` array, else the `source` object, else the app's default.
    let default_source = serde_json::json!({ "wireIndex": 0, "segmentIndex": 0, "voltage": 1.0 });
    let raw_sources: Vec<&Value> = match v.get("sources").and_then(Value::as_array) {
        Some(arr) if !arr.is_empty() => arr.iter().collect(),
        _ => match v.get("source").filter(|s| s.is_object()) {
            Some(s) => vec![s],
            None => {
                notes.push("The save has no source; the app's default (wire 1, first segment, 1 V) is used.".into());
                vec![&default_source]
            }
        },
    };
    let mut sources = Vec::with_capacity(raw_sources.len());
    for (k, s) in raw_sources.iter().enumerate() {
        let what = format!("source {}", k + 1);
        let at = place_of(s, &wires, &what, &mut notes).map_err(|e| format!("{name}: {e}"))?;
        let kind = match text(s, "type").or_else(|| text(s, "kind")) {
            Some(t) if t.eq_ignore_ascii_case("current") => SourceKind::Current,
            _ => SourceKind::Voltage,
        };
        sources.push(Source {
            at,
            kind,
            magnitude: num(s, "voltage")
                .or_else(|| num(s, "magnitude"))
                .unwrap_or(1.0),
            phase_deg: num(s, "phase")
                .or_else(|| num(s, "phaseDeg"))
                .unwrap_or(0.0),
        });
    }

    // Loads.
    let mut loads = Vec::new();
    for (k, l) in v
        .get("loads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let what = format!("load {}", k + 1);
        let at = match place_of(l, &wires, &what, &mut notes) {
            Ok(p) => p,
            Err(e) => {
                notes.push(format!("{e}; the load is left out."));
                continue;
            }
        };
        let (r, l_h, c_f) = (
            num(l, "r").unwrap_or(0.0),
            num(l, "l").unwrap_or(0.0),
            num(l, "c").unwrap_or(0.0),
        );
        let topology = text(l, "topology").unwrap_or("series_rlc");
        let empty = r == 0.0 && l_h == 0.0 && c_f == 0.0;
        let kind = match topology {
            "parallel_rlc" => {
                if empty {
                    notes.push(format!("Load {} is a parallel RLC with no parts (an open circuit); it is left out.", k + 1));
                    continue;
                }
                LoadKind::ParallelRlc { r, l_h, c_f }
            }
            other => {
                if other != "series_rlc" {
                    notes.push(format!(
                        "Load {} has topology {other:?}, which Antenna Studio does not define; it is read as a series RLC.",
                        k + 1
                    ));
                }
                if empty {
                    continue;
                }
                LoadKind::SeriesRlc { r, l_h, c_f }
            }
        };
        loads.push(Load { at, kind });
    }

    // Transmission lines.
    let mut lines = Vec::new();
    for (k, t) in v
        .get("transmissionLines")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let k1 = k + 1;
        let mut end = |key: &str| -> Result<LineEnd, String> {
            let e = t
                .get(key)
                .filter(|e| e.is_object())
                .ok_or_else(|| format!("transmission line {k1} has no end {key}"))?;
            match int(e, "wireIndex") {
                Some(-1) => Ok(LineEnd::Short),
                Some(-2) => Ok(LineEnd::Open),
                _ => place_of(
                    e,
                    &wires,
                    &format!("transmission line {k1} end {key}"),
                    &mut notes,
                )
                .map(LineEnd::At),
            }
        };
        let (a, b) = match end("a").and_then(|a| end("b").map(|b| (a, b))) {
            Ok(ends) => ends,
            Err(e) => {
                notes.push(format!("{e}; the line is left out."));
                continue;
            }
        };
        if !matches!(a, LineEnd::At(_)) && !matches!(b, LineEnd::At(_)) {
            notes.push(format!(
                "Transmission line {k1} has two stub ends and connects to nothing; it is left out."
            ));
            continue;
        }
        let z0_ohm = match num(t, "z0") {
            Some(z) if z > 0.0 => z,
            _ => {
                notes.push(format!(
                    "Transmission line {k1} has no Z0; 50 Ω is assumed."
                ));
                50.0
            }
        };
        let length = num(t, "length").unwrap_or(0.0);
        let velocity_factor = match num(t, "velocityFactor") {
            Some(vf) if vf > 0.0 && vf <= 1.0 => vf,
            _ => 1.0,
        };
        let loss = num(t, "lossDbPerM").unwrap_or(0.0);
        if loss > 0.0 {
            notes.push(format!(
                "Transmission line {k1}'s loss ({loss} dB/m) is not modelled; the line is lossless here."
            ));
        }
        lines.push(TransmissionLine {
            a,
            b,
            z0_ohm,
            length_m: (length > 0.0).then_some(length),
            velocity_factor,
            reversed: false,
        });
    }

    // Ground.
    let ground = match v.get("ground").filter(|g| g.is_object()) {
        Some(g) => match text(g, "type").unwrap_or("free_space") {
            "perfect" => Ground::Perfect,
            "real" => Ground::Real {
                eps_r: num(g, "permittivity").filter(|e| *e >= 1.0).unwrap_or(13.0),
                sigma: num(g, "conductivity")
                    .filter(|s| *s >= 0.0)
                    .unwrap_or(0.005),
            },
            "free_space" => Ground::FreeSpace,
            other => {
                notes.push(format!("Ground type {other:?} is not one Antenna Studio defines; free space is assumed."));
                Ground::FreeSpace
            }
        },
        None => {
            notes.push("The save has no ground section; free space is assumed.".into());
            Ground::FreeSpace
        }
    };

    // Frequency: the single-point value; a sweep's range is noted.
    let freq_mhz = match v.get("frequency").filter(|f| f.is_object()) {
        Some(f) => {
            let single = num(f, "frequencyMhz").filter(|x| *x > 0.0);
            let (start, end) = (
                num(f, "freqStart").unwrap_or(0.0),
                num(f, "freqEnd").unwrap_or(0.0),
            );
            if text(f, "mode") == Some("sweep") {
                notes.push(format!(
                    "The save is set to a frequency sweep ({start} to {end} MHz); the model takes {}.",
                    match single {
                        Some(x) => format!("its single-point frequency, {x} MHz"),
                        None => "the middle of the sweep".to_string(),
                    }
                ));
            }
            match single {
                Some(x) => x,
                None if start > 0.0 && end >= start => (start + end) / 2.0,
                None => {
                    notes.push(format!("The save has no usable frequency; the app's default of {DEFAULT_MHZ} MHz is used."));
                    DEFAULT_MHZ
                }
            }
        }
        None => {
            notes.push(format!("The save has no frequency section; the app's default of {DEFAULT_MHZ} MHz is used."));
            DEFAULT_MHZ
        }
    };

    Ok(AntennaModel {
        title: text(&v, "title")
            .or_else(|| text(&v, "name"))
            .unwrap_or("")
            .trim()
            .to_string(),
        freq_mhz,
        wires,
        sources,
        loads,
        lines,
        ground,
        conductivity,
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIPOLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/antennas/ve3ksm_dipole.json"
    );

    fn read(json: &str) -> Result<AntennaModel, String> {
        let m = import("test.json", json.as_bytes())?;
        m.validate()?;
        Ok(m)
    }

    #[test]
    fn dipole_fixture() {
        let data = std::fs::read(DIPOLE).unwrap();
        assert!(looks_like(&data));
        let m = import("ve3ksm_dipole.json", &data).unwrap();
        m.validate().unwrap();
        assert!(
            m.title.is_empty(),
            "the save has no title; the caller uses the file stem"
        );
        assert_eq!(m.freq_mhz, 14.2);
        assert_eq!(m.wires.len(), 1);
        let w = &m.wires[0];
        assert_eq!((w.a, w.b), ([-5.1, 0.0, 10.0], [5.1, 0.0, 10.0]));
        assert_eq!((w.radius_m, w.segments), (0.001, 21));
        assert_eq!(m.conductivity, Some(5.8e7));
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.005
            }
        );
        assert_eq!(m.sources.len(), 1);
        let s = &m.sources[0];
        assert_eq!(s.at.wire, 0);
        assert!(
            (s.at.t - 0.5).abs() < 1e-12,
            "segmentIndex 10 of 21 is the middle segment"
        );
        assert_eq!(
            (s.kind, s.magnitude, s.phase_deg),
            (SourceKind::Voltage, 1.0, 0.0)
        );
        assert_eq!(m.loads.len(), 1);
        assert!((m.loads[0].at.t - 15.5 / 21.0).abs() < 1e-12);
        assert_eq!(
            m.loads[0].kind,
            LoadKind::SeriesRlc {
                r: 0.0,
                l_h: 2e-6,
                c_f: 0.0
            }
        );
        assert_eq!(m.lines.len(), 1);
        let t = &m.lines[0];
        assert_eq!(t.a, LineEnd::At(Place { wire: 0, t: 0.5 }));
        assert_eq!(t.b, LineEnd::Short);
        assert_eq!(
            (t.z0_ohm, t.length_m, t.velocity_factor, t.reversed),
            (450.0, Some(3.5), 0.9, false)
        );
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn tolerant_of_variants_and_defaults() {
        let json = r#"{
            "wires": [
                {"x1": 0, "y1": 0, "z1": 1, "x2": 0, "y2": 0, "z2": 6, "radius": 0.002, "segments": 9, "material": "aluminum"},
                {"x1": 0, "y1": 0, "z1": 6, "x2": 0, "y2": 3, "z2": 6, "radiusStart": 0.002, "radiusEnd": 0.001, "material": "steel", "coatingThickness": 0.001, "coatingEpsR": 3.0}
            ],
            "sources": [
                {"wireIndex": 0, "segmentIndex": 0, "voltage": 2.0, "phase": 90},
                {"wireIndex": 1, "segmentIndex": 40, "voltage": 1.0}
            ],
            "loads": [
                {"wireIndex": 0, "segmentIndex": 4, "topology": "parallel_rlc", "r": 0, "l": 0, "c": 0},
                {"wireIndex": 0, "segmentIndex": 4, "topology": "parallel_rlc", "r": 0, "l": 1e-6, "c": 1e-10},
                {"wireIndex": 7, "segmentIndex": 0, "topology": "series_rlc", "r": 1, "l": 0, "c": 0}
            ],
            "transmissionLines": [
                {"a": {"wireIndex": 0, "segmentIndex": 0}, "b": {"wireIndex": -2, "segmentIndex": 0}, "length": 2.0, "velocityFactor": 0.66, "lossDbPerM": 0.01}
            ],
            "ground": {"type": "perfect"}
        }"#;
        let m = read(json).unwrap();
        assert_eq!(m.freq_mhz, DEFAULT_MHZ);
        assert_eq!(m.ground, Ground::Perfect);
        assert_eq!(m.wires[1].segments, DEFAULT_SEGMENTS);
        assert_eq!(m.wires[1].radius_m, 0.0015);
        assert_eq!(m.conductivity, None);
        assert_eq!(
            (m.wires[0].conductivity, m.wires[1].conductivity),
            (Some(3.5e7), Some(7.0e6))
        );
        assert_eq!(m.sources.len(), 2);
        assert_eq!(
            (m.sources[0].magnitude, m.sources[0].phase_deg),
            (2.0, 90.0)
        );
        assert!((m.sources[0].at.t - 0.5 / 9.0).abs() < 1e-12);
        assert!(
            (m.sources[1].at.t - 10.5 / 11.0).abs() < 1e-12,
            "segment 40 is clamped to the last"
        );
        assert_eq!(
            m.loads.len(),
            1,
            "the empty parallel load and the one on a missing wire are left out"
        );
        assert_eq!(m.lines.len(), 1);
        assert_eq!(m.lines[0].b, LineEnd::Open);
        assert_eq!(
            (
                m.lines[0].z0_ohm,
                m.lines[0].length_m,
                m.lines[0].velocity_factor
            ),
            (50.0, Some(2.0), 0.66)
        );
        let text = m.notes.join(" ");
        for word in [
            "frequency section",
            "Steel",
            "coating",
            "Tapered",
            "nearest segment",
            "open circuit",
            "wire index 7",
            "Z0",
            "loss",
        ] {
            assert!(text.contains(word), "{word}: {text}");
        }
        let m = read(r#"{"wires": [{"x1": -5, "y1": 0, "z1": 10, "x2": 5, "y2": 0, "z2": 10, "radius": 0.001, "segments": 11}], "frequency": {"mode": "sweep", "freqStart": 13, "freqEnd": 15, "freqSteps": 50}}"#).unwrap();
        assert_eq!(m.freq_mhz, 14.0);
        assert!(
            m.notes.iter().any(|n| n.contains("sweep"))
                && m.notes.iter().any(|n| n.contains("no source"))
        );
        assert!((m.sources[0].at.t - 0.5 / 11.0).abs() < 1e-12);
    }

    #[test]
    fn refusals_and_detection() {
        assert!(read("").unwrap_err().contains("not valid JSON"));
        assert!(read("[]").unwrap_err().contains("not an object"));
        assert!(read(r#"{"wires": []}"#).unwrap_err().contains("no wires"));
        assert!(read(r#"{"wires": [{"x1": 0, "y1": 0, "z1": 0, "x2": 1, "y2": 0, "z2": 0, "radius": 0, "segments": 5}]}"#)
            .unwrap_err()
            .contains("radius"));
        assert!(read(r#"{"wires": [{"x1": 0, "y1": 0, "z1": 0, "x2": 1, "y2": 0, "z2": 0, "radius": 0.001, "segments": 5}], "source": {"wireIndex": 3, "segmentIndex": 0, "voltage": 1}}"#)
            .unwrap_err()
            .contains("wire index 3"));
        assert!(looks_like(b"  {\"wires\": [], \"version\": 1}"));
        assert!(!looks_like(b"{\"foo\": 1}"));
        assert!(!looks_like(b"[{\"wires\": []}]"));
        assert!(!looks_like(b""));
        assert_eq!(conductivity_of("Copper"), Ok(Some(5.8e7)));
        assert_eq!(conductivity_of(""), Ok(None));
        assert!(conductivity_of("unobtainium").is_err());
    }
}
