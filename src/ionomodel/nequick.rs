//! NeQuick 2, rewritten from the ITU-R P.531 reference code.
//!
//! A port of `NeQuick_2.for` (release of 22 October 2011, developers'
//! reference 2.1.0) from the software supplement of Recommendation ITU-R
//! P.531, with the vertical integration of its `slQu_2.for` driver. The
//! original was developed at the Abdus Salam ICTP, Trieste, and the
//! University of Graz; its readme says it is meant for scientific use
//! only and asks that the ICTP Aeronomy and Radiopropagation Laboratory
//! be acknowledged. This is a rewrite, not ITU-R or author material.
//!
//! The profile hangs on three anchor points: the E peak at 120 km, the F1
//! peak and the F2 peak. foF2 and M(3000)F2 come from the CCIR maps of
//! the month, foE from Titheridge's model, foF1 from foE; below the F2
//! peak the density is a sum of five semi-Epstein layers, above it one
//! Epstein layer whose thickness grows with height.

use chrono::{Datelike, Timelike};

use super::{Drivers, Env, Output};
use crate::geo::LatLon;
use crate::ionoconfig::{Val, Values};

const MODIP_BIN: &[u8] = include_bytes!("../../assets/nequick_modip.bin");
const R12_DAT: &str = include_str!("../../assets/nequick_r12.dat");

/// The last foF2 coefficient of `ccir17.asc` to `ccir22.asc` (July to
/// December) as the ITU-R package has it. The files distributed with IRI,
/// which the app's embedded coefficients come from, differ from the
/// package's in this one number of each of those months and in nothing
/// else, so it is put back to reproduce the package.
const PACKAGE_LAST_F2: [Option<f32>; 12] = [
    None,
    None,
    None,
    None,
    None,
    None,
    Some(0.01096512),
    Some(0.015270163),
    Some(-0.0042232424),
    Some(0.011161234),
    Some(-0.0046856813),
    Some(0.0056073926),
];

/// `fexp`: the exponential, held inside what single precision can carry.
fn fexp(a: f64) -> f64 {
    if a > 80.0 {
        5.5406e34
    } else if a < -80.0 {
        1.8049e-35
    } else {
        a.exp()
    }
}

/// `djoin`: `f1` where `x` is well above zero, `f2` where well below, a
/// smooth change between of sharpness `alpha`.
fn djoin(f1: f64, f2: f64, alpha: f64, x: f64) -> f64 {
    let ee = fexp(alpha * x);
    (f1 * ee + f2) / (ee + 1.0)
}

/// `finter3`: third-order interpolation through four equally spaced
/// values, at fraction `x` between the second and the third.
fn finter3(z: [f64; 4], x: f64) -> f64 {
    let dx = x + x - 1.0;
    if (dx + 1.0).abs() < 1e-10 {
        return z[1];
    }
    let (g1, g2, g3, g4) = (z[2] + z[1], z[2] - z[1], z[3] + z[0], (z[3] - z[0]) / 3.0);
    let a = [9.0 * g1 - g3, 9.0 * g2 - g4, g3 - g1, g4 - g2];
    (((a[3] * dx + a[2]) * dx + a[1]) * dx + a[0]) / 16.0
}

/// The package's `modip.asc`: modified dip latitude on a 1° by 2° grid,
/// made for the magnetic field of 1970.
struct Modip {
    /// `pmodip(0:183, -1:182)` of the original, row-major.
    grid: Vec<f32>,
}

const MCOLS: usize = 184;

