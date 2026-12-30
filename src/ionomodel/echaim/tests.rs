//! Checks against the C E-CHAIM 3.2.4, built from its sources and run on the
//! same indices (`tests/data/echaim_ref.txt`, made by the harness that comes
//! with this port; each line: place and time | AACGM lat, lon, MLT | indices
//! as the C interpolates them from its database | NmF2 hmF2 HF1 HE H0 hmF1
//! HTop storm-log10 | quiet profile | FIRI | precipitation q/alpha | profile
//! with storm, precipitation and D region | quiet TEC 60-2000 km).

use super::*;
use crate::ionomodel::Model as _;

const REF: &str = include_str!("../../../tests/data/echaim_ref.txt");
const ALTS: [f64; 13] = [70.0, 85.0, 90.0, 100.0, 110.0, 120.0, 140.0, 175.0, 250.0, 350.0, 500.0, 1000.0, 2000.0];

struct Case {
    lat: f64,
    lon: f64,
    t: [i32; 6],
    mag: [f64; 3],
    ind: [f64; 11],
    par: [f64; 8],
    quiet: Vec<f64>,
    firi: Vec<f64>,
    precip: Vec<f64>,
    full: Vec<f64>,
    tec: f64,
}

fn nums(s: &str) -> Vec<f64> {
    s.split_whitespace().map(|x| if x == "nan" { f64::NAN } else { x.parse().unwrap() }).collect()
}

fn cases() -> Vec<Case> {
    REF.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let p: Vec<&str> = l.split('|').collect();
            let h = nums(p[0]);
            let mut t = [0; 6];
            for k in 0..6 {
                t[k] = h[2 + k] as i32;
            }
            Case {
                lat: h[0],
                lon: h[1],
                t,
                mag: nums(p[1]).try_into().unwrap(),
                ind: nums(p[2]).try_into().unwrap(),
                par: nums(p[3]).try_into().unwrap(),
                quiet: nums(p[4]),
                firi: nums(p[5]),
                precip: nums(p[6]),
                full: nums(p[7]),
                tec: nums(p[8])[0],
            }
        })
        .collect()
}

fn indices(c: &Case) -> Indices {
    let i = c.ind;
    Indices { f10: i[0], f10_27: i[1], f10_81: i[2], ig: i[3], aei: i[4], dsti: i[5], api: i[6], ap8: i[7], ae: i[8], pc: i[9] }
}

/// Largest and median of a set of differences.
#[derive(Default)]
struct Stat(Vec<f64>);

impl Stat {
    fn add(&mut self, d: f64) {
        self.0.push(d);
    }
    fn report(&mut self, name: &str) -> f64 {
        self.0.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = self.0.len();
        let max = self.0.last().copied().unwrap_or(0.0);
        let med = if n > 0 { self.0[n / 2] } else { 0.0 };
        let p95 = if n > 0 { self.0[(n * 95 / 100).min(n - 1)] } else { 0.0 };
        println!("{name:28} n={n:5} median={med:.3e} p95={p95:.3e} max={max:.3e}");
        max
    }
}

fn rel(a: f64, b: f64) -> f64 {
    if a == b {
        0.0
    } else {
        (a - b).abs() / b.abs().max(1e-300)
    }
}

/// Relative difference of densities, ignoring those below `floor` in both.
fn rel_floor(a: f64, b: f64, floor: f64) -> Option<f64> {
    if a.abs() < floor && b.abs() < floor {
        None
    } else {
        Some(rel(a, b))
    }
}

fn same_nan(a: f64, b: f64) -> bool {
    a.is_nan() == b.is_nan()
}

