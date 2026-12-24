//! CCIR / URSI monthly-median F2 maps.
//!
//! The coefficients are the ones distributed with the International Reference
//! Ionosphere (files `ccir11.asc` … `ccir22.asc` for January … December, each
//! holding foF2 as `F2(13,76,2)` and M(3000)F2 as `FM3(9,49,2)`, and the URSI
//! alternative foF2 set `ursi11.asc` … `ursi22.asc`). They are packed into
//! `assets/ccir_ursi.bin` as little-endian f32 in file order.
//!
//! Evaluation follows IRI's `GAMMA1`: for each geographic basis function the
//! coefficient is a Fourier series in universal time (6 harmonics for foF2,
//! 4 for M3000); the basis functions are powers of sin(modip) alone and then,
//! for each longitude harmonic `m`, `cos^m(lat) sin^j(modip) {cos, sin}(m lon)`.
//! The two solar-activity levels (R12 = 0 and 100) are interpolated linearly
//! in R12, and the two nearest months are blended by day of month.
//!
//! hmF2 comes from M(3000)F2 with Bilitza's 1979 correction, as in IRI.

use crate::geo::LatLon;
use crate::wmm::WmmEpoch;

const CCIR_BIN: &[u8] = include_bytes!("../assets/ccir_ursi.bin");
const N_F2: usize = 13 * 76 * 2;
const N_FM3: usize = 9 * 49 * 2;
const PER_MONTH: usize = N_F2 + N_FM3 + N_F2;

/// Which foF2 coefficient set to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoefSet {
    /// URSI-88 foF2 maps (IRI's default; better over oceans).
    Ursi,
    /// Original CCIR (Oslo 1966) foF2 maps.
    Ccir,
}

impl CoefSet {
    pub fn label(self) -> &'static str {
        match self {
            CoefSet::Ursi => "URSI",
            CoefSet::Ccir => "CCIR",
        }
    }
}

pub struct Ccir {
    data: Vec<f32>,
}

/// Number of (sin modip)-power terms, minus one, per longitude harmonic.
const QF: [usize; 9] = [11, 11, 8, 4, 1, 0, 0, 0, 0];
const QM: [usize; 7] = [6, 7, 5, 2, 1, 0, 0];

impl Ccir {
    pub fn embedded() -> Self {
        assert!(
            CCIR_BIN.len() >= 8 && &CCIR_BIN[..4] == b"CCIR",
            "ccir asset header"
        );
        let body = &CCIR_BIN[8..];
        assert_eq!(body.len(), 12 * PER_MONTH * 4, "ccir asset size");
        let data = body
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        Self { data }
    }

    /// Coefficient block for a month (1..=12): (foF2 CCIR, M3000, foF2 URSI).
    fn month(&self, m: u32) -> (&[f32], &[f32], &[f32]) {
        let base = ((m.clamp(1, 12) - 1) as usize) * PER_MONTH;
        let s = &self.data[base..base + PER_MONTH];
        (&s[..N_F2], &s[N_F2..N_F2 + N_FM3], &s[N_F2 + N_FM3..])
    }

    /// Blend of the two nearest months for `month` (1..=12) and `day` (1..=31):
    /// ((month a, weight a), (month b, weight b)).
    pub fn month_weights(month: u32, day: u32) -> ((u32, f64), (u32, f64)) {
        let d = day.clamp(1, 31) as f64;
        if d >= 15.0 {
            let w = (d - 15.0) / 30.0;
            (((month), 1.0 - w), (month % 12 + 1, w))
        } else {
            let w = (15.0 - d) / 30.0;
            ((month, 1.0 - w), ((month + 10) % 12 + 1, w))
        }
    }

    /// Evaluate one Jones–Gallet map with R12 interpolation between the two levels.
    #[allow(clippy::too_many_arguments)]
    fn gamma1(
        coefs: &[f32],
        n_time: usize,
        nq: &[usize],
        n_geo: usize,
        modip_deg: f64,
        lat_deg: f64,
        lon_deg: f64,
        ut_hours: f64,
        r12: f64,
    ) -> f64 {
        jones_gallet(
            coefs,
            n_time,
            nq,
            n_geo,
            modip_deg,
            lat_deg,
            lon_deg,
            ut_hours,
            (r12.clamp(0.0, 150.0) / 100.0) as f32,
        )
    }
}