impl Modip {
    fn bundled() -> Self {
        assert!(MODIP_BIN.len() == 4 + 181 * 181 * 2 && &MODIP_BIN[..4] == b"MODP", "modip asset");
        let raw: Vec<f32> = MODIP_BIN[4..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 100.0)
            .collect();
        // Fortran index (i, j), i in 0..=183, j in -1..=182.
        let mut grid = vec![0.0f32; 184 * MCOLS];
        let at = |i: usize, j: i32| i * MCOLS + (j + 1) as usize;
        for r in 0..181 {
            for c in 0..181 {
                grid[at(r + 1, c as i32)] = raw[r * 181 + c];
            }
        }
        // Rows beyond the poles are those just inside, half-way round.
        for i in 0..=180i32 {
            let o = (i + 90) % 180;
            grid[at(0, i)] = grid[at(2, o)];
            grid[at(182, i)] = grid[at(180, o)];
            grid[at(183, i)] = grid[at(179, o)];
        }
        for i in 0..184 {
            grid[at(i, -1)] = grid[at(i, 179)];
            grid[at(i, 181)] = grid[at(i, 1)];
        }
        Self { grid }
    }

    /// `amodip`.
    fn at(&self, lat: f64, lon: f64) -> f64 {
        let lon1 = (lon + 360.0).rem_euclid(360.0);
        let t = (lon1 + 180.0) / 2.0;
        let dlng = t - t.trunc();
        let mut j1 = t.trunc() as i32 - 2;
        if j1 < 0 {
            j1 += 180;
        }
        if j1 > 177 {
            j1 -= 180;
        }
        let a = (lat + 90.0) + 1.0;
        let i = (a.trunc() as i32 - 2).clamp(-1, 179);
        let a = a - (i + 2) as f64;
        let mut z = [0.0; 4];
        for (k, zk) in z.iter_mut().enumerate() {
            let mut z1 = [0.0; 4];
            for (j, v) in z1.iter_mut().enumerate() {
                let row = (i + j as i32 + 1) as usize;
                let col = (j1 + k as i32 + 1 + 1) as usize;
                *v = self.grid[row * MCOLS + col] as f64;
            }
            *zk = finter3(z1, a);
        }
        finter3(z, dlng)
    }
}

/// The settings of a NeQuick 2 config.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// "table", "daily" or "user".
    pub solar_source: String,
    /// "f107" or "r12", for a user value.
    pub solar_index: String,
    pub f107_user: f64,
    pub r12_user: f64,
    pub itu_limits: bool,
    /// foF2 (MHz) and M(3000)F2 in place of the maps.
    pub measured: Option<(f64, f64)>,
    pub tec_top: f64,
    pub eps_low: f64,
    pub eps_high: f64,
}

impl Settings {
    pub fn from_values(v: &Values) -> Self {
        let text = |k: &str, d: &str| match v.get(k) {
            Some(Val::Choice(c)) => c.clone(),
            _ => d.to_owned(),
        };
        let num = |k: &str, d: f64| match v.get(k) {
            Some(Val::Number(x)) => *x,
            _ => d,
        };
        let mut solar_source = text("solar_source", "table");
        if solar_source == "table" && matches!(v.get("live_r12"), Some(Val::Source(crate::ionoconfig::live::Source::Captured { .. }))) {
            solar_source = "live".into();
        }
        Self {
            solar_source,
            solar_index: text("solar_index", "f107"),
            f107_user: num("f107_user", 120.0),
            r12_user: num("r12_user", 70.0),
            itu_limits: !matches!(v.get("itu_limits"), Some(Val::Toggle(false))),
            measured: (text("f2_anchor", "ccir") == "measured")
                .then(|| (num("fof2_user", 7.0), num("m3000_user", 3.0))),
            tec_top: num("tec_top", 20000.0),
            eps_low: num("eps_low", 1e-3),
            eps_high: num("eps_high", 1e-2),
        }
    }
}

/// R12 for a year and month from the package's `R12.dat`.
fn table_r12(year: i32, month: u32) -> Option<f64> {
    R12_DAT.lines().find_map(|l| {
        let mut it = l.split_whitespace();
        (it.next()?.parse::<i32>().ok()? == year)
            .then(|| it.nth(month as usize - 1)?.parse().ok())
            .flatten()
    })
}

/// The ITU-R relation between R12 and the 10.7 cm flux.
pub fn flux_from_r12(r12: f64) -> f64 {
    63.7 + 8.9e-4 * r12 * r12 + 0.728 * r12
}