#[test]
fn against_c() {
    let all = cases();
    assert!(all.len() >= 200, "{} cases", all.len());
    let quiet_s = Settings::default();
    let full_s = Settings { storm: true, precip: true, dregion: true, ..Settings::default() };
    let full_nod = Settings { dregion: false, ..full_s.clone() };
    let names = ["mlat (deg)", "mlon (deg)", "mlt (h)"];
    let mut mag: [Stat; 3] = Default::default();
    let pn = ["NmF2 (rel)", "hmF2 (km)", "HF1 (km)", "HE (km)", "H0 (km)", "hmF1 (km)", "HTop (km)", "storm log10"];
    let mut par: [Stat; 8] = Default::default();
    let (mut sq, mut sf, mut sp, mut sfull, mut stec) = (Stat::default(), Stat::default(), Stat::default(), Stat::default(), Stat::default());
    let mut precip_cases = 0;
    for c in &all {
        let ind = indices(c);
        let p = LatLon::new(c.lat, c.lon);
        let mq = Model::with_indices(&quiet_s, c.t, ind);
        let fq = mq.profile(p).unwrap_or_else(|| panic!("no profile at {} {} {:?}", c.lat, c.lon, c.t));
        let ctx = format!("{} {} {:?}", c.lat, c.lon, c.t);
        mag[0].add((fq.mlat - c.mag[0]).abs());
        let mut dl = (fq.mlon - c.mag[1]).rem_euclid(360.0);
        if dl > 180.0 {
            dl = 360.0 - dl;
        }
        mag[1].add(dl);
        let mut dt = (fq.mlt - c.mag[2]).rem_euclid(24.0);
        if dt > 12.0 {
            dt = 24.0 - dt;
        }
        mag[2].add(dt);

        // The storm factor needs the storm model on.
        let ms = Model::with_indices(&Settings { storm: true, ..Settings::default() }, c.t, ind);
        let fs = ms.profile(p).unwrap();
        let mine = [fq.nmf2_quiet, fq.hmf2_model, fq.hf1, fq.he, fq.h0, fq.hmf1, fq.htop, fs.pert];
        for k in 0..8 {
            assert!(same_nan(mine[k], c.par[k]), "{} NaN mismatch at {ctx}: {} vs {}", pn[k], mine[k], c.par[k]);
            if c.par[k].is_nan() {
                continue;
            }
            par[k].add(if k == 0 { rel(mine[k], c.par[k]) } else { (mine[k] - c.par[k]).abs() });
        }
        for (k, &h) in ALTS.iter().enumerate() {
            if let Some(d) = rel_floor(mq.density_at(&fq, h), c.quiet[k], 1e3) {
                sq.add(d);
            }
        }
        let (tec, _) = mq.tec_and_e_peak(&fq);
        stec.add(rel(tec, c.tec));

        let firi_ok = !c.firi[0].is_nan();
        let mf = Model::with_indices(if firi_ok { &full_s } else { &full_nod }, c.t, ind);
        let ff = mf.profile(p).unwrap();
        if firi_ok {
            for (k, &h) in ALTS.iter().enumerate() {
                if let Some(d) = rel_floor(mf.firi_density(&ff, h), c.firi[k], 1e3) {
                    sf.add(d);
                }
            }
        }
        // The PC-driven precipitation maps are not embedded: compare where the
        // C uses its AE-driven maps (AE known, or neither AE nor PC).
        if !ind.ae.is_nan() || ind.pc.is_nan() {
            precip_cases += 1;
            for (k, &h) in ALTS.iter().enumerate() {
                if let Some(d) = rel_floor(mf.precip_q(&ff, h), c.precip[k], 1e-2) {
                    sp.add(d);
                }
            }
            for (k, &h) in ALTS.iter().enumerate() {
                if let Some(d) = rel_floor(mf.density_at(&ff, h), c.full[k], 1e3) {
                    sfull.add(d);
                }
            }
        }
    }
    println!("{} cases, {} with precipitation compared", all.len(), precip_cases);
    let mm: Vec<f64> = mag.iter_mut().zip(names).map(|(s, n)| s.report(n)).collect();
    let pm: Vec<f64> = par.iter_mut().zip(pn).map(|(s, n)| s.report(n)).collect();
    let q = sq.report("quiet density (rel)");
    let f = sf.report("FIRI density (rel)");
    let pr = sp.report("precip q/alpha (rel)");
    let fu = sfull.report("full profile (rel)");
    let te = stec.report("TEC vs C 1-km trapezoid (rel)");
    // The reference keeps 10 significant digits for the AACGM coordinates,
    // indices and parameters, 7 for densities.
    assert!(mm[0] < 1e-6 && mm[1] < 1e-6 && mm[2] < 1e-6, "AACGM {mm:?}");
    assert!(pm[0] < 1e-8 && pm[1..7].iter().all(|&x| x < 1e-6) && pm[7] < 1e-8, "parameters {pm:?}");
    assert!(q < 2e-6, "quiet {q}");
    assert!(f < 2e-6, "firi {f}");
    assert!(pr < 2e-6, "precip {pr}");
    assert!(fu < 2e-6, "full {fu}");
    // Simpson on 1/5/20 km steps against the C profile summed by 1 km trapezoids.
    assert!(te < 1e-4, "tec {te}");
}

#[test]
fn coverage_and_outputs() {
    let s = Settings { storm: true, precip: true, dregion: true, ..Settings::default() };
    let keys: Vec<&str> = outputs(&s).iter().map(|o| o.key).collect();
    assert_eq!(keys, ["fof2", "nmf2", "hmf2", "hmf1", "storm_ratio", "hbot", "htop", "hf1", "he", "nme_precip", "ne90", "tec", "aacgm_lat"]);
    assert_eq!(outputs(&Settings::default()).len(), 10);
    let ind = indices(&cases()[0]);
    let m = Model::with_indices(&s, [2010, 3, 15, 12, 30, 0], ind);
    // Equator and southern hemisphere: not covered.
    for (lat, lon) in [(0.0, 0.0), (-75.0, 0.0), (40.0, 0.0), (35.0, 100.0)] {
        let v = m.eval(LatLon::new(lat, lon));
        assert_eq!(v.len(), keys.len());
        assert!(v.iter().all(|x| x.is_nan()), "{lat} {lon}");
    }
    let v = m.eval(LatLon::new(75.0, -90.0));
    assert!(v.iter().all(|x| x.is_finite()), "{v:?}");
    assert!(m.density(LatLon::new(75.0, -90.0), 300.0) > 1e10);
}