/// Evaluate a CCIR-style numerical map (IRI's `GAMMA1`, VOACAP's `VERSY` with
/// `VIRTIM`): coefficients laid out `[level][geo][time]`, `w2` the weight of
/// the second solar-activity level.
#[allow(clippy::too_many_arguments)]
pub(crate) fn jones_gallet(
    coefs: &[f32],
    n_time: usize,
    nq: &[usize],
    n_geo: usize,
    modip_deg: f64,
    lat_deg: f64,
    lon_deg: f64,
    ut_hours: f64,
    w2: f32,
) -> f64 {
    let rr2 = w2;
    let rr1 = 1.0 - rr2;
    let level = |lvl: usize, geo: usize, t: usize| coefs[lvl * n_geo * n_time + geo * n_time + t];
    let hou = (15.0 * ut_hours - 180.0).to_radians();
    let harm = (n_time - 1) / 2;
    let mut sc = [(0.0f64, 0.0f64); 6];
    for (k, v) in sc.iter_mut().enumerate().take(harm) {
        *v = ((k + 1) as f64 * hou).sin_cos();
    }
    // Time-dependent coefficient per geographic function.
    let mut coef = [0.0f64; 76];
    for (g, c) in coef.iter_mut().enumerate().take(n_geo) {
        let at = |t: usize| (level(0, g, t) * rr1 + level(1, g, t) * rr2) as f64;
        let mut v = at(0);
        for (k, (s, co)) in sc.iter().enumerate().take(harm) {
            v += at(2 * k + 1) * s + at(2 * k + 2) * co;
        }
        *c = v;
    }
    let sm = modip_deg.to_radians().sin();
    let cl = lat_deg.to_radians().cos();
    let mut powers = [1.0f64; 13];
    for i in 1..13 {
        powers[i] = powers[i - 1] * sm;
    }
    let mut idx = 0;
    let mut sum = 0.0;
    for p in powers.iter().take(nq[0] + 1) {
        sum += coef[idx] * p;
        idx += 1;
    }
    let mut clm = 1.0;
    for (m, q) in nq.iter().enumerate().skip(1) {
        clm *= cl;
        let (s, co) = (m as f64 * lon_deg.to_radians()).sin_cos();
        for p in powers.iter().take(q + 1) {
            sum += coef[idx] * p * clm * co;
            sum += coef[idx + 1] * p * clm * s;
            idx += 2;
        }
    }
    debug_assert_eq!(idx, n_geo);
    sum
}

impl Ccir {
    /// One month's CCIR coefficients as the files hold them: foF2
    /// (`F2(13,76,2)`) and M(3000)F2 (`FM3(9,49,2)`), for [`ccir_maps`].
    pub fn month_coefs(&self, month: u32) -> (&[f32], &[f32]) {
        let (c, fm3, _) = self.month(month);
        (c, fm3)
    }

    /// Monthly-median foF2, MHz.
    #[allow(clippy::too_many_arguments)]
    pub fn fof2(
        &self,
        set: CoefSet,
        month: u32,
        day: u32,
        ut_hours: f64,
        modip_deg: f64,
        p: LatLon,
        r12: f64,
    ) -> f64 {
        let ((ma, wa), (mb, wb)) = Self::month_weights(month, day);
        let eval = |m: u32| {
            let (c, _, u) = self.month(m);
            let coefs = match set {
                CoefSet::Ursi => u,
                CoefSet::Ccir => c,
            };
            Self::gamma1(coefs, 13, &QF, 76, modip_deg, p.lat, p.lon, ut_hours, r12)
        };
        let v = if wb < 0.01 {
            eval(ma)
        } else {
            eval(ma) * wa + eval(mb) * wb
        };
        v.max(0.5)
    }

    /// Monthly-median M(3000)F2 propagation factor.
    pub fn m3000(
        &self,
        month: u32,
        day: u32,
        ut_hours: f64,
        modip_deg: f64,
        p: LatLon,
        r12: f64,
    ) -> f64 {
        let ((ma, wa), (mb, wb)) = Self::month_weights(month, day);
        let eval = |m: u32| {
            let (_, fm3, _) = self.month(m);
            Self::gamma1(fm3, 9, &QM, 49, modip_deg, p.lat, p.lon, ut_hours, r12)
        };
        let v = if wb < 0.01 {
            eval(ma)
        } else {
            eval(ma) * wa + eval(mb) * wb
        };
        v.clamp(1.5, 4.5)
    }
}

/// foF2 (MHz) and M(3000)F2 from one month's coefficients alone, with no
/// blending of months and no limits on R12 or on the result: the maps as
/// NeQuick's and IRI's own code evaluate them.
pub fn ccir_maps(f2: &[f32], fm3: &[f32], ut_hours: f64, modip_deg: f64, p: LatLon, r12: f64) -> (f64, f64) {
    let w2 = (r12 / 100.0) as f32;
    (
        jones_gallet(f2, 13, &QF, 76, modip_deg, p.lat, p.lon, ut_hours, w2),
        jones_gallet(fm3, 9, &QM, 49, modip_deg, p.lat, p.lon, ut_hours, w2),
    )
}

