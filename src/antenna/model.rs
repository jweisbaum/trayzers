//! Normalised description of a wire antenna, as imported from EZNEC, MMANA-GAL,
//! a NEC-2 deck or VE3KSM Antenna Studio.
//!
//! Every importer produces this structure; the solver reads only this
//! structure. Positions on a wire are fractions of its length from end `a`
//! (0) to end `b` (1), so a source at the centre of the 6th of 11 segments is
//! `t = 5.5 / 11`. The solver cuts a segment wherever a source or load sits so
//! that a current node lands exactly there.

use num_complex::Complex64;
use serde_json::{json, Value};

pub const C0_M_S: f64 = 299_792_458.0;
pub const MU0: f64 = 4e-7 * std::f64::consts::PI;
pub const EPS0: f64 = 1.0 / (MU0 * C0_M_S * C0_M_S);
/// Wave impedance of free space, ohms.
pub const ETA0: f64 = MU0 * C0_M_S;

#[derive(Clone, Debug, PartialEq)]
pub struct AntennaModel {
    pub title: String,
    /// Design frequency, MHz.
    pub freq_mhz: f64,
    pub wires: Vec<Wire>,
    pub sources: Vec<Source>,
    pub loads: Vec<Load>,
    pub lines: Vec<TransmissionLine>,
    pub ground: Ground,
    /// Bulk conductivity of the wire material, S/m; None is lossless.
    /// A wire's own `conductivity` overrides it.
    pub conductivity: Option<f64>,
    /// What the importer approximated or left out, one sentence each.
    pub notes: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    /// End 1, metres (x, y, z).
    pub a: [f64; 3],
    /// End 2, metres.
    pub b: [f64; 3],
    pub radius_m: f64,
    /// Requested segment count; 0 lets the solver choose from the wavelength.
    pub segments: usize,
    /// Conductivity override for this wire, S/m.
    pub conductivity: Option<f64>,
}

impl Wire {
    pub fn length_m(&self) -> f64 {
        let d = [
            self.b[0] - self.a[0],
            self.b[1] - self.a[1],
            self.b[2] - self.a[2],
        ];
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    }

    /// Point at fraction `t` of the way from end `a` to end `b`.
    pub fn point(&self, t: f64) -> [f64; 3] {
        [
            self.a[0] + (self.b[0] - self.a[0]) * t,
            self.a[1] + (self.b[1] - self.a[1]) * t,
            self.a[2] + (self.b[2] - self.a[2]) * t,
        ]
    }

    /// Unit vector from end `a` to end `b`.
    pub fn direction(&self) -> [f64; 3] {
        let l = self.length_m().max(1e-12);
        [
            (self.b[0] - self.a[0]) / l,
            (self.b[1] - self.a[1]) / l,
            (self.b[2] - self.a[2]) / l,
        ]
    }
}

/// A point on a wire: wire index and fraction of the wire length from end `a`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub wire: usize,
    pub t: f64,
}

