//! EZNEC `.ez` project files (EZNEC 3 to 7, EZNEC Pro/2+ and Pro/4+, and the
//! files AutoEZ writes for them).
//!
//! An `.ez` is binary: a 170-byte header, then 170-byte records holding one
//! row each of the media, wire, source, load and transmission-line tables
//! side by side, two fixed records (the near-field request and a reserved
//! one), then typed blocks for the later features (frequency sweep, wire
//! insulation, wire loss, line loss, transformers, Y-parameter and L
//! networks, virtual segments, plane-wave source, info, calculating engine).
//! Coordinates and diameters are stored in metres whatever the display
//! units; source magnitudes are RMS and are converted to peak here.
//!
//! Read into the model: title, frequency, ground (free space, perfect, or
//! real with the first medium's soil), wires (diameter halved to a radius,
//! EZNEC's own segment counts), sources (voltage or current; a split source
//! becomes one source at its position), loads (R + jX, series and parallel
//! RLC, trap, Laplace Z(s) with s = jω), transmission lines (length in
//! metres, in degrees at the model frequency, or the distance between the
//! ends; velocity factor; crossed lines; open and shorted stubs) and wire
//! loss (the model-wide resistivity or the per-wire loss table, as a
//! conductivity). A position given in % from end 1 lands at the centre of
//! the segment EZNEC's own placement rule puts it on ([`ez_segment`]), or at
//! the segment end when the file says the external NEC-5 engine was in use.
//!
//! Approximated, and said so in the notes: a source on a virtual segment is
//! moved to the wire points its transmission lines and networks reach (one
//! equal source per point, a crossed line flipping the phase) and those
//! lines and networks are dropped; parallel-connected loads, loads on
//! virtual segments, insulation, line loss, transformers, Y and L networks,
//! a second ground medium, NEC radials, frequency-variable resistances,
//! magnetic wires and an active plane-wave excitation are noted and left
//! out. Files from before EZNEC 4.0 (version code 10) are read with their
//! own layout.
//!
//! The layout follows `ez_import.py` of antennaknobs
//! (github.com/stevenmburns/antennaknobs, MIT licence, © 2024 Steven
//! Burns), a reverse-engineered reader checked against EZNEC's own exports.

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::SQRT_2;

use super::super::model::{
    AntennaModel, Ground, LineEnd, Load, LoadKind, Place, Source, SourceKind, TransmissionLine,
    Wire, C0_M_S,
};

const HEADER: usize = 170;
const RECORD: usize = 170;
const CHECK_OFFSET: usize = 0x3F;
const CHECK_WORD: i16 = 1304;
/// Files from before EZNEC 4.0: the records end the file, a blank load type
/// is R + jX and a blank load connection is series.
const LEGACY_VERCODE: i16 = 10;
/// The oldest 4.0+ version code whose layout is known.
const OLDEST_VERCODE: i16 = 30;
/// Version codes seen with a layout the reader accounts for.
const KNOWN_VERCODES: [i16; 10] = [75, 51, 50, 49, 48, 46, 45, 31, 30, 10];
/// The calculating-engine block's code for the external NEC-5 engine, which
/// connects sources and loads at segment ends.
const ENGINE_NEC5: i32 = 8;
const KNOWN_BLOCKS: [i16; 11] = [11, 12, 13, 14, 15, 16, 17, 18, 31, 101, 102];
const AVERAGE_SOIL: Ground = Ground::Real {
    eps_r: 13.0,
    sigma: 0.005,
};

/// True when the bytes carry EZNEC's integrity word.
pub fn looks_like(data: &[u8]) -> bool {
    i16_at(data, CHECK_OFFSET) == Some(CHECK_WORD)
}

// ---------------------------------------------------------------------------
// Raw reads
// ---------------------------------------------------------------------------

fn i16_at(d: &[u8], o: usize) -> Option<i16> {
    d.get(o..o + 2).map(|b| i16::from_le_bytes([b[0], b[1]]))
}

