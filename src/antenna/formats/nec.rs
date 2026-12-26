//! NEC wire card decks (`.nec`), as EZNEC Pro, 4nec2, VE3KSM Antenna Studio,
//! AN-SOF, xnec2c and hand editing write them.
//!
//! Cards are read free-format (fields separated by blanks or commas, an
//! empty comma field being zero) or in the fixed columns of classic decks,
//! case-insensitively, with Fortran `D` exponents allowed. The first `CM`
//! line is the title. Geometry: `GW` (tag, segments, ends, radius; a zero
//! radius takes the mean of the following `GC` taper card's radii), `GS`
//! scale, `GM` move/rotate/copy with tag increments, `GX` reflection, `GR`
//! rotational copies, `GA` arcs and `GH` helices as polylines of
//! one-segment wires, `GE`. Controls: `FR` (the first frequency of a
//! sweep), `GN` (−1 free space, 1 perfect, 0/2/3 real with εr and σ; `GE 1`
//! without a `GN` card is perfect ground, as in NEC), `EX` (types 0 and 5
//! voltage sources, 4 with a tag and 6 current sources; plane waves noted
//! and skipped), `LD` (0/1 lumped series/parallel RLC, 2/3 per-length RLC
//! turned into one lumped load per segment, 4 R + jX, 5 wire conductivity
//! on a tag or on every wire, −1 clears the loads), `TL` (Z0, negative for a
//! crossed line; length 0 means the distance between the ends; shunt
//! admittances noted). A tag may span several `GW` cards: NEC numbers the
//! segments across them in order, and tag 0 numbers them across the whole
//! structure; both resolve to the right wire and segment centre.
//!
//! Noted and left out: `NT` networks, `GD` second media and `GN` radial
//! screens or cliffs, surface patches, `GF` Green's-function files,
//! frequency sweeps beyond the first step, and cards this reader does not
//! know. A deck without `FR` takes NEC's default of 299.8 MHz.

use super::super::model::{
    AntennaModel, Ground, LineEnd, Load, LoadKind, Place, Source, SourceKind, TransmissionLine,
    Wire,
};
use super::{decode_text, expr};

/// NEC's frequency when a deck has no `FR` card.
const NEC_DEFAULT_MHZ: f64 = 299.8;

/// True when some line starts with a `GW` card.
pub fn looks_like(data: &[u8]) -> bool {
    if data.iter().take(4096).any(|&b| b == 0) {
        return false;
    }
    let text = String::from_utf8_lossy(data);
    text.lines().any(|l| mnemonic(l).as_deref() == Some("GW"))
}

/// The two-letter card name, upper case, when the line looks like a card.
fn mnemonic(line: &str) -> Option<String> {
    let t = line.trim_start().as_bytes();
    if t.len() < 2 || !t[0].is_ascii_alphabetic() || !t[1].is_ascii_alphabetic() {
        return None;
    }
    let separated = t
        .get(2)
        .is_none_or(|c| matches!(c, b' ' | b'\t' | b',' | b'0'..=b'9' | b'-' | b'+' | b'.'));
    separated.then(|| String::from_utf8_lossy(&t[..2]).to_ascii_uppercase())
}

struct Card {
    line: usize,
    name: String,
    vals: Vec<f64>,
    text: String,
}

impl Card {
    fn int(&self, i: usize) -> i64 {
        self.vals.get(i).map_or(0, |v| v.round() as i64)
    }

    fn num(&self, i: usize) -> f64 {
        self.vals.get(i).copied().unwrap_or(0.0)
    }
}

fn parse_card(
    k: usize,
    line: &str,
    name: &str,
    vars: &mut expr::Vars,
) -> Result<Option<Card>, String> {
    let Some(mn) = mnemonic(line) else {
        return Ok(None);
    };
    let rest = &line.trim_start()[2..];
    if mn == "CM" || mn == "CE" {
        return Ok(Some(Card {
            line: k,
            name: mn,
            vals: Vec::new(),
            text: rest.trim().to_string(),
        }));
    }
    let rest = rest.split(['\'', '!', ';']).next().unwrap_or_default();
    let rest = rest.strip_prefix(',').unwrap_or(rest);
    if mn == "SY" {
        for pair in expr::fields(rest, false) {
            let (key, value) = pair
                .split_once('=')
                .ok_or_else(|| format!("{name} line {k}: expected SY variable=value"))?;
            let key = key.trim().to_ascii_uppercase();
            if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_') {
                return Err(format!("{name} line {k}: invalid variable name {key:?}"));
            }
            let value = expr::eval(value, vars, false)
                .map_err(|e| format!("{name} line {k}: SY {key} · {e}"))?;
            vars.insert(key, value);
        }
        return Ok(None);
    }
    let mut vals = Vec::new();
    // The original fixed-column GW format is A2,I3,I5,7F10.
    if mn == "GW" && rest.is_ascii() && rest.len() >= 78 && !rest.contains(',') {
        let fixed = std::iter::once(&rest[..3])
            .chain(std::iter::once(&rest[3..8]))
            .chain((0..7).map(|i| &rest[8 + i * 10..18 + i * 10]))
            .map(|s| {
                if s.trim().is_empty() {
                    Some(0.)
                } else {
                    super::parse_num(s)
                }
            })
            .collect::<Option<Vec<_>>>();
        if let Some(row) = fixed.filter(|r| r[1] >= 1.) {
            vals = row;
        }
    }
    if vals.is_empty() {
        for piece in expr::fields(rest, false) {
            let p = piece.trim();
            if p.is_empty() {
                vals.push(0.);
                continue;
            }
            for tok in expr::fields(p, true).into_iter().filter(|s| !s.is_empty()) {
                let val = if mn == "GW" && vals.len() == 8 && tok.starts_with('#') {
                    expr::eval(&tok[1..], vars, false).map(|n| expr::awg(n) * 0.5)
                } else {
                    expr::eval(tok, vars, false)
                };
                vals.push(val.map_err(|e| {
                    format!("{name} line {k}: field {tok:?} on card {mn} is not a number · {e}")
                })?);
            }
        }
    }
    Ok(Some(Card {
        line: k,
        name: mn,
        vals,
        text: String::new(),
    }))
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct NecWire {
    tag: i64,
    segments: usize,
    a: [f64; 3],
    b: [f64; 3],
    radius: f64,
}