/// IRI's hmF2 from M(3000)F2 (Bilitza, Eyfrig & Sheikh 1979). `ratio` is
/// foF2/foE (floored at 1.7) and `dip_lat_deg` the magnetic dip latitude.
pub fn hmf2_from_m3000(m3000: f64, ratio: f64, r12: f64, dip_lat_deg: f64) -> f64 {
    let x = ratio.max(1.7);
    let f1 = 0.00232 * r12 + 0.222;
    let f2 = 1.2 - 0.0116 * (0.0239 * r12).exp();
    let f3 = 0.096 * (r12 - 25.0) / 150.0;
    let f4 = 1.0 - r12 / 150.0 * (-dip_lat_deg * dip_lat_deg / 1600.0).exp();
    let delm = f1 * f4 / (x - f2) + f3;
    (1490.0 / (m3000 + delm) - 176.0).clamp(180.0, 500.0)
}

/// Equivalent mirror reflection height for the F2 layer: the height at which
/// the secant law reproduces `MUF(3000) = foF2 · M(3000)F2` for a 3000 km hop.
/// Using it (rather than the true peak height) keeps mirror-geometry MUFs and
/// take-off angles consistent with the CCIR M-factor.
pub fn virtual_height_km(m3000: f64) -> f64 {
    let sec_at = |h: f64| {
        let beta = crate::layers::takeoff_angle_deg(3000.0, 1, h)
            .max(0.1)
            .to_radians();
        let sin_phi = (crate::geo::EARTH_RADIUS_KM * beta.cos()
            / (crate::geo::EARTH_RADIUS_KM + h))
            .min(0.9999);
        1.0 / (1.0 - sin_phi * sin_phi).sqrt()
    };
    let target = m3000.clamp(1.6, 4.4);
    let (mut lo, mut hi) = (150.0, 900.0);
    for _ in 0..40 {
        let mid = 0.5 * (lo + hi);
        if sec_at(mid) > target {
            lo = mid; // too low a height gives too large an obliquity
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

/// Modified dip latitude and dip latitude on a 1° grid, from the WMM field at 300 km.
pub struct ModipGrid {
    modip: Vec<f32>,
    dip_lat: Vec<f32>,
}

impl ModipGrid {
    const STEP: f64 = 1.0;
    const NLAT: usize = 181;
    const NLON: usize = 361;

    pub fn compute(epoch: &WmmEpoch) -> Self {
        use rayon::prelude::*;
        let (modip, dip_lat) = (0..Self::NLAT * Self::NLON)
            .into_par_iter()
            .map(|index| {
                let lat = -90.0 + (index / Self::NLON) as f64 * Self::STEP;
                let lon = -180.0 + (index % Self::NLON) as f64 * Self::STEP;
                let inc = epoch
                    .field(LatLon::new(lat.clamp(-89.99, 89.99), lon), 300.0)
                    .inclination_deg()
                    .to_radians();
                let cl = lat.to_radians().cos().max(1e-6);
                // Rawer's modified dip uses the inclination in radians.
                (
                    (inc / cl.sqrt()).atan().to_degrees() as f32,
                    (0.5 * inc.tan()).atan().to_degrees() as f32,
                )
            })
            .unzip();
        Self { modip, dip_lat }
    }

    fn sample(v: &[f32], p: LatLon) -> f64 {
        let fy = ((p.lat + 90.0) / Self::STEP).clamp(0.0, (Self::NLAT - 1) as f64);
        let fx =
            ((p.lon + 180.0).rem_euclid(360.0) / Self::STEP).clamp(0.0, (Self::NLON - 1) as f64);
        let (y0, x0) = (fy.floor() as usize, fx.floor() as usize);
        let (y1, x1) = ((y0 + 1).min(Self::NLAT - 1), (x0 + 1).min(Self::NLON - 1));
        let (ty, tx) = ((fy - y0 as f64) as f32, (fx - x0 as f64) as f32);
        let at = |y: usize, x: usize| v[y * Self::NLON + x];
        let a = at(y0, x0) * (1.0 - tx) + at(y0, x1) * tx;
        let b = at(y1, x0) * (1.0 - tx) + at(y1, x1) * tx;
        (a * (1.0 - ty) + b * ty) as f64
    }

    pub fn modip(&self, p: LatLon) -> f64 {
        Self::sample(&self.modip, p)
    }

    pub fn dip_lat(&self, p: LatLon) -> f64 {
        Self::sample(&self.dip_lat, p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wmm::Wmm;

    fn grid() -> ModipGrid {
        ModipGrid::compute(&Wmm::embedded().at(2026.9))
    }

    #[test]
    fn magnetic_grid_preserves_odd_degree_knots_and_wraps_longitude() {
        let epoch = Wmm::embedded().at(2026.9);
        let table = ModipGrid::compute(&epoch);
        for point in [LatLon::new(-31., 149.), LatLon::new(71., -179.)] {
            let inc = epoch.field(point, 300.).inclination_deg().to_radians();
            let dip = (0.5 * inc.tan()).atan().to_degrees();
            let modip = (inc / point.lat.to_radians().cos().sqrt()).atan().to_degrees();
            assert!((table.dip_lat(point) - dip).abs() < 1e-5);
            assert!((table.modip(point) - modip).abs() < 1e-5);
        }
        assert_eq!(table.modip(LatLon::new(15., 180.)), table.modip(LatLon::new(15., -180.)));
    }

    #[test]
    fn asset_loads_and_values_are_in_range() {
        let c = Ccir::embedded();
        let g = grid();
        for &(lat, lon) in &[
            (39.4, -76.7),
            (-33.9, 151.2),
            (51.5, -0.1),
            (0.0, 20.0),
            (65.0, 25.0),
        ] {
            let p = LatLon::new(lat, lon);
            let modip = g.modip(p);
            for month in [1u32, 4, 7, 10] {
                for ut in [0.0, 6.0, 12.0, 18.0] {
                    for r12 in [10.0, 80.0, 150.0] {
                        for set in [CoefSet::Ursi, CoefSet::Ccir] {
                            let f = c.fof2(set, month, 15, ut, modip, p, r12);
                            assert!(
                                (1.0..20.0).contains(&f),
                                "foF2 {f} at {lat},{lon} m{month} {ut}h R{r12} {set:?}"
                            );
                        }
                        let m = c.m3000(month, 15, ut, modip, p, r12);
                        assert!(
                            (2.0..4.0).contains(&m),
                            "M3000 {m} at {lat},{lon} m{month} {ut}h R{r12}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn fof2_peaks_in_the_local_afternoon_and_grows_with_r12() {
        // A wrong time offset or swapped cos/sin longitude terms would move the
        // daily maximum away from the early afternoon.
        let c = Ccir::embedded();
        let g = grid();
        for &(lat, lon) in &[(40.0, -75.0), (45.0, 10.0), (35.0, 135.0), (-30.0, -60.0)] {
            let p = LatLon::new(lat, lon);
            let modip = g.modip(p);
            let (mut best_ut, mut best) = (0.0, 0.0);
            for k in 0..48 {
                let ut = k as f64 * 0.5;
                let f = c.fof2(CoefSet::Ursi, 3, 21, ut, modip, p, 80.0);
                if f > best {
                    best = f;
                    best_ut = ut;
                }
            }
            let local = (best_ut + lon / 15.0).rem_euclid(24.0);
            assert!(
                (11.0..17.5).contains(&local),
                "peak at local {local:.1} h for {lat},{lon}"
            );
            let lo = c.fof2(CoefSet::Ursi, 3, 21, 17.0, modip, p, 10.0);
            let hi = c.fof2(CoefSet::Ursi, 3, 21, 17.0, modip, p, 120.0);
            assert!(hi > lo * 1.3, "{lo} -> {hi}");
        }
    }

    #[test]
    fn month_blend_and_hmf2() {
        assert_eq!(Ccir::month_weights(12, 15), ((12, 1.0), (1, 0.0)));
        let ((a, wa), (b, wb)) = Ccir::month_weights(1, 1);
        assert_eq!((a, b), (1, 12));
        assert!((wa + wb - 1.0).abs() < 1e-9 && wb > 0.4);
        let h = hmf2_from_m3000(3.0, 4.0, 80.0, 45.0);
        assert!((230.0..360.0).contains(&h), "{h}");
        let v3 = virtual_height_km(3.0);
        let v35 = virtual_height_km(3.5);
        assert!((250.0..450.0).contains(&v3), "{v3}");
        assert!(v35 < v3, "{v35} {v3}");
        assert!(hmf2_from_m3000(2.5, 4.0, 80.0, 45.0) > h);
        let g = grid();
        assert!(g.modip(LatLon::new(0.0, -75.0)).abs() < 25.0);
        assert!(g.modip(LatLon::new(60.0, 10.0)) > 50.0);
    }
}