pub(super) fn r12_from_flux(flx: f64) -> f64 {
    (167273.0 + (flx - 63.7) * 1123.6).max(0.0).sqrt() - 408.99
}

/// The anchor points and thicknesses of one profile (`prepNeQ`).
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    /// Peak heights: F2, F1, E, km.
    pub hm: [f64; 3],
    /// Epstein amplitudes of the F2, F1 and E layers, 10^11 m^-3.
    pub aep: [f64; 3],
    /// Thicknesses: E bottom, E top, F1 bottom, F1 top, F2 bottom, and
    /// the topside H0, km.
    pub bb: [f64; 6],
    pub fo_f2: f64,
    pub m3000: f64,
    pub fo_e: f64,
    pub fo_f1: f64,
    pub modip: f64,
    /// The topside shape factor k.
    pub k: f64,
}

impl Profile {
    /// `NeMdGR`: the bottomside sum of Epstein layers, m^-3.
    fn bottom(&self, h: f64) -> f64 {
        let (hm, bb) = (&self.hm, &self.bb);
        let b = [
            bb[4],
            if h > hm[1] { bb[3] } else { bb[2] },
            if h > hm[2] { bb[1] } else { bb[0] },
        ];
        let mut sum = 0.0;
        for jj in 0..3 {
            let mut arg = (h - hm[jj]) / b[jj];
            if jj > 0 {
                arg *= (10.0 / (1.0 + (h - hm[0]).abs())).exp();
            }
            if h < 90.0 {
                arg *= (5.0 + 90.0 - h) / 5.0;
            }
            if arg.abs() <= 25.0 {
                let ee = arg.exp();
                sum += self.aep[jj] * ee / ((1.0 + ee) * (1.0 + ee));
            }
        }
        sum * 1e11
    }

    /// `NeNeQ`: electron density at a height, m^-3.
    pub fn density(&self, h: f64) -> f64 {
        if h <= self.hm[0] {
            return self.bottom(h);
        }
        // `topq`.
        let n0 = self.bottom(self.hm[0]);
        let h0 = self.bb[5];
        let gh = 0.125 * (h - self.hm[0]);
        let z = (h - self.hm[0]) / (h0 * (1.0 + 100.0 * gh / (100.0 * h0 + gh)));
        let ee = fexp(z);
        let ep = if ee > 1e11 { 4.0 / ee } else { 4.0 * ee / ((1.0 + ee) * (1.0 + ee)) };
        n0 * ep
    }

    /// The peak density of the summed profile, m^-3.
    pub fn nm_f2(&self) -> f64 {
        self.bottom(self.hm[0])
    }

    /// `gintv`: the vertical integral between two heights, m^-2, refined
    /// until it changes by less than `eps`.
    fn gintv(&self, g1: f64, g2: f64, eps: f64) -> f64 {
        let (mut gint1, mut gint2);
        gint1 = 0.0;
        let mut n = 8usize;
        loop {
            let h = (g2 - g1) / n as f64;
            let g = h * 0.5773502691896;
            let mut y = g1 + (h - g) * 0.5;
            gint2 = self.density(y) + self.density(y + g);
            for _ in 1..n {
                gint2 += self.density(y + h + g) + self.density(y + h);
                y += h;
            }
            gint2 *= 0.5 * h;
            if n == 8 || (gint1 - gint2).abs() > eps * gint1.abs() {
                n *= 2;
                gint1 = gint2;
                if n < 1024 {
                    continue;
                }
            }
            break;
        }
        (gint2 + (gint2 - gint1) / 15.0) * 1000.0
    }

    /// Vertical electron content from the ground to `top` km, m^-2, split
    /// at 1,000 and 2,000 km as the driver does.
    pub fn tec(&self, top: f64, eps_low: f64, eps_high: f64) -> f64 {
        let mut sum = self.gintv(0.0, top.min(1000.0), eps_low);
        if top > 1000.0 {
            sum += self.gintv(1000.0, top.min(2000.0), eps_high);
        }
        if top > 2000.0 {
            sum += self.gintv(2000.0, top, eps_high);
        }
        sum
    }
}