impl NecWire {
    fn length(&self) -> f64 {
        ((self.a[0] - self.b[0]).powi(2)
            + (self.a[1] - self.b[1]).powi(2)
            + (self.a[2] - self.b[2]).powi(2))
        .sqrt()
    }
}

/// NEC's rotation: about x, then y, then z (radians).
fn rotate(p: [f64; 3], rot: [f64; 3]) -> [f64; 3] {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();
    let m = [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ];
    let row = |r: [f64; 3]| r[0] * p[0] + r[1] * p[1] + r[2] * p[2];
    [row(m[0]), row(m[1]), row(m[2])]
}

fn transform(w: &mut NecWire, rot: [f64; 3], shift: [f64; 3]) {
    for p in [&mut w.a, &mut w.b] {
        let r = rotate(*p, rot);
        *p = [r[0] + shift[0], r[1] + shift[1], r[2] + shift[2]];
    }
}

/// `GM ITSI NRPT ROX ROY ROZ XS YS ZS ITS`: move the wires from the first one
/// tagged ITS (all when 0), or make NRPT copies, each transformed once more
/// than the last and its tag raised by ITSI.
fn apply_gm(wires: &mut Vec<NecWire>, c: &Card) {
    let itsi = c.int(0);
    let nrpt = c.int(1).max(0);
    let rot = [
        c.num(2).to_radians(),
        c.num(3).to_radians(),
        c.num(4).to_radians(),
    ];
    let shift = [c.num(5), c.num(6), c.num(7)];
    let its = c.int(8);
    let start = if its > 0 {
        wires
            .iter()
            .position(|w| w.tag == its)
            .unwrap_or(wires.len())
    } else {
        0
    };
    if nrpt == 0 {
        for w in wires[start..].iter_mut() {
            transform(w, rot, shift);
        }
        return;
    }
    let mut base: Vec<NecWire> = wires[start..].to_vec();
    for k in 1..=nrpt {
        for w in &mut base {
            transform(w, rot, shift);
            let mut copy = w.clone();
            if copy.tag != 0 {
                copy.tag += itsi * k;
            }
            wires.push(copy);
        }
    }
}

/// `GX ITSI XYZ`: reflect the structure in the planes the three digits mark
/// (z first, then y, then x, each doubling the structure, as NEC does).
fn apply_gx(wires: &mut Vec<NecWire>, c: &Card) {
    let itsi = c.int(0);
    let flags = c.int(1).max(0);
    let planes = [
        (2usize, flags % 10 != 0),
        (1, (flags / 10) % 10 != 0),
        (0, (flags / 100) % 10 != 0),
    ];
    for (axis, on) in planes {
        if !on {
            continue;
        }
        let copies: Vec<NecWire> = wires
            .iter()
            .map(|w| {
                let mut m = w.clone();
                m.a[axis] = -m.a[axis];
                m.b[axis] = -m.b[axis];
                if m.tag != 0 {
                    m.tag += itsi;
                }
                m
            })
            .collect();
        wires.extend(copies);
    }
}

/// `GR ITSI NRPT`: NRPT copies of the structure around the z axis.
fn apply_gr(wires: &mut Vec<NecWire>, c: &Card) {
    let itsi = c.int(0);
    let n = c.int(1);
    if n < 2 {
        return;
    }
    let base: Vec<NecWire> = wires.clone();
    for k in 1..n {
        let ang = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
        for w in &base {
            let mut copy = w.clone();
            transform(&mut copy, [0.0, 0.0, ang], [0.0; 3]);
            if copy.tag != 0 {
                copy.tag += itsi * k;
            }
            wires.push(copy);
        }
    }
}

