//! VOACAP's long-term coefficient database: CCIR Report 322 atmospheric
//! noise maps and the CCIR sporadic-E (foEs) median and decile maps.
//!
//! The data comes from the public-domain `coeff01.asc` … `coeff12.asc` files
//! of the ITS VOACAP distribution (one per month), packed in
//! `assets/voacap_coeff.bin` as little-endian f32 (IKIM as i32) in the Fortran
//! element order of each array.
//!
//! * Atmospheric noise follows `ANOIS1`/`NOISY`/`GENFAM`: `FAKP(29,16,6)` holds a
//!   two-variable Fourier series of the 1 MHz noise figure for six four-hour
//!   local-time blocks, `FAKABP(2,6)` the linear normalisation, `FAM(14,12)` the
//!   frequency law per block and hemisphere, `DUD(5,12,5)` the decile and
//!   standard-deviation polynomials. The two blocks nearest the local time are
//!   interpolated.
//! * foEs maps (`XESLCF`, `XESMCF`, `XESUCF`) are Jones–Gallet expansions in
//!   modified dip and longitude with a UT Fourier series, at sunspot numbers 10
//!   and 150, with the basis sizes given by `IKIM`.

use crate::ccir::jones_gallet;

const VOA_BIN: &[u8] = include_bytes!("../assets/voacap_coeff.bin");

const N_IKIM: usize = 60;
const N_FAKP: usize = 29 * 16 * 6;
const N_FAKABP: usize = 12;
const N_DUD: usize = 300;
const N_FAM: usize = 168;
const N_ESM: usize = 7 * 61 * 2;
const N_ESL: usize = 5 * 55 * 2;
const N_ESU: usize = 5 * 55 * 2;
const N_F2D: usize = 16 * 6 * 6;
const N_SYS: usize = 9 * 16 * 6;
const PER_MONTH: usize =
    N_IKIM + N_FAKP + N_FAKABP + N_DUD + N_FAM + N_ESM + N_ESL + N_ESU + N_F2D + N_SYS;

struct Month {
    ikim: [[i32; 10]; 6],
    fakp: Vec<f32>,
    fakabp: Vec<f32>,
    dud: Vec<f32>,
    fam: Vec<f32>,
    esm: Vec<f32>,
    esl: Vec<f32>,
    esu: Vec<f32>,
}

pub struct Voacap {
    months: Vec<Month>,
}

/// Atmospheric noise figure and its statistics at one frequency.
#[derive(Clone, Copy, Debug)]
pub struct AtmosNoise {
    /// Median Fa, dB above kT0 in 1 Hz.
    pub fa_db: f64,
    /// Upper decile above the median, dB.
    pub du_db: f64,
    /// Median above the lower decile, dB.
    pub dl_db: f64,
}

impl Voacap {
    pub fn embedded() -> Self {
        assert!(
            VOA_BIN.len() >= 8 && &VOA_BIN[..4] == b"VOAC",
            "voacap asset header"
        );
        let body = &VOA_BIN[8..];
        assert_eq!(body.len(), 12 * PER_MONTH * 4, "voacap asset size");
        let mut months = Vec::with_capacity(12);
        for m in 0..12 {
            let base = m * PER_MONTH * 4;
            let mut off = base;
            let mut take = |n: usize| {
                let s = &body[off..off + n * 4];
                off += n * 4;
                s
            };
            let ikim_raw = take(N_IKIM);
            let mut ikim = [[0i32; 10]; 6];
            // Fortran IKIM(10,6): first index fastest.
            for (k, row) in ikim.iter_mut().enumerate() {
                for (i, cell) in row.iter_mut().enumerate() {
                    let o = (k * 10 + i) * 4;
                    *cell = i32::from_le_bytes([
                        ikim_raw[o],
                        ikim_raw[o + 1],
                        ikim_raw[o + 2],
                        ikim_raw[o + 3],
                    ]);
                }
            }
            let f32s = |s: &[u8]| {
                s.chunks_exact(4)
                    .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
                    .collect::<Vec<f32>>()
            };
            let fakp = f32s(take(N_FAKP));
            let fakabp = f32s(take(N_FAKABP));
            let dud = f32s(take(N_DUD));
            let fam = f32s(take(N_FAM));
            let esm = f32s(take(N_ESM));
            let esl = f32s(take(N_ESL));
            let esu = f32s(take(N_ESU));
            let _f2d = take(N_F2D);
            let _sys = take(N_SYS);
            months.push(Month {
                ikim,
                fakp,
                fakabp,
                dud,
                fam,
                esm,
                esl,
                esu,
            });
        }
        Self { months }
    }

    fn month(&self, month: u32) -> &Month {
        &self.months[(month.clamp(1, 12) - 1) as usize]
    }

    // ------------------------------------------------------------ noise