impl Place {
    /// Centre of segment `seg` (1-based) of a wire cut into `n` segments, the
    /// NEC/EZNEC way of naming a position.
    pub fn segment_centre(wire: usize, seg: usize, n: usize) -> Self {
        let n = n.max(1) as f64;
        Self {
            wire,
            t: ((seg.max(1) as f64) - 0.5) / n,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Voltage,
    Current,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    pub at: Place,
    pub kind: SourceKind,
    /// Volts or amperes (peak); only ratios between sources matter.
    pub magnitude: f64,
    pub phase_deg: f64,
}

impl Source {
    pub fn phasor(&self) -> Complex64 {
        Complex64::from_polar(self.magnitude, self.phase_deg.to_radians())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadKind {
    /// Fixed R + jX, ohms, at every frequency.
    Impedance { r: f64, x: f64 },
    /// Series R, L (henries), C (farads); a zero part is absent.
    SeriesRlc { r: f64, l_h: f64, c_f: f64 },
    /// Parallel R, L, C; a zero part is absent.
    ParallelRlc { r: f64, l_h: f64, c_f: f64 },
    /// R and L in series, that branch in parallel with C.
    Trap { r: f64, l_h: f64, c_f: f64 },
    /// Z(s) = Σ num[i] s^i / Σ den[i] s^i with s = jω.
    Laplace { num: Vec<f64>, den: Vec<f64> },
}

impl LoadKind {
    /// Impedance at `f_hz`, ohms.
    pub fn impedance(&self, f_hz: f64) -> Complex64 {
        let w = 2.0 * std::f64::consts::PI * f_hz.max(1e-9);
        let j = Complex64::new(0.0, 1.0);
        match *self {
            LoadKind::Impedance { r, x } => Complex64::new(r, x),
            LoadKind::SeriesRlc { r, l_h, c_f } => {
                let mut z = Complex64::new(r, w * l_h);
                if c_f > 0.0 {
                    z -= j / (w * c_f);
                }
                z
            }
            LoadKind::ParallelRlc { r, l_h, c_f } => {
                let mut y = Complex64::new(0.0, 0.0);
                if r > 0.0 {
                    y += 1.0 / r;
                }
                if l_h > 0.0 {
                    y -= j / (w * l_h);
                }
                if c_f > 0.0 {
                    y += j * w * c_f;
                }
                if y.norm() < 1e-30 {
                    Complex64::new(1e30, 0.0)
                } else {
                    1.0 / y
                }
            }
            LoadKind::Trap { r, l_h, c_f } => {
                let z_rl = Complex64::new(r, w * l_h);
                if c_f <= 0.0 {
                    return z_rl;
                }
                let y = 1.0 / z_rl + j * w * c_f;
                if y.norm() < 1e-30 {
                    Complex64::new(1e30, 0.0)
                } else {
                    1.0 / y
                }
            }
            LoadKind::Laplace { ref num, ref den } => {
                let s = j * w;
                let poly = |c: &[f64]| -> Complex64 {
                    c.iter()
                        .rev()
                        .fold(Complex64::new(0.0, 0.0), |acc, &k| acc * s + k)
                };
                let d = poly(den);
                if d.norm() < 1e-30 {
                    Complex64::new(1e30, 0.0)
                } else {
                    poly(num) / d
                }
            }
        }
    }

    pub fn label(&self) -> String {
        match *self {
            LoadKind::Impedance { r, x } => format!("{r:.3} {x:+.3}j Ω"),
            LoadKind::SeriesRlc { r, l_h, c_f } => {
                format!(
                    "series R {r:.3} Ω, L {:.4} µH, C {:.3} pF",
                    l_h * 1e6,
                    c_f * 1e12
                )
            }
            LoadKind::ParallelRlc { r, l_h, c_f } => {
                format!(
                    "parallel R {r:.3} Ω, L {:.4} µH, C {:.3} pF",
                    l_h * 1e6,
                    c_f * 1e12
                )
            }
            LoadKind::Trap { r, l_h, c_f } => {
                format!(
                    "trap R {r:.3} Ω, L {:.4} µH, C {:.3} pF",
                    l_h * 1e6,
                    c_f * 1e12
                )
            }
            LoadKind::Laplace { .. } => "Laplace Z(s)".to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub at: Place,
    pub kind: LoadKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineEnd {
    At(Place),
    /// Stub end left open.
    Open,
    /// Stub end shorted.
    Short,
}

/// A lossless transmission line between two points of the structure, or a
/// stub from one point to an open or short.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TransmissionLine {
    pub a: LineEnd,
    pub b: LineEnd,
    pub z0_ohm: f64,
    /// Physical length, metres; None means the straight-line distance between the ends.
    pub length_m: Option<f64>,
    pub velocity_factor: f64,
    /// Conductors crossed at end `b` (a 180° phase reversal).
    pub reversed: bool,
}

impl TransmissionLine {
    /// Electrical length in radians at `f_hz`, given the wires for an unspecified length.
    pub fn beta_length(&self, f_hz: f64, wires: &[Wire]) -> f64 {
        let len = self.length_m.unwrap_or_else(|| match (self.a, self.b) {
            (LineEnd::At(p), LineEnd::At(q)) => {
                let (wp, wq) = (wires.get(p.wire), wires.get(q.wire));
                match (wp, wq) {
                    (Some(wp), Some(wq)) => {
                        let (r, s) = (wp.point(p.t), wq.point(q.t));
                        ((r[0] - s[0]).powi(2) + (r[1] - s[1]).powi(2) + (r[2] - s[2]).powi(2))
                            .sqrt()
                    }
                    _ => 0.0,
                }
            }
            _ => 0.0,
        });
        let vf = if self.velocity_factor > 0.0 {
            self.velocity_factor.min(1.0)
        } else {
            1.0
        };
        2.0 * std::f64::consts::PI * f_hz * len / (C0_M_S * vf)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ground {
    FreeSpace,
    Perfect,
    /// Real ground: relative permittivity and conductivity (S/m). The solver
    /// uses it MININEC-style: perfect ground for the currents, Fresnel
    /// reflection in the far field.
    Real {
        eps_r: f64,
        sigma: f64,
    },
}

impl Ground {
    pub fn label(&self) -> String {
        match *self {
            Ground::FreeSpace => "free space".into(),
            Ground::Perfect => "perfect ground".into(),
            Ground::Real { eps_r, sigma } => format!("real ground εr {eps_r}, σ {sigma} S/m"),
        }
    }

    pub fn has_ground(&self) -> bool {
        !matches!(self, Ground::FreeSpace)
    }
}

impl AntennaModel {
    pub fn wavelength_m(&self) -> f64 {
        C0_M_S / (self.freq_mhz.max(1e-6) * 1e6)
    }

    pub fn freq_hz(&self) -> f64 {
        self.freq_mhz * 1e6
    }

    /// Structural checks every importer's output must pass.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.freq_mhz.is_finite() && self.freq_mhz > 0.0) {
            return Err(format!("frequency {} MHz is not usable", self.freq_mhz));
        }
        if self.wires.is_empty() {
            return Err("the model has no wires".into());
        }
        for (i, w) in self.wires.iter().enumerate() {
            if !(w.radius_m.is_finite() && w.radius_m > 0.0) {
                return Err(format!("wire {} has radius {} m", i + 1, w.radius_m));
            }
            let l = w.length_m();
            if !(l.is_finite() && l > 1e-6) {
                return Err(format!("wire {} has length {l} m", i + 1));
            }
            if w.a.iter().chain(w.b.iter()).any(|v| !v.is_finite()) {
                return Err(format!("wire {} has a non-finite coordinate", i + 1));
            }
            if self.ground.has_ground() && (w.a[2] < -1e-9 || w.b[2] < -1e-9) {
                return Err(format!("wire {} is below ground", i + 1));
            }
        }
        if self.sources.is_empty() {
            return Err("the model has no source".into());
        }
        let check = |p: Place, what: &str| -> Result<(), String> {
            if p.wire >= self.wires.len() {
                return Err(format!(
                    "{what} refers to wire {}, which does not exist",
                    p.wire + 1
                ));
            }
            if !(-1e-9..=1.0 + 1e-9).contains(&p.t) || !p.t.is_finite() {
                return Err(format!(
                    "{what} is at fraction {} of wire {}",
                    p.t,
                    p.wire + 1
                ));
            }
            Ok(())
        };
        for s in &self.sources {
            check(s.at, "a source")?;
        }
        for l in &self.loads {
            check(l.at, "a load")?;
        }
        for t in &self.lines {
            for e in [t.a, t.b] {
                if let LineEnd::At(p) = e {
                    check(p, "a transmission line end")?;
                }
            }
            if !(t.z0_ohm.is_finite() && t.z0_ohm > 0.0) {
                return Err(format!("a transmission line has Z0 {} Ω", t.z0_ohm));
            }
        }
        Ok(())
    }

    /// One-line description: wires, frequency, ground.
    pub fn summary(&self) -> String {
        let segs: usize = self.wires.iter().map(|w| w.segments).sum();
        format!(
            "{} wire{} ({} segment{}), {} source{}, {} load{}, {} line{}, {} MHz, {}",
            self.wires.len(),
            if self.wires.len() == 1 { "" } else { "s" },
            segs,
            if segs == 1 { "" } else { "s" },
            self.sources.len(),
            if self.sources.len() == 1 { "" } else { "s" },
            self.loads.len(),
            if self.loads.len() == 1 { "" } else { "s" },
            self.lines.len(),
            if self.lines.len() == 1 { "" } else { "s" },
            self.freq_mhz,
            self.ground.label()
        )
    }

    /// Largest horizontal extent and height, metres (for drawing).
    pub fn extent_m(&self) -> (f64, f64) {
        let mut r = 0.0f64;
        let mut h = 0.0f64;
        for w in &self.wires {
            for p in [w.a, w.b] {
                r = r.max((p[0] * p[0] + p[1] * p[1]).sqrt());
                h = h.max(p[2]);
            }
        }
        (r, h)
    }

    pub fn to_json(&self) -> Value {
        let place = |p: Place| json!({ "wire": p.wire, "t": p.t });
        let line_end = |e: LineEnd| match e {
            LineEnd::At(p) => json!({ "at": place(p) }),
            LineEnd::Open => json!("open"),
            LineEnd::Short => json!("short"),
        };
        json!({
            "version": 1,
            "title": self.title,
            "freq_mhz": self.freq_mhz,
            "ground": match self.ground {
                Ground::FreeSpace => json!({ "type": "free_space" }),
                Ground::Perfect => json!({ "type": "perfect" }),
                Ground::Real { eps_r, sigma } => json!({ "type": "real", "eps_r": eps_r, "sigma": sigma }),
            },
            "conductivity": self.conductivity,
            "wires": self.wires.iter().map(|w| json!({
                "a": w.a, "b": w.b, "radius_m": w.radius_m, "segments": w.segments,
                "conductivity": w.conductivity,
            })).collect::<Vec<_>>(),
            "sources": self.sources.iter().map(|s| json!({
                "at": place(s.at),
                "kind": match s.kind { SourceKind::Voltage => "voltage", SourceKind::Current => "current" },
                "magnitude": s.magnitude, "phase_deg": s.phase_deg,
            })).collect::<Vec<_>>(),
            "loads": self.loads.iter().map(|l| {
                let kind = match &l.kind {
                    LoadKind::Impedance { r, x } => json!({ "type": "impedance", "r": r, "x": x }),
                    LoadKind::SeriesRlc { r, l_h, c_f } => json!({ "type": "series_rlc", "r": r, "l_h": l_h, "c_f": c_f }),
                    LoadKind::ParallelRlc { r, l_h, c_f } => json!({ "type": "parallel_rlc", "r": r, "l_h": l_h, "c_f": c_f }),
                    LoadKind::Trap { r, l_h, c_f } => json!({ "type": "trap", "r": r, "l_h": l_h, "c_f": c_f }),
                    LoadKind::Laplace { num, den } => json!({ "type": "laplace", "num": num, "den": den }),
                };
                json!({ "at": place(l.at), "kind": kind })
            }).collect::<Vec<_>>(),
            "lines": self.lines.iter().map(|t| json!({
                "a": line_end(t.a), "b": line_end(t.b), "z0_ohm": t.z0_ohm,
                "length_m": t.length_m, "velocity_factor": t.velocity_factor, "reversed": t.reversed,
            })).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }

    pub fn from_json(v: &Value) -> Result<Self, String> {
        let f = |v: &Value, k: &str| -> Result<f64, String> {
            v.get(k)
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("missing number '{k}'"))
        };
        let place = |v: &Value| -> Result<Place, String> {
            Ok(Place {
                wire: v
                    .get("wire")
                    .and_then(Value::as_u64)
                    .ok_or("missing 'wire'")? as usize,
                t: f(v, "t")?,
            })
        };
        let xyz = |v: &Value, k: &str| -> Result<[f64; 3], String> {
            let a = v
                .get(k)
                .and_then(Value::as_array)
                .ok_or_else(|| format!("missing point '{k}'"))?;
            if a.len() != 3 {
                return Err(format!("point '{k}' needs 3 numbers"));
            }
            let mut out = [0.0; 3];
            for (i, x) in a.iter().enumerate() {
                out[i] = x
                    .as_f64()
                    .ok_or_else(|| format!("point '{k}' is not numeric"))?;
            }
            Ok(out)
        };
        let ground = match v.get("ground") {
            Some(g) => match g
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("free_space")
            {
                "perfect" => Ground::Perfect,
                "real" => Ground::Real {
                    eps_r: f(g, "eps_r")?,
                    sigma: f(g, "sigma")?,
                },
                _ => Ground::FreeSpace,
            },
            None => Ground::FreeSpace,
        };
        let arr = |k: &str| -> Vec<Value> {
            v.get(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut wires = Vec::new();
        for w in arr("wires") {
            wires.push(Wire {
                a: xyz(&w, "a")?,
                b: xyz(&w, "b")?,
                radius_m: f(&w, "radius_m")?,
                segments: w.get("segments").and_then(Value::as_u64).unwrap_or(0) as usize,
                conductivity: w.get("conductivity").and_then(Value::as_f64),
            });
        }
        let mut sources = Vec::new();
        for s in arr("sources") {
            sources.push(Source {
                at: place(s.get("at").ok_or("source without 'at'")?)?,
                kind: match s.get("kind").and_then(Value::as_str).unwrap_or("voltage") {
                    "current" => SourceKind::Current,
                    _ => SourceKind::Voltage,
                },
                magnitude: s.get("magnitude").and_then(Value::as_f64).unwrap_or(1.0),
                phase_deg: s.get("phase_deg").and_then(Value::as_f64).unwrap_or(0.0),
            });
        }
        let mut loads = Vec::new();
        for l in arr("loads") {
            let k = l.get("kind").ok_or("load without 'kind'")?;
            let kind = match k.get("type").and_then(Value::as_str).unwrap_or("impedance") {
                "series_rlc" => LoadKind::SeriesRlc {
                    r: f(k, "r")?,
                    l_h: f(k, "l_h")?,
                    c_f: f(k, "c_f")?,
                },
                "parallel_rlc" => LoadKind::ParallelRlc {
                    r: f(k, "r")?,
                    l_h: f(k, "l_h")?,
                    c_f: f(k, "c_f")?,
                },
                "trap" => LoadKind::Trap {
                    r: f(k, "r")?,
                    l_h: f(k, "l_h")?,
                    c_f: f(k, "c_f")?,
                },
                "laplace" => {
                    let coeffs = |n: &str| -> Vec<f64> {
                        k.get(n)
                            .and_then(Value::as_array)
                            .map(|a| a.iter().filter_map(Value::as_f64).collect())
                            .unwrap_or_default()
                    };
                    LoadKind::Laplace {
                        num: coeffs("num"),
                        den: coeffs("den"),
                    }
                }
                _ => LoadKind::Impedance {
                    r: f(k, "r")?,
                    x: f(k, "x")?,
                },
            };
            loads.push(Load {
                at: place(l.get("at").ok_or("load without 'at'")?)?,
                kind,
            });
        }
        let line_end = |v: &Value| -> Result<LineEnd, String> {
            match v.as_str() {
                Some("open") => Ok(LineEnd::Open),
                Some("short") => Ok(LineEnd::Short),
                _ => Ok(LineEnd::At(place(
                    v.get("at").ok_or("line end without 'at'")?,
                )?)),
            }
        };
        let mut lines = Vec::new();
        for t in arr("lines") {
            lines.push(TransmissionLine {
                a: line_end(t.get("a").ok_or("line without 'a'")?)?,
                b: line_end(t.get("b").ok_or("line without 'b'")?)?,
                z0_ohm: f(&t, "z0_ohm")?,
                length_m: t.get("length_m").and_then(Value::as_f64),
                velocity_factor: t
                    .get("velocity_factor")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0),
                reversed: t.get("reversed").and_then(Value::as_bool).unwrap_or(false),
            });
        }
        Ok(Self {
            title: v
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            freq_mhz: f(v, "freq_mhz")?,
            wires,
            sources,
            loads,
            lines,
            ground,
            conductivity: v.get("conductivity").and_then(Value::as_f64),
            notes: arr("notes")
                .iter()
                .filter_map(|n| n.as_str().map(str::to_string))
                .collect(),
        })
    }

    #[cfg(test)]
    /// A resonant half-wave dipole at `freq_mhz`, `height_m` above the ground
    /// (free space when `ground` says so), along the x axis.
    pub fn dipole(freq_mhz: f64, height_m: f64, ground: Ground) -> Self {
        let lam = C0_M_S / (freq_mhz * 1e6);
        let half = 0.4758 * lam / 2.0;
        Self {
            title: format!("{freq_mhz} MHz dipole"),
            freq_mhz,
            wires: vec![Wire {
                a: [-half, 0.0, height_m],
                b: [half, 0.0, height_m],
                radius_m: 0.001,
                segments: 21,
                conductivity: None,
            }],
            sources: vec![Source {
                at: Place { wire: 0, t: 0.5 },
                kind: SourceKind::Voltage,
                magnitude: 1.0,
                phase_deg: 0.0,
            }],
            loads: Vec::new(),
            lines: Vec::new(),
            ground,
            conductivity: None,
            notes: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let mut m = AntennaModel::dipole(
            14.1,
            10.0,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.005,
            },
        );
        m.loads.push(Load {
            at: Place { wire: 0, t: 0.25 },
            kind: LoadKind::Trap {
                r: 0.5,
                l_h: 2e-6,
                c_f: 50e-12,
            },
        });
        m.lines.push(TransmissionLine {
            a: LineEnd::At(Place { wire: 0, t: 0.5 }),
            b: LineEnd::Open,
            z0_ohm: 450.0,
            length_m: Some(3.2),
            velocity_factor: 0.9,
            reversed: true,
        });
        m.notes.push("test".into());
        let back = AntennaModel::from_json(&m.to_json()).unwrap();
        assert_eq!(back, m);
        back.validate().unwrap();
    }

    #[test]
    fn load_impedances() {
        let f = 14.1e6;
        let w = 2.0 * std::f64::consts::PI * f;
        let z = LoadKind::SeriesRlc {
            r: 1.0,
            l_h: 1e-6,
            c_f: 0.0,
        }
        .impedance(f);
        assert!((z.re - 1.0).abs() < 1e-9 && (z.im - w * 1e-6).abs() < 1e-6);
        // A trap resonant at f has a very high impedance there.
        let l = 1e-6;
        let c = 1.0 / (w * w * l);
        let zt = LoadKind::Trap {
            r: 0.0,
            l_h: l,
            c_f: c,
        }
        .impedance(f);
        assert!(zt.norm() > 1e6, "{zt}");
        // Laplace Z(s) = s L is an inductor.
        let zl = LoadKind::Laplace {
            num: vec![0.0, l],
            den: vec![1.0],
        }
        .impedance(f);
        assert!((zl.im - w * l).abs() < 1e-6 && zl.re.abs() < 1e-9);
    }

    #[test]
    fn validation_catches_bad_models() {
        let mut m = AntennaModel::dipole(7.1, 10.0, Ground::Perfect);
        m.validate().unwrap();
        m.sources[0].at.wire = 3;
        assert!(m.validate().is_err());
        let mut m = AntennaModel::dipole(7.1, -1.0, Ground::Perfect);
        assert!(m.validate().is_err());
        m.ground = Ground::FreeSpace;
        m.validate().unwrap();
    }

    #[test]
    fn segment_centre_fractions() {
        let p = Place::segment_centre(0, 6, 11);
        assert!((p.t - 0.5).abs() < 1e-12);
        assert!((Place::segment_centre(0, 1, 10).t - 0.05).abs() < 1e-12);
    }
}