/// `GA ITG NS RADA ANG1 ANG2 RAD`: an arc in the xz plane about the origin,
/// built as NS straight one-segment wires.
fn arc(wires: &mut Vec<NecWire>, c: &Card, notes: &mut Vec<String>) {
    let tag = c.int(0);
    let ns = c.int(1).max(1) as usize;
    let rada = c.num(2);
    let (a1, a2) = (c.num(3).to_radians(), c.num(4).to_radians());
    let radius = c.num(5);
    let point = |i: usize| {
        let ang = a1 + (a2 - a1) * i as f64 / ns as f64;
        [rada * ang.cos(), 0.0, rada * ang.sin()]
    };
    for i in 0..ns {
        wires.push(NecWire {
            tag,
            segments: 1,
            a: point(i),
            b: point(i + 1),
            radius,
        });
    }
    notes.push(format!(
        "The GA arc (tag {tag}, radius {rada} m) is built as {ns} straight wires of one segment each."
    ));
}

/// `GH ITG NS S HL A1 B1 A2 B2 RAD`: a helix of NS segments, built as NS
/// straight one-segment wires; a negative length makes it left-handed.
fn helix(wires: &mut Vec<NecWire>, c: &Card, notes: &mut Vec<String>) {
    let tag = c.int(0);
    let ns = c.int(1);
    let (s, hl) = (c.num(2), c.num(3));
    let (a1, b1, a2, b2) = (c.num(4), c.num(5), c.num(6), c.num(7));
    let radius = c.num(8);
    if ns < 1 || s == 0.0 || hl == 0.0 {
        notes.push(format!(
            "Line {}: the GH helix (tag {tag}) has {ns} segments, turn spacing {s} m and length {hl} m, which do not make a helix; it is left out.",
            c.line
        ));
        return;
    }
    let ns = ns as usize;
    let point = |i: usize| {
        let z = hl.abs() * i as f64 / ns as f64;
        let frac = z / hl.abs();
        let (ax, by) = (a1 + (a2 - a1) * frac, b1 + (b2 - b1) * frac);
        let ang = 2.0 * std::f64::consts::PI * z / s;
        let (x, y) = (ax * ang.cos(), by * ang.sin());
        if hl > 0.0 {
            [x, y, z]
        } else {
            [y, x, z]
        }
    };
    for i in 0..ns {
        wires.push(NecWire {
            tag,
            segments: 1,
            a: point(i),
            b: point(i + 1),
            radius,
        });
    }
    notes.push(format!(
        "The GH helix (tag {tag}, {} m long) is built as {ns} straight wires of one segment each.",
        hl.abs()
    ));
}

/// Segment centres (and segment lengths) for an `LD`-style address: tag 0
/// numbers the segments across the whole structure, a tag across its own
/// wires in order; `s1` 0 selects every segment, `s2` 0 the segment `s1` alone.
fn select(wires: &[NecWire], tag: i64, s1: i64, s2: i64) -> Vec<(Place, f64)> {
    let mut out = Vec::new();
    let mut absolute = 0i64;
    let mut in_tag = 0i64;
    for (i, w) in wires.iter().enumerate() {
        let n = w.segments as i64;
        if tag == 0 || w.tag == tag {
            let first = if tag == 0 { absolute + 1 } else { in_tag + 1 };
            for s in 0..n {
                let number = first + s;
                let hit =
                    s1 <= 0 || (s2 <= 0 && number == s1) || (s2 > 0 && (s1..=s2).contains(&number));
                if hit {
                    out.push((
                        Place::segment_centre(i, (s + 1) as usize, w.segments),
                        w.length() / n as f64,
                    ));
                }
            }
            if w.tag == tag {
                in_tag += n;
            }
        }
        absolute += n;
    }
    out
}

fn locate(wires: &[NecWire], tag: i64, seg: i64) -> Result<Place, String> {
    if seg < 1 {
        return Err(format!("segment {seg} of tag {tag} is not a segment"));
    }
    select(wires, tag, seg, seg)
        .first()
        .map(|(p, _)| *p)
        .ok_or_else(|| format!("tag {tag} has no segment {seg}"))
}

// ---------------------------------------------------------------------------
// The import
// ---------------------------------------------------------------------------

