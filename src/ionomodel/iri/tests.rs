use super::*;

/// One line of `tests/data/iri2026_ref.txt` (see `tools/compact.py`).
struct Case {
    lat: f64,
    lon: f64,
    year: i32,
    month: usize,
    day: u32,
    ut: f64,
    s: Settings,
    ind: Indices,
    out: Vec<f64>,
}

fn cases() -> Vec<Case> {
    let text = include_str!("../../../tests/data/iri2026_ref.txt");
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| {
            let c: Vec<&str> = line.split_whitespace().collect();
            let f = |i: usize| c[i].parse::<f64>().unwrap();
            let mut jf = [true; 50];
            for (i, ch) in c[7].chars().enumerate() {
                jf[i] = ch == 'T';
            }
            let mmdd = f(3) as i64;
            let s = Settings {
                jf,
                fof2_user: f(8),
                hmf2_user: f(9),
                fof1_user: f(10),
                hmf1_user: f(11),
                foe_user: f(12),
                hme_user: f(13),
                b0_user: f(14),
                b1_user: f(15),
                rz12_user: f(5),
                ig12_user: f(6),
                f107d_user: f(16),
                f107_81_user: f(17),
                tec: true,
                tec_min: f(18),
                tec_max: f(19),
            };
            let ind = Indices {
                rz: [f(36), f(37), f64::NAN],
                ig: [f(38), f(39), f64::NAN],
                f107d: f(20),
                f107_81: f(21),
                f107_365: f(22),
                ap: (23..36).map(f).collect(),
                kp: 3.0,
            };
            Case {
                lat: f(0),
                lon: f(1),
                year: f(2) as i32,
                month: (mmdd / 100) as usize,
                day: (mmdd % 100) as u32,
                ut: f(4),
                s,
                ind,
                out: (40..c.len()).map(f).collect(),
            }
        })
        .collect()
}

const HEIGHTS: [f64; 15] = [65., 80., 90., 100., 110., 120., 130., 150., 200., 250., 300., 400., 600., 1000., 2000.];

/// Our values in the order of the reference outputs (NaN where IRI gives
/// -1/-99 placeholders that we do not reproduce).
fn ours(c: &Case) -> Vec<f64> {
    let m = Model::build(&c.s, c.year, c.month, c.day, c.ut, &c.ind);
    let q = m.point(LatLon::new(c.lat, c.lon));
    let (dec, dip, magbr, modip) = m.field.dip(c.lat, if c.lon < 0.0 { c.lon + 360.0 } else { c.lon }, 300.0);
    let _ = (dec, modip);
    let (mlat, mlong) = m.dipole.geo_to_mag(c.lat, c.lon);
    let xmlt = m.mlt.mlt(c.lat, c.lon);
    let (tec, top) = m.tec(&q);
    let mut v = vec![
        q.nmf2,
        q.p.hmf2,
        if q.fof1.is_finite() { q.fof1.powi(2) * 1.24e10 } else { 0.0 },
        if q.hmf1.is_finite() { q.hmf1 } else { 0.0 },
        q.nme,
        q.p.hme,
        q.p.nmd,
        q.p.hmd,
        q.p.b0,
        q.p.hef,
        dip,
        magbr,
        q.modip,
        q.m3000,
        q.p.b1,
        q.f1pb,
        q.p.c1,
        q.drift,
        q.stormcorr,
        q.estormcor,
        q.spreadf,
        mlat,
        mlong,
        xmlt,
        q.aurora,
        f64::NAN,
        q.esp,
        q.ibp,
    ];
    for h in HEIGHTS {
        v.push(m.ne(&q, h));
    }
    v.push(tec / 1e16);
    v.push(top / tec * 100.0);
    v
}

const NAMES: [&str; 45] = [
    "NmF2", "hmF2", "NmF1", "hmF1", "NmE", "hmE", "NmD", "hmD", "B0", "HEF", "dip", "diplat", "modip", "M3000", "B1", "F1prob", "C1",
    "drift", "stormF2", "stormE", "spreadF", "mlat", "mlon", "MLT", "aurora", "Kp", "Esprob", "bubble", "Ne65", "Ne80", "Ne90",
    "Ne100", "Ne110", "Ne120", "Ne130", "Ne150", "Ne200", "Ne250", "Ne300", "Ne400", "Ne600", "Ne1000", "Ne2000", "TEC", "TECtop%",
];

