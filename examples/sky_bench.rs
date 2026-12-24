//! Full-sky forward surveys and fixed-radius F/J endpoint benchmarks. See docs/sky-bench.md.
#![allow(dead_code)]
#[path = "../src/geo.rs"]
mod geo;
#[path = "../src/netcdf3.rs"]
mod netcdf3;
#[path = "../src/wmm.rs"]
mod wmm;
use chrono::Utc;
use geo::LatLon;
use hf_raytracers::*;
use std::{env, time::Instant};
use wmm::{Wmm, WmmEpoch};
fn wmm_vector(wmm: &WmmEpoch, at: Geo, h: f64) -> Vec3 {
    let sample = |p: Geo| {
        let b = wmm.field(LatLon::new(p.lat, p.lon), h);
        let (north, east, down) = p.ned();
        (north * b.x + east * b.y + down * b.z) * 1e-9
    };
    // WMM's local east component is singular at a pole. Interpolate in
    // Earth-fixed coordinates across the last ~110 m of the meridian, so
    // all approach longitudes give the same polar field for 3D gradients.
    const EDGE: f64 = 89.999;
    if at.lat.abs() > EDGE {
        let lat = EDGE.copysign(at.lat);
        let t = 0.5 * (at.lat.abs() - EDGE) / (90. - EDGE);
        sample(Geo::new(lat, at.lon)) * (1. - t) + sample(Geo::new(lat, at.lon + 180.)) * t
    } else {
        sample(at)
    }
}
const IONS: [&str; 7] = [
    "O_plus_density",
    "H_plus_density",
    "He_plus_density",
    "N_plus_density",
    "NO_plus_density",
    "O2_plus_density",
    "N2_plus_density",
];
struct Field {
    native: Volume,
    wmm: WmmEpoch,
}
impl Medium for Field {
    fn ne(&self, p: Vec3) -> f64 {
        self.native.ne(p)
    }
    fn ne_column(&self, up: Vec3, z: &[f64], vals: &mut [f64]) {
        self.native.ne_column(up, z, vals)
    }
    fn ne_batch(&self, ps: &[Vec3], vs: &mut [f64]) {
        self.native.ne_batch(ps, vs)
    }
    fn top_km(&self) -> f64 {
        self.native.top_km().min(1000.)
    }
    fn device_density(&self) -> Option<DensitySource<'_>> {
        Some(DensitySource::Grid(&self.native))
    }
    fn allow_field_table(&self) -> bool {
        true
    }
    fn field(&self, p: Vec3) -> Vec3 {
        let at = Geo::from_ecef(p);
        let h = p.norm() - EARTH;
        wmm_vector(&self.wmm, at, h)
    }
}