/// Read a NEC-2 deck into a model. `name` is used in error messages.
pub fn import(name: &str, data: &[u8]) -> Result<AntennaModel, String> {
    let text = decode_text(data);
    let mut notes: Vec<String> = Vec::new();
    let mut title = String::new();
    let mut wires: Vec<NecWire> = Vec::new();
    let mut pending_gc: Option<usize> = None;
    let mut controls: Vec<Card> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut ge_ground = false;

    let mut vars = expr::Vars::new();
    for (k, raw) in text.lines().enumerate() {
        let Some(card) = parse_card(k + 1, raw, name, &mut vars)? else {
            continue;
        };
        // Validate counts before expanding a formula into geometry.
        let count = card.int(1).max(0) as usize;
        let size = match card.name.as_str() {
            "GR" | "GM" => wires.len().max(1).saturating_mul(count.saturating_add(1)),
            "GX" => wires.len().saturating_mul(8),
            "GA" | "GH" | "GW" => wires.len().saturating_add(count),
            _ => 0,
        };
        if size > 100_000 || card.vals.iter().take(2).any(|x| x.abs() > 1e10) {
            return Err(format!(
                "{name} line {} · unreasonable card index or geometry count",
                card.line
            ));
        }
        match card.name.as_str() {
            "CM" => {
                if title.is_empty() {
                    title = card.text.clone();
                }
            }
            "CE" => {}
            "GW" => {
                if let Some(i) = pending_gc.take() {
                    return Err(format!(
                        "{name}: the GW card for tag {} has radius 0 and no GC card follows it",
                        wires[i].tag
                    ));
                }
                let segments = card.int(1);
                if segments < 1 {
                    return Err(format!(
                        "{name} line {}: a GW card with {segments} segments",
                        card.line
                    ));
                }
                let radius = card.num(8);
                wires.push(NecWire {
                    tag: card.int(0),
                    segments: segments as usize,
                    a: [card.num(2), card.num(3), card.num(4)],
                    b: [card.num(5), card.num(6), card.num(7)],
                    radius,
                });
                if radius <= 0.0 {
                    pending_gc = Some(wires.len() - 1);
                }
            }
            "GC" => match pending_gc.take() {
                Some(i) => {
                    let (r1, r2) = (card.num(3), card.num(4));
                    wires[i].radius = (r1 + r2) / 2.0;
                    notes.push(format!(
                        "Wire {} (tag {}) tapers from radius {r1} to {r2} m (GC card); one radius of {} m is used.",
                        i + 1,
                        wires[i].tag,
                        wires[i].radius
                    ));
                }
                None => notes.push(format!(
                    "Line {}: a GC card without a zero-radius GW card before it is ignored.",
                    card.line
                )),
            },
            "GS" => {
                let s = card.num(2);
                if s > 0.0 && s != 1.0 {
                    for w in &mut wires {
                        for c in w.a.iter_mut().chain(w.b.iter_mut()) {
                            *c *= s;
                        }
                        w.radius *= s;
                    }
                }
            }
            "GM" => apply_gm(&mut wires, &card),
            "GX" => apply_gx(&mut wires, &card),
            "GR" => apply_gr(&mut wires, &card),
            "GA" => arc(&mut wires, &card, &mut notes),
            "GH" => helix(&mut wires, &card, &mut notes),
            "GE" => ge_ground = card.int(0) != 0,
            "EN" => break,
            "EX" | "LD" | "TL" | "FR" | "GN" | "GD" | "NT" | "SP" | "SM" | "SC" | "GF" => {
                controls.push(card)
            }
            "RP" | "XQ" | "PT" | "PQ" | "PL" | "NE" | "NH" | "KH" | "EK" | "CP" | "WG" | "NX"
            | "TC" | "DS" => {}
            other => {
                if !unknown.iter().any(|u| u == other) {
                    unknown.push(other.to_string());
                }
            }
        }
    }
    if let Some(i) = pending_gc {
        return Err(format!(
            "{name}: the GW card for tag {} has radius 0 and no GC card follows it",
            wires[i].tag
        ));
    }
    if wires.is_empty() {
        return Err(format!("{name}: the deck has no GW cards, so no wires"));
    }
    if let Some((i, w)) = wires
        .iter()
        .enumerate()
        .find(|(_, w)| !(w.radius > 0.0 && w.radius.is_finite()))
    {
        return Err(format!(
            "{name}: wire {} (tag {}) has radius {} m",
            i + 1,
            w.tag,
            w.radius
        ));
    }

    // Control cards.
    let mut freq: Option<f64> = None;
    let mut ground: Option<Ground> = None;
    let mut sources: Vec<Source> = Vec::new();
    let mut loads: Vec<Load> = Vec::new();
    let mut lines: Vec<TransmissionLine> = Vec::new();
    let mut conductivity: Option<f64> = None;
    let mut per_wire: Vec<Option<f64>> = vec![None; wires.len()];
    let mut patches = false;
    let mut distributed = false;
    for c in &controls {
        let at = |msg: String| format!("Line {}: {msg}", c.line);
        match c.name.as_str() {
            "FR" => {
                let steps = c.int(1);
                let f = c.num(4);
                if freq.is_some() {
                    notes.push(at(format!("a second FR card ({f} MHz) is ignored; the first one's frequency is used.")));
                } else if f > 0.0 {
                    freq = Some(f);
                    if steps > 1 {
                        notes.push(format!(
                            "The deck sweeps {steps} frequencies from {f} MHz; the model is set to the first."
                        ));
                    }
                } else {
                    notes.push(at(format!("an FR card with frequency {f} MHz is ignored.")));
                }
            }
            "GN" => {
                let typ = c.int(0);
                let radials = c.int(1);
                let (eps_r, sigma) = (c.num(4), c.num(5));
                let g = match typ {
                    -1 => Ground::FreeSpace,
                    1 => Ground::Perfect,
                    0 | 2 | 3 => {
                        if eps_r >= 1.0 && sigma >= 0.0 {
                            Ground::Real { eps_r, sigma }
                        } else {
                            notes.push(at(format!(
                                "GN {typ} gives εr {eps_r} and σ {sigma} S/m, outside the physical range; average soil (εr 13, σ 0.005 S/m) is used."
                            )));
                            Ground::Real {
                                eps_r: 13.0,
                                sigma: 0.005,
                            }
                        }
                    }
                    other => {
                        notes.push(at(format!("GN type {other} is not one NEC defines; perfect ground is assumed.")));
                        Ground::Perfect
                    }
                };
                if radials > 0 {
                    notes.push(format!(
                        "The GN card's radial-wire ground screen ({radials} radials) is not modelled; the soil alone is used."
                    ));
                }
                if typ != 1 && (c.num(6) != 0.0 || c.num(7) != 0.0) {
                    notes.push("The GN card's second medium or cliff (fields 7 to 10) is not modelled; the first medium alone is used.".into());
                }
                if ground.is_some() {
                    notes.push(at("a second GN card replaces the first.".into()));
                }
                ground = Some(g);
            }
            "GD" => notes.push("The GD card's second ground medium is not modelled; the first medium alone is used.".into()),
            "EX" => {
                let typ = c.int(0);
                let kind = match typ {
                    0 | 5 => SourceKind::Voltage,
                    4 if c.int(1) > 0 => SourceKind::Current,
                    6 => SourceKind::Current,
                    1..=3 => {
                        notes.push(at(format!(
                            "EX {typ} is an incident plane wave (a receiving analysis), which the model cannot hold; it is skipped."
                        )));
                        continue;
                    }
                    4 => {
                        notes.push(at("EX 4 is an elementary current source in space, which the model cannot hold; it is skipped.".into()));
                        continue;
                    }
                    other => {
                        notes.push(at(format!("EX {other} is not a source type this reader knows; it is skipped.")));
                        continue;
                    }
                };
                if typ == 5 {
                    notes.push(at("EX 5 (a voltage source with a current-slope discontinuity) is read as a plain voltage source.".into()));
                }
                let place = locate(&wires, c.int(1), c.int(2))
                    .map_err(|e| format!("{name} line {}: EX card: {e}", c.line))?;
                let (re, im) = (c.num(4), c.num(5));
                let magnitude = re.hypot(im);
                let (magnitude, phase_deg) = if magnitude > 0.0 {
                    (magnitude, im.atan2(re).to_degrees())
                } else {
                    notes.push(at("an EX card with zero amplitude is read as 1 V at 0°.".into()));
                    (1.0, 0.0)
                };
                sources.push(Source {
                    at: place,
                    kind,
                    magnitude,
                    phase_deg,
                });
            }
            "LD" => {
                let typ = c.int(0);
                let tag = c.int(1);
                let (s1, s2) = (c.int(2), c.int(3));
                let (f1, f2, f3) = (c.num(4), c.num(5), c.num(6));
                if typ == -1 {
                    loads.clear();
                    conductivity = None;
                    per_wire = vec![None; wires.len()];
                    continue;
                }
                if typ == 5 {
                    if f1 <= 0.0 {
                        notes.push(at(format!("LD 5 with conductivity {f1} S/m is ignored.")));
                        continue;
                    }
                    if tag == 0 {
                        conductivity = Some(f1);
                    } else {
                        let mut hit = false;
                        for (w, cnd) in wires.iter().zip(per_wire.iter_mut()) {
                            if w.tag == tag {
                                *cnd = Some(f1);
                                hit = true;
                            }
                        }
                        if !hit {
                            notes.push(at(format!("LD 5 names tag {tag}, which no wire has; it is ignored.")));
                        }
                    }
                    continue;
                }
                let targets = select(&wires, tag, s1, s2);
                if targets.is_empty() {
                    notes.push(at(format!("LD {typ} names tag {tag} segments {s1}–{s2}, which do not exist; it is ignored.")));
                    continue;
                }
                for (place, seg_len) in targets {
                    let kind = match typ {
                        0 => LoadKind::SeriesRlc {
                            r: f1,
                            l_h: f2,
                            c_f: f3,
                        },
                        1 => LoadKind::ParallelRlc {
                            r: f1,
                            l_h: f2,
                            c_f: f3,
                        },
                        2 => {
                            distributed = true;
                            LoadKind::SeriesRlc {
                                r: f1 * seg_len,
                                l_h: f2 * seg_len,
                                c_f: if f3 > 0.0 { f3 / seg_len } else { 0.0 },
                            }
                        }
                        3 => {
                            distributed = true;
                            LoadKind::ParallelRlc {
                                r: if f1 > 0.0 { f1 / seg_len } else { 0.0 },
                                l_h: if f2 > 0.0 { f2 / seg_len } else { 0.0 },
                                c_f: f3 * seg_len,
                            }
                        }
                        4 => LoadKind::Impedance { r: f1, x: f2 },
                        other => {
                            notes.push(at(format!("LD {other} is not a load type this reader knows; it is ignored.")));
                            break;
                        }
                    };
                    let empty = match &kind {
                        LoadKind::Impedance { r, x } => *r == 0.0 && *x == 0.0,
                        LoadKind::SeriesRlc { r, l_h, c_f }
                        | LoadKind::ParallelRlc { r, l_h, c_f }
                        | LoadKind::Trap { r, l_h, c_f } => *r == 0.0 && *l_h == 0.0 && *c_f == 0.0,
                        LoadKind::Laplace { .. } => false,
                    };
                    if empty {
                        if matches!(kind, LoadKind::ParallelRlc { .. }) {
                            notes.push(at("a parallel RLC load with no parts (an open circuit) is ignored.".into()));
                        }
                        break;
                    }
                    loads.push(Load { at: place, kind });
                }
            }
            "TL" => {
                let z0 = c.num(4);
                if z0 == 0.0 {
                    notes.push(at("a TL card with Z0 0 is ignored.".into()));
                    continue;
                }
                let ends = locate(&wires, c.int(0), c.int(1)).and_then(|a| locate(&wires, c.int(2), c.int(3)).map(|b| (a, b)));
                let (a, b) = match ends {
                    Ok(e) => e,
                    Err(e) => {
                        notes.push(at(format!("TL card: {e}; the line is left out.")));
                        continue;
                    }
                };
                if (6..10).any(|i| c.num(i) != 0.0) {
                    notes.push(at("the TL card's shunt admittances at the line ends are not modelled; the line alone is kept.".into()));
                }
                let length = c.num(5);
                lines.push(TransmissionLine {
                    a: LineEnd::At(a),
                    b: LineEnd::At(b),
                    z0_ohm: z0.abs(),
                    length_m: (length > 0.0).then_some(length),
                    velocity_factor: 1.0,
                    reversed: z0 < 0.0,
                });
            }
            "NT" => notes.push(at(format!(
                "the NT network between tag {} segment {} and tag {} segment {} is not modelled and is dropped.",
                c.int(0),
                c.int(1),
                c.int(2),
                c.int(3)
            ))),
            "SP" | "SM" | "SC" => patches = true,
            "GF" => notes.push("The GF card's numerical Green's function file is not available; the deck's wires alone are modelled.".into()),
            _ => {}
        }
    }
    if patches {
        notes.push("Surface patches (SP/SM/SC cards) are not modelled and are dropped.".into());
    }
    if distributed {
        notes.push(
            "Distributed loads (LD 2/3, per metre) are turned into one lumped load per segment."
                .into(),
        );
    }
    if !vars.is_empty() {
        notes.push(format!(
            "Evaluated {} 4nec2 variables at their saved values.",
            vars.len()
        ));
    }
    if !unknown.is_empty() {
        notes.push(format!(
            "Cards {} are not understood and are ignored.",
            unknown.join(", ")
        ));
    }
    if sources.is_empty() {
        return Err(format!(
            "{name}: the deck has no EX card that puts a source on a wire"
        ));
    }
    let freq_mhz = freq.unwrap_or_else(|| {
        notes.push(format!(
            "The deck has no FR card; NEC's default of {NEC_DEFAULT_MHZ} MHz is assumed."
        ));
        NEC_DEFAULT_MHZ
    });
    let ground = ground.unwrap_or_else(|| {
        if ge_ground {
            notes.push("GE says a ground plane is present but no GN card describes it; perfect ground is assumed, as NEC does.".into());
            Ground::Perfect
        } else {
            Ground::FreeSpace
        }
    });

    Ok(AntennaModel {
        title,
        freq_mhz,
        wires: wires
            .iter()
            .zip(per_wire)
            .map(|(w, cnd)| Wire {
                a: w.a,
                b: w.b,
                radius_m: w.radius,
                segments: w.segments,
                conductivity: cnd,
            })
            .collect(),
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

    const YAGI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/antennas/yagi3.nec");

    fn read(deck: &str) -> Result<AntennaModel, String> {
        let m = import("test.nec", deck.as_bytes())?;
        m.validate()?;
        Ok(m)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn yagi_fixture() {
        let data = std::fs::read(YAGI).unwrap();
        assert!(looks_like(&data));
        let m = import("yagi3.nec", &data).unwrap();
        m.validate().unwrap();
        assert!(m.title.starts_with("3-element Yagi"), "{}", m.title);
        assert_eq!(m.freq_mhz, 14.1);
        assert_eq!(m.wires.len(), 3);
        assert!(m
            .wires
            .iter()
            .all(|w| w.segments == 21 && w.radius_m == 0.01));
        assert_eq!(m.wires[0].a, [0.0, -5.4, 12.0]);
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.005
            }
        );
        assert_eq!(m.conductivity, Some(5.8e7));
        assert_eq!(m.sources.len(), 1);
        assert_eq!(m.sources[0].at.wire, 1);
        assert!(close(m.sources[0].at.t, 0.5));
        assert_eq!(m.sources[0].kind, SourceKind::Voltage);
        assert_eq!(m.loads.len(), 1);
        assert_eq!(m.loads[0].at.wire, 1);
        assert_eq!(
            m.loads[0].kind,
            LoadKind::SeriesRlc {
                r: 0.5,
                l_h: 0.0,
                c_f: 3e-10
            }
        );
        assert_eq!(m.lines.len(), 1);
        let t = &m.lines[0];
        assert_eq!(t.a, LineEnd::At(Place { wire: 1, t: 0.5 }));
        assert_eq!(t.b, LineEnd::At(Place { wire: 0, t: 0.5 }));
        assert!(
            t.reversed && t.z0_ohm == 300.0 && t.length_m == Some(2.4) && t.velocity_factor == 1.0
        );
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn fixed_column_deck_and_ge_ground() {
        let deck = "CM fixed columns\nCE\nGW  1    9    0.00000    0.00000    1.00000    0.00000    0.00000    6.00000    0.00100\nGE  1\nEX  0    1    5    0    1.00000    0.00000\nFR  0    1    0    0   14.00000    0.00000\nEN\n";
        let m = read(deck).unwrap();
        assert_eq!(m.ground, Ground::Perfect);
        assert_eq!(m.title, "fixed columns");
        assert!(m.notes.iter().any(|n| n.contains("GE")));
        assert!(close(m.sources[0].at.t, 0.5));
    }

    #[test]
    fn tags_spanning_cards_and_absolute_segments() {
        let deck = "CE\nGW 1 4 0 0 1 0 0 2 .001\nGW 1 6 0 0 2 0 0 5 .001\nGW 2 2 1 0 1 1 0 2 .001\nGE 0\nEX 0 1 7 0 1 0\nEX 0 0 5 0 0 1\nEX 0 2 2 0 2 0\nFR 0 1 0 0 7 0\nEN\n";
        let m = read(deck).unwrap();
        assert_eq!(m.sources.len(), 3);
        // Tag 1 segment 7 is segment 3 of the second GW card.
        assert_eq!(m.sources[0].at.wire, 1);
        assert!(close(m.sources[0].at.t, 2.5 / 6.0));
        // Absolute segment 5 is segment 1 of the second card.
        assert_eq!(m.sources[1].at.wire, 1);
        assert!(close(m.sources[1].at.t, 0.5 / 6.0));
        assert_eq!(m.sources[1].phase_deg, 90.0);
        assert_eq!(m.sources[2].at.wire, 2);
        assert_eq!(m.sources[2].magnitude, 2.0);
        assert!(
            read("CE\nGW 1 4 0 0 1 0 0 2 .001\nGE\nEX 0 1 9 0 1 0\nEN\n")
                .unwrap_err()
                .contains("no segment 9")
        );
    }

    #[test]
    fn gm_gx_gr_copies() {
        let m = read("CE\nGW 1 5 0 0 1 0 0 2 .001\nGM 1 2 0 0 0 1 0 0\nGE 0\nEX 0 1 3 0 1 0\nFR 0 1 0 0 10 0\nEN\n").unwrap();
        assert_eq!(m.wires.len(), 3);
        assert_eq!(m.wires[2].a[0], 2.0);
        let m = read(
            "CE\nGW 1 3 0 1 0 0 2 0 .001\nGX 10 010\nGE 0\nEX 0 11 2 0 1 0\nFR 0 1 0 0 10 0\nEN\n",
        )
        .unwrap();
        assert_eq!(m.wires.len(), 2);
        assert_eq!(m.wires[1].a, [0.0, -1.0, 0.0]);
        assert_eq!(m.wires[1].b, [0.0, -2.0, 0.0]);
        assert_eq!(m.sources[0].at.wire, 1);
        let m = read(
            "CE\nGW 1 3 1 0 0 2 0 0 .001\nGR 1 4\nGE 0\nEX 0 1 2 0 1 0\nFR 0 1 0 0 10 0\nEN\n",
        )
        .unwrap();
        assert_eq!(m.wires.len(), 4);
        assert!(close(m.wires[1].a[1], 1.0) && m.wires[1].a[0].abs() < 1e-12);
        assert!(close(m.wires[2].a[0], -1.0));
        // A rotation about z by 90° takes +x to +y.
        let m = read("CE\nGW 1 3 1 0 0 2 0 0 .001\nGM 0 0 0 0 90 0 0 0\nGE 0\nEX 0 1 2 0 1 0\nFR 0 1 0 0 10 0\nEN\n").unwrap();
        assert!(m.wires[0].a[0].abs() < 1e-12 && close(m.wires[0].a[1], 1.0));
        // GS scales everything, GA and GH become polylines.
        let m = read("CE\nGW 1 3 1 0 0 2 0 0 .001\nGS 0 0 2\nGA 2 4 1 0 180 .001\nGH 3 8 .1 .2 .05 .05 .05 .05 .001\nGE 0\nEX 0 1 2 0 1 0\nEN\n").unwrap();
        assert_eq!(m.wires[0].b, [4.0, 0.0, 0.0]);
        assert_eq!(m.wires[0].radius_m, 0.002);
        assert_eq!(m.wires.len(), 1 + 4 + 8);
        assert!(close(m.wires[4].b[0], -1.0));
        assert!(close(m.wires[12].b[2], 0.2));
        assert_eq!(m.freq_mhz, NEC_DEFAULT_MHZ);
        assert!(m.notes.iter().any(|n| n.contains("no FR card")));
    }

    #[test]
    fn loads_lines_and_ground_variants() {
        let deck = "CM loads\nCE\nGW 1 10 0 0 1 0 0 11 .001\nGW 2 10 1 0 1 1 0 11 .001\nGE 1\nGN 0 8 0 0 20 0.01\nLD 5 1 0 0 3.5E7\nLD 4 1 1 1 10 5\nLD 1 2 5 5 1000 0 0\nLD 2 2 2 3 1 0 0\nLD 0 2 8 8 0 0 0\nTL 1 5 2 5 450 0 0 0 1e-3 0\nEX 0 1 5 0 1 0\nEX 1 0 0 0 45 0 0\nFR 0 11 0 0 7 0.1\nNT 1 1 2 1 1 0 0 0 1 0\nEN\n";
        let m = read(deck).unwrap();
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 20.0,
                sigma: 0.01
            }
        );
        assert_eq!(m.freq_mhz, 7.0);
        assert_eq!(m.conductivity, None);
        assert_eq!(m.wires[0].conductivity, Some(3.5e7));
        assert_eq!(m.wires[1].conductivity, None);
        // One R+jX, one parallel, two per-segment series loads (1 m segments).
        assert_eq!(m.loads.len(), 4);
        assert_eq!(m.loads[0].kind, LoadKind::Impedance { r: 10.0, x: 5.0 });
        assert_eq!(
            m.loads[1].kind,
            LoadKind::ParallelRlc {
                r: 1000.0,
                l_h: 0.0,
                c_f: 0.0
            }
        );
        assert_eq!(
            m.loads[2].kind,
            LoadKind::SeriesRlc {
                r: 1.0,
                l_h: 0.0,
                c_f: 0.0
            }
        );
        assert!(close(m.loads[3].at.t, 0.25));
        assert_eq!(m.lines.len(), 1);
        assert_eq!(m.lines[0].length_m, None);
        assert!(!m.lines[0].reversed);
        assert_eq!(m.sources.len(), 1, "the plane wave is skipped");
        let text = m.notes.join(" ");
        for word in [
            "radial",
            "plane wave",
            "sweeps 11",
            "shunt admittances",
            "NT network",
            "Distributed",
        ] {
            assert!(text.contains(word), "{word}: {text}");
        }
        // LD -1 clears what came before it.
        let m =
            read("CE\nGW 1 10 0 0 1 0 0 11 .001\nGE\nLD 4 1 1 1 10 5\nLD -1\nEX 0 1 5 0 1 0\nEN\n")
                .unwrap();
        assert!(m.loads.is_empty());
        let m = read("CE\nGW 1 10 0 0 1 0 0 11 .001\nGE 0\nGN -1\nEX 6 1 5 0 1 0\nEN\n").unwrap();
        assert_eq!(m.ground, Ground::FreeSpace);
        assert_eq!(m.sources[0].kind, SourceKind::Current);
    }

    #[test]
    fn errors_and_detection() {
        assert!(read("").unwrap_err().contains("no GW"));
        assert!(read("CE\nGW 1 10 0 0 1 0 0 11 .001\nGE\nEN\n")
            .unwrap_err()
            .contains("no EX"));
        assert!(read("CE\nGW 1 10 0 0 1 0 0 11 abc\nGE\nEN\n")
            .unwrap_err()
            .contains("not a number"));
        assert!(read("CE\nGW 1 10 0 0 1 0 0 11 0\nGE\nEX 0 1 5 0 1 0\nEN\n")
            .unwrap_err()
            .contains("GC"));
        let m =
            read("CE\nGW 1 10 0 0 1 0 0 11 0\nGC 0 0 1 .01 .02\nGE\nEX 0 1 5 0 1 0\nEN\n").unwrap();
        assert!(close(m.wires[0].radius_m, 0.015));
        assert!(looks_like(b"gw 1 2 0 0 0 0 0 1 .001\n"));
        assert!(!looks_like(b"GWEN\n"));
        assert!(!looks_like(b"{\"wires\": []}"));
        assert!(!looks_like(b"\x00\x01GW"));
        assert_eq!(mnemonic("  Ex 0 1"), Some("EX".into()));
        assert_eq!(mnemonic("Antenna model"), None);
    }
}

#[cfg(test)]
#[test]
fn symbolic_4nec2_and_wire_deck_extensions() {
    let s="CM Dipole\nCE\nSY len=10, h=5*cos(60) ' comment\nSY f = 7.1 * 2\nGW 1 21 -len/2 0 h len/2 0 h #12\nGE 0\nEX 0 1 11 0 1 0\nFR 0 1 0 0 f\nEN";
    for ext in ["nec", "nec1", "nec2", "nec3", "nec4", "nec5", "inp"] {
        let (_, m) = super::import_bytes(&format!("test.{ext}"), s.as_bytes()).unwrap();
        assert!((m.wires[0].a[2] - 2.5).abs() < 1e-10);
        assert!((m.wires[0].radius_m - 0.001026).abs() < 2e-6);
        assert_eq!(m.wires[0].length_m(), 10.);
        assert_eq!(m.freq_mhz, 14.2);
    }
    assert!(import("unknown.nec", s.replace("len/2", "missing").as_bytes()).is_err());
}