/// `peakh`: hmF2 from M(3000)F2 by Dudeney's formula.
fn peakh(fo_e: f64, fo_f2: f64, m3000: f64) -> f64 {
    let sq = m3000 * m3000;
    let mf = m3000 * ((0.0196 * sq + 1.0) / (1.2967 * sq - 1.0)).sqrt();
    let dm = if fo_e >= 1e-30 {
        let ratio = fo_f2 / fo_e;
        let ratio = djoin(ratio, 1.75, 20.0, ratio - 1.75);
        0.253 / (ratio - 1.215) - 0.012
    } else {
        -0.012
    };
    1490.0 * mf / (m3000 + dm) - 176.0
}

/// NeQuick 2 for one month, time and solar activity level.
pub struct Model {
    peaks: crate::ionoconfig::peaks::Peaks,
    month: u32,
    ut: f64,
    /// The flux the model runs on, and the R12 that goes with it.
    pub flux: f64,
    r12: f64,
    sdelta: f64,
    cdelta: f64,
    modip: Modip,
    /// The month's foF2 and M(3000)F2 coefficients.
    f2: Vec<f32>,
    fm3: Vec<f32>,
    s: Settings,
    /// Why the model cannot run, when it cannot.
    pub refused: Option<String>,
}

impl Model {
    pub fn new(s: &Settings, d: &Drivers, env: &Env) -> Self {
        let month = d.time.month();
        let ut = d.time.hour() as f64 + d.time.minute() as f64 / 60.0 + d.time.second() as f64 / 3600.0;
        let mut flux = match s.solar_source.as_str() {
            "daily" => d.f107,
            "live" => flux_from_r12(d.r12),
            "user" if s.solar_index == "r12" => flux_from_r12(s.r12_user),
            "user" => s.f107_user,
            _ => flux_from_r12(table_r12(d.time.year(), month).unwrap_or(d.r12)),
        };
        let mut refused = None;
        if s.itu_limits {
            if flux > 193.0 {
                flux = 193.0;
            }
            if flux < 63.0 {
                refused = Some(format!(
                    "solar flux {flux:.1} is below 63, which the ITU-R limits refuse"
                ));
            }
        }
        // `sdec`: the sun's declination at the middle of the month.
        let doy = month as f64 * 30.5 - 15.0;
        let t = doy + (18.0 - ut) / 24.0;
        let am = (0.9856 * t - 3.289).to_radians();
        let al = am + (1.916 * am.sin() + 0.020 * (2.0 * am).sin() + 282.634).to_radians();
        let sdelta = 0.39782 * al.sin();
        let (f2, fm3) = env.ccir.month_coefs(month);
        let (mut f2, fm3) = (f2.to_vec(), fm3.to_vec());
        if let Some(v) = PACKAGE_LAST_F2[month as usize - 1] {
            *f2.last_mut().expect("foF2 coefficients") = v;
        }
        Self {
            peaks: d.peaks.clone(),
            month,
            ut,
            flux,
            r12: r12_from_flux(flux),
            sdelta,
            cdelta: (1.0 - sdelta * sdelta).sqrt(),
            modip: Modip::bundled(),
            f2,
            fm3,
            s: s.clone(),
            refused,
        }
    }