// NOMADS IPE10 native geographic snapshot, with the two vacuum knots used by the dashboard.
fn load(path: String) -> Field {
    let bytes = std::fs::read(path).unwrap();
    let nc = netcdf3::NetCdf3::parse(&bytes).unwrap();
    let read = |key| nc.read_f64(nc.var(key).unwrap()).unwrap();
    let (lat, lon, heights) = (read("lat"), read("lon"), read("alt"));
    let cells = lat.len() * lon.len();
    let mut ne = vec![0.; cells * heights.len()];
    for ion in IONS {
        for (s, n) in ne.iter_mut().zip(read(ion)) {
            *s += n;
        }
    }
    let mut z = vec![
        0.,
        heights[0] - (heights[1] - heights[0]).min(10.).min(heights[0] / 2.),
    ];
    z.extend(heights);
    let time = env::var("EPOCH")
        .expect("set EPOCH to the snapshot UTC time in RFC3339 format")
        .parse::<chrono::DateTime<Utc>>()
        .unwrap();
    let native = Volume::prepare_native(
        Source::new(Provider::WamIpe, "benchmark", time.timestamp()),
        z,
        (lat[0], lat[1] - lat[0], lat.len()),
        (lon[0], lon.len()),
        DensityUnit::PerM3,
        |i, j, out| {
            out[0] = 0.;
            out[1] = 0.;
            for (n, t) in out[2..].iter_mut().enumerate() {
                *t = ne[n * cells + i * lon.len() + j] as f32 as f64;
            }
            Ok(())
        },
        &Control::default(),
    )
    .unwrap();
    Field {
        native,
        wmm: Wmm::embedded().at(Wmm::decimal_year(time)),
    }
}
fn number(key: &str, default: usize) -> usize {
    env::var(key).map_or(default, |s| s.parse().expect("positive integer"))
}
fn main() {
    let medium = env::var("WAM").ok().map(load);
    let chapman = Chapman::default();
    let field: &dyn Medium = match &medium {
        Some(f) => f,
        None => &chapman,
    };
    let tx = Station::at(Geo::new(38., -92.));
    let az = number("AZ", 10);
    let el = number("EL", 5);
    assert!(az > 0 && el > 0 && 360 % az == 0 && 90 % el == 0);
    let bearings = (0..360).step_by(az);
    let endpoint_step = number("RX_AZ", az);
    assert!(endpoint_step > 0 && 360 % endpoint_step == 0);
    let ranges = env::var("RANGES_KM")
        .unwrap_or_else(|_| "2000".into())
        .split(',')
        .map(|v| v.parse::<f64>().unwrap())
        .collect::<Vec<_>>();
    let targets: Vec<_> = (0..360)
        .step_by(endpoint_step)
        .flat_map(|a| {
            ranges
                .iter()
                .map(move |&km| tx.at.destination(a as f64, km))
        })
        .collect();
    let fan: Vec<_> = bearings
        .flat_map(|a| {
            (0..=90)
                .step_by(el)
                .map(move |e| Launch::new(a as f64, e as f64))
        })
        .collect();
    let methods = env::var("METHODS").unwrap_or("ABCDEFGHIJKLMNOP".into());
    let backend = match env::var("BACKEND").as_deref() {
        Ok("cpu") => Backend::Cpu,
        Ok("wgpu") => Backend::Wgpu,
        Ok("cubecl") => Backend::CubeCl,
        Err(_) | Ok("auto") => Backend::Auto,
        _ => panic!("unknown BACKEND"),
    };
    let detailed = env::var_os("DETAIL").is_some();
    println!("method,pass,items,ms,returns,escapes,numerical,substituted,steps,cubecl,wgpu,gpu_legs,cpu_legs,retries,unresolved,failures,limited,reused,readback_bytes");
    // Every ensemble pass starts with a fresh cache. Only the other
    // methods in the same pass may contribute reused trajectories.
    let shared = env::var_os("ENSEMBLE").is_some();
    let passes = number("PASSES", 2);
    for sweep in 1..=if shared { passes } else { 1 } {
        let group = shared.then(|| Ensemble::new(field));
        for method in Method::ALL {
            if !methods.contains(&format!("{method:?}")) {
                continue;
            }
            let endpoint = matches!(method, Method::F | Method::J);
            let cfg = Settings {
                method,
                geometry: Geometry::Volume,
                max_hops: number("HOPS", 1),
                tolerance: env::var("TOL")
                    .ok()
                    .map_or(Settings::default().tolerance, |v| v.parse().unwrap()),
                step_km: env::var("STEP_KM")
                    .ok()
                    .map_or(Settings::default().step_km, |v| v.parse().unwrap()),
                mhz: 14.,
                paths: !endpoint && number("PATHS", 1) != 0,
                ..Default::default()
            };
            let e = match &group {
                Some(g) => g.engine(cfg),
                None => Engine::new(field, cfg),
            }
            .unwrap()
            .with_acceleration(backend);
            let e = if !endpoint && env::var_os("MAP_ROUTES").is_some() {
                e.with_map_routes(5.)
            } else {
                e
            };
            let search = Search {
                step_deg: el as f64,
                long_path: false,
                ..Default::default()
            };
            for pass in sweep..=if shared { sweep } else { passes } {
                let before = e.acceleration_stats();
                let ctl = Control::default();
                let mut total = 0;
                let mut escaped = 0;
                let mut num = 0;
                let mut sub = 0;
                let mut steps = 0;
                let mut limited = 0;
                let mut detail = Vec::new();
                let mut routes = Vec::new();
                let mut problems = Vec::new();
                // Keep detail formatting, route checks and CSV output outside the timer.
                let elapsed;
                if method == Method::F {
                    let now = Instant::now();
                    let rows = e.connect_arc_batch(&tx, &targets, search, &ctl).unwrap();
                    elapsed = now.elapsed();
                    for row in rows {
                        total += row.paths.len();
                        limited += usize::from(row.limited);
                    }
                } else if method == Method::J {
                    let receivers: Vec<_> = targets.iter().copied().map(Station::at).collect();
                    let serial = env::var_os("SERIAL_J").is_some();
                    let now = Instant::now();
                    let rows = if serial {
                        receivers
                            .iter()
                            .map(|r| {
                                e.diffraction_arc(&tx, r, &Service::default(), 100., search, &ctl)
                                    .unwrap()
                            })
                            .collect()
                    } else {
                        e.diffraction_arc_batch(
                            &tx,
                            &receivers,
                            &Service::default(),
                            100.,
                            search,
                            &ctl,
                        )
                        .unwrap()
                    };
                    elapsed = now.elapsed();
                    for (i, (at, (pairs, limit))) in targets.iter().zip(rows).enumerate() {
                        if detailed {
                            eprintln!(
                                "target,{pass},{i},{},{},{},{limit}",
                                at.lat,
                                at.lon,
                                pairs.len()
                            );
                            for (j, p) in pairs.iter().enumerate() {
                                eprintln!(
                                    "fold,{pass},{i},{j},{},{},{},{},{},{}",
                                    p.lower.hit.launch.az_deg,
                                    p.lower.hit.launch.el_deg,
                                    p.upper.hit.launch.az_deg,
                                    p.upper.hit.launch.el_deg,
                                    p.reference_offset_km,
                                    p.mean_dbm1
                                );
                            }
                        }
                        total += pairs.len();
                        limited += usize::from(limit);
                    }
                } else {
                    let now = Instant::now();
                    let survey = e.survey(&tx, &fan, &ctl).unwrap();
                    elapsed = now.elapsed();
                    assert!(!survey.cancelled && survey.traces.len() == fan.len());
                    for row in &survey.traces {
                        total += row.hits.len();
                        if row.stops.contains(&Stop::Numerical) {
                            problems.push(row.launch);
                        }
                        num += row.stops.iter().filter(|&&s| s == Stop::Numerical).count();
                        escaped += row.stops.iter().filter(|&&s| s == Stop::Escape).count();
                        limited += row.stops.iter().filter(|&&s| s == Stop::Limit).count();
                        for leg in row.exits.iter().chain(
                            row.hits
                                .iter()
                                .filter_map(|h| h.legs.last().map(|leg| leg.as_ref())),
                        ) {
                            sub += usize::from(leg.substituted);
                            steps += leg.steps;
                        }
                        if detailed {
                            for h in &row.hits {
                                if let Some(leg) = h.legs.last() {
                                    let (long, route) = PathDeviation::measure(tx.at, h.at, h, 5.);
                                    routes.push(format!(
                                        "path,{method:?},{pass},{},{},{:?},{},{},{},{},{:?},{:?}",
                                        row.launch.az_deg,
                                        row.launch.el_deg,
                                        h.history,
                                        h.hops,
                                        leg.apex.norm() - EARTH,
                                        leg.path.len(),
                                        long,
                                        route.class,
                                        route.peak_km
                                    ));
                                }
                                detail.push((row.launch, h.history[0], h.at, h.group_km));
                            }
                        }
                    }
                }
                let ms = elapsed.as_secs_f64() * 1000.;
                let a = e.acceleration_stats();
                for launch in problems {
                    eprintln!("{method:?} pass {pass} numerical stop at {launch:?}");
                }
                if let Some(err) = a.last_issue {
                    eprintln!("{method:?} {err}");
                }
                let items = if endpoint { targets.len() } else { fan.len() };
                println!("{method:?},{pass},{items},{ms:.3},{total},{escaped},{num},{sub},{steps},{},{},{},{},{},{},{},{limited},{},{}",
                a.cubecl_batches-before.cubecl_batches,
                a.wgpu_batches-before.wgpu_batches,
                a.gpu_legs-before.gpu_legs,
                a.cpu_legs-before.cpu_legs,
                a.gpu_retries-before.gpu_retries,
                a.gpu_unresolved-before.gpu_unresolved,
                a.backend_failures-before.backend_failures, a.reused_cubecl_legs-before.reused_cubecl_legs+a.reused_wgpu_legs-before.reused_wgpu_legs,a.readback_bytes-before.readback_bytes);
                for row in routes {
                    eprintln!("{row}");
                }
                for (l, m, p, g) in detail {
                    eprintln!(
                        "{method:?},{pass},{},{},{m:?},{},{},{g}",
                        l.az_deg, l.el_deg, p.lat, p.lon
                    );
                }
            }
        }
    }
}
