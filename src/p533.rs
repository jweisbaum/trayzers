//! Parts of Recommendation ITU-R P.533-14 beyond the ray-path core in
//! [`crate::predict`]: the auroral loss table Lh (Table 2), the
//! operational-MUF ratio Rop (Recommendation ITU-R P.1240, Table 1) and the
//! empirical method for long paths (§ 5.3) with its interpolation (§ 5.4).

use crate::geo::{LatLon, EARTH_RADIUS_KM};
use crate::iono::{gyro_mhz, solar_zenith_deg};
use crate::layers::takeoff_angle_deg;
use crate::predict::{Circuit, ModelEnv};

/// P.533-14 Table 2: Lh, dB. Blocks: range (<= 2500 km, > 2500 km) x season
/// (winter, equinox, summer); rows from Gn >= 77.5 deg down to 42.5-47.5 deg;
/// columns are mid-path local time in 3-hour steps from 01-04 to 22-01.
#[rustfmt::skip]
const LH: [[[f32; 8]; 8]; 6] = [
    // <= 2500 km, winter
    [
        [2.0, 6.6, 6.2, 1.5, 0.5, 1.4, 1.5, 1.0],
        [3.4, 8.3, 8.6, 0.9, 0.5, 2.5, 3.0, 3.0],
        [6.2, 15.6, 12.8, 2.3, 1.5, 4.6, 7.0, 5.0],
        [7.0, 16.0, 14.0, 3.6, 2.0, 6.8, 9.8, 6.6],
        [2.0, 4.5, 6.6, 1.4, 0.8, 2.7, 3.0, 2.0],
        [1.3, 1.0, 3.2, 0.3, 0.4, 1.8, 2.3, 0.9],
        [0.9, 0.6, 2.2, 0.2, 0.2, 1.2, 1.5, 0.6],
        [0.4, 0.3, 1.1, 0.1, 0.1, 0.6, 0.7, 0.3],
    ],
    // <= 2500 km, equinox
    [
        [1.4, 2.5, 7.4, 3.8, 1.0, 2.4, 2.4, 3.3],
        [3.3, 11.0, 11.6, 5.1, 2.6, 4.0, 6.0, 7.0],
        [6.5, 12.0, 21.4, 8.5, 4.8, 6.0, 10.0, 13.7],
        [6.7, 11.2, 17.0, 9.0, 7.2, 9.0, 10.9, 15.0],
        [2.4, 4.4, 7.5, 5.0, 2.6, 4.8, 5.5, 6.1],
        [1.7, 2.0, 5.0, 3.0, 2.2, 4.0, 3.0, 4.0],
        [1.1, 1.3, 3.3, 2.0, 1.4, 2.6, 2.0, 2.6],
        [0.5, 0.6, 1.6, 1.0, 0.7, 1.3, 1.0, 1.3],
    ],
    // <= 2500 km, summer
    [
        [2.2, 2.7, 1.2, 2.3, 2.2, 3.8, 4.2, 3.8],
        [2.4, 3.0, 2.8, 3.0, 2.7, 4.2, 4.8, 4.5],
        [4.9, 4.2, 6.2, 4.5, 3.8, 5.4, 7.7, 7.2],
        [6.5, 4.8, 9.0, 6.0, 4.8, 9.1, 9.5, 8.9],
        [3.2, 2.7, 4.0, 3.0, 3.0, 6.5, 6.7, 5.0],
        [2.5, 1.8, 2.4, 2.3, 2.6, 5.0, 4.6, 4.0],
        [1.6, 1.2, 1.6, 1.5, 1.7, 3.3, 3.1, 2.6],
        [0.8, 0.6, 0.8, 0.7, 0.8, 1.6, 1.5, 1.3],
    ],
    // > 2500 km, winter
    [
        [1.5, 2.7, 2.5, 0.8, 0.0, 0.9, 0.8, 1.6],
        [2.5, 4.5, 4.3, 0.8, 0.3, 1.6, 2.0, 4.8],
        [5.5, 5.0, 7.0, 1.9, 0.5, 3.0, 4.5, 9.6],
        [5.3, 7.0, 5.9, 2.0, 0.7, 4.0, 4.5, 10.0],
        [1.6, 2.4, 2.7, 0.6, 0.4, 1.7, 1.8, 3.5],
        [0.9, 1.0, 1.3, 0.1, 0.1, 1.0, 1.5, 1.4],
        [0.6, 0.6, 0.8, 0.1, 0.1, 0.6, 1.0, 0.5],
        [0.3, 0.3, 0.4, 0.0, 0.0, 0.3, 0.5, 0.4],
    ],
    // > 2500 km, equinox
    [
        [1.0, 1.2, 2.7, 3.0, 0.6, 2.0, 2.3, 1.6],
        [1.8, 2.9, 4.1, 5.7, 1.5, 3.2, 5.6, 3.6],
        [3.7, 5.6, 7.7, 8.1, 3.5, 5.0, 9.5, 7.3],
        [3.9, 5.2, 7.6, 9.0, 5.0, 7.5, 10.0, 7.9],
        [1.4, 2.0, 3.2, 3.8, 1.8, 4.0, 5.4, 3.4],
        [0.9, 0.9, 1.8, 2.0, 1.3, 3.1, 2.7, 2.0],
        [0.6, 0.6, 1.2, 1.3, 0.8, 2.0, 1.8, 1.3],
        [0.3, 0.3, 0.6, 0.6, 0.4, 1.0, 0.9, 0.6],
    ],
    // > 2500 km, summer
    [
        [1.9, 3.8, 2.2, 1.1, 2.1, 1.2, 2.3, 2.4],
        [1.9, 4.6, 2.9, 1.3, 2.2, 1.3, 2.8, 2.7],
        [4.4, 6.3, 5.9, 1.9, 3.3, 1.7, 4.4, 4.5],
        [5.5, 8.5, 7.6, 2.6, 4.2, 3.2, 5.5, 5.7],
        [2.8, 3.8, 3.7, 1.4, 2.7, 1.6, 4.5, 3.2],
        [2.2, 2.4, 2.2, 1.0, 2.2, 1.2, 4.4, 2.5],
        [1.4, 1.6, 1.4, 0.6, 1.4, 0.8, 2.9, 1.6],
        [0.7, 0.8, 0.7, 0.3, 0.7, 0.4, 1.4, 0.8],
    ],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Season {
    Winter,
    Equinox,
    Summer,
}

/// Season of `month` (1..=12) at latitude `lat`: winter is December to
/// February in the north, June to August in the south.
fn season(month: u32, lat: f64) -> Season {
    let northern = match month {
        12 | 1 | 2 => Season::Winter,
        6..=8 => Season::Summer,
        _ => Season::Equinox,
    };
    match (northern, lat < 0.0) {
        (Season::Winter, true) => Season::Summer,
        (Season::Summer, true) => Season::Winter,
        (s, _) => s,
    }
}

/// Geomagnetic latitude for the centred dipole P.533 prescribes for Lh
/// (pole at 78.5° N, 68.2° W), degrees.
pub fn lh_geomagnetic_lat(p: LatLon) -> f64 {
    let (lat, pole) = (p.lat.to_radians(), 78.5f64.to_radians());
    (lat.sin() * pole.sin() + lat.cos() * pole.cos() * (p.lon + 68.2).to_radians().cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// Lh at one control point: Table 2 by geomagnetic latitude, local time,
/// season and path length.
pub fn lh_db(p: LatLon, ut_hours: f64, month: u32, path_km: f64) -> f64 {
    let gn = lh_geomagnetic_lat(p).abs();
    if gn < 42.5 {
        return 0.0;
    }
    let row = (((77.5 - gn) / 5.0).ceil().max(0.0) as usize).min(7);
    let local = (ut_hours + p.lon / 15.0).rem_euclid(24.0);
    let col = (((local - 1.0).rem_euclid(24.0)) / 3.0) as usize % 8;
    let s = match season(month, p.lat) {
        Season::Winter => 0,
        Season::Equinox => 1,
        Season::Summer => 2,
    };
    let block = if path_km <= 2500.0 { s } else { 3 + s };
    LH[block][row][col] as f64
}

/// P.1240 Table 1: ratio of the operational to the basic MUF of an F2 mode.
pub fn rop(eirp_dbw: f64, month: u32, mid: LatLon, mid_chi_deg: f64) -> f64 {
    let day = mid_chi_deg < 90.0;
    let base = match (season(month, mid.lat), day) {
        (Season::Summer, false) => 1.20,
        (Season::Summer, true) => 1.10,
        (Season::Equinox, false) => 1.25,
        (Season::Equinox, true) => 1.15,
        (Season::Winter, false) => 1.30,
        (Season::Winter, true) => 1.20,
    };
    if eirp_dbw > 30.0 {
        base + 0.05
    } else {
        base
    }
}

/// Settings of the long-path method.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LongPath {
    /// Below this length only the ray-path method is used, km (7000).
    pub from_km: f64,
    /// Above this length only the long-path method is used, km (9000).
    pub full_km: f64,
    /// Ly, dB (-0.14 in P.533-14, -3.7 in P.533-7).
    pub ly_db: f64,
}

/// Frequency-independent results of § 5.3 for one circuit and hour.
#[derive(Clone, Copy, Debug)]
pub struct LongPrep {
    /// Operational MUF fM, MHz (§ 5.3.1).
    pub f_m: f64,
    /// Basic MUF fBM, MHz.
    pub f_bm: f64,
    /// LUF fL, MHz (§ 5.3.2).
    pub f_l: f64,
    /// Mean gyrofrequency at the control points, MHz.
    pub f_h: f64,
    /// Slant path p' through 300 km, km.
    pub slant_km: f64,
    /// Focusing gain Gap, dB.
    pub gap_db: f64,
    pub hops: u32,
    /// Share of the long-path result in the answer, 0..=1 (§ 5.4).
    pub weight: f64,
}

/// Equation (30): reduction of the 4000 km MUF to a hop of `d_km`.
pub fn distance_factor(d_km: f64) -> f64 {
    const C: [f64; 7] = [
        29.1996868566837e-6,
        87.4376851991085e-9,
        22.0776941764705e-12,
        102.342990689362e-15,
        -92.4986988833091e-18,
        25.8520201885984e-21,
        -2.40074637494790e-24,
    ];
    let d = d_km.clamp(0.0, 4000.0);
    (((((((C[6] * d + C[5]) * d + C[4]) * d + C[3]) * d + C[2]) * d + C[1]) * d + C[0]) * d)
        .clamp(0.0, 1.0)
}

/// Winter-anomaly factor Aw (Table 5): zero up to 30° and at 90°, the
/// tabulated maximum at 60°, linear in between.
fn winter_anomaly(month: u32, lat: f64) -> f64 {
    const NORTH: [f64; 12] = [
        0.30, 0.15, 0.03, 0.00, 0.00, 0.00, 0.00, 0.00, 0.01, 0.03, 0.15, 0.30,
    ];
    const SOUTH: [f64; 12] = [
        0.00, 0.00, 0.00, 0.03, 0.15, 0.30, 0.30, 0.15, 0.03, 0.00, 0.00, 0.00,
    ];
    let i = (month.clamp(1, 12) - 1) as usize;
    let peak = if lat >= 0.0 { NORTH[i] } else { SOUTH[i] };
    let a = lat.abs();
    let shape = if a <= 30.0 {
        0.0
    } else if a <= 60.0 {
        (a - 30.0) / 30.0
    } else {
        (90.0 - a) / 30.0
    };
    peak * shape.clamp(0.0, 1.0)
}

/// Equation (19): slant range of `n` hops of `d_km` each through `h_km`.
fn slant_km(d_km: f64, n: u32, h_km: f64) -> f64 {
    let half = d_km / (2.0 * EARTH_RADIUS_KM);
    let elev = takeoff_angle_deg(d_km, 1, h_km).to_radians();
    2.0 * EARTH_RADIUS_KM * n as f64 * half.sin() / (elev + half).cos().max(1e-6)
}

/// §§ 5.3.1 and 5.3.2: fM and fL of the circuit. None without the monthly maps.
pub fn long_prepare(c: &Circuit, env: &ModelEnv, lp: &LongPath) -> Option<LongPrep> {
    let d = c.dist_km;
    if d <= lp.from_km {
        return None;
    }
    env.iono.clim?;
    let io = &env.iono;
    let sub_at = |ut: f64| {
        LatLon::new(
            io.subsolar.lat,
            (io.subsolar.lon - 15.0 * (ut - io.ut_hours) + 540.0).rem_euclid(360.0) - 180.0,
        )
    };
    let fh300 = |p: LatLon| {
        gyro_mhz(io.frame.to_magnetic(p).0)
            * ((EARTH_RADIUS_KM + 100.0) / (EARTH_RADIUS_KM + 300.0)).powi(3)
    };

    // fM: the fewest equal hops of at most 4000 km that leave at 3° or more.
    let mut n_m = (d / 4000.0).ceil().max(1.0) as u32;
    while takeoff_angle_deg(d, n_m, 300.0) < 3.0 && n_m < 40 {
        n_m += 1;
    }
    let d_m = d / n_m as f64;
    let f_d = distance_factor(d_m);
    let controls = [c.point_at(d_m / 2.0), c.point_at(d - d_m / 2.0)];
    let fbm_at = |p: LatLon, ut: f64, fh: f64| -> Option<f64> {
        let ut = ut.rem_euclid(24.0);
        let (fo, _, _) = io.f2_median_full(p, sub_at(ut), ut);
        let m3 = io.m3000_at(p, ut)?;
        let (f4, fz) = (1.1 * fo * m3, fo + fh / 2.0);
        Some(fz + (f4 - fz) * f_d)
    };
    // W, X, Y of Table 3 by the path's bearing at its centre.
    let mid = c.point_at(d / 2.0);
    let az_mid = crate::geo::bearing(mid, c.point_at(d / 2.0 + 50.0));
    let from_ew = ((az_mid.rem_euclid(180.0)) - 90.0).abs() / 90.0; // 0 east-west, 1 north-south
    let (w, x, y) = (
        0.1 + 0.1 * from_ew,
        1.2 - 1.0 * from_ew,
        0.6 - 0.2 * from_ew,
    );
    let (mut f_m, mut f_bm, mut f_h) = (f64::INFINITY, f64::INFINITY, 0.0);
    for p in controls {
        let fh = fh300(p);
        f_h += fh / 2.0;
        // Now, with any live correction the state carries.
        let st = io.state(p);
        let m3 = io.m3000(p)?;
        let (f4, fz) = (1.1 * st.fo_f2 * m3, st.fo_f2 + fh / 2.0);
        let now = fz + (f4 - fz) * f_d;
        let noon = fbm_at(p, 12.0 - p.lon / 15.0, fh)?;
        let min = (0..24)
            .filter_map(|h| fbm_at(p, h as f64, fh))
            .fold(f64::INFINITY, f64::min);
        let k = 1.2
            + w * now / noon
            + x * ((noon / now.max(0.01)).cbrt() - 1.0)
            + y * (min / noon).powi(2);
        f_bm = f_bm.min(now);
        f_m = f_m.min(k * now);
    }

    // fL: hops of at most 3000 km, absorption at the 90 km crossings.
    let n_l = (d / 3000.0).ceil().max(1.0) as u32;
    let d_l = d / n_l as f64;
    let elev = takeoff_angle_deg(d, n_l, 300.0).max(0.1).to_radians();
    let sin_i90 = (EARTH_RADIUS_KM * elev.cos() / (EARTH_RADIUS_KM + 90.0)).clamp(0.0, 0.9999);
    let cos_i90 = (1.0 - sin_i90 * sin_i90).sqrt();
    // Ground distance from a hop end to where the ray is 90 km up.
    let to_90 =
        (sin_i90.asin().mul_add(-1.0, std::f64::consts::FRAC_PI_2) - elev) * EARTH_RADIUS_KM;
    let crossings: Vec<LatLon> = (0..n_l)
        .flat_map(|i| {
            let start = d_l * i as f64;
            [c.point_at(start + to_90), c.point_at(start + d_l - to_90)]
        })
        .collect();
    let p_l = slant_km(d_l, n_l, 300.0);
    let aw = winter_anomaly(io.month, mid.lat);
    let f_ln = (d / 3000.0).sqrt();
    let day_luf = |ut: f64| {
        let sub = sub_at(ut);
        let sum: f64 = crossings
            .iter()
            .map(|p| solar_zenith_deg(*p, sub).to_radians().cos().max(0.0).sqrt())
            .sum();
        let core = (1.0 + 0.009 * io.r12) * sum / (cos_i90 * (9.5e6 / p_l).ln());
        (5.3 * core.max(0.0).sqrt() - f_h) * (aw + 1.0)
    };
    // The 24 hours ending now, oldest first.
    let mut fl: Vec<f64> = (0..24)
        .map(|j| day_luf(io.ut_hours - 23.0 + j as f64).max(f_ln))
        .collect();
    // The LUF lags the sun after sunset: decay from the day to the night value.
    let initial = fl.clone();
    let e = (-0.23f64).exp();
    for tr in 0..24 {
        let prev = initial[(tr + 23) % 24];
        if initial[tr] < 2.0 * f_ln && prev > 2.0 * f_ln {
            let dt = (2.0 * f_ln - initial[tr]) / (prev - initial[tr]);
            let mut v = e * prev * (dt * (1.0 - e) + e);
            fl[tr] = fl[tr].max(v);
            for n in 1..=3 {
                v *= e;
                let k = tr + n;
                if k < 24 {
                    fl[k] = fl[k].max(v);
                }
            }
        }
    }
    let f_l = fl[23];

    let gap = (10.0
        * (d / (EARTH_RADIUS_KM * (d / EARTH_RADIUS_KM).sin().abs()).max(1e-9)).log10())
    .min(15.0);
    Some(LongPrep {
        f_m,
        f_bm,
        f_l,
        f_h,
        slant_km: slant_km(d_m, n_m, 300.0),
        gap_db: gap,
        hops: n_m,
        weight: ((d - lp.from_km) / (lp.full_km - lp.from_km).max(1.0)).clamp(0.0, 1.0),
    })
}

/// Equations (39), (40) and (43): median received power of the composite
/// signal, dBW. `power_dbw` is the transmitter power; the gains are the
/// largest antenna gains between 0° and 8° elevation.
pub fn long_power_dbw(
    p: &LongPrep,
    lp: &LongPath,
    f_mhz: f64,
    power_dbw: f64,
    tx_gain_dbi: f64,
    rx_gain_dbi: f64,
) -> f64 {
    let (fm, fl, f) = (p.f_m + p.f_h, p.f_l + p.f_h, f_mhz + p.f_h);
    let e0 = 139.6 - 20.0 * p.slant_km.log10();
    let shape = 1.0 - fm * fm / (fm * fm + fl * fl) * ((fl / f).powi(2) + (f / fm).powi(2));
    let e_tl = e0 * shape - 30.0 + (power_dbw - 30.0) + tx_gain_dbi + p.gap_db - lp.ly_db;
    e_tl + rx_gain_dbi - 20.0 * f_mhz.log10() - 107.2
}

/// Equation (42): interpolate two powers (dBW) between the methods.
pub fn interpolate_db(short_dbw: f64, long_dbw: f64, weight: f64) -> f64 {
    let x = |v: f64| {
        if v.is_finite() {
            10f64.powf(0.01 * v)
        } else {
            0.0
        }
    };
    let (xs, xl) = (x(short_dbw), x(long_dbw));
    100.0 * (xs + weight * (xl - xs)).max(1e-300).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lh_table_lookups() {
        // Below 42.5° geomagnetic there is no loss.
        assert_eq!(lh_db(LatLon::new(0.0, 0.0), 12.0, 1, 1000.0), 0.0);
        // The dipole pole itself: top row.
        let pole = LatLon::new(78.5, -68.2);
        assert!((lh_geomagnetic_lat(pole) - 90.0).abs() < 1e-6);
        // Winter, short range, local time 02 h: first column of the first row.
        let ut = 2.0 + 68.2 / 15.0;
        assert!((lh_db(pole, ut, 1, 1000.0) - 2.0).abs() < 1e-6);
        // Same place and time, long range, summer.
        assert!((lh_db(pole, ut, 7, 5000.0) - 1.9).abs() < 1e-6);
        // Last column is 22 h to 01 h.
        assert!((lh_db(pole, ut + 22.0, 1, 1000.0) - 1.0).abs() < 1e-6);
        // Largest value of the table: equinox, 67.5-72.5°, 07-10 h.
        assert_eq!(LH[1][2][2], 21.4);
    }

    #[test]
    fn rop_follows_the_table() {
        let north = LatLon::new(45.0, 0.0);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(rop(20.0, 7, north, 40.0), 1.10));
        assert!(near(rop(20.0, 1, north, 120.0), 1.30));
        assert!(near(rop(40.0, 4, north, 120.0), 1.30));
        // Southern winter in July.
        assert!(near(rop(20.0, 7, LatLon::new(-45.0, 0.0), 40.0), 1.20));
    }

    #[test]
    fn long_path_pieces() {
        assert!(distance_factor(0.0).abs() < 1e-12);
        // The published polynomial gives 0.966 at 4000 km.
        assert!((distance_factor(4000.0) - 1.0).abs() < 0.05);
        assert!(distance_factor(2000.0) > 0.3 && distance_factor(2000.0) < 0.9);
        assert_eq!(winter_anomaly(1, 60.0), 0.30);
        assert_eq!(winter_anomaly(1, 20.0), 0.0);
        assert!((winter_anomaly(1, 45.0) - 0.15).abs() < 1e-9);
        assert_eq!(winter_anomaly(1, -60.0), 0.0);
        // Interpolation ends at the two methods' own values.
        assert!((interpolate_db(-120.0, -140.0, 0.0) + 120.0).abs() < 1e-9);
        assert!((interpolate_db(-120.0, -140.0, 1.0) + 140.0).abs() < 1e-9);
        let mid = interpolate_db(-120.0, -140.0, 0.5);
        assert!(mid < -120.0 && mid > -140.0);
        // The field strength peaks between fL and fM and falls outside.
        let p = LongPrep {
            f_m: 20.0,
            f_bm: 15.0,
            f_l: 5.0,
            f_h: 1.2,
            slant_km: 10_300.0,
            gap_db: 2.0,
            hops: 3,
            weight: 1.0,
        };
        let lp = LongPath {
            from_km: 7000.0,
            full_km: 9000.0,
            ly_db: -0.14,
        };
        let at = |f: f64| long_power_dbw(&p, &lp, f, 20.0, 0.0, 0.0);
        assert!(at(10.0) > at(3.0) && at(10.0) > at(40.0));
        assert!((-160.0..-120.0).contains(&at(14.0)), "{}", at(14.0));
    }
}