#[test]
fn from_values_and_drivers() {
    use chrono::TimeZone;
    let mut v = Values::new();
    v.insert("storm".into(), Val::Toggle(true));
    v.insert("nmf2_source".into(), Val::Choice("user".into()));
    v.insert("nmf2_user".into(), Val::Number(4.5));
    v.insert("hmf2_source".into(), Val::Choice("model".into()));
    let s = Settings::from_values(&v);
    assert_eq!(s, Settings { storm: true, precip: false, dregion: false, nmf2_user: Some(4.5), hmf2_user: None });

    let d = Drivers {
        r12: 120.0,
        ig12: 130.0,
        f107: 160.0,
        f107_81: 165.0,
        f107_365: 150.0,
        ap_3h: vec![7.0; 80],
        ..Drivers::quiet(chrono::Utc.with_ymd_and_hms(2024, 3, 1, 12, 0, 0).unwrap())
    };
    let ind = Indices::from_drivers(&d);
    assert!((ind.api - 7.0).abs() < 1e-6 && ind.ap8 == 7.0 && ind.dsti == DST_SUBSTITUTE && ind.ae.is_nan());
    assert!(ind.aei >= 15.0);
    let m = Model::new(&s, &d, &Env::embedded(d.time));
    assert!(m.refused.is_none());
    let x = m.eval(LatLon::new(80.0, 0.0));
    assert!((x[1] - 4.5).abs() < 1e-6, "user NmF2 {x:?}");
    assert!(m.note().contains("stand-in"));
    let live = Drivers { dsti: Some(-58.5), f107_27: Some(151.), ..d.clone() };
    let m = Model::new(&s, &live, &Env::embedded(live.time));
    assert_eq!((m.ind.dsti, m.ind.f10_27), (-58.5, 151.));
    assert!(!m.note().contains("stand-in"));
    // Past the AACGM coefficients nothing is computed.
    let late = Drivers { time: chrono::Utc.with_ymd_and_hms(2031, 1, 1, 0, 0, 0).unwrap(), ..d };
    let m = Model::new(&s, &late, &Env::embedded(late.time));
    assert!(m.refused.is_some() && m.eval(LatLon::new(80.0, 0.0))[0].is_nan());
}

/// The synthetic AE of `from_drivers` is the C's (PC = 0 past both records).
#[test]
fn synthetic_ae_matches_c() {
    let c = Coefs::embedded();
    let mut n = 0;
    for k in cases() {
        let jd = julian_date(k.t[0], k.t[1], k.t[2], k.t[3], k.t[4], k.t[5]);
        let a = synthetic_ae(jd, k.ind[2], 0.0, &c.ae);
        assert!((a - k.ind[10]).abs() < 1e-6 * k.ind[10].abs().max(1.0), "{a} vs {}", k.ind[10]);
        n += 1;
    }
    assert!(n > 0);
}

#[test]
#[ignore]
fn timing() {
    let s = Settings { storm: true, precip: true, dregion: true, ..Settings::default() };
    let ind = indices(&cases()[0]);
    for s in [Settings::default(), Settings { precip: false, ..s.clone() }, s] {
        let m = Model::with_indices(&s, [2010, 3, 15, 12, 30, 0], ind);
        let t0 = std::time::Instant::now();
        let mut n = 0;
        let mut acc = 0.0f32;
        for i in 0..30 {
            for j in 0..36 {
                let v = m.eval(LatLon::new(55.0 + i as f64, -180.0 + 10.0 * j as f64));
                acc += v[0];
                n += 1;
            }
        }
        println!("{:?}: {:.1} us per eval ({acc})", s, t0.elapsed().as_secs_f64() * 1e6 / n as f64);
    }
}


/// The node table behind TEC and the E peak against q/alpha computed at every height.
#[test]
fn precip_table_error() {
    let s = Settings { precip: true, ..Settings::default() };
    let (mut et, mut ep) = (Stat::default(), Stat::default());
    for c in cases().iter().take(80) {
        let m = Model::with_indices(&s, c.t, indices(c));
        let f = m.profile(LatLon::new(c.lat, c.lon)).unwrap();
        let (tec, peak) = m.tec_and_e_peak(&f);
        // Exact: the same Simpson grid and peak search with q at every height.
        let mut tx = 0.0;
        let mut px = 0.0f64;
        for (a, b, step) in [(60.0, 200.0, 1.0), (200.0, 600.0, 5.0), (600.0, 2000.0, 20.0)] {
            let n = ((b - a) / step) as usize;
            let mut sum = 0.0;
            for i in 0..=n {
                let h = a + i as f64 * step;
                let v = m.density_at(&f, h);
                if (90.0..=150.0).contains(&h) {
                    px = px.max(v);
                }
                sum += v * if i == 0 || i == n { 1.0 } else if i % 2 == 1 { 4.0 } else { 2.0 };
            }
            tx += sum * step / 3.0 * 1e3;
        }
        et.add(rel(tec, tx));
        ep.add(rel(peak, px));
    }
    let t = et.report("TEC table vs exact q");
    let p = ep.report("E peak table vs exact q");
    assert!(t < 2e-3 && p < 2e-3, "{t} {p}");
}
