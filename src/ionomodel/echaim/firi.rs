//! The D region E-CHAIM adds below 150 km: the FIRI-2018 table of
//! `ECHAIM_FIRI.db` (Friedrich et al., 2018, J. Geophys. Res. Space Physics
//! 123, 6737-6751), looked up as `ECHAIMFIRI2018.c` does.

const FIRI_BIN: &[u8] = include_bytes!("../../../assets/echaim_firi.bin");

const W: [f64; 3] = [75.0, 130.0, 200.0];
const V: [f64; 14] = [-16.0, 15.0, 46.0, 75.0, 106.0, 136.0, 167.0, 197.0, 228.0, 259.0, 289.0, 320.0, 350.0, 381.0];
const X: [f64; 11] = [0.0, 30.0, 45.0, 60.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 130.0];
const Y: [f64; 3] = [30.0, 45.0, 60.0];
const NZ: usize = 101;
const DIMS: [usize; 5] = [3, 14, 11, 3, NZ];

/// The table: density added (m^-3) by F10.7, day of year, solar zenith
/// angle, latitude and height (50 to 150 km by 1 km), F10.7 fastest.
pub struct Firi {
    dens: Vec<f32>,
}

/// The four non-height axes resolved at a place and time.
#[derive(Clone, Debug)]
pub struct Point {
    idx: [usize; 4],
    dec: [f64; 4],
    ok: bool,
}

/// Nearest node as the C finds it: |(int)(node - value)| (C `abs` on a
/// double truncates it), first node on ties; then the cell and the fraction.
fn axis(nodes: &[f64], val: f64, int_abs: bool) -> Option<(usize, f64)> {
    let score = |n: f64| if int_abs { ((n - val) as i32).abs() as f64 } else { (n - val).abs() };
    let mut m = 0;
    for (i, &n) in nodes.iter().enumerate() {
        if score(n) < score(nodes[m]) {
            m = i;
        }
    }
    if nodes[m] == val {
        Some((m, 0.0))
    } else if val > nodes[m] {
        let next = *nodes.get(m + 1)?;
        Some((m, (val - nodes[m]) / (next - nodes[m])))
    } else {
        let prev = *nodes.get(m.checked_sub(1)?)?;
        Some((m - 1, (val - prev) / (nodes[m] - prev)))
    }
}

impl Firi {
    pub fn embedded() -> Self {
        assert!(&FIRI_BIN[..4] == b"ECHF" && FIRI_BIN.len() == 4 + 4 * 139986, "FIRI asset");
        Self { dens: FIRI_BIN[4..].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect() }
    }

    /// Daily F10.7, day of year, solar zenith angle (degrees), geographic latitude.
    pub fn point(&self, f10: f64, doy: f64, sza: f64, lat: f64) -> Point {
        let tf10 = f10.clamp(75.0, 200.0);
        let tsza = sza.min(130.0);
        let tlat = lat.min(60.0);
        // `gregDate` puts January in month 13 of the year before, so `jdDOY`
        // runs from 366 to 396 in January. Past the last node (381 = 16 January)
        // the C reads outside its arrays; there the day is wrapped back into
        // the table, which is what the day axis (-16 .. 381) is laid out for.
        let doy = if doy > 381.0 { doy - 365.0 } else { doy };
        let a = [axis(&W, tf10, true), axis(&V, doy, true), axis(&X, tsza, true), axis(&Y, tlat, true)];
        let ok = a.iter().all(|x| x.is_some()) && tf10.is_finite();
        let mut idx = [0; 4];
        let mut dec = [0.0; 4];
        for (k, v) in a.iter().enumerate() {
            if let Some((i, d)) = v {
                idx[k] = *i;
                dec[k] = *d;
            }
        }
        Point { idx, dec, ok }
    }

    /// The D-region density at a height, m^-3 (0 outside 50 to 150 km).
    pub fn density(&self, p: &Point, alt: f64) -> f64 {
        if alt >= 150.0 || alt <= 50.0 {
            return 0.0;
        }
        if !p.ok {
            return f64::NAN;
        }
        let zm = (alt - 50.0).round().clamp(0.0, 100.0) as usize;
        // Nearest height node (first on ties), then the cell.
        let zn = |i: usize| 50.0 + i as f64;
        let mut m = zm;
        if m > 0 && (zn(m - 1) - alt).abs() <= (zn(m) - alt).abs() {
            m -= 1;
        }
        let (iz, dz) = if zn(m) == alt {
            (m, 0.0)
        } else if alt > zn(m) {
            (m, alt - zn(m))
        } else {
            (m - 1, alt - zn(m - 1))
        };
        let idx = [p.idx[0], p.idx[1], p.idx[2], p.idx[3], iz];
        let dec = [p.dec[0], p.dec[1], p.dec[2], p.dec[3], dz];
        let mut out = 0.0;
        for c in 0..32usize {
            let o = [c >> 4 & 1, c >> 3 & 1, c >> 2 & 1, c >> 1 & 1, c & 1];
            let mut w = 1.0;
            for k in 0..5 {
                w *= if o[k] == 1 { dec[k] } else { 1.0 - dec[k] };
            }
            // A corner of no weight is skipped: the C reads it, past the end
            // of its table when an index carried out of the latitude axis
            // (latitude at or above 60°) at the top height cell.
            if w == 0.0 {
                continue;
            }
            let mut di = [0usize; 5];
            for k in 0..5 {
                di[k] = idx[k] + o[k];
            }
            // The C carries an index that runs off its axis into the next one.
            for k in 0..4 {
                if di[k] >= DIMS[k] {
                    di[k] -= DIMS[k];
                    di[k + 1] += 1;
                }
            }
            if di[4] >= DIMS[4] {
                return f64::NAN;
            }
            let n = di[0] + 3 * (di[1] + 14 * (di[2] + 11 * (di[3] + 3 * di[4])));
            out += w * self.dens[n] as f64;
        }
        out
    }
}
