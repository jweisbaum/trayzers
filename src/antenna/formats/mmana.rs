//! MMANA-GAL `.maa` files.
//!
//! A `.maa` is MMANA-GAL's saved model in a fixed positional layout: the
//! title; a bare `*`; the design frequency in MHz; then the Wires, Source,
//! Load, Segmentation and G/H/M/R/AzEl/X blocks, each behind a header line
//! that is cosmetic and localised (`***Wires***`, `* Провода *`), so the
//! blocks are found by position, never by their header's text; then an
//! optional `$$$` taper-wire table and an optional `###` comment. Fields
//! split on commas, tabs and spaces; the text is ASCII, UTF-8 or
//! Windows-1251.
//!
//! Read into the model: wires `X1 Y1 Z1 X2 Y2 Z2 R SEG` in metres (R the
//! radius; the ground line's H added to every z), sources `POS, phase,
//! volts`, loads (type 0 `L µH, C pF, Q` as an inductor, a capacitor or a
//! parallel trap, the Q turned into a loss resistance at the design
//! frequency; type 1 `R, jX`; type 2 Laplace `A0..A4, B0..B4` as Z(s) with
//! s = jω), the ground type (G 0 free space, 1 perfect, 2 real) and the
//! wire material (M 1–2 copper 5.8e7 S/m, 3–4 aluminium 3.5e7 S/m). A
//! position `w<wire><b|c|e>[±offset]` is a pulse: the wire's start, centre
//! or end (the centre letter may be the Cyrillic с), moved by the offset in
//! pulses; one pulse is one segment end here, so `w1c` is t = 0.5, `w1b` 0
//! and `w1e` 1. A source at a free wire end, where MININEC has no pulse, is
//! an error; at a junction or on the ground it is fine.
//!
//! Approximated, and said so in the notes: MMANA's own mesher is not
//! emulated. A wire with automatic segmentation (SEG 0, or −1/−2/−3 for its
//! tapered forms) is cut into segments of about λ/20, rounded up to an even
//! count so a centre pulse exists, and an offset on such a wire is resolved
//! against that mesh; an odd manual count is rounded up to even, as MMANA
//! does. Real ground takes εr 13, σ 0.005 S/m because the file carries no
//! soil (MMANA keeps it in its own settings). A taper-wire set (negative R)
//! becomes one length-weighted mean radius; an insulator wire (R = 0) is
//! refused; iron and user-defined materials, a Make Stack setting, a zero
//! design frequency (MMANA's built-in 14.15 MHz) and switched-off loads are
//! noted.
//!
//! The layout follows `maa_import.py` of antennaknobs
//! (github.com/stevenmburns/antennaknobs, MIT licence, © 2024 Steven
//! Burns), which was checked against MMANA-GAL itself.

use super::super::model::{
    AntennaModel, Ground, Load, LoadKind, Place, Source, SourceKind, Wire, C0_M_S,
};
use super::{decode_text, parse_num};

/// The soil a `.maa`'s real ground is given: the file does not carry MMANA's.
const DEFAULT_SOIL: Ground = Ground::Real {
    eps_r: 13.0,
    sigma: 0.005,
};
/// MMANA's compiled-in frequency, which it uses silently for a file saying 0.
const MMANA_DEFAULT_MHZ: f64 = 14.15;
/// The automatic mesher: segments no longer than this fraction of a wavelength.
const SEGMENTS_PER_WAVELENGTH: f64 = 20.0;

/// True when the text has MMANA's bare `*` as its first or second non-empty line.
pub fn looks_like(data: &[u8]) -> bool {
    if data.iter().take(512).any(|&b| b == 0) {
        return false;
    }
    let text = decode_text(data);
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    match lines.next() {
        Some("*") => true,
        Some(_) => lines.next() == Some("*"),
        None => false,
    }
}

// ---------------------------------------------------------------------------
// The file, as read
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Anchor {
    Start,
    Centre,
    End,
}

#[derive(Clone, Debug)]
struct Pos {
    text: String,
    /// 1-based, as written.
    wire: usize,
    anchor: Anchor,
    /// Pulses from the anchor: towards the end from `b` and `c`, inward from `e`.
    offset: i64,
}

struct RawWire {
    p1: [f64; 3],
    p2: [f64; 3],
    radius: f64,
    seg: i64,
    line: usize,
}

struct RawSource {
    pos: Pos,
    phase_deg: f64,
    volts: f64,
    line: usize,
}

struct RawLoad {
    pos: Pos,
    kind: i64,
    values: Vec<f64>,
    line: usize,
}

struct Taper {
    pointer: f64,
    kind: i64,
    /// (length m, radius m); the last length is MMANA's 99999.9 "to the end".
    sections: Vec<(f64, f64)>,
}

struct MaaFile {
    title: String,
    freq_mhz: f64,
    wires: Vec<RawWire>,
    sources: Vec<RawSource>,
    loads: Vec<RawLoad>,
    loads_on: bool,
    ground: i64,
    height: f64,
    material: i64,
    tapers: Vec<Taper>,
}

/// The file's non-blank lines, numbered, read in order.
struct Lines<'a> {
    name: &'a str,
    lines: Vec<(usize, &'a str)>,
    i: usize,
}

fn is_header(s: &str) -> bool {
    s.starts_with(['*', '#', '$'])
}

fn split(s: &str) -> Vec<&str> {
    s.split([',', '\t', ' '])
        .filter(|f| !f.is_empty())
        .collect()
}