    /// `prepNeQ` and `prepmdgr`: the profile at a place.
    pub fn profile(&self, p: LatLon) -> Profile {
        let (lat, lon) = (p.lat.clamp(-90.0, 90.0), p.lon);
        let xlt = (self.ut + lon / 15.0 + 48.0).rem_euclid(24.0);
        let modip = self.modip.at(lat, lon);
        let latr = lat.to_radians();
        let cchi = latr.sin() * self.sdelta
            - latr.cos() * self.cdelta * (std::f64::consts::PI / 12.0 * xlt).cos();
        let chi = (1.0 - cchi * cchi).max(0.0).sqrt().atan2(cchi).to_degrees();
        let (fo_f2, m3000) = match self.s.measured {
            Some(v) => v,
            None => crate::ccir::ccir_maps(&self.f2, &self.fm3, self.ut, modip, LatLon::new(lat, lon), self.r12),
        };

        let fo_f2 = self.peaks.sample(crate::ionoconfig::peaks::Peak::FoF2, p).unwrap_or(fo_f2);

        // foE after Titheridge, foF1 from foE.
        const CHI0: f64 = 86.23292796211615;
        let chin = djoin(90.0 - 0.24 * fexp(20.0 - 0.20 * chi), chi, 12.0, chi - CHI0);
        let ee = fexp(0.3 * lat);
        let seas = 1.0 - 2.0 / (ee + 1.0);
        let sfac = match self.month {
            1 | 2 | 11 | 12 => 1.112 + 0.019 * seas,
            3 | 4 | 9 | 10 => 1.112,
            _ => 1.112 - 0.019 * seas,
        } * self.flux.powf(0.25);
        let fa = sfac * fexp(chin.to_radians().cos().ln() * 0.3);
        let fo_e = (fa * fa + 0.49).sqrt();
        let mut fo_f1 = djoin(1.4 * fo_e, 0.0, 1000.0, fo_e - 2.0);
        fo_f1 = djoin(0.0, fo_f1, 1000.0, fo_e - fo_f1);
        fo_f1 = djoin(fo_f1, 0.85 * fo_f1, 60.0, 0.85 * fo_f2 - fo_f1);
        if fo_f1 < 1e-6 {
            fo_f1 = 0.0;
        }

        // `prepmdgr`.
        let fne = |x: f64| 0.124 * x * x;
        let fepst = |x: f64, y: f64, z: f64, w: f64| {
            let e = fexp((w - y) / z);
            x * e / ((1.0 + e) * (1.0 + e))
        };
        let (nm_f2, nm_f1, nm_e) = (fne(fo_f2), fne(fo_f1), fne(fo_e));
        const HM_E: f64 = 120.0;
        let hm_f2 = peakh(fo_e, fo_f2, m3000);
        let hm_f1 = 0.5 * (hm_f2 + HM_E);
        let dndhmx = (-3.467 + 1.714 * fo_f2.ln() + 2.02 * m3000.ln()).exp();
        let b2bot = 38.5 * nm_f2 / dndhmx;
        let b1top = 0.3 * (hm_f2 - hm_f1);
        let b1bot = 0.5 * (hm_f2 - hm_f1);
        let betop = b1bot.max(7.0);
        let mut aep = [4.0 * nm_f2, 4.0 * nm_f1, 4.0 * nm_e];
        if fo_f1 <= 0.5 {
            aep[1] = 0.0;
            aep[2] = 4.0 * (nm_e - fepst(aep[0], hm_f2, b2bot, HM_E));
        } else {
            for _ in 0..5 {
                aep[1] = 4.0
                    * (nm_f1 - fepst(aep[0], hm_f2, b2bot, hm_f1) - fepst(aep[2], HM_E, betop, hm_f1));
                aep[1] = djoin(aep[1], 0.8 * nm_f1, 1.0, aep[1] - 0.8 * nm_f1);
                aep[2] = 4.0
                    * (nm_e - fepst(aep[1], hm_f1, b1bot, HM_E) - fepst(aep[0], hm_f2, b2bot, HM_E));
            }
            if aep[1] < 0.0 {
                aep[1] = 0.0;
                aep[2] = 4.0 * (nm_e - fepst(aep[0], hm_f2, b2bot, HM_E));
            }
        }
        aep[2] = djoin(aep[2], 0.5e-2, 60.0, aep[2] - 0.5e-2);
        let k = 3.22 - 0.0538 * fo_f2 - 0.00664 * hm_f2 + 0.113 * hm_f2 / b2bot + 0.00257 * self.r12;
        let k = djoin(k, 1.0, 2.0, k - 1.0);
        Profile {
            hm: [hm_f2, hm_f1, HM_E],
            aep,
            bb: [5.0, betop, b1bot, b1top, b2bot, k * b2bot],
            fo_f2,
            m3000,
            fo_e,
            fo_f1,
            modip,
            k,
        }
    }
}