    /// `NOISY`: 1 MHz atmospheric noise figure for time block `kj` (1..=6).
    fn noisy(m: &Month, kj: usize, lat_deg: f64, east_lon_deg: f64) -> f64 {
        let p = |j: usize, k: usize| m.fakp[j + 29 * (k + 16 * (kj - 1))] as f64; // j: 0..29, k: 0..16
        let alf = m.fakabp[2 * (kj - 1)] as f64;
        let bet = m.fakabp[2 * (kj - 1) + 1] as f64;
        // Longitude series in the half angle.
        let q = 0.008_726_646_6 * east_lon_deg;
        let (s1, c1) = q.sin_cos();
        let mut sx = [0.0f64; 15];
        sx[0] = s1;
        let mut cx = c1;
        for k in 1..15 {
            let tx = sx[k - 1];
            sx[k] = tx * c1 + cx * s1;
            cx = cx * c1 - tx * s1;
        }
        let mut zz = [0.0f64; 29];
        for (j, z) in zz.iter_mut().enumerate() {
            let mut r = 0.0;
            for (k, s) in sx.iter().enumerate() {
                r += s * p(j, k);
            }
            *z = r + p(j, 15);
        }
        // Latitude series in (lat + 90°).
        let q2 = 0.017_453_292_52 * (lat_deg + 90.0);
        let (s1, c1) = q2.sin_cos();
        let mut s = s1;
        let mut cx = c1;
        let mut r = 0.0;
        for z in zz {
            r += s * z;
            let ss = s * c1 + cx * s1;
            cx = cx * c1 - s * s1;
            s = ss;
        }
        r + alf + bet * q2
    }

    /// `GENFAM`: noise figure at `f_mhz` from the 1 MHz value `z` of block
    /// `iblk` (1..=6) in the given hemisphere, plus deciles.
    fn genfam(m: &Month, southern: bool, iblk: usize, f_mhz: f64, z: f64) -> (f64, f64, f64) {
        let ibk = if southern { iblk + 6 } else { iblk }; // 1..=12
        let fam = |i: usize| m.fam[(i - 1) + 14 * (ibk - 1)] as f64; // FAM(i, ibk)
        let x = f_mhz.log10();
        let u = (8.0 * 2f64.powf(x) - 11.0) / 4.0;
        let eval = |u1: f64| {
            let mut pz = u1 * fam(1) + fam(2);
            let mut px = u1 * fam(8) + fam(9);
            for i in 3..=7 {
                pz = u1 * pz + fam(i);
                px = u1 * px + fam(i + 7);
            }
            (pz, px)
        };
        let (pz, px) = eval(-0.75);
        let cz = 2.0 * z - (z * pz + px);
        let (pz, px) = eval(u);
        let fa = cz * pz + px;
        // Deciles: polynomials in log10(f), curves end at 20 MHz.
        let xl = if f_mhz > 20.0 { 20f64.log10() } else { x };
        let dud = |j: usize, i: usize| m.dud[(j - 1) + 5 * ((ibk - 1) + 12 * (i - 1))] as f64; // DUD(j, ibk, i)
        let poly = |i: usize| {
            let mut y = dud(1, i);
            for j in 2..=5 {
                y = y * xl + dud(j, i);
            }
            y
        };
        (fa, poly(1), poly(2))
    }

    /// Median atmospheric noise figure at the receiver (`ANOIS1` + `GENOIS`
    /// interpolation between the two nearest four-hour local-time blocks).
    /// `local_time_h` is local mean time in hours.
    pub fn atmospheric_noise(
        &self,
        month: u32,
        lat_deg: f64,
        lon_deg: f64,
        local_time_h: f64,
        f_mhz: f64,
    ) -> AtmosNoise {
        let m = self.month(month);
        let cc = local_time_h.rem_euclid(24.0);
        let kj = if cc < 22.0 {
            (cc / 4.0).floor() as usize + 1
        } else {
            6
        };
        let tm = (4 * kj) as f64 - 2.0;
        let mut jk = if cc < tm {
            kj as i32 - 1
        } else if cc > tm {
            kj as i32 + 1
        } else {
            kj as i32
        };
        if jk < 1 {
            jk = 6;
        }
        if jk > 6 {
            jk = 1;
        }
        let jk = jk as usize;
        let east = lon_deg.rem_euclid(360.0);
        let f = f_mhz.clamp(0.1, 55.0);
        let southern = lat_deg < 0.0;
        let atnu = Self::noisy(m, kj, lat_deg, east);
        let atny = Self::noisy(m, jk, lat_deg, east);
        let (fz, du1, dl1) = Self::genfam(m, southern, kj, f, atnu);
        let (fx, du2, dl2) = Self::genfam(m, southern, jk, f, atny);
        let slop = (cc - tm).abs() / 4.0;
        AtmosNoise {
            fa_db: fz + (fx - fz) * slop,
            du_db: du1 + (du2 - du1) * slop,
            dl_db: dl1 + (dl2 - dl1) * slop,
        }
    }