fn i32_at(d: &[u8], o: usize) -> Option<i32> {
    d.get(o..o + 4)
        .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn f32_at(d: &[u8], o: usize) -> Option<f32> {
    d.get(o..o + 4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn byte(d: &[u8], o: usize) -> u8 {
    d.get(o).copied().unwrap_or(0)
}

fn int16(d: &[u8], o: usize) -> i32 {
    i16_at(d, o).map_or(0, i32::from)
}

fn int32(d: &[u8], o: usize) -> i32 {
    i32_at(d, o).unwrap_or(0)
}

/// A stored single, exact.
fn single(d: &[u8], o: usize) -> f64 {
    f32_at(d, o).map_or(0.0, f64::from)
}

/// A stored single as EZNEC prints it: seven significant digits, which is
/// what its own `.nec` export carries.
fn printed(d: &[u8], o: usize) -> f64 {
    r7(single(d, o))
}

fn r7(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    format!("{x:.6e}").parse().unwrap_or(x)
}

// ---------------------------------------------------------------------------
// EZNEC's placement of a position given in % from end 1
// ---------------------------------------------------------------------------

/// The segment (1 to `n`) EZNEC's NEC-2 and NEC-4 readings put a position
/// on: one hundredth of the percentage times the segment count plus a half,
/// each constant in single precision, rounded to the nearest integer with an
/// exact half going to the even one. Away from a junction it is the segment
/// the position lands on; an exact midpoint goes whichever way the
/// single-precision rounding takes it, as in EZNEC itself.
pub(crate) fn ez_segment(pct: f64, n: usize) -> usize {
    let n = n.max(1);
    let x = f64::from(0.01f32) * f64::from(pct as f32) * n as f64 + f64::from(0.5f32);
    (x.round_ties_even() as i64).clamp(1, n as i64) as usize
}

/// The knot (segment end, 0 to `n`) EZNEC's NEC-5 reading puts a position
/// on: the percentage divided by one segment's share of 100 %, held in
/// single precision, rounded half to even.
fn ez_knot(pct: f64, n: usize) -> usize {
    let n = n.max(1);
    let share = f64::from(100.0f32 / n as f32);
    ((f64::from(pct as f32) / share).round_ties_even() as i64).clamp(0, n as i64) as usize
}

// ---------------------------------------------------------------------------
// The decoded records
// ---------------------------------------------------------------------------

/// Where an object attaches: a wire (1-based, the stored numbering; -1 and
/// -2 are a shorted and an open stub end) and a position in % from end 1.
#[derive(Clone, Copy, Debug)]
struct End {
    wire: i32,
    pct: f64,
}

impl End {
    fn stub(self) -> Option<LineEnd> {
        match self.wire {
            -1 => Some(LineEnd::Short),
            -2 => Some(LineEnd::Open),
            _ => None,
        }
    }
}

struct EzWire {
    a: [f64; 3],
    b: [f64; 3],
    diameter: f64,
    segments: usize,
}

struct EzSource {
    at: End,
    /// RMS volts or amperes.
    magnitude: f64,
    phase_deg: f64,
    /// `V` voltage, `I` current, `W` split voltage, `J` split current.
    kind: u8,
}

struct EzLoad {
    at: End,
    /// The impedance EZNEC stores beside every load (its R + jX for the Z type).
    stored: (f64, f64),
    /// `Z` R + jX, `R` RLC, `L` Laplace.
    kind: u8,
    /// `S` in series with the wire, `P` across the segment's gap.
    connection: u8,
    /// `S` series, `P` parallel, `T` trap.
    rlc: u8,
    r: f64,
    l: f64,
    c: f64,
    /// Frequency a variable R holds its value at; 0 = fixed.
    r_freq_mhz: f64,
    num: Vec<f64>,
    den: Vec<f64>,
}

struct EzLine {
    end1: End,
    end2: End,
    z0: f64,
    reversed: bool,
    /// > 0 metres, < 0 degrees, 0 = the distance between the ends.
    length: f64,
    vf: f64,
    loss_db_m: f64,
    loss_freq_mhz: f64,
}

struct Network {
    what: String,
    port1: End,
    port2: End,
    reversed: bool,
}

fn read_wire(r: &[u8], k: usize, name: &str) -> Result<EzWire, String> {
    let c: Vec<f64> = (0..6).map(|i| printed(r, 16 + 4 * i)).collect();
    let diameter = printed(r, 40);
    let segments = int16(r, 46);
    if segments < 1 || !(diameter > 0.0 && diameter.is_finite()) || c.iter().any(|v| !v.is_finite())
    {
        return Err(format!(
            "{name}: wire {} is unreadable (diameter {diameter} m, {segments} segments)",
            k + 1
        ));
    }
    Ok(EzWire {
        a: [c[0], c[1], c[2]],
        b: [c[3], c[4], c[5]],
        diameter,
        segments: segments as usize,
    })
}

fn read_source(r: &[u8]) -> EzSource {
    EzSource {
        at: End {
            wire: int16(r, 48),
            pct: printed(r, 50),
        },
        magnitude: printed(r, 54),
        phase_deg: printed(r, 58),
        kind: byte(r, 62),
    }
}

fn read_load(r: &[u8], kind: u8, legacy: bool) -> EzLoad {
    let mut connection = byte(r, 149);
    if legacy && connection == 0 {
        connection = b'S';
    }
    let (num, den) = if kind == b'L' {
        (
            (0..6).map(|i| single(r, 77 + 4 * i)).collect(),
            (0..6).map(|i| single(r, 101 + 4 * i)).collect(),
        )
    } else {
        (Vec::new(), Vec::new())
    };
    EzLoad {
        at: End {
            wire: int16(r, 63),
            pct: printed(r, 65),
        },
        stored: (printed(r, 69), printed(r, 73)),
        kind,
        connection,
        rlc: byte(r, 150),
        // The parts as stored: a trap near resonance amplifies the seventh digit.
        r: single(r, 151),
        l: single(r, 155),
        c: single(r, 159),
        r_freq_mhz: single(r, 163),
        num,
        den,
    }
}

fn read_line(r: &[u8]) -> EzLine {
    let z0 = printed(r, 137);
    EzLine {
        end1: End {
            wire: int16(r, 125),
            pct: printed(r, 127),
        },
        end2: End {
            wire: int16(r, 131),
            pct: printed(r, 133),
        },
        z0: z0.abs(),
        reversed: z0 < 0.0,
        length: printed(r, 141),
        vf: printed(r, 145),
        loss_db_m: 0.0,
        loss_freq_mhz: 0.0,
    }
}

fn title_of(d: &[u8]) -> String {
    d[0x12..0x30]
        .iter()
        .map(|&b| {
            if b < 32 || b == 127 {
                ' '
            } else {
                char::from(b)
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// The header's load type: `Z`, `R` or `L`, with the older field and the
/// pre-4.0 default as fallbacks.
fn load_kind_code(d: &[u8], n_load: usize, legacy: bool, notes: &mut Vec<String>) -> u8 {
    let lt = byte(d, 0x75);
    if n_load == 0 || matches!(lt, b'Z' | b'R' | b'L') {
        return lt;
    }
    let blank = lt == 0 || lt == b' ';
    if legacy && blank {
        return b'Z';
    }
    let old = byte(d, 0x50);
    if blank && old == b'Z' {
        return b'Z';
    }
    if blank && old == b'S' {
        notes.push(
            "The load type field is blank (a pre-3.0 file); the older field names a Laplace load, which is what the loads are read as."
                .into(),
        );
        return b'L';
    }
    notes.push(format!(
        "The load type byte {:?} is not Z, R or L; the loads are read as R + jX from the impedance EZNEC stores beside them.",
        char::from(lt)
    ));
    b'Z'
}

/// The typed blocks after the records: type -> (body, revision).
fn walk_blocks<'a>(
    d: &'a [u8],
    mut o: usize,
    notes: &mut Vec<String>,
) -> BTreeMap<i16, (&'a [u8], u8)> {
    let mut out = BTreeMap::new();
    let mut custom = 0usize;
    while o < d.len() {
        let (Some(typ), Some(len)) = (i16_at(d, o), i32_at(d, o + 2)) else {
            notes.push(format!(
                "The file ends inside a block header at byte {o}; the blocks after it are skipped."
            ));
            break;
        };
        let rev = byte(d, o + 6);
        if len < 7 || o + len as usize > d.len() {
            notes.push(format!(
                "Block type {typ} has length {len} at byte {o}, which does not fit the file; it and anything after it are skipped."
            ));
            break;
        }
        let body = &d[o + 7..o + len as usize];
        o += len as usize;
        if typ < 0 {
            custom += 1;
            continue;
        }
        if !KNOWN_BLOCKS.contains(&typ) {
            notes.push(format!(
                "Block type {typ} (revision {rev}, {len} bytes) is not one this reader knows and is skipped."
            ));
            continue;
        }
        if out.insert(typ, (body, rev)).is_some() {
            notes.push(format!(
                "Block type {typ} appears twice; the later copy is used."
            ));
        }
    }
    if custom > 0 {
        notes.push(format!(
            "{custom} custom block{} holding another program's data {} skipped.",
            if custom == 1 { "" } else { "s" },
            if custom == 1 { "is" } else { "are" }
        ));
    }
    out
}

/// Network `k`'s two ports (1-based `k`; entry 0 is a dummy) in a block
/// holding `m = n + 1` entries.
fn ports(b: &[u8], m: usize, k: usize) -> (End, End) {
    let end = |i: usize| End {
        wire: int32(b, 4 + 4 * i),
        pct: printed(b, 4 + 8 * m + 4 * i),
    };
    (end(2 * k), end(2 * k + 1))
}

fn read_networks(
    blocks: &BTreeMap<i16, (&[u8], u8)>,
    counts: [usize; 3],
    notes: &mut Vec<String>,
) -> Vec<Network> {
    let [n_xfmr, n_ynet, n_lnet] = counts;
    let mut out = Vec::new();
    let missing = |what: &str, n: usize, notes: &mut Vec<String>| {
        notes.push(format!(
            "The header counts {n} {what}{} but the file holds no readable block for them; they are left out.",
            if n == 1 { "" } else { "s" }
        ));
    };
    if n_xfmr > 0 {
        let m = n_xfmr + 1;
        match blocks.get(&15) {
            Some((b, _)) if b.len() == 4 + 24 * m => {
                for k in 1..m {
                    let (port1, port2) = ports(b, m, k);
                    let z1 = printed(b, 4 + 16 * m + 8 * k);
                    let z2 = printed(b, 4 + 16 * m + 8 * k + 4);
                    out.push(Network {
                        what: format!("Transformer {k} ({z1} Ω : {} Ω)", z2.abs()),
                        port1,
                        port2,
                        reversed: z2 < 0.0,
                    });
                }
            }
            _ => missing("transformer", n_xfmr, notes),
        }
    }
    if n_ynet > 0 {
        let m = n_ynet + 1;
        match blocks.get(&16) {
            Some((b, _)) if b.len() == 4 + 44 * m => {
                for k in 1..m {
                    let (port1, port2) = ports(b, m, k);
                    let flag = single(b, 4 + 16 * m + 28 * k + 24);
                    out.push(Network {
                        what: format!("Y-parameter network {k}"),
                        port1,
                        port2,
                        reversed: flag < 0.0,
                    });
                }
            }
            _ => missing("Y-parameter network", n_ynet, notes),
        }
    }
    if n_lnet > 0 {
        let m = n_lnet + 1;
        match blocks.get(&17) {
            Some((b, _)) if b.len() >= 4 + 32 * m + 4 => {
                for k in 1..m {
                    let (port1, port2) = ports(b, m, k);
                    out.push(Network {
                        what: format!("L network {k}"),
                        port1,
                        port2,
                        reversed: false,
                    });
                }
            }
            _ => missing("L network", n_lnet, notes),
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Placing attachments on the model's wires
// ---------------------------------------------------------------------------

struct Geo<'a> {
    /// Every stored wire; the last one is the virtual-segment wire when
    /// `n_user < wires.len()`.
    wires: &'a [EzWire],
    n_user: usize,
    nec5: bool,
    grounded: bool,
}

impl Geo<'_> {
    fn is_virtual(&self, e: End) -> bool {
        self.n_user < self.wires.len() && e.wire == self.wires.len() as i32
    }

    /// The model's wire index for a stored wire number.
    fn index(&self, e: End) -> Option<usize> {
        if e.wire >= 1 && (e.wire as usize) <= self.n_user {
            Some(e.wire as usize - 1)
        } else {
            None
        }
    }

    /// The virtual segment (segment of the virtual wire) an end names.
    fn vseg(&self, e: End) -> usize {
        ez_segment(e.pct, self.wires[self.wires.len() - 1].segments)
    }

    /// (wire index, segment, segment count) under EZNEC's NEC-2 placement.
    fn segment(&self, e: End) -> Option<(usize, usize, usize)> {
        let i = self.index(e)?;
        let n = self.wires[i].segments;
        Some((i, ez_segment(e.pct, n), n))
    }

    fn place(&self, e: End) -> Option<Place> {
        let (i, seg, n) = self.segment(e)?;
        if self.nec5 {
            let k = ez_knot(e.pct, n);
            let free = (k == 0 && self.free_end(i, false)) || (k == n && self.free_end(i, true));
            if !free {
                return Some(Place {
                    wire: i,
                    t: k as f64 / n as f64,
                });
            }
        }
        Some(Place::segment_centre(i, seg, n))
    }

    /// No other wire ends at this wire's end, and it is not on the ground.
    fn free_end(&self, i: usize, end2: bool) -> bool {
        let w = &self.wires[i];
        let p = if end2 { w.b } else { w.a };
        if self.grounded && p[2].abs() <= 1e-6 {
            return false;
        }
        let near = |q: [f64; 3]| (0..3).all(|c| (p[c] - q[c]).abs() <= 1e-6 * p[c].abs().max(1.0));
        !self.wires[..self.n_user]
            .iter()
            .enumerate()
            .any(|(j, o)| j != i && (near(o.a) || near(o.b)))
    }

    fn describe(&self, e: End) -> String {
        match e.stub() {
            Some(LineEnd::Open) => return "an open end".into(),
            Some(_) => return "a shorted end".into(),
            None => {}
        }
        if self.is_virtual(e) {
            return format!("virtual segment {}", self.vseg(e));
        }
        match self.segment(e) {
            Some((i, seg, n)) => format!("wire {} at {} % (segment {seg} of {n})", i + 1, e.pct),
            None => format!("wire {} (which the model does not have)", e.wire),
        }
    }
}

/// A wire point a virtual segment reaches through lines and networks.
struct Attach {
    place: Place,
    /// Reached through a crossed line or a reversed network.
    flip: bool,
    via: String,
    desc: String,
}

/// The feed network EZNEC keeps on virtual segments: edges between virtual
/// segments and attachments to real wires.
struct VirtualGraph {
    edges: Vec<(usize, usize, bool)>,
    attachments: Vec<(usize, Attach)>,
}

impl VirtualGraph {
    fn build(geo: &Geo, lines: &[EzLine], nets: &[Network]) -> Self {
        let mut g = VirtualGraph {
            edges: Vec::new(),
            attachments: Vec::new(),
        };
        let mut link = |e1: End, e2: End, flip: bool, via: String| match (
            geo.is_virtual(e1),
            geo.is_virtual(e2),
        ) {
            (true, true) => g.edges.push((geo.vseg(e1), geo.vseg(e2), flip)),
            (true, false) => {
                if let Some(place) = geo.place(e2) {
                    g.attachments.push((
                        geo.vseg(e1),
                        Attach {
                            place,
                            flip,
                            via,
                            desc: geo.describe(e2),
                        },
                    ));
                }
            }
            (false, true) => {
                if let Some(place) = geo.place(e1) {
                    g.attachments.push((
                        geo.vseg(e2),
                        Attach {
                            place,
                            flip,
                            via,
                            desc: geo.describe(e1),
                        },
                    ));
                }
            }
            (false, false) => {}
        };
        for (k, t) in lines.iter().enumerate() {
            link(
                t.end1,
                t.end2,
                t.reversed,
                format!("transmission line {}", k + 1),
            );
        }
        for n in nets {
            link(n.port1, n.port2, n.reversed, n.what.to_lowercase());
        }
        g
    }

    /// Every wire point reachable from virtual segment `start`, each once.
    fn reach(&self, start: usize) -> Vec<Attach> {
        let mut seen = vec![start];
        let mut queue = VecDeque::from([(start, false)]);
        let mut out: Vec<Attach> = Vec::new();
        while let Some((node, flip)) = queue.pop_front() {
            for (v, a) in &self.attachments {
                let dup = out
                    .iter()
                    .any(|o| o.place.wire == a.place.wire && (o.place.t - a.place.t).abs() < 1e-9);
                if *v == node && !dup {
                    out.push(Attach {
                        place: a.place,
                        flip: flip != a.flip,
                        via: a.via.clone(),
                        desc: a.desc.clone(),
                    });
                }
            }
            for &(x, y, f) in &self.edges {
                let next = if x == node {
                    y
                } else if y == node {
                    x
                } else {
                    continue;
                };
                if !seen.contains(&next) {
                    seen.push(next);
                    queue.push_back((next, flip != f));
                }
            }
        }
        out
    }
}

fn load_label(ld: &EzLoad) -> &'static str {
    match (ld.kind, ld.rlc) {
        (b'L', _) => "Laplace",
        (b'R', b'S') => "series RLC",
        (b'R', b'P') => "parallel RLC",
        (b'R', b'T') => "trap",
        (b'R', _) => "RLC",
        _ => "R + jX",
    }
}

fn trim_zeros(v: &[f64]) -> Vec<f64> {
    let mut out = v.to_vec();
    while out.last() == Some(&0.0) {
        out.pop();
    }
    out
}

fn load_kind(k1: usize, ld: &EzLoad, freq_mhz: f64, notes: &mut Vec<String>) -> Option<LoadKind> {
    match ld.kind {
        b'L' => {
            let num = trim_zeros(&ld.num);
            let den = trim_zeros(&ld.den);
            if den.is_empty() {
                notes.push(format!(
                    "Load {k1} is a Laplace load whose denominator is zero; it is left out."
                ));
                return None;
            }
            Some(LoadKind::Laplace { num, den })
        }
        b'R' => {
            let mut r = ld.r;
            if ld.r_freq_mhz > 0.0 && r > 0.0 {
                let ratio = freq_mhz / ld.r_freq_mhz;
                r = if ld.rlc == b'P' {
                    r / ratio
                } else {
                    r * ratio.sqrt()
                };
                notes.push(format!(
                    "Load {k1}'s resistance varies with frequency from {} Ω at {} MHz; it is held at {r:.4} Ω, its value at the model frequency.",
                    ld.r, ld.r_freq_mhz
                ));
            }
            let empty = r == 0.0 && ld.l == 0.0 && ld.c == 0.0;
            match ld.rlc {
                b'P' => {
                    if empty {
                        notes.push(format!("Load {k1} is a parallel RLC with no parts (an open circuit); it is left out."));
                        return None;
                    }
                    Some(LoadKind::ParallelRlc {
                        r,
                        l_h: ld.l,
                        c_f: ld.c,
                    })
                }
                b'T' => (!empty).then_some(LoadKind::Trap {
                    r,
                    l_h: ld.l,
                    c_f: ld.c,
                }),
                other => {
                    if other != b'S' {
                        notes.push(format!(
                            "Load {k1} has RLC type {:?}, which this reader does not know; it is read as a series RLC.",
                            char::from(other)
                        ));
                    }
                    (!empty).then_some(LoadKind::SeriesRlc {
                        r,
                        l_h: ld.l,
                        c_f: ld.c,
                    })
                }
            }
        }
        _ => {
            let (r, x) = ld.stored;
            (r != 0.0 || x != 0.0).then_some(LoadKind::Impedance { r, x })
        }
    }
}

fn list(items: &[String]) -> String {
    match items.len() {
        0 => String::new(),
        1 => items[0].clone(),
        n => format!("{} and {}", items[..n - 1].join(", "), items[n - 1]),
    }
}

// ---------------------------------------------------------------------------
// The import
// ---------------------------------------------------------------------------

/// Decode an `.ez` file into a model. `name` is used in error messages and
/// as the title when the file has none.
pub fn import(name: &str, data: &[u8]) -> Result<AntennaModel, String> {
    let fail = |msg: String| format!("{name}: {msg}");
    if data.len() < HEADER {
        return Err(fail(format!(
            "{} bytes is shorter than an EZNEC header",
            data.len()
        )));
    }
    let ck = int16(data, CHECK_OFFSET);
    if ck != i32::from(CHECK_WORD) {
        return Err(fail(format!(
            "integrity word {ck} where every EZNEC file holds {CHECK_WORD}; this is not an EZNEC .ez file"
        )));
    }
    let vc = i16_at(data, 0x72).unwrap_or(0);
    if vc != LEGACY_VERCODE && vc < OLDEST_VERCODE {
        return Err(fail(format!(
            "file version code {vc} is older than any layout this reader knows"
        )));
    }
    let legacy = vc == LEGACY_VERCODE;
    let mut notes: Vec<String> = Vec::new();
    if !KNOWN_VERCODES.contains(&vc) {
        notes.push(format!(
            "The file's version code {vc} is not one this reader has seen; it is read with the EZNEC 7 layout."
        ));
    }

    // Counts and extent.
    let count = |o: usize| int16(data, o).max(0) as usize;
    let (n_media, n_src, n_load, n_line) = (count(0x02), count(0x32), count(0x34), count(0x78));
    let (n_rec, n_wire) = if vc >= 50 {
        (int32(data, 0x7C), int32(data, 0x80))
    } else {
        (int16(data, 0x00), int16(data, 0x30))
    };
    if n_wire < 1 {
        return Err(fail("the model has no wires".into()));
    }
    let (n_rec, n_wire) = (n_rec.max(0) as usize, n_wire as usize);
    let largest = n_media.max(n_wire).max(n_src).max(n_load).max(n_line);
    if n_rec < largest {
        return Err(fail(format!(
            "the header counts {n_rec} records but its largest table has {largest} rows"
        )));
    }
    let blocks_at = HEADER + RECORD * (n_rec + if legacy { 0 } else { 2 });
    if data.len() < blocks_at {
        return Err(fail(format!(
            "{} bytes where {n_rec} records need {blocks_at}; the file is truncated",
            data.len()
        )));
    }
    let rec = |k: usize| &data[HEADER + RECORD * k..HEADER + RECORD * (k + 1)];

    let title = title_of(data);
    let freq_mhz = printed(data, 0x05);
    if !(freq_mhz.is_finite() && freq_mhz > 0.0) {
        return Err(fail(format!("the frequency {freq_mhz} MHz is not usable")));
    }

    // Ground: the type byte, then the first medium's soil.
    let ground = match byte(data, 0x36) {
        b'F' => Ground::FreeSpace,
        b'P' => Ground::Perfect,
        b'R' => {
            if n_media == 0 {
                notes.push("Real ground is selected but the file holds no ground medium; average soil (εr 13, σ 0.005 S/m) is assumed.".into());
                AVERAGE_SOIL
            } else {
                let r0 = rec(0);
                let (sigma, eps_r) = (printed(r0, 0), printed(r0, 4));
                if sigma >= 0.0 && eps_r >= 1.0 && sigma.is_finite() && eps_r.is_finite() {
                    Ground::Real { eps_r, sigma }
                } else {
                    notes.push(format!(
                        "The first ground medium has σ {sigma} S/m and εr {eps_r}, outside the physical range; average soil (εr 13, σ 0.005 S/m) is assumed."
                    ));
                    AVERAGE_SOIL
                }
            }
        }
        other => {
            notes.push(format!(
                "The ground type byte {:?} is not F, P or R; free space is assumed.",
                char::from(other)
            ));
            Ground::FreeSpace
        }
    };
    if let Ground::Real { .. } = ground {
        if n_media >= 2 {
            let r1 = rec(1);
            let (s2, e2, coord, height) = (
                printed(r1, 0),
                printed(r1, 4),
                printed(r1, 8),
                printed(r1, 12),
            );
            let boundary = match byte(data, 0x04) {
                b'X' => format!("beyond X = {coord} m"),
                _ => format!("beyond a radius of {coord} m"),
            };
            notes.push(format!(
                "A second ground medium (εr {e2}, σ {s2} S/m, {boundary}, {} m {} the first) is left out; the pattern is computed over the first medium alone.",
                height.abs(),
                if height < 0.0 { "below" } else { "above" }
            ));
            if n_media > 2 {
                notes.push(format!(
                    "The file holds {n_media} ground media; only the first is used."
                ));
            }
        }
        let radials = int16(data, 0x37);
        if radials > 0 {
            notes.push(format!(
                "{radials} NEC radials in EZNEC's radial ground screen are not modelled; the ground is the first medium alone."
            ));
        }
    }

    // The records.
    let load_code = load_kind_code(data, n_load, legacy, &mut notes);
    let wires: Vec<EzWire> = (0..n_wire)
        .map(|k| read_wire(rec(k), k, name))
        .collect::<Result<_, _>>()?;
    let sources: Vec<EzSource> = (0..n_src).map(|k| read_source(rec(k))).collect();
    let loads: Vec<EzLoad> = (0..n_load)
        .map(|k| read_load(rec(k), load_code, legacy))
        .collect();
    let mut lines: Vec<EzLine> = (0..n_line).map(|k| read_line(rec(k))).collect();

    // The blocks.
    let blocks = walk_blocks(data, blocks_at, &mut notes);
    let nec5 = blocks.get(&102).map(|(b, _)| int32(b, 0)) == Some(ENGINE_NEC5);
    let virtual_present = match blocks.get(&18) {
        Some((b, _)) => {
            if int32(b, 4) != n_wire as i32 {
                notes.push(format!(
                    "The virtual-segment block names wire {} where the stored virtual wire is {n_wire}; the last wire is read as the virtual one.",
                    int32(b, 4)
                ));
            }
            true
        }
        None => false,
    };
    if count(0x9E) > 0 && !virtual_present {
        notes.push(format!(
            "The header counts {} virtual segments but the file holds no virtual-segment block; every wire is read as a real wire.",
            count(0x9E)
        ));
    }
    let n_user = n_wire - usize::from(virtual_present);
    if n_user < 1 {
        return Err(fail(
            "the only wire is the virtual-segment wire; there is no antenna".into(),
        ));
    }
    if let Some((b, _)) = blocks.get(&14) {
        if int32(b, 0) == n_line as i32 && b.len() == 4 + 8 * n_line {
            for (k, t) in lines.iter_mut().enumerate() {
                t.loss_db_m = printed(b, 4 + 4 * k);
                t.loss_freq_mhz = printed(b, 4 + 4 * n_line + 4 * k);
            }
        } else {
            notes.push(
                "The transmission-line loss block does not match the line table and is ignored."
                    .into(),
            );
        }
    }
    let networks = read_networks(&blocks, [count(0x98), count(0x9A), count(0x9C)], &mut notes);
    if let Some((b, _)) = blocks.get(&31) {
        if int32(b, 0) == 1 {
            notes.push("The file's active excitation is an incident plane wave (a receiving analysis), which the model cannot hold; its sources are used instead.".into());
        }
    }
    if nec5 {
        notes.push("The file's calculating engine is NEC-5, so sources, loads and line ends are placed at segment ends (knots), as EZNEC does for that engine.".into());
    }

    let geo = Geo {
        wires: &wires,
        n_user,
        nec5,
        grounded: ground.has_ground(),
    };
    let graph = VirtualGraph::build(&geo, &lines, &networks);

    let mut model = AntennaModel {
        title,
        freq_mhz,
        wires: wires[..n_user]
            .iter()
            .map(|w| Wire {
                a: w.a,
                b: w.b,
                radius_m: w.diameter / 2.0,
                segments: w.segments,
                conductivity: None,
            })
            .collect(),
        sources: Vec::new(),
        loads: Vec::new(),
        lines: Vec::new(),
        ground,
        conductivity: None,
        notes: Vec::new(),
    };

    // Sources. EZNEC stores RMS; the model's magnitudes are peak.
    let mut carried: Vec<String> = Vec::new();
    for (k, s) in sources.iter().enumerate() {
        let k1 = k + 1;
        let kind = match s.kind {
            b'I' | b'J' => SourceKind::Current,
            b'V' | b'W' => SourceKind::Voltage,
            other => {
                notes.push(format!(
                    "Source {k1} has type {:?}, which this reader does not know; it is read as a voltage source.",
                    char::from(other)
                ));
                SourceKind::Voltage
            }
        };
        if matches!(s.kind, b'W' | b'J') {
            notes.push(format!(
                "Source {k1} is a split source (two half sources either side of its position); it is read as one source at that position."
            ));
        }
        let make = |place: Place, flip: bool| Source {
            at: place,
            kind,
            magnitude: s.magnitude * SQRT_2,
            phase_deg: s.phase_deg + if flip { 180.0 } else { 0.0 },
        };
        if geo.is_virtual(s.at) {
            let v = geo.vseg(s.at);
            let reached = graph.reach(v);
            match reached.len() {
                0 => notes.push(format!(
                    "Source {k1} sits on virtual segment {v}, which no transmission line or network connects to a wire; it is dropped."
                )),
                1 => {
                    let a = &reached[0];
                    notes.push(format!(
                        "Source {k1} sits on virtual segment {v}, a feed-network node the model cannot hold; it is placed at the far end of {}, {}, and that element is dropped (it changes the feed impedance, not the pattern).",
                        a.via, a.desc
                    ));
                    carried.push(a.via.clone());
                    model.sources.push(make(a.place, a.flip));
                }
                n => {
                    let where_: Vec<String> = reached
                        .iter()
                        .map(|a| format!("{} through {}{}", a.desc, a.via, if a.flip { ", 180° out of phase" } else { "" }))
                        .collect();
                    notes.push(format!(
                        "Source {k1} sits on virtual segment {v} and reaches {n} points of the structure through transmission lines and networks; one source of equal amplitude is placed at each ({}), so the pattern is that of equal feeds while the dropped lines and networks set the real phasing.",
                        where_.join("; ")
                    ));
                    for a in &reached {
                        model.sources.push(make(a.place, a.flip));
                    }
                }
            }
        } else if let Some(place) = geo.place(s.at) {
            model.sources.push(make(place, false));
        } else {
            notes.push(format!(
                "Source {k1} names wire {}, which the model does not have; it is dropped.",
                s.at.wire
            ));
        }
    }
    if model.sources.is_empty() {
        return Err(fail(if sources.is_empty() {
            "the model has no source".into()
        } else {
            "none of the file's sources reaches a wire of the model".into()
        }));
    }

    // Loads.
    for (k, ld) in loads.iter().enumerate() {
        let k1 = k + 1;
        let label = load_label(ld);
        if geo.is_virtual(ld.at) {
            notes.push(format!(
                "Load {k1} ({label}) sits on virtual segment {}, a feed-network node the model cannot hold; it is left out.",
                geo.vseg(ld.at)
            ));
            continue;
        }
        if ld.connection == b'P' {
            notes.push(format!(
                "Load {k1} ({label}) is parallel-connected across its segment, shunting whatever feeds it there, which the model cannot hold; it is left out (it changes the feed impedance, not the pattern of a single-source antenna)."
            ));
            continue;
        }
        let Some(place) = geo.place(ld.at) else {
            notes.push(format!(
                "Load {k1} names wire {}, which the model does not have; it is left out.",
                ld.at.wire
            ));
            continue;
        };
        if let Some(kind) = load_kind(k1, ld, freq_mhz, &mut notes) {
            model.loads.push(Load { at: place, kind });
        }
    }

    // Transmission lines between wires; those on virtual segments are dropped.
    let mut on_virtual: Vec<String> = Vec::new();
    for (k, t) in lines.iter().enumerate() {
        let k1 = k + 1;
        if geo.is_virtual(t.end1) || geo.is_virtual(t.end2) {
            if !carried.contains(&format!("transmission line {k1}")) {
                on_virtual.push(k1.to_string());
            }
            continue;
        }
        let stubbed = t.end1.stub().is_some() || t.end2.stub().is_some();
        if t.end1.stub().is_some() && t.end2.stub().is_some() {
            notes.push(format!(
                "Transmission line {k1} has two stub ends and connects to nothing; it is left out."
            ));
            continue;
        }
        let end = |e: End| e.stub().or_else(|| geo.place(e).map(LineEnd::At));
        let (Some(a), Some(b)) = (end(t.end1), end(t.end2)) else {
            notes.push(format!(
                "Transmission line {k1} names a wire the model does not have; it is left out."
            ));
            continue;
        };
        if !(t.z0 > 0.0 && t.z0.is_finite()) {
            notes.push(format!(
                "Transmission line {k1} has Z0 {} Ω; it is left out.",
                t.z0
            ));
            continue;
        }
        let vf = if t.vf > 0.0 && t.vf <= 1.0 {
            t.vf
        } else {
            notes.push(format!(
                "Transmission line {k1} has velocity factor {}; it is read as 1.",
                t.vf
            ));
            1.0
        };
        let length_m = if t.length > 0.0 {
            Some(t.length)
        } else if t.length < 0.0 {
            let deg = -t.length;
            let m = deg / 360.0 * vf * C0_M_S / (freq_mhz * 1e6);
            notes.push(format!(
                "Transmission line {k1}'s length is {deg}° electrical, which EZNEC holds at every frequency; it is fixed at {m:.4} m, its length at {freq_mhz} MHz."
            ));
            Some(m)
        } else if stubbed {
            notes.push(format!(
                "Transmission line {k1} is a stub whose length is given as the distance between its ends, which a stub has not; it is left out."
            ));
            continue;
        } else {
            None
        };
        if t.loss_db_m > 0.0 {
            let at = if t.loss_freq_mhz > 0.0 {
                format!(" at {} MHz", t.loss_freq_mhz)
            } else {
                String::new()
            };
            notes.push(format!(
                "Transmission line {k1}'s loss ({} dB/m{at}) is not modelled; the line is lossless here.",
                t.loss_db_m
            ));
        }
        model.lines.push(TransmissionLine {
            a,
            b,
            z0_ohm: t.z0,
            length_m,
            velocity_factor: vf,
            reversed: t.reversed,
        });
    }
    if !on_virtual.is_empty() {
        let one = on_virtual.len() == 1;
        notes.push(format!(
            "Transmission line{} {} connect{} to virtual segments, feed-network nodes the model cannot hold, and {} dropped.",
            if one { "" } else { "s" },
            list(&on_virtual),
            if one { "s" } else { "" },
            if one { "is" } else { "are" }
        ));
    }
    for n in &networks {
        notes.push(format!(
            "{} between {} and {} is not modelled and is dropped.",
            n.what,
            geo.describe(n.port1),
            geo.describe(n.port2)
        ));
    }

    // Wire loss: the per-wire table when present, else the model-wide resistivity.
    let header_row = (printed(data, 0x62), printed(data, 0x66));
    let rows: Vec<(f64, f64)> = match blocks.get(&13) {
        Some((b, _)) => {
            let cnt = int32(b, 0).max(0) as usize;
            if cnt == 1 && b.len() == 12 {
                vec![(printed(b, 4), printed(b, 8)); n_user]
            } else if cnt >= n_user && b.len() == 4 + 8 * cnt {
                (0..n_user)
                    .map(|k| (printed(b, 4 + 8 * k), printed(b, 8 + 8 * k)))
                    .collect()
            } else {
                notes.push("The wire-loss block does not match the wire table; the model-wide wire loss is used instead.".into());
                vec![header_row; n_user]
            }
        }
        None => vec![header_row; n_user],
    };
    let magnetic: Vec<String> = rows
        .iter()
        .enumerate()
        .filter(|(_, (rho, mu))| *rho > 0.0 && *mu != 0.0 && *mu != 1.0)
        .map(|(i, _)| (i + 1).to_string())
        .collect();
    if !magnetic.is_empty() {
        notes.push(format!(
            "Wire{} {} {} a relative permeability other than 1, which the model cannot hold; only the conductivity is kept.",
            if magnetic.len() == 1 { "" } else { "s" },
            list(&magnetic),
            if magnetic.len() == 1 { "has" } else { "have" }
        ));
    }
    let conductivities: Vec<Option<f64>> = rows
        .iter()
        .map(|(rho, _)| (*rho > 0.0 && rho.is_finite()).then(|| 1.0 / rho))
        .collect();
    if conductivities.windows(2).all(|w| w[0] == w[1]) {
        model.conductivity = conductivities[0];
    } else {
        for (w, c) in model.wires.iter_mut().zip(conductivities) {
            w.conductivity = c;
        }
    }

    // Insulation: not modelled.
    if let Some((b, _)) = blocks.get(&12) {
        let cnt = int32(b, 0).max(0) as usize;
        if b.len() == 4 + 12 * cnt {
            let insulated: Vec<(f64, f64, f64)> = (0..cnt.min(n_user))
                .map(|k| {
                    (
                        printed(b, 4 + 12 * k),
                        printed(b, 8 + 12 * k),
                        printed(b, 12 + 12 * k),
                    )
                })
                .filter(|(eps, th, tand)| *th > 0.0 && !(*eps <= 1.0 && *tand == 0.0))
                .collect();
            if let Some((eps, th, tand)) = insulated.first() {
                notes.push(format!(
                    "{} wire{} insulated (εr {eps}, {:.3} mm thick{}), which the model cannot hold; bare wires resonate a little higher than EZNEC's insulated ones.",
                    insulated.len(),
                    if insulated.len() == 1 { " is" } else { "s are" },
                    th * 1e3,
                    if *tand > 0.0 { format!(", loss tangent {tand}") } else { String::new() }
                ));
            }
        } else {
            notes.push(
                "The wire-insulation block does not match the wire table and is ignored.".into(),
            );
        }
    }

    model.notes = notes;
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/antennas/");

    fn load(name: &str) -> AntennaModel {
        let data = std::fs::read(format!("{DIR}{name}")).unwrap_or_else(|e| panic!("{name}: {e}"));
        let m = import(name, &data).unwrap_or_else(|e| panic!("{e}"));
        m.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
        m
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-30) || (a - b).abs() < 1e-12
    }

    #[test]
    fn placement_rules_match_eznec() {
        assert_eq!(ez_segment(50.0, 11), 6);
        assert_eq!(ez_segment(50.0, 3), 2);
        assert_eq!(ez_segment(0.0, 39), 1);
        assert_eq!(ez_segment(100.0, 39), 39);
        assert_eq!(ez_segment(83.33333587646484, 3), 3);
        assert_eq!(ez_segment(16.66666603088379, 3), 1);
        assert_eq!(ez_segment(50.0, 1), 1);
        assert_eq!(ez_segment(50.0, 2), 1);
        assert_eq!(ez_segment(25.0, 4), 1);
        assert_eq!(ez_segment(75.0, 4), 3);
        assert_eq!(ez_segment(50.0, 10), 5);
        assert_eq!(ez_segment(33.333332, 3), 1);
        // NEC-5 knots measured against EZNEC's exports (ties included).
        assert_eq!(ez_knot(50.0, 21), 11);
        assert_eq!(ez_knot(50.0, 17), 9);
        assert_eq!(ez_knot(50.0, 183), 91);
        assert_eq!(ez_knot(50.0, 51), 25);
        assert_eq!(ez_knot(50.0, 41), 20);
        assert_eq!(ez_knot(90.0, 15), 14);
        assert_eq!(ez_knot(0.0, 5), 0);
        assert_eq!(ez_knot(100.0, 5), 5);
        assert_eq!(r7(7.150000095367432), 7.15);
        assert_eq!(r7(0.0), 0.0);
    }

    #[test]
    fn dipole_40m() {
        let m = load("40m-Dipole.ez");
        assert_eq!(m.title, "Back yard dipole");
        assert!(close(m.freq_mhz, 7.15), "{}", m.freq_mhz);
        assert_eq!(m.wires.len(), 1);
        let w = &m.wires[0];
        assert_eq!(w.segments, 11);
        // 30 ft up, 66 ft long: stored in metres although the display units are feet.
        assert!(close(w.a[2], 9.144) && close(w.b[1], 20.1168), "{w:?}");
        assert!(close(w.radius_m, 0.001026210), "{}", w.radius_m);
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.002
            }
        );
        assert_eq!(m.sources.len(), 1);
        let s = &m.sources[0];
        assert_eq!(s.at.wire, 0);
        assert!(close(s.at.t, 0.5), "{}", s.at.t);
        assert_eq!(s.kind, SourceKind::Current);
        assert!(close(s.magnitude, SQRT_2) && s.phase_deg == 0.0);
        assert!(m.loads.is_empty() && m.lines.is_empty());
        // Copper, 1.74e-8 ohm·m, model-wide.
        let sigma = m.conductivity.expect("copper");
        assert!((sigma - 5.747e7).abs() < 1e4, "{sigma}");
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn ground_plane_with_virtual_feed() {
        let m = load("20m-10m-GP-WA7ARK.ez");
        assert_eq!(m.title, "20m/10m Vertical-WA7ARK");
        assert!(close(m.freq_mhz, 28.5));
        assert_eq!(
            m.wires.len(),
            8,
            "the virtual wire is not a wire of the model"
        );
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.005
            }
        );
        // The source sat on the virtual segment; it moves to wire 1 at 50 %
        // (segment 2 of 3) through the 1 cm feed line, which is dropped.
        assert_eq!(m.sources.len(), 1);
        assert_eq!(m.sources[0].at.wire, 0);
        assert!(close(m.sources[0].at.t, 0.5), "{}", m.sources[0].at.t);
        assert_eq!(m.sources[0].kind, SourceKind::Current);
        assert!(m.lines.is_empty());
        // The 10 m trap: segment 2 of 3 on wire 3.
        assert_eq!(m.loads.len(), 1);
        assert_eq!(m.loads[0].at.wire, 2);
        assert!(close(m.loads[0].at.t, 0.5));
        match &m.loads[0].kind {
            LoadKind::Trap { r, l_h, c_f } => {
                assert_eq!(*r, 0.0);
                assert!((l_h - 0.536e-6).abs() < 1e-12, "{l_h}");
                assert!((c_f - 58.99e-12).abs() < 1e-16, "{c_f}");
            }
            other => panic!("{other:?}"),
        }
        // Per-wire loss table, every wire copper.
        let sigma = m.conductivity.expect("copper");
        assert!((sigma - 5.747e7).abs() < 1e4, "{sigma}");
        assert!(m.wires.iter().all(|w| w.conductivity.is_none()));
        let text = m.notes.join(" ");
        assert!(text.contains("virtual segment 1"), "{text}");
        assert!(text.contains("transmission line 1"), "{text}");
        assert!(text.contains("insulated"), "{text}");
    }

    #[test]
    fn phased_verticals_through_l_networks() {
        let m = load("W6NBC_40m_Vert_2El_OVF.ez");
        assert!(close(m.freq_mhz, 7.1));
        assert_eq!(m.wires.len(), 8);
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 13.0,
                sigma: 0.002
            }
        );
        // One equal source per element feed point; the crossed line's copy is reversed.
        assert_eq!(m.sources.len(), 2);
        let by_wire = |w: usize| {
            m.sources
                .iter()
                .find(|s| s.at.wire == w)
                .unwrap_or_else(|| panic!("wire {w}"))
        };
        let s3 = by_wire(2);
        let s7 = by_wire(6);
        assert!(close(s3.at.t, 0.5) && close(s7.at.t, 0.5));
        assert_eq!(s3.phase_deg, 180.0);
        assert_eq!(s7.phase_deg, 0.0);
        assert!(close(s3.magnitude, s7.magnitude));
        // Loading coils on wires 2 and 6, segment 2 of 3.
        assert_eq!(m.loads.len(), 2);
        for (ld, wire) in m.loads.iter().zip([1usize, 5]) {
            assert_eq!(ld.at.wire, wire);
            assert!(close(ld.at.t, 0.5));
            match &ld.kind {
                LoadKind::SeriesRlc { r, l_h, c_f } => {
                    assert_eq!((*r, *c_f), (0.0, 0.0));
                    assert!((l_h - 16.7e-6).abs() < 1e-11, "{l_h}");
                }
                other => panic!("{other:?}"),
            }
        }
        assert!(m.lines.is_empty());
        let text = m.notes.join(" ");
        assert!(
            text.contains("L network 1") && text.contains("L network 2"),
            "{text}"
        );
        assert!(text.contains("Transmission lines 1 and 2"), "{text}");
        assert!(m.conductivity.is_some());
    }

    #[test]
    fn receiving_loop_fed_from_two_corners() {
        let m = load("K6STI-RX-Loop.ez");
        assert!(close(m.freq_mhz, 3.8));
        assert_eq!(m.wires.len(), 4);
        assert!(m.wires.iter().all(|w| w.segments == 39));
        assert_eq!(
            m.ground,
            Ground::Real {
                eps_r: 20.0,
                sigma: 0.0303
            }
        );
        assert_eq!(m.conductivity, None, "zero resistivity is lossless");
        assert_eq!(m.sources.len(), 2);
        let a = &m.sources[0];
        let b = &m.sources[1];
        assert_eq!((a.at.wire, b.at.wire), (0, 1));
        assert!(close(a.at.t, 0.5 / 39.0), "{}", a.at.t);
        assert!(close(b.at.t, 38.5 / 39.0), "{}", b.at.t);
        assert_eq!((a.phase_deg, b.phase_deg), (0.0, 180.0));
        assert!(m.lines.is_empty() && m.loads.is_empty());
        assert!(
            m.notes.iter().any(|n| n.contains("2 points")),
            "{:?}",
            m.notes
        );
    }

    #[test]
    fn refuses_what_is_not_an_antenna() {
        let data = std::fs::read(format!("{DIR}40m-Dipole.ez")).unwrap();
        assert!(!looks_like(b""));
        assert!(looks_like(&data));
        let mut bad = data.clone();
        bad[0x3F] = 0;
        assert!(!looks_like(&bad));
        assert!(import("bad.ez", &bad)
            .unwrap_err()
            .contains("integrity word"));
        assert!(import("short.ez", &data[..200])
            .unwrap_err()
            .contains("truncated"));
        // No sources: meaningless.
        let mut none = data.clone();
        none[0x32] = 0;
        assert!(import("none.ez", &none).unwrap_err().contains("no source"));
        // A version code from before every known layout.
        let mut old = data.clone();
        old[0x72] = 5;
        old[0x73] = 0;
        assert!(import("old.ez", &old).unwrap_err().contains("version code"));
    }

    #[test]
    fn load_kinds_and_notes() {
        let mut notes = Vec::new();
        let base = EzLoad {
            at: End { wire: 1, pct: 50.0 },
            stored: (0.0, 0.0),
            kind: b'R',
            connection: b'S',
            rlc: b'S',
            r: 10.0,
            l: 0.0,
            c: 0.0,
            r_freq_mhz: 7.0,
            num: Vec::new(),
            den: Vec::new(),
        };
        // A variable R follows sqrt(f/F) in a series configuration.
        match load_kind(1, &base, 28.0, &mut notes) {
            Some(LoadKind::SeriesRlc { r, .. }) => assert!(close(r, 20.0), "{r}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(notes.len(), 1);
        let laplace = EzLoad {
            kind: b'L',
            num: vec![73.0, 2.8906e-5, 0.0, 0.0, 0.0, 0.0],
            den: vec![1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            ..base
        };
        match load_kind(2, &laplace, 1.85, &mut notes) {
            Some(LoadKind::Laplace { num, den }) => {
                assert_eq!(den, vec![1.0]);
                assert_eq!(num.len(), 2);
                let z = LoadKind::Laplace { num, den }.impedance(1.85e6);
                assert!(
                    (z.re - 73.0).abs() < 1e-9 && (z.im - 336.0).abs() < 0.5,
                    "{z}"
                );
            }
            other => panic!("{other:?}"),
        }
        let zero = EzLoad {
            kind: b'Z',
            ..laplace
        };
        assert!(load_kind(3, &zero, 7.0, &mut notes).is_none());
    }
}