impl<'a> Lines<'a> {
    fn new(text: &'a str, name: &'a str) -> Self {
        let lines = text
            .lines()
            .enumerate()
            .map(|(k, s)| (k + 1, s.trim()))
            .filter(|(_, s)| !s.is_empty())
            .collect();
        Lines { name, lines, i: 0 }
    }

    fn err(&self, line: Option<usize>, msg: &str) -> String {
        match line {
            Some(l) => format!("{} line {l}: {msg}", self.name),
            None => format!("{}: {msg}", self.name),
        }
    }

    fn peek(&self) -> Option<(usize, &'a str)> {
        self.lines.get(self.i).copied()
    }

    fn take(&mut self, what: &str) -> Result<(usize, &'a str), String> {
        let out = self
            .peek()
            .ok_or_else(|| self.err(None, &format!("the file ends before its {what}")))?;
        self.i += 1;
        Ok(out)
    }

    fn header(&mut self, what: &str) -> Result<(), String> {
        let (k, s) = self.take(&format!("{what} header"))?;
        if !is_header(s) {
            return Err(self.err(
                Some(k),
                &format!(
                    "expected the {what} block's header line (a line starting with '*'), found {s:?}; a count above it does not match its lines"
                ),
            ));
        }
        Ok(())
    }

    fn fields(&mut self, what: &str) -> Result<(usize, Vec<&'a str>), String> {
        let (k, s) = self.take(what)?;
        if is_header(s) {
            return Err(self.err(
                Some(k),
                &format!("expected the {what}, found the header line {s:?}"),
            ));
        }
        Ok((k, split(s)))
    }

    fn num(&self, tok: &str, line: usize, what: &str) -> Result<f64, String> {
        parse_num(tok)
            .ok_or_else(|| self.err(Some(line), &format!("{what} is {tok:?}, not a number")))
    }

    fn int(&self, tok: &str, line: usize, what: &str) -> Result<i64, String> {
        let v = self.num(tok, line, what)?;
        if v.fract() != 0.0 {
            return Err(self.err(
                Some(line),
                &format!("{what} is {tok:?}, not a whole number"),
            ));
        }
        Ok(v as i64)
    }

    fn count(&self, f: &[&str], line: usize, what: &str) -> Result<usize, String> {
        let n = self.int(f[0], line, &format!("the {what} count"))?;
        if n < 0 {
            return Err(self.err(Some(line), &format!("the {what} count is {n}")));
        }
        Ok(n as usize)
    }

    fn pos(&self, tok: &str, line: usize) -> Result<Pos, String> {
        parse_pos(tok).ok_or_else(|| {
            self.err(
                Some(line),
                &format!("position {tok:?} is not MMANA's w<wire><b|c|e>[offset] (e.g. w1c, w2b, w3e1, w1c-1)"),
            )
        })
    }
}

/// `w<wire><b|c|e>[±offset]`; the centre letter may be the Cyrillic с.
fn parse_pos(tok: &str) -> Option<Pos> {
    let mut chars = tok.chars();
    if !matches!(chars.next(), Some('w' | 'W')) {
        return None;
    }
    let rest = chars.as_str();
    let digits = rest.find(|c: char| !c.is_ascii_digit())?;
    let wire: usize = rest[..digits].parse().ok()?;
    let mut tail = rest[digits..].chars();
    let anchor = match tail.next()? {
        'b' | 'B' => Anchor::Start,
        'c' | 'C' | 'с' | 'С' => Anchor::Centre,
        'e' | 'E' => Anchor::End,
        _ => return None,
    };
    let off = tail.as_str();
    let offset = if off.is_empty() {
        0
    } else {
        off.parse::<i64>().ok()?
    };
    Some(Pos {
        text: tok.to_string(),
        wire,
        anchor,
        offset,
    })
}