/// Whether IRI's value is a placeholder for "not computed".
fn placeholder(i: usize, v: f64) -> bool {
    match NAMES[i] {
        "drift" => v == -1.0,
        "stormF2" | "stormE" | "spreadF" | "F1prob" | "NmF1" => v == -1.0,
        "aurora" => v == -99.0 || v == -99.99,
        "M3000" => v == -1.0,
        n if n.starts_with("Ne") => v == -1.0,
        _ => false,
    }
}

#[test]
fn matches_the_reference_code() {
    let all = cases();
    assert!(all.len() >= 200);
    let mut worst: Vec<(f64, usize)> = vec![(0.0, 0); NAMES.len()];
    let mut sum = vec![0.0; NAMES.len()];
    let mut cnt = vec![0usize; NAMES.len()];
    let mut mism = vec![0usize; NAMES.len()];
    let mut bad = 0;
    for (k, c) in all.iter().enumerate() {
        let o = ours(c);
        for i in 0..NAMES.len() {
            let r = c.out[i];
            let v = o[i];
            if NAMES[i] == "Kp" {
                continue;
            }
            // With foF1 given or no F1 layer, IRI leaves F1 PROB as it was.
            if NAMES[i] == "F1prob" && (!c.s.jf(13) || !c.s.has_f1()) {
                continue;
            }
            // IRI's ESP and XIBP keep old values when not computed.
            if (NAMES[i] == "Esprob" || NAMES[i] == "bubble") && v.is_nan() {
                continue;
            }
            if placeholder(i, r) {
                if v.is_finite() && NAMES[i] != "NmF1" {
                    mism[i] += 1;
                }
                continue;
            }
            if !v.is_finite() {
                mism[i] += 1;
                if mism[i] < 4 {
                    eprintln!("case {k} {}: ours {v} ref {r}", NAMES[i]);
                }
                continue;
            }
            let angle = matches!(NAMES[i], "dip" | "diplat" | "modip" | "mlat" | "mlon" | "MLT" | "aurora" | "hmF2" | "hmE" | "hmD" | "HEF" | "hmF1" | "B0" | "drift");
            let d = if angle {
                let mut d = (v - r).abs();
                if NAMES[i] == "mlon" {
                    d = d.min(360.0 - d);
                }
                if NAMES[i] == "MLT" {
                    d = d.min(24.0 - d);
                }
                d
            } else {
                (v - r).abs() / r.abs().max(1e-30)
            };
            let d = if NAMES[i].ends_with("prob") || NAMES[i] == "spreadF" || NAMES[i] == "bubble" || NAMES[i] == "Esprob" { (v - r).abs() } else { d };
            // km, degrees and hours absolute; densities, ratios relative;
            // probabilities absolute.
            let tol = if angle { 0.02 } else { 1e-3 };
            if d > tol {
                bad += 1;
                eprintln!("case {k} {}: ours {v} ref {r}", NAMES[i]);
            }
            sum[i] += d;
            cnt[i] += 1;
            if d > worst[i].0 {
                worst[i] = (d, k);
            }
        }
    }
    eprintln!("{:<9} {:>5} {:>12} {:>12} {:>5} {:>6}", "quantity", "n", "max", "mean", "case", "mism");
    for i in 0..NAMES.len() {
        eprintln!(
            "{:<9} {:>5} {:>12.3e} {:>12.3e} {:>5} {:>6}",
            NAMES[i],
            cnt[i],
            worst[i].0,
            sum[i] / cnt[i].max(1) as f64,
            worst[i].1,
            mism[i]
        );
    }
    assert_eq!(bad, 0);
    assert_eq!(mism.iter().sum::<usize>(), 0);
}

/// Time per point over the map grid (run with --ignored --nocapture in release).
#[test]
#[ignore]
fn timing() {
    use super::super::Model as _;
    use chrono::TimeZone;
    let time = chrono::Utc.with_ymd_and_hms(2024, 6, 15, 14, 30, 0).unwrap();
    let d = Drivers { ap_3h: vec![5.0; 16], ..Drivers::quiet(time) };
    for (name, tec, es) in [("default", false, true), ("no Es", false, false), ("default + TEC", true, true)] {
        let mut v = crate::ionoconfig::ModelType::Iri2026.defaults();
        v.insert("tec".into(), Val::Toggle(tec));
        if !es {
            v.insert("es_prob".into(), Val::Choice("off".into()));
        }
        let s = Settings::from_values(&v);
        let t0 = std::time::Instant::now();
        let m = Model::new(&s, &d, &Env::embedded(time));
        let tn = t0.elapsed();
        let t0 = std::time::Instant::now();
        let mut n = 0;
        let mut acc = 0.0f32;
        for i in 0..73 {
            for j in (0..145).step_by(4) {
                let p = LatLon::new(-90.0 + 2.5 * i as f64, -180.0 + 2.5 * j as f64);
                acc += m.eval(p).iter().filter(|x| x.is_finite()).sum::<f32>();
                n += 1;
            }
        }
        let dt = t0.elapsed().as_secs_f64() / n as f64;
        eprintln!("{name}: new {:?}, eval {:.1} us/point ({n} points) {acc}", tn, dt * 1e6);
    }
}

