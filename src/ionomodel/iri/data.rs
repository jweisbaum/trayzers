//! The embedded coefficients: `assets/iri2026.bin` (built from the
//! IRI-2026 coefficient files and the DATA tables of its Fortran code)
//! and the app's `assets/ccir_ursi.bin` (the CCIR and URSI foF2/M(3000)F2
//! maps, identical to IRI-2026's `ccirNN.asc` and `ursiNN.asc`).

const IRI_BIN: &[u8] = include_bytes!("../../../assets/iri2026.bin");
const CCIR_BIN: &[u8] = include_bytes!("../../../assets/ccir_ursi.bin");

/// Sections of `iri2026.bin`, in file order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sec {
    Igrf,
    Shubin,
    Amtb,
    AbtB0,
    AbtB1,
    Cormag,
    Storme,
    Spreadf,
    Aurora,
    Esprob,
    Drift,
    Ibp,
}

const LENGTHS: [usize; 12] = [
    18 * 196,
    12 * 48 * 149,
    4 * 405,
    4 * 245,
    4 * 245,
    20 * 91,
    3 * 185,
    2 * 684,
    480,
    24 * 4 * (289 + 2 * 81 + 2 * 49),
    59 * 25 * 4 * 11,
    5 + 5 + 60 + 4320,
];

fn le_f32(b: &[u8], i: usize) -> f32 {
    f32::from_le_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]])
}

/// A section of `iri2026.bin` as f64 values; empty if the file is not
/// the expected one (which the tests would catch).
pub fn section(s: Sec) -> Vec<f64> {
    let b = IRI_BIN;
    let n = LENGTHS.len();
    let head = 12 + 4 * n;
    if b.len() < head || &b[..5] != b"IRI26" {
        return Vec::new();
    }
    let mut off = head;
    for (i, &len) in LENGTHS.iter().enumerate() {
        let stored = u32::from_le_bytes([b[12 + 4 * i], b[13 + 4 * i], b[14 + 4 * i], b[15 + 4 * i]]) as usize;
        if stored != len {
            return Vec::new();
        }
        if i == s as usize {
            if b.len() < off + 4 * len {
                return Vec::new();
            }
            return (0..len).map(|k| le_f32(&b[off..], k) as f64).collect();
        }
        off += 4 * len;
    }
    Vec::new()
}

/// Part of a section, `from..from + len`, without converting the rest.
pub fn section_part(s: Sec, from: usize, len: usize) -> Vec<f64> {
    let b = IRI_BIN;
    let n = LENGTHS.len();
    let head = 12 + 4 * n;
    if b.len() < head || &b[..5] != b"IRI26" || from + len > LENGTHS[s as usize] {
        return vec![f64::NAN; len];
    }
    let off = head + 4 * LENGTHS[..s as usize].iter().sum::<usize>() + 4 * from;
    if b.len() < off + 4 * len {
        return vec![f64::NAN; len];
    }
    (0..len).map(|k| le_f32(&b[off..], k) as f64).collect()
}

/// Number of foF2 coefficients of one map (13 x 76 x 2) and of the
/// M(3000)F2 map (9 x 49 x 2).
pub const NF2: usize = 13 * 76 * 2;
pub const NM3: usize = 9 * 49 * 2;

/// One month (1..12) of the CCIR and URSI maps: (CCIR foF2, M(3000)F2,
/// URSI foF2), each in the order of the `.asc` files.
pub fn ccir_month(month: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let per = NF2 + NM3 + NF2;
    let b = CCIR_BIN;
    let m = month.clamp(1, 12) - 1;
    if b.len() < 8 + 4 * per * 12 || &b[..4] != b"CCIR" {
        return (vec![f64::NAN; NF2], vec![f64::NAN; NM3], vec![f64::NAN; NF2]);
    }
    let base = &b[8 + 4 * per * m..];
    let get = |from: usize, len: usize| (from..from + len).map(|k| le_f32(base, k) as f64).collect::<Vec<_>>();
    (get(0, NF2), get(NF2, NM3), get(NF2 + NM3, NF2))
}