fn parse(text: &str, name: &str) -> Result<(MaaFile, Vec<String>), String> {
    let mut ln = Lines::new(text, name);
    let mut notes = Vec::new();
    if ln.lines.is_empty() {
        return Err(ln.err(None, "the file is empty"));
    }
    // Title: the line(s) before the first bare '*'; some files omit it.
    let mut title_parts: Vec<&str> = Vec::new();
    loop {
        let Some((k, s)) = ln.peek() else {
            return Err(ln.err(
                None,
                "no bare '*' line after the title; this is not an MMANA-GAL .maa model",
            ));
        };
        ln.i += 1;
        if s == "*" {
            break;
        }
        title_parts.push(s);
        if title_parts.len() > 3 {
            return Err(ln.err(
                Some(k),
                "no bare '*' line after the title; this is not an MMANA-GAL .maa model",
            ));
        }
    }
    let title = title_parts.join(" ");
    let (k, f) = ln.fields("design frequency")?;
    let mut freq_mhz = ln.num(f[0], k, "the design frequency")?;
    if freq_mhz <= 0.0 {
        notes.push(format!(
            "The file's design frequency is {freq_mhz} MHz; MMANA's built-in {MMANA_DEFAULT_MHZ} MHz is used, as MMANA itself would."
        ));
        freq_mhz = MMANA_DEFAULT_MHZ;
    }

    // Wires: the count line is the count alone, or the count and a stack setting.
    ln.header("Wires")?;
    let (k, f) = ln.fields("wire count line")?;
    let nw = ln.count(&f, k, "wire")?;
    if f.len() == 6 {
        let rows = ln.num(f[1], k, "the stack's first count")?;
        let cols = ln.num(f[2], k, "the stack's second count")?;
        if rows * cols != 1.0 {
            notes.push(format!(
                "The wire count line carries MMANA's Make Stack setting ({rows} × {cols}); the stack is not built and one antenna is modelled."
            ));
        }
    }
    if nw == 0 {
        return Err(ln.err(Some(k), "the model has no wires"));
    }
    let mut wires = Vec::with_capacity(nw);
    for _ in 0..nw {
        let (k, f) = ln.fields("wire line")?;
        if f.len() < 8 {
            return Err(ln.err(
                Some(k),
                &format!(
                    "a wire line has 8 fields (X1 Y1 Z1 X2 Y2 Z2 R SEG), this one {}",
                    f.len()
                ),
            ));
        }
        let mut v = [0.0; 7];
        for (slot, tok) in v.iter_mut().zip(&f[..7]) {
            *slot = ln.num(tok, k, "a wire field")?;
        }
        let seg = ln.int(f[7], k, "the wire's segmentation (SEG)")?;
        wires.push(RawWire {
            p1: [v[0], v[1], v[2]],
            p2: [v[3], v[4], v[5]],
            radius: v[6],
            seg,
            line: k,
        });
    }

    // Sources: `n, flag`, then `position, phase (deg), volts`.
    ln.header("Source")?;
    let (k, f) = ln.fields("source count line")?;
    let ns = ln.count(&f, k, "source")?;
    let mut sources = Vec::with_capacity(ns);
    for _ in 0..ns {
        let (k, f) = ln.fields("source line")?;
        if f.len() < 3 {
            return Err(ln.err(
                Some(k),
                &format!(
                    "a source line has 3 fields (position, phase in degrees, volts), this one {}",
                    f.len()
                ),
            ));
        }
        sources.push(RawSource {
            pos: ln.pos(f[0], k)?,
            phase_deg: ln.num(f[1], k, "the source's phase")?,
            volts: ln.num(f[2], k, "the source's voltage")?,
            line: k,
        });
    }

    // Loads: `n, use-loads`, then `position, type, values...`.
    ln.header("Load")?;
    let (k, f) = ln.fields("load count line")?;
    let nl = ln.count(&f, k, "load")?;
    let loads_on = match f.get(1) {
        Some(tok) => ln.int(tok, k, "the load switch (Use loads)")? != 0,
        None => true,
    };
    let mut loads = Vec::with_capacity(nl);
    for _ in 0..nl {
        let (k, f) = ln.fields("load line")?;
        if f.len() < 2 {
            return Err(ln.err(Some(k), "a load line needs a position and a type"));
        }
        let pos = ln.pos(f[0], k)?;
        let kind = ln.int(f[1], k, "the load type")?;
        let want = match kind {
            0 => 2,  // L, C and an optional Q
            1 => 2,  // R, jX
            2 => 10, // A0..A4, B0..B4
            _ => 0,
        };
        if f.len() < 2 + want {
            return Err(ln.err(
                Some(k),
                &format!(
                    "a type {kind} load line has at least {} fields, this one {}",
                    2 + want,
                    f.len()
                ),
            ));
        }
        let values = f[2..]
            .iter()
            .map(|t| ln.num(t, k, "a load value"))
            .collect::<Result<Vec<_>, _>>()?;
        loads.push(RawLoad {
            pos,
            kind,
            values,
            line: k,
        });
    }

    // Segmentation `DM1 DM2 SC EC`: MMANA's mesher settings, read past.
    ln.header("Segmentation")?;
    let (k, f) = ln.fields("segmentation line (DM1, DM2, SC, EC)")?;
    for tok in &f {
        ln.num(tok, k, "a segmentation field")?;
    }

    // Ground `G H M R Az El X`.
    ln.header("G/H/M/R/AzEl/X")?;
    let (k, f) = ln.fields("ground line (G, H, M, R, Az, El, X)")?;
    if f.len() < 3 {
        return Err(ln.err(
            Some(k),
            &format!("the ground line has 7 fields (G, H, M, R, Az, El, X), this one {}; the line is incomplete", f.len()),
        ));
    }
    let ground = ln.int(f[0], k, "the ground type (G)")?;
    let height = ln.num(f[1], k, "the added height (H)")?;
    let material = ln.int(f[2], k, "the wire material (M)")?;

    // Optional taper-wire set, then an optional comment (everything after '#').
    let mut tapers = Vec::new();
    if let Some((_, s)) = ln.peek() {
        if s.starts_with('$') {
            ln.take("taper wire set header")?;
            let (k, f) = ln.fields("taper wire set count")?;
            let nt = ln.count(&f, k, "taper wire set")?;
            for _ in 0..nt {
                let (k, f) = ln.fields("taper wire set row")?;
                if f.len() < 4 || f.len() % 2 == 1 {
                    return Err(ln.err(
                        Some(k),
                        "a taper wire set row is the pointer, the type, then (length, radius) pairs",
                    ));
                }
                let vals = f
                    .iter()
                    .map(|t| ln.num(t, k, "a taper wire set field"))
                    .collect::<Result<Vec<_>, _>>()?;
                tapers.push(Taper {
                    pointer: vals[0],
                    kind: vals[1] as i64,
                    sections: vals[2..].chunks(2).map(|c| (c[0], c[1])).collect(),
                });
            }
        }
    }
    if let Some((k, s)) = ln.peek() {
        if !s.starts_with('#') {
            notes.push(format!(
                "Line {k} after the ground line ({:?}) is not the taper wire set or the comment and is ignored.",
                s.chars().take(40).collect::<String>()
            ));
        }
    }

    Ok((
        MaaFile {
            title,
            freq_mhz,
            wires,
            sources,
            loads,
            loads_on,
            ground,
            height,
            material,
            tapers,
        },
        notes,
    ))
}