    // ------------------------------------------------------------ sporadic E

    /// Basis sizes (`nq`), geographic term count and time-coefficient count from an IKIM row.
    fn layout(row: &[i32; 10]) -> (Vec<usize>, usize, usize) {
        let mut nq = vec![row[0] as usize];
        let mut prev = row[0];
        for &v in &row[1..9] {
            if v <= prev {
                break;
            }
            nq.push(((v - prev) / 2 - 1) as usize);
            prev = v;
        }
        let n_geo = row[8] as usize + 1;
        let n_time = 2 * row[9] as usize + 1;
        (nq, n_geo, n_time)
    }

    /// foEs (lower decile, median, upper decile), MHz, for the modelled UT.
    pub fn fo_es(
        &self,
        month: u32,
        modip_deg: f64,
        lat_deg: f64,
        lon_deg: f64,
        ut_hours: f64,
        ssn: f64,
    ) -> (f64, f64, f64) {
        let m = self.month(month);
        let w2 = ((ssn - 10.0) / 140.0).clamp(0.0, 1.2) as f32;
        let eval = |coefs: &[f32], row: usize| {
            let (nq, n_geo, n_time) = Self::layout(&m.ikim[row]);
            jones_gallet(
                coefs, n_time, &nq, n_geo, modip_deg, lat_deg, lon_deg, ut_hours, w2,
            )
            .max(0.0)
        };
        let a = eval(&m.esl, 0);
        let med = eval(&m.esm, 1);
        let b = eval(&m.esu, 2);
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        (lo.min(med), med, hi.max(med))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asset_loads_and_layouts_match_arrays() {
        let v = Voacap::embedded();
        assert_eq!(v.months.len(), 12);
        let m = v.month(1);
        let (nq, n_geo, n_time) = Voacap::layout(&m.ikim[1]);
        assert_eq!((n_geo, n_time), (61, 7));
        assert_eq!(
            nq.iter().map(|q| q + 1).sum::<usize>()
                + nq.iter().skip(1).map(|q| q + 1).sum::<usize>(),
            61
        );
        let (nq, n_geo, n_time) = Voacap::layout(&m.ikim[0]);
        assert_eq!((n_geo, n_time), (55, 5));
        assert_eq!(
            nq.iter().map(|q| q + 1).sum::<usize>()
                + nq.iter().skip(1).map(|q| q + 1).sum::<usize>(),
            55
        );
    }

    #[test]
    fn atmospheric_noise_behaves_like_report_322() {
        let v = Voacap::embedded();
        // Tropical night in July versus a mid-latitude winter afternoon, 3 MHz.
        let night = v.atmospheric_noise(7, 5.0, 20.0, 2.0, 3.0);
        let day = v.atmospheric_noise(1, 50.0, -100.0, 14.0, 3.0);
        assert!(night.fa_db > day.fa_db + 15.0, "{:?} vs {:?}", night, day);
        assert!((20.0..130.0).contains(&night.fa_db) && (0.0..110.0).contains(&day.fa_db));
        // Falls with frequency.
        let f1 = v.atmospheric_noise(7, 5.0, 20.0, 2.0, 1.0).fa_db;
        let f10 = v.atmospheric_noise(7, 5.0, 20.0, 2.0, 10.0).fa_db;
        let f20 = v.atmospheric_noise(7, 5.0, 20.0, 2.0, 20.0).fa_db;
        assert!(f1 > f10 && f10 > f20, "{f1} {f10} {f20}");
        // Deciles are positive and modest.
        assert!(night.du_db > 0.0 && night.du_db < 25.0 && night.dl_db > 0.0 && night.dl_db < 25.0);
        // Continuous across block boundaries.
        let a = v.atmospheric_noise(7, 5.0, 20.0, 3.99, 3.0).fa_db;
        let b = v.atmospheric_noise(7, 5.0, 20.0, 4.01, 3.0).fa_db;
        assert!((a - b).abs() < 1.0, "{a} {b}");
    }

    #[test]
    fn sporadic_e_maps_are_ordered_and_seasonal() {
        let v = Voacap::embedded();
        let modip = 52.0;
        let (lat, lon) = (40.0, -75.0);
        // Summer noon (17 UT) versus winter midnight (05 UT).
        let summer = v.fo_es(7, modip, lat, lon, 17.0, 80.0);
        let winter = v.fo_es(1, modip, lat, lon, 5.0, 80.0);
        assert!(summer.0 <= summer.1 && summer.1 <= summer.2, "{summer:?}");
        assert!(winter.0 <= winter.1 && winter.1 <= winter.2, "{winter:?}");
        assert!((0.0..15.0).contains(&summer.2) && (0.0..15.0).contains(&winter.2));
        assert!(summer.1 > winter.1, "summer {summer:?} winter {winter:?}");
        assert!(summer.1 > 2.5, "summer median foEs {}", summer.1);
    }
}