/// The maps a NeQuick 2 config yields.
pub fn outputs(s: &Settings) -> Vec<Output> {
    let top = s.tec_top;
    let mut v = vec![
        Output::new("fof2", "foF2", "MHz", 1.0, 16.0, "F2 critical frequency: the CCIR map of the month, or the value given."),
        Output::new("nmf2", "NmF2", "10^11 m^-3", 0.0, 30.0, "Peak electron density of the profile."),
        Output::new("hmf2", "hmF2", "km", 200.0, 500.0, "Height of the F2 peak, from M(3000)F2 by Dudeney's formula."),
        Output::new("m3000", "M(3000)F2", "", 2.2, 4.0, "The CCIR propagation factor the peak height is worked out from."),
        Output::new("foe", "foE", "MHz", 0.5, 4.5, "E-layer critical frequency, from Titheridge's model."),
        Output::new("fof1", "foF1", "MHz", 0.0, 6.5, "F1 critical frequency: 1.4 foE by day, none at night."),
        Output::new("hmf1", "hmF1", "km", 150.0, 320.0, "Height of the F1 anchor point, half-way between the E peak at 120 km and the F2 peak."),
        Output::new("b2bot", "F2 bottomside thickness B2bot", "km", 10.0, 80.0, "Thickness parameter of the Epstein layer under the F2 peak."),
        Output::new("h0", "Topside scale height H0", "km", 20.0, 120.0, "Thickness parameter of the topside at the peak: k times B2bot."),
        Output::new("k", "Topside shape factor k", "", 1.0, 8.0, "The NeQuick 2 topside factor, from foF2, hmF2, B2bot and R12."),
        Output::new("modip", "MODIP", "°", -90.0, 90.0, "Modified dip latitude from the package's grid, made for the magnetic field of 1970."),
    ];
    v.push(Output {
        label: format!("Vertical TEC to {top:.0} km"),
        ..Output::new("tec", "", "TECU", 0.0, 100.0, "Electron content of the profile from the ground to the top of the integration.")
    });
    v
}

impl super::Model for Model {
    fn eval(&self, p: LatLon) -> Vec<f32> {
        if self.refused.is_some() {
            return vec![f32::NAN; 12];
        }
        let f = self.profile(p);
        let tec = f.tec(self.s.tec_top.max(100.0), self.s.eps_low, self.s.eps_high) / 1e16;
        [
            f.fo_f2,
            f.nm_f2() / 1e11,
            f.hm[0],
            f.m3000,
            f.fo_e,
            if f.fo_f1 > 0.0 { f.fo_f1 } else { f64::NAN },
            f.hm[1],
            f.bb[4],
            f.bb[5],
            f.k,
            f.modip,
            tec,
        ]
        .map(|x| x as f32)
        .to_vec()
    }

    fn density(&self, p: LatLon, h_km: f64) -> f64 {
        if self.refused.is_some() {
            return f64::NAN;
        }
        self.profile(p).density(h_km)
    }

    fn bands(&self, pt: LatLon) -> super::Bands {
        use super::Band;
        let f = self.profile(pt);
        let (hm, bb) = (&f.hm, &f.bb);
        let e = Band::new(hm[2], hm[2] - bb[0], hm[2] + bb[1], f.fo_e);
        let f1 = if f.aep[1] > 0.0 && f.fo_f1 > 0.5 {
            Band::new(hm[1], hm[1] - bb[2], hm[1] + bb[3], f.fo_f1)
        } else {
            None
        };
        let f2 = Band::new(hm[0], hm[0] - bb[4], hm[0] + bb[5], f.fo_f2);
        [None, e, f1, f2]
    }