// ---------------------------------------------------------------------------
// The mesh and the pulses
// ---------------------------------------------------------------------------

/// Segments for an automatically meshed wire: no longer than λ/20, an even
/// count (at least 2) so the centre is a pulse.
fn auto_segments(length_m: f64, lambda_m: f64) -> usize {
    let n = (length_m / (lambda_m / SEGMENTS_PER_WAVELENGTH) - 1e-9)
        .ceil()
        .max(2.0) as usize;
    n + n % 2
}

/// The pulse (segment end, 0 to `n`) a position names on a wire of `n` segments.
fn knot(pos: &Pos, n: usize) -> Option<usize> {
    let n = n as i64;
    let k = match pos.anchor {
        Anchor::Start => pos.offset,
        Anchor::End => n - pos.offset,
        Anchor::Centre => n / 2 + pos.offset,
    };
    (0..=n).contains(&k).then_some(k as usize)
}

/// One radius for a stepped taper-wire row: the length-weighted mean over
/// the wire. Type 0 (`<>`) is symmetric about the centre with the first
/// length the whole centre section and each later one on both sides; type 1
/// (`->`) runs from the wire's start; the starred types 2 and 3 are read as
/// 0 and 1.
fn taper_mean_radius(row: &Taper, length: f64) -> Option<f64> {
    if row.sections.is_empty()
        || row.sections.iter().any(|&(l, r)| !(l > 0.0 && r > 0.0))
        || length <= 0.0
    {
        return None;
    }
    let from_start = row.kind % 2 == 1;
    let (mut covered, mut weighted) = (0.0, 0.0);
    for (i, &(l, r)) in row.sections.iter().enumerate() {
        let last = i + 1 == row.sections.len();
        let span = if from_start || i == 0 { l } else { 2.0 * l };
        let take = if last {
            length - covered
        } else {
            span.min(length - covered)
        };
        if take <= 0.0 {
            break;
        }
        weighted += take * r;
        covered += take;
    }
    (covered > 0.0).then(|| weighted / covered)
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// No other wire ends at this wire's end, and it is not on the ground.
fn free_end(wires: &[Wire], i: usize, end2: bool, grounded: bool, tol: f64) -> bool {
    let p = if end2 { wires[i].b } else { wires[i].a };
    if grounded && p[2].abs() <= tol {
        return false;
    }
    !wires
        .iter()
        .enumerate()
        .any(|(j, w)| j != i && (dist(p, w.a) <= tol || dist(p, w.b) <= tol))
}

fn trim_zeros(v: &[f64]) -> Vec<f64> {
    let mut out = v.to_vec();
    while out.last() == Some(&0.0) {
        out.pop();
    }
    out
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 {
        one
    } else {
        many
    }
}

// ---------------------------------------------------------------------------
// The import
// ---------------------------------------------------------------------------

/// Read a `.maa` file into a model. `name` is used in error messages.
pub fn import(name: &str, data: &[u8]) -> Result<AntennaModel, String> {
    let text = decode_text(data);
    let (f, mut notes) = parse(&text, name)?;
    let at_line = |line: usize, msg: String| format!("{name} line {line}: {msg}");
    let lambda = C0_M_S / (f.freq_mhz * 1e6);
    let grounded = f.ground != 0;
    let extent = f
        .wires
        .iter()
        .flat_map(|w| [w.p1, w.p2])
        .fold(0.0f64, |m, p| {
            m.max(p[0].abs())
                .max(p[1].abs())
                .max((p[2] + f.height).abs())
        });
    let tol = 1e-6 * extent.max(1.0);

    // Wires: H added to every z, a z this close to 0 put on the ground.
    let mut wires: Vec<Wire> = Vec::with_capacity(f.wires.len());
    let mut is_auto = Vec::with_capacity(f.wires.len());
    let mut odd: Vec<String> = Vec::new();
    let mut tapered: Vec<String> = Vec::new();
    for (i, w) in f.wires.iter().enumerate() {
        let lift = |p: [f64; 3]| {
            let z = p[2] + f.height;
            [p[0], p[1], if grounded && z.abs() <= tol { 0.0 } else { z }]
        };
        let (a, b) = (lift(w.p1), lift(w.p2));
        if grounded && (a[2] < 0.0 || b[2] < 0.0) {
            return Err(at_line(
                w.line,
                format!("wire {} goes below the ground (z + H < 0); MMANA's ground models nothing buried", i + 1),
            ));
        }
        let length = dist(a, b);
        if length <= 1e-9 {
            return Err(at_line(w.line, format!("wire {} has zero length", i + 1)));
        }
        let radius_m = if w.radius > 0.0 {
            w.radius
        } else if w.radius == 0.0 {
            return Err(at_line(
                w.line,
                format!(
                    "wire {} has radius 0, MMANA's insulator wire (it joins wires without electrical contact), which nothing here models",
                    i + 1
                ),
            ));
        } else {
            let row = f
                .tapers
                .iter()
                .find(|t| (t.pointer - w.radius).abs() <= 1e-9)
                .ok_or_else(|| {
                    at_line(
                        w.line,
                        format!("wire {}'s radius {} points into the taper wire set, which has no row for it", i + 1, w.radius),
                    )
                })?;
            let r = taper_mean_radius(row, length).ok_or_else(|| {
                at_line(
                    w.line,
                    format!("wire {}'s taper wire set row has no usable sections", i + 1),
                )
            })?;
            tapered.push(format!("wire {} ({:.3} mm)", i + 1, r * 1e3));
            r
        };
        let segments = if w.seg > 0 {
            let n = w.seg as usize;
            if n % 2 == 1 {
                odd.push(format!("wire {}, {n} → {}", i + 1, n + 1));
            }
            n + n % 2
        } else {
            auto_segments(length, lambda)
        };
        is_auto.push(w.seg <= 0);
        wires.push(Wire {
            a,
            b,
            radius_m,
            segments,
            conductivity: None,
        });
    }

    // Positions: (wire index, pulse, segment count).
    let resolve = |pos: &Pos, line: usize, what: &str| -> Result<(usize, usize, usize), String> {
        if pos.wire < 1 || pos.wire > wires.len() {
            return Err(at_line(
                line,
                format!(
                    "{what} {} names wire {}; the model has {} wires",
                    pos.text,
                    pos.wire,
                    wires.len()
                ),
            ));
        }
        let i = pos.wire - 1;
        let n = wires[i].segments;
        let k = knot(pos, n).ok_or_else(|| {
            at_line(
                line,
                format!(
                    "{what} {} is off wire {}, which has {n} segments",
                    pos.text, pos.wire
                ),
            )
        })?;
        Ok((i, k, n))
    };
    let mut offsets_on_auto = false;

    // Sources: voltage sources on pulses; two on one pulse are summed.
    let mut sources: Vec<Source> = Vec::new();
    for s in &f.sources {
        let (i, k, n) = resolve(&s.pos, s.line, "source")?;
        offsets_on_auto |= s.pos.offset != 0 && is_auto[i];
        if (k == 0 || k == n) && free_end(&wires, i, k == n, grounded, tol) {
            return Err(at_line(
                s.line,
                format!(
                    "source {} is at a free wire end (wire {}'s {} joins no other wire and is not on the ground), where MININEC has no pulse",
                    s.pos.text,
                    s.pos.wire,
                    if k == 0 { "start" } else { "end" }
                ),
            ));
        }
        let t = k as f64 / n as f64;
        let (sin, cos) = s.phase_deg.to_radians().sin_cos();
        let (re, im) = (s.volts * cos, s.volts * sin);
        if let Some(e) = sources
            .iter_mut()
            .find(|e| e.at.wire == i && (e.at.t - t).abs() < 1e-9)
        {
            let (esin, ecos) = e.phase_deg.to_radians().sin_cos();
            let (sr, si) = (e.magnitude * ecos + re, e.magnitude * esin + im);
            e.magnitude = sr.hypot(si);
            e.phase_deg = si.atan2(sr).to_degrees();
            notes.push(format!(
                "Two sources share the pulse {}; they are summed into one.",
                s.pos.text
            ));
        } else {
            sources.push(Source {
                at: Place { wire: i, t },
                kind: SourceKind::Voltage,
                magnitude: s.volts,
                phase_deg: s.phase_deg,
            });
        }
    }
    if sources.is_empty() {
        return Err(format!("{name}: the model has no source"));
    }
    if sources.iter().all(|s| s.magnitude == 0.0) {
        return Err(format!(
            "{name}: every source has zero volts, which drives nothing"
        ));
    }

    // Loads.
    let omega = 2.0 * std::f64::consts::PI * f.freq_mhz * 1e6;
    let mut loads: Vec<Load> = Vec::new();
    let mut q_notes: Vec<String> = Vec::new();
    let mut laplace_read = false;
    if !f.loads_on && !f.loads.is_empty() {
        let n = f.loads.len();
        notes.push(format!(
            "The file's {n} load{} switched off (MMANA's 'Use loads' is unticked) and {} not applied.",
            plural(n, " is", "s are"),
            plural(n, "it is", "they are")
        ));
    }
    for ld in f.loads.iter().filter(|_| f.loads_on) {
        let (i, k, n) = resolve(&ld.pos, ld.line, "load")?;
        offsets_on_auto |= ld.pos.offset != 0 && is_auto[i];
        if (k == 0 || k == n) && free_end(&wires, i, k == n, grounded, tol) {
            notes.push(format!(
                "Load {} is at a free wire end, where no current flows; it is left out.",
                ld.pos.text
            ));
            continue;
        }
        let at = Place {
            wire: i,
            t: k as f64 / n as f64,
        };
        let kind = match ld.kind {
            1 => {
                let (r, x) = (ld.values[0], ld.values[1]);
                if r == 0.0 && x == 0.0 {
                    continue;
                }
                LoadKind::Impedance { r, x }
            }
            0 => {
                let (l_h, c_f) = (ld.values[0] * 1e-6, ld.values[1] * 1e-12);
                let q = ld.values.get(2).copied().unwrap_or(0.0);
                if l_h < 0.0 || c_f < 0.0 || q < 0.0 {
                    notes.push(format!(
                        "Load {} has a negative L, C or Q; it is left out.",
                        ld.pos.text
                    ));
                    continue;
                }
                if l_h == 0.0 && c_f == 0.0 {
                    continue;
                }
                if l_h > 0.0 && c_f > 0.0 {
                    let r = if q > 0.0 { omega * l_h / q } else { 0.0 };
                    if q > 0.0 {
                        q_notes.push(format!(
                            "{} (trap, {r:.4} Ω in series with its coil)",
                            ld.pos.text
                        ));
                    }
                    LoadKind::Trap { r, l_h, c_f }
                } else if l_h > 0.0 {
                    let r = if q > 0.0 { omega * l_h / q } else { 0.0 };
                    if q > 0.0 {
                        q_notes.push(format!("{} (coil, {r:.4} Ω in series)", ld.pos.text));
                    }
                    LoadKind::SeriesRlc { r, l_h, c_f: 0.0 }
                } else {
                    let r = if q > 0.0 {
                        1.0 / (omega * c_f * q)
                    } else {
                        0.0
                    };
                    if q > 0.0 {
                        q_notes.push(format!("{} (capacitor, {r:.4} Ω in series)", ld.pos.text));
                    }
                    LoadKind::SeriesRlc { r, l_h: 0.0, c_f }
                }
            }
            2 => {
                let num = trim_zeros(&ld.values[..5]);
                let den = trim_zeros(&ld.values[5..10]);
                if den.is_empty() {
                    notes.push(format!(
                        "The Laplace load at {} has a zero denominator; it is left out.",
                        ld.pos.text
                    ));
                    continue;
                }
                laplace_read = true;
                LoadKind::Laplace { num, den }
            }
            other => {
                notes.push(format!(
                    "Load type {other} at {} is not one MMANA writes (0 L/C/Q, 1 R + jX, 2 Laplace); it is left out.",
                    ld.pos.text
                ));
                continue;
            }
        };
        loads.push(Load { at, kind });
    }

    // Ground and material.
    let ground = match f.ground {
        0 => Ground::FreeSpace,
        1 => Ground::Perfect,
        2 => {
            notes.push(
                "Real ground (G = 2) is MMANA's MININEC type, and the .maa does not carry its soil (MMANA keeps it in its own settings), so εr 13, σ 0.005 S/m is assumed."
                    .into(),
            );
            DEFAULT_SOIL
        }
        other => {
            notes.push(format!(
                "The ground type G = {other} is not 0, 1 or 2; free space is assumed."
            ));
            Ground::FreeSpace
        }
    };
    let conductivity = match f.material {
        0 => None,
        1 | 2 => Some(5.8e7),
        3 | 4 => Some(3.5e7),
        5 | 6 => {
            notes.push(
                "The wire material (M = 5 or 6) is MMANA's iron, whose loss is set by a permeability as well as a conductivity; only a conductivity of 1e7 S/m is kept."
                    .into(),
            );
            Some(1.0e7)
        }
        7 => {
            notes.push(
                "The wire material (M = 7) is user-defined, and MMANA keeps its constants in its own settings, not in the .maa; the wires are read as lossless."
                    .into(),
            );
            None
        }
        other => {
            notes.push(format!("The wire material M = {other} is outside MMANA's list (0 to 7); the wires are read as lossless."));
            None
        }
    };

    // The mesh, in the notes.
    let n_auto = is_auto.iter().filter(|a| **a).count();
    if n_auto > 0 {
        notes.push(format!(
            "MMANA's automatic segmentation is not emulated: {n_auto} wire{} (SEG ≤ 0) {} cut into segments of about λ/{SEGMENTS_PER_WAVELENGTH:.0} ({:.3} m at {} MHz), rounded up to an even count so the centre is a pulse; tapering is ignored.",
            plural(n_auto, "", "s"),
            plural(n_auto, "is", "are"),
            lambda / SEGMENTS_PER_WAVELENGTH,
            f.freq_mhz
        ));
    }
    if offsets_on_auto {
        notes.push(
            "A position offset in pulses on an automatically meshed wire is resolved against this mesh (one pulse = one segment end), not MMANA's."
                .into(),
        );
    }
    if !odd.is_empty() {
        notes.push(format!(
            "An odd manual segment count is rounded up to even, as MMANA does, so the wire has a pulse at its centre: {}.",
            odd.join("; ")
        ));
    }
    if !tapered.is_empty() {
        notes.push(format!(
            "A stepped-radius taper wire becomes one wire of its length-weighted mean radius: {}.",
            tapered.join("; ")
        ));
    }
    if !q_notes.is_empty() {
        notes.push(format!(
            "A load's Q is taken as its coil's (a capacitor's when it has no coil) and becomes a loss resistance held at the file's {} MHz: {}.",
            f.freq_mhz,
            q_notes.join("; ")
        ));
    }
    if laplace_read {
        notes.push(
            "A Laplace load is read as Z(s) = (A0 + A1 s + … + A4 s⁴) / (B0 + … + B4 s⁴) with s = jω in rad/s, the order the file lists its ten values in."
                .into(),
        );
    }

    Ok(AntennaModel {
        title: f.title,
        freq_mhz: f.freq_mhz,
        wires,
        sources,
        loads,
        lines: Vec::new(),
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
        "/tests/data/antennas/dipole_20m.maa"
    );

    fn maa(
        freq: &str,
        wires: &[&str],
        sources: &[&str],
        load_count: &str,
        loads: &[&str],
        ground: &str,
    ) -> String {
        let mut s = format!("Test model\n*\n{freq}\n***Wires***\n{}\n", wires.len());
        for w in wires {
            s.push_str(w);
            s.push('\n');
        }
        s.push_str(&format!("***Source***\n{}, 0\n", sources.len()));
        for src in sources {
            s.push_str(src);
            s.push('\n');
        }
        s.push_str(&format!("***Load***\n{load_count}\n"));
        for l in loads {
            s.push_str(l);
            s.push('\n');
        }
        s.push_str("***Segmentation***\n400, 40, 2.0, 1\n***G/H/M/R/AzEl/X***\n");
        s.push_str(ground);
        s.push('\n');
        s
    }

    fn read(text: &str) -> Result<AntennaModel, String> {
        let m = import("test.maa", text.as_bytes())?;
        m.validate()?;
        Ok(m)
    }

    #[test]
    fn dipole_fixture() {
        let data = std::fs::read(DIPOLE).unwrap();
        let m = import("dipole_20m.maa", &data).unwrap();
        m.validate().unwrap();
        assert_eq!(m.title, "20 m dipole at 10 m");
        assert_eq!(m.freq_mhz, 14.1);
        assert_eq!(m.wires.len(), 1);
        let w = &m.wires[0];
        assert_eq!(w.segments, 10, "10.1 m at λ/20 ≈ 1.06 m is 10 segments");
        assert_eq!((w.a[2], w.b[2]), (10.0, 10.0));
        assert_eq!(w.radius_m, 1e-3);
        assert_eq!(m.ground, DEFAULT_SOIL);
        assert_eq!(m.conductivity, Some(5.8e7));
        assert_eq!(m.sources.len(), 1);
        let s = &m.sources[0];
        assert_eq!((s.at.wire, s.at.t), (0, 0.5));
        assert_eq!(s.kind, SourceKind::Voltage);
        assert_eq!((s.magnitude, s.phase_deg), (1.0, 0.0));
        assert_eq!(m.loads.len(), 1);
        assert_eq!(m.loads[0].at.wire, 0);
        assert!(
            (m.loads[0].at.t - 0.7).abs() < 1e-12,
            "w1c+2 on 10 segments is pulse 7"
        );
        match &m.loads[0].kind {
            LoadKind::SeriesRlc { r, l_h, c_f } => {
                assert!((r - 0.885929).abs() < 1e-5, "{r}");
                assert_eq!((*l_h, *c_f), (2e-6, 0.0));
            }
            other => panic!("{other:?}"),
        }
        assert!(m.lines.is_empty());
        let text = m.notes.join(" ");
        assert!(
            text.contains("soil") && text.contains("not emulated") && text.contains("Q"),
            "{text}"
        );
    }

    #[test]
    fn positions_on_pulses() {
        // A grounded vertical fed at its base: w1b is on the ground, not a free end.
        let m = read(&maa(
            "7.1",
            &["0, 0, 0, 0, 0, 10.2, 0.01, 8"],
            &["w1b, 0.0, 1.0"],
            "0, 1",
            &[],
            "1, 0.0, 0, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert_eq!(m.sources[0].at.t, 0.0);
        assert_eq!(m.ground, Ground::Perfect);
        assert_eq!(m.conductivity, None);
        // Cyrillic centre letter, an offset from the centre, and end-anchored offsets.
        let m = read(&maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 8"],
            &["w1с, 0.0, 1.0"],
            "2, 1",
            &["w1c-1, 1, 10, -20", "w1e1, 1, 5, 0"],
            "0, 0.0, 3, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert_eq!(m.sources[0].at.t, 0.5);
        assert_eq!(m.loads[0].at.t, 0.375);
        assert_eq!(m.loads[0].kind, LoadKind::Impedance { r: 10.0, x: -20.0 });
        assert_eq!(m.loads[1].at.t, 0.875);
        assert_eq!(m.conductivity, Some(3.5e7));
        // An odd manual count rounds up to even.
        let m = read(&maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 7"],
            &["w1c, 0.0, 1.0"],
            "0, 1",
            &[],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert_eq!(m.wires[0].segments, 8);
        assert!(m.notes.iter().any(|n| n.contains("odd")));
        // H lifts the geometry; a source at a junction of two wires is fine.
        let m = read(&maa(
            "14.0",
            &["-5, 0, 0, 0, 0, 0, 0.001, 4", "0, 0, 0, 5, 0, 0, 0.001, 4"],
            &["w1e, 0.0, 1.0"],
            "0, 1",
            &[],
            "2, 10.0, 1, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert_eq!(m.wires[0].a[2], 10.0);
        assert_eq!((m.sources[0].at.wire, m.sources[0].at.t), (0, 1.0));
    }

    #[test]
    fn refusals_and_notes() {
        let free_end = maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 8"],
            &["w1e, 0.0, 1.0"],
            "0, 1",
            &[],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        );
        assert!(read(&free_end).unwrap_err().contains("free wire end"));
        let insulator = maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.0, 8"],
            &["w1c, 0.0, 1.0"],
            "0, 1",
            &[],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        );
        assert!(read(&insulator).unwrap_err().contains("insulator"));
        let buried = maa(
            "14.0",
            &["-5, 0, -1, 5, 0, -1, 0.001, 8"],
            &["w1c, 0.0, 1.0"],
            "0, 1",
            &[],
            "1, 0.0, 0, 50.0, 120, 60, 0.0",
        );
        assert!(read(&buried).unwrap_err().contains("below the ground"));
        assert!(read("").unwrap_err().contains("empty"));
        assert!(read("CM a NEC deck\nCE\nGW 1 1 0 0 0 0 0 1 .001\n")
            .unwrap_err()
            .contains("not an MMANA"));
        let off_wire = maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 8"],
            &["w1b-1, 0.0, 1.0"],
            "0, 1",
            &[],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        );
        assert!(read(&off_wire).unwrap_err().contains("off wire"));
        // Loads switched off are kept out and said so; a zero frequency takes MMANA's default.
        let m = read(&maa(
            "0.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 8"],
            &["w1c, 0.0, 1.0"],
            "1, 0",
            &["w1c, 1, 10, 0"],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert!(m.loads.is_empty());
        assert_eq!(m.freq_mhz, MMANA_DEFAULT_MHZ);
        assert!(m.notes.iter().any(|n| n.contains("switched off")));
        assert!(m.notes.iter().any(|n| n.contains("14.15")));
    }

    #[test]
    fn loads_traps_and_laplace() {
        let m = read(&maa(
            "7.1",
            &["-10, 0, 10, 10, 0, 10, 0.001, 12"],
            &["w1c, 0.0, 1.0"],
            "3, 1",
            &[
                "w1c+3, 0, 2.5, 100.0, 200.0",
                "w1c-3, 0, 0.0, 50.0, 0.0",
                "w1b1, 2, 73, 2.8906e-5, 0, 0, 0, 1, 0, 0, 0, 0",
            ],
            "0, 0.0, 1, 50.0, 120, 60, 0.0",
        ))
        .unwrap();
        assert_eq!(m.loads.len(), 3);
        match &m.loads[0].kind {
            LoadKind::Trap { r, l_h, c_f } => {
                assert!((l_h - 2.5e-6).abs() < 1e-18 && (c_f - 100e-12).abs() < 1e-24);
                let omega = 2.0 * std::f64::consts::PI * 7.1e6;
                assert!((r - omega * 2.5e-6 / 200.0).abs() < 1e-9, "{r}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            m.loads[1].kind,
            LoadKind::SeriesRlc {
                r: 0.0,
                l_h: 0.0,
                c_f: 50e-12
            }
        );
        match &m.loads[2].kind {
            LoadKind::Laplace { num, den } => {
                assert_eq!(num, &vec![73.0, 2.8906e-5]);
                assert_eq!(den, &vec![1.0]);
            }
            other => panic!("{other:?}"),
        }
        assert!((m.loads[2].at.t - 1.0 / 12.0).abs() < 1e-12);
        assert!(m.notes.iter().any(|n| n.contains("Laplace")));
    }

    #[test]
    fn taper_table_stack_and_encoding() {
        let text = format!(
            "{}$$$\n1\n-1.0, 1, 2.0, 0.02, 99999.9, 0.01\n###\nA comment\n",
            maa(
                "14.0",
                &["0, 0, 0, 0, 0, 10, -1.0, 10"],
                &["w1b, 0.0, 1.0"],
                "0, 1",
                &[],
                "1, 0.0, 0, 50.0, 120, 60, 0.0",
            )
        );
        let m = read(&text).unwrap();
        // 2 m of 20 mm then 8 m of 10 mm: the mean is 12 mm.
        assert!(
            (m.wires[0].radius_m - 0.012).abs() < 1e-12,
            "{}",
            m.wires[0].radius_m
        );
        assert!(m.notes.iter().any(|n| n.contains("taper")));
        // A Make Stack count line.
        let stack = maa(
            "14.0",
            &["-5, 0, 10, 5, 0, 10, 0.001, 8"],
            &["w1c, 0.0, 1.0"],
            "0, 1",
            &[],
            "0, 0.0, 0, 50.0, 120, 60, 0.0",
        )
        .replace("***Wires***\n1\n", "***Wires***\n1, 2, 2, 0, 10, 10\n");
        let m = read(&stack).unwrap();
        assert!(m.notes.iter().any(|n| n.contains("Stack")));
        // Windows-1251 title and a Cyrillic header line.
        let mut bytes =
            b"\xC4\xE8\xEF\xEE\xEB\xFC\n*\n14.0\n* \xCF\xF0\xEE\xE2\xEE\xE4\xE0 *\n1\n".to_vec();
        bytes.extend_from_slice(b"-5, 0, 10, 5, 0, 10, 0.001, 8\n***Source***\n1, 0\nw1c, 0, 1\n***Load***\n0, 1\n***Segmentation***\n400, 40, 2, 1\n***G/H/M/R/AzEl/X***\n0, 0, 0, 50, 120, 60, 0\n");
        assert!(looks_like(&bytes));
        let m = import("dipole.maa", &bytes).unwrap();
        assert_eq!(m.title, "Диполь");
        assert!(!looks_like(b"CM x\nCE\nGW 1 1 0 0 0 0 0 1 .001\n"));
        assert!(!looks_like(b""));
    }

    #[test]
    fn mesher_and_parsers() {
        assert_eq!(auto_segments(10.1, 21.26), 10);
        assert_eq!(auto_segments(0.1, 21.26), 2);
        assert_eq!(auto_segments(11.0, 20.0), 12);
        let p = parse_pos("w12e-3").unwrap();
        assert_eq!((p.wire, p.anchor, p.offset), (12, Anchor::End, -3));
        assert!(parse_pos("w1").is_none());
        assert!(parse_pos("x1c").is_none());
        assert!(parse_pos("w1cx").is_none());
        let row = Taper {
            pointer: -1.0,
            kind: 0,
            sections: vec![(2.0, 0.02), (1.0, 0.01), (99999.9, 0.005)],
        };
        // Centre 2 m at 20 mm, 1 m each side at 10 mm, the remaining 6 m at 5 mm.
        let r = taper_mean_radius(&row, 10.0).unwrap();
        assert!(
            (r - (2.0 * 0.02 + 2.0 * 0.01 + 6.0 * 0.005) / 10.0).abs() < 1e-12,
            "{r}"
        );
    }
}