/// How far the app's WMM-based modip and dip latitude (as `ccir::ModipGrid`
/// builds them: WMM at 300 km on a 1° grid, bilinear) are from IRI's IGRF.
#[test]
#[ignore]
fn wmm_modip_against_igrf() {
    use crate::wmm::Wmm;
    for year in [2015.5, 2020.5, 2026.9] {
        let w = Wmm::embedded().at(year);
        let f = Field::new(year);
        let grid = |lat: f64, lon: f64| {
            let inc = w.field(LatLon::new(lat.clamp(-89.99, 89.99), lon), 300.0).inclination_deg().to_radians();
            let cl = lat.to_radians().cos().max(1e-6);
            ((inc / cl.sqrt()).atan().to_degrees(), (0.5 * inc.tan()).atan().to_degrees())
        };
        let table = crate::ccir::ModipGrid::compute(&w);
        let sample = |lat: f64, lon: f64| {
            let p = LatLon::new(lat, lon);
            (table.modip(p), table.dip_lat(p))
        };
        let (mut wm, mut wd, mut gm, mut gd, mut sm, mut n) = (0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0, 0);
        let mut lat = -84.3;
        while lat < 85.0 {
            let mut lon = -179.1;
            while lon < 180.0 {
                let (_, _, dipl, modip) = f.dip(lat, if lon < 0.0 { lon + 360.0 } else { lon }, 300.0);
                let (m, d) = grid(lat, lon);
                let (gmv, gdv) = sample(lat, lon);
                wm = wm.max((m - modip).abs());
                wd = wd.max((d - dipl).abs());
                gm = gm.max((gmv - modip).abs());
                gd = gd.max((gdv - dipl).abs());
                sm += (gmv - modip).abs();
                n += 1;
                lon += 3.7;
            }
            lat += 2.9;
        }
        eprintln!("{year}: WMM exact vs IGRF: modip max {wm:.3}°, dip lat max {wd:.3}°; 1° grid: modip max {gm:.3}° (mean {:.3}°), dip lat max {gd:.3}°", sm / n as f64);
    }
}

/// Every choice of every option gives as many values as outputs, over the
/// whole globe including the poles, without panics.
#[test]
fn every_option_evaluates_everywhere() {
    use super::super::Model as _;
    use crate::ionoconfig::{Kind, ModelType};
    use chrono::TimeZone;
    let time = chrono::Utc.with_ymd_and_hms(2019, 12, 1, 3, 0, 0).unwrap();
    let defaults = ModelType::Iri2026.defaults();
    let mut variants = vec![defaults.clone()];
    for o in ModelType::Iri2026.options() {
        match &o.kind {
            Kind::Choice(cs) => {
                for c in cs.iter() {
                    let mut v = defaults.clone();
                    v.insert(o.key.to_string(), Val::Choice(c.0.to_string()));
                    variants.push(v);
                }
            }
            Kind::Toggle => {
                let mut v = defaults.clone();
                let cur = matches!(defaults.get(o.key), Some(Val::Toggle(true)));
                v.insert(o.key.to_string(), Val::Toggle(!cur));
                variants.push(v);
            }
            _ => {}
        }
    }
    for ap in [vec![], vec![80.0; 20]] {
        let d = Drivers { ap_3h: ap, ..Drivers::quiet(time) };
        for v in &variants {
            let s = Settings::from_values(v);
            let m = Model::new(&s, &d, &Env::embedded(time));
            let n = outputs(&s).len();
            let _ = m.note();
            for lat in [-90.0, -61.0, -12.5, 0.0, 33.0, 77.0, 90.0] {
                for lon in [-180.0, -97.0, 0.0, 45.0, 179.9] {
                    let p = LatLon::new(lat, lon);
                    assert_eq!(m.eval(p).len(), n);
                    for h in [60.0, 85.0, 150.0, 350.0, 5000.0, 29000.0] {
                        let _ = m.density(p, h);
                    }
                }
            }
        }
    }
}