    fn note(&self) -> String {
        match &self.refused {
            Some(why) => format!("Not computed: {why}."),
            None => format!("Run on F10.7 = {:.1} (R12 = {:.1}).", self.flux, self.r12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn model(month: u32, ut: f64, flux: f64) -> Model {
        let s = Settings {
            solar_source: "user".into(),
            solar_index: "f107".into(),
            f107_user: flux,
            ..Settings::from_values(&Values::new())
        };
        let secs = (ut * 3600.0).round() as u32;
        let time = chrono::Utc
            .with_ymd_and_hms(2001, month, 15, secs / 3600, secs % 3600 / 60, secs % 60)
            .unwrap();
        Model::new(&s, &Drivers::quiet(time), &Env::embedded(time))
    }

    /// Against the original Fortran built with gfortran: anchor heights,
    /// amplitudes, thicknesses, electron content to 20,000 km and the
    /// density at eight heights, for 240 places, months, hours and fluxes.
    #[test]
    fn matches_the_reference_code() {
        let text = include_str!("../../tests/data/nequick2_ref.txt");
        let heights = [80.0, 110.0, 150.0, 220.0, 300.0, 450.0, 1000.0, 5000.0];
        let mut worst = 0.0f64;
        let mut n = 0;
        for line in text.lines() {
            let v: Vec<f64> = line.split_whitespace().map(|x| x.parse().unwrap()).collect();
            let m = model(v[2] as u32, v[3], v[4]);
            let f = m.profile(LatLon::new(v[0], v[1]));
            let mut ours = Vec::new();
            ours.extend(f.hm);
            ours.extend(f.aep);
            ours.extend(f.bb);
            ours.push(f.tec(20000.0, 1e-3, 1e-2) / 1000.0);
            ours.extend(heights.map(|h| f.density(h)));
            for (i, (a, b)) in ours.iter().zip(&v[5..]).enumerate() {
                let rel = (a - b).abs() / b.abs().max(1e-3);
                worst = worst.max(rel);
                // The maps are kept in single precision here, which shows in
                // the fourth figure of the vanishing densities at 80 km.
                assert!(rel < 1e-3, "{line}\nvalue {i}: ours {a}, reference {b}");
            }
            n += 1;
        }
        assert_eq!(n, 240);
        eprintln!("worst relative difference {worst:.2e}");
    }

    #[test]
    fn the_solar_activity_options_set_the_flux() {
        let time = chrono::Utc.with_ymd_and_hms(2000, 9, 15, 15, 0, 0).unwrap();
        let env = Env::embedded(time);
        let d = Drivers { f107: 250.0, ..Drivers::quiet(time) };
        let base = Settings::from_values(&Values::new());
        // The package's first test case: September 2000 is R12 116.3, S10.7 160.4.
        let m = Model::new(&base, &d, &env);
        assert!((m.flux - 160.4).abs() < 0.05 && (m.r12 - 116.3).abs() < 0.05, "{} {}", m.flux, m.r12);
        // Daily flux, held at 193 by the ITU-R limits and free without them.
        let daily = Settings { solar_source: "daily".into(), ..base.clone() };
        assert_eq!(Model::new(&daily, &d, &env).flux, 193.0);
        let free = Settings { itu_limits: false, ..daily };
        assert_eq!(Model::new(&free, &d, &env).flux, 250.0);
        // A flux under 63 is refused, as the original stops.
        let low = Settings { solar_source: "user".into(), f107_user: 50.0, ..base.clone() };
        let m = Model::new(&low, &d, &env);
        assert!(m.refused.is_some());
        assert!(super::super::Model::eval(&m, LatLon::new(10.0, 10.0)).iter().all(|x| x.is_nan()));
        // A measured foF2 and M(3000)F2 take the place of the maps.
        let meas = Settings { measured: Some((9.4, 3.1)), ..base };
        let f = Model::new(&meas, &d, &env).profile(LatLon::new(45.0, 15.0));
        assert_eq!((f.fo_f2, f.m3000), (9.4, 3.1));
        assert!((f.nm_f2() / (0.124e11 * 9.4 * 9.4) - 1.0).abs() < 0.02);
    }
}
