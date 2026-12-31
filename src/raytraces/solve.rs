//! Solve on a frozen section or geographic volume and project into the slice.
mod fan;
#[cfg(test)]
mod route_tests;

use super::{Options, Output, Profile, Ray, RayMetrics, RayPoint, Section};
#[cfg(test)]
use hf_raytracers::Geometry;
use hf_raytracers::{
    Connection, Control, Engine, Hit, Launch, Leg, Medium, Method, Mode, PathClass,
    Search, Service, Settings, Station, Stop, Vec3, EARTH,
};
use std::f64::consts::PI;

#[cfg(test)]
pub(super) fn run(
    section: Section,
    options: &Options,
    env: &dyn Medium,
    tx: &Station,
    rx: &Station,
    ctl: &Control,
) -> Result<Output, String> {
    run_group(section, options, env, tx, rx, ctl, None, &Profile::default())
}

pub(super) fn run_group<'a>(
    section: Section,
    options: &Options,
    env: &'a dyn Medium,
    tx: &Station,
    rx: &Station,
    ctl: &Control,
    group: Option<&hf_raytracers::Ensemble<'a>>,
    profile: &Profile,
) -> Result<Output, String> {
    check_cancelled(ctl)?;
    if !(0.0..=1500.).contains(&options.power_w) {
        return Err("Use a transmit power from 0 to 1500 W.".into());
    }
    let settings = Settings {
        method: options.method,
        geometry: options.slice_geometry(),
        paths: true,
        mhz: options.mhz,
        max_hops: options.max_hops,
        step_km: options.step_km,
        tolerance: options.tolerance,
        max_legs: if options.method == Method::I {
            options.max_legs
        } else {
            2 * options.max_hops
        },
        branch_floor: options.branch_floor,
        // Clipping is a display operation. A range limit here would discard
        // an entire hop if its landing lay just beyond the edge of the slice.
        ..Settings::default()
    };
    let engine = super::build_engine(env, settings, group, profile.backend)?;
    let mut plot = Plot::new(section, tx.at, options.volume());
    if options.is_homing() {
        plot.remaining = 200_000;
    }
    let started = std::time::Instant::now();
    let result = if options.is_homing() {
        plot.endpoint(&engine, options, tx, rx, ctl, profile)
    } else {
        plot.fan(&engine, options, tx, section.az_deg, ctl, profile)
    };
    let stats = engine.acceleration_stats();
    profile.traced(&stats);
    log::debug!(
        "Slice {:?} {:?} {} MHz in {:.3}s, {stats:?}",
        options.method,
        options.mode(),
        options.mhz,
        started.elapsed().as_secs_f64()
    );
    let mut summary = result?;
    check_cancelled(ctl)?;
    let backend = super::GpuBatches::from_stats(&stats)
        .label()
        .filter(|_| stats.gpu_legs > 0 || stats.fermat_batches > 0);
    if let Some(name) = backend {
        if options.is_homing() {
            summary.push_str(if stats.gpu_connections > 0 {
                " · GPU-assisted search and paths"
            } else if stats.cpu_legs > 0 {
                " · GPU-assisted search, CPU-verified paths"
            } else {
                " · GPU-assisted search"
            });
        } else {
            summary.push_str(" · GPU-assisted fan");
        }
        summary.push_str(&format!(" ({name})"));
    } else if matches!(options.method, Method::External(..)) {
        summary.push_str(" · Python tracing");
    } else {
        summary.push_str(" · CPU tracing");
    }
    if stats.gpu_unresolved > 0 {
        summary.push_str(&format!(
            " · {} unresolved GPU legs (including search probes)",
            stats.gpu_unresolved
        ));
    }
    if plot.rays.is_empty() {
        return Err(format!("No visible ray paths. {summary}"));
    }
    Ok(Output {
        rays: plot.rays,
        summary,
    })
}

// Power scales the library's one-watt transfers. A zero-watt run retains
// the same trajectories and reports silence instead of a non-finite dBm.
pub(super) fn service(o: &Options, rx: Option<&Station>) -> Service {
    Service {
        watts: o.power_w,
        bandwidth_hz: o.bandwidth_hz,
        remote: rx.cloned(),
        ..Service::default()
    }
}

// A fan has a separate transfer to every landing. Homed paths carry the
// receiver's transfer on every hop, including the mean of an Airy pair.
pub(super) fn landing(hit: &Hit, tx: &Station, dbm1: Option<f64>, service: &Service, mhz: f64) -> RayMetrics {
    let dbm1 = dbm1.filter(|v| v.is_finite());
    let noise = service.remote.as_ref().and_then(|rx| rx.noise_figure_db);
    let span = hit.legs.iter().map(|leg| leg.apex.norm() - EARTH)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), h| (lo.min(h), hi.max(h)));
    RayMetrics {
        propagation: super::filters::Propagation::from_span(hit.hops, span),
        takeoff_gain_dbi: pattern_gain(tx, hit.launch, hit.tx_h),
        arrival_gain_dbi: service.remote.as_ref().and_then(|rx| pattern_gain(rx, hit.arrival, hit.rx_h)),
        off_circle: None,
        arrival_hop: Some(hit.hops),
        arrival_miss_km: None,
        launch_az_deg: Some(hit.launch.az_deg),
        escaped: false,
        unreported_mode: false,
        surface_km: Some(hit.surface_km).filter(|d| d.is_finite()),
        signal_dbm: dbm1
            .map(|v| service.reading(v, mhz, noise).dbm)
            .filter(|v| v.is_finite()),
        // Net loss includes the selected antenna gains. 1 W is 30 dBm.
        loss_db: dbm1.map(|v| 30. - v),
        absorption_db: hit.absorption_db.is_finite().then_some(hit.absorption_db),
        delay_ms: Some(hit.delay_ms()).filter(|v| v.is_finite()),
        elevation_deg: hit.launch.el_deg,
        hop: hit.hops,
    }
}

fn received(service: &Service, signal_dbm: Option<f64>) -> String {
    match signal_dbm {
        _ if service.watts == 0. => "silent (0 W)".into(),
        Some(dbm) if dbm.is_finite() => format!("{dbm:.1} dBm"),
        _ => "signal unavailable".into(),
    }
}

// Show the actual look directions' pattern gains on the ray, including
// polarization where the raytracer supplies the horizontal fractions.
pub(super) fn pattern_gain(station: &Station, look: Launch, fraction: Option<f64>) -> Option<f64> {
    station.antenna.as_ref()?;
    station.gain(look, fraction).filter(|v| v.is_finite())
}

fn pattern_gains(metrics: &RayMetrics) -> String {
    let mut text = String::new();
    for (role, gain) in [("TX", metrics.takeoff_gain_dbi), ("RX", metrics.arrival_gain_dbi)] {
        if let Some(gain) = gain {
            text.push_str(&format!(" · {role} gain {gain:+.1} dBi"));
        }
    }
    text
}

fn check_cancelled(ctl: &Control) -> Result<(), String> {
    if ctl.cancelled() {
        return Err("Raytrace cancelled.".into());
    }
    Ok(())
}

pub(super) fn launches(az: f64, o: &Options) -> Result<Vec<Launch>, String> {
    if !(o.min_deg >= 0.
        && o.min_deg <= o.max_deg
        && o.max_deg <= 90.
        && o.step_deg.is_finite()
        && o.step_deg > 0.)
    {
        return Err("Use elevations from 0° through 90° and a positive launch interval.".into());
    }
    let steps = ((o.max_deg - o.min_deg) / o.step_deg + 1e-9).floor();
    if steps > 180. {
        return Err("Increase the elevation interval to launch at most 181 rays.".into());
    }
    let sector = o.fan_azimuths;
    let sides = if o.volume() && !o.is_homing() {
        sector.side_count().ok_or("Invalid fan azimuth range or step.")?
    } else {
        0
    };
    // Keep the central launch and both edges even for a fractional final
    // interval. Only the launch varies. The plot and target stay on A–B.
    let mut launches = Vec::with_capacity((2 * sides + 1) as usize * (steps as usize + 1));
    for side in -sides..=sides {
        let offset = if side == 0 {
            0.
        } else {
            f64::from(side.signum()) * (f64::from(side.abs()) * sector.step_deg).min(sector.half_deg)
        };
        let bearing = (az + offset).rem_euclid(360.);
        for i in 0..=steps as usize {
            let elevation = (o.min_deg + i as f64 * o.step_deg).min(o.max_deg);
            launches.push(Launch::new(bearing, elevation));
        }
    }
    Ok(launches)
}

fn route_label(class: PathClass, km: f64, az_deg: f64) -> String {
    let kind = match class {
        PathClass::GreatCircle => "Great-circle",
        PathClass::OffGreatCircle => "Non-great-circle",
        PathClass::Indeterminate => return format!("Unclassified · az {az_deg:.2}°"),
    };
    let side = super::cross_track_side(km).map_or_else(String::new, |s| format!(" {s}"));
    format!(
        "{kind} · az {az_deg:.2}° · peak cross-track {:.2} km{side}",
        km.abs()
    )
}

// Use the ground projection so a high-altitude sample has the same
// signed offset as the surface point directly underneath it.
fn cross_track_km(normal: Vec3, p: Vec3) -> f64 {
    EARTH * (normal.dot(p) / p.norm()).clamp(-1., 1.).asin()
}

pub(super) struct Plot {
    volume: bool,
    normal: Vec3,
    max_km: f64,
    pub(super) rays: Vec<Ray>,
    remaining: usize,
}

impl Plot {
    pub(super) fn new(section: Section, tx: hf_raytracers::Geo, volume: bool) -> Self {
        Self {
            volume,
            normal: tx.ecef(0.).unit().cross(tx.direction(section.az_deg, 0.)).unit(),
            max_km: section.max_km,
            rays: vec![],
            // Reserve room for the fan, drawing buffers and saved plot.
            remaining: hf_raytracers::BatchResources::current()
                .rows(8 * std::mem::size_of::<RayPoint>()),
        }
    }

    fn endpoint(
        &mut self,
        engine: &Engine<'_>,
        o: &Options,
        tx: &Station,
        rx: &Station,
        ctl: &Control,
        profile: &Profile,
    ) -> Result<String, String> {
        let distance = tx.at.distance(rx.at);
        if distance < 1e-4 || (distance - PI * EARTH).abs() < 1e-4 {
            return Err("Choose a distinct endpoint away from the exact antipode.".into());
        }
        let long_path = self.max_km > PI * EARTH;
        let volume = self.volume;
        let search = Search {
            max_seeds: o.max_seeds,
            elevation_deg: Some([o.search_min_deg, o.search_max_deg]),
            step_deg: o.search_step_deg,
            miss_km: o.miss_km,
            long_path,
            // In 2D the section itself constrains every launch. Ignore any
            // hidden 3D filters left over after editing the path type.
            off_gc: if volume { o.off_gc } else { Default::default() },
        };
        let strict = search.off_gc.policy == hf_raytracers::PathPolicy::OffGreatCircleOnly;
        let arc_name = if long_path { "long" } else { "short" };
        let route_summary = |off: usize, rays: usize| {
            if volume {
                format!(" · 3D {arc_name} arc · {off} of {rays} rays non-great-circle")
            } else {
                String::new()
            }
        };
        let route_hint = if strict {
            format!(
                " The {arc_name} arc requires at least {} km of cross-track displacement. Try Great-Circle or Non-GC or widen the bearing search.",
                search.off_gc.threshold_km
            )
        } else {
            String::new()
        };
        let service = service(o, Some(rx));
        if o.method != Method::J {
            // connect_station includes both arcs when long_path is true.
            // Reserve all 3D search seeds for the displayed long arc, then
            // apply B's terrain because the batch API takes positions only.
            let tracing = profile.raytrace();
            let routes = if volume && long_path {
                let mut routes = engine
                    .connect_arc_batch(tx, &[rx.at], search, ctl)
                    .map_err(|e| e.to_string())?
                    .remove(0);
                let before = routes.paths.len();
                routes.paths.retain(|p| rx.clears_terrain(p.hit.arrival));
                routes.arcs[1].terrain_blocked += before - routes.paths.len();
                routes
            } else {
                engine
                    .connect_station(tx, rx, search, ctl)
                    .map_err(|e| e.to_string())?
            };
            drop(tracing);
            check_cancelled(ctl)?;
            let mut count = 0;
            let mut off = 0;
            let mut strongest = None;
            for path in routes.paths.iter().filter(|p| p.long_path == long_path) {
                count += 1;
                off += usize::from(path.deviation.class == PathClass::OffGreatCircle);
                let dbm1 = path.hit.dbm1(tx, Some(rx), o.mhz);
                let metrics = landing(&path.hit, tx, dbm1, &service, o.mhz);
                if let Some(dbm) = metrics.signal_dbm {
                    strongest = Some(strongest.map_or(dbm, |best| dbm.max(best)));
                }
                let kind = if path.stationary_seed {
                    "Stationary path"
                } else {
                    "Homed path"
                };
                let signal = received(&service, metrics.signal_dbm);
                self.connection(
                    path,
                    &format!("{kind} {count} · RX {signal}"),
                    metrics,
                )?;
            }
            if count == 0 {
                let kind = if o.method == Method::F {
                    "stationary"
                } else {
                    "homed"
                };
                let arc = routes.arcs[usize::from(long_path)];
                let advice = match arc.range_km {
                    _ if arc.terrain_blocked > 0 => {
                        "Station terrain blocked the verified arrivals.".to_owned()
                    }
                    _ if volume && strict => "No arrival met the non-great-circle filter and endpoint tolerance.".to_owned(),
                    _ if volume => format!(
                        "No 3D arrival was verified on the {arc_name} arc. Try more hops, a finer search or a different frequency."
                    ),
                    _ if o.method == Method::F => {
                        "Try a different frequency or hop limit.".to_owned()
                    }
                    None => "No sampled ray returned to ground. Try widening the elevation range, reducing the elevation increment or lowering the frequency.".to_owned(),
                    Some((min, _)) if min > self.max_km + search.miss_km => format!(
                        "The shortest sampled return was {min:.1} km, beyond the {:.1} km target. Try a lower frequency.",
                        self.max_km
                    ),
                    Some((_, max)) if max < self.max_km - search.miss_km => format!(
                        "The longest sampled return was {max:.1} km, short of the {:.1} km target. Try more hops or a different frequency.",
                        self.max_km
                    ),
                    Some(_) => format!(
                        "No arrival was verified within {} km. Try a wider elevation range or a smaller elevation increment.",
                        search.miss_km
                    ),
                };
                let limit = if routes.limited {
                    " The search was incomplete."
                } else {
                    ""
                };
                return Err(format!(
                    "No {kind} path reached the endpoint. {advice}{route_hint}{limit}"
                ));
            }
            let note = if routes.limited {
                " · search limited"
            } else {
                ""
            };
            return Ok(format!(
                "Verified paths {count} · strongest RX {} · seeds {}{}{note}",
                received(&service, strongest),
                routes.seeds,
                route_summary(off, count)
            ));
        }

        let tracing = profile.raytrace();
        let (folds, limited) = if volume {
            engine.diffraction_arc(tx, rx, &service, o.width_km, search, ctl)
        } else {
            engine
                .diffraction(tx, rx, &service, o.width_km, search, ctl)
                .map(|pairs| (pairs, false))
        }
        .map_err(|e| e.to_string())?;
        drop(tracing);
        check_cancelled(ctl)?;
        let mut count = 0;
        let mut off = 0;
        let mut strongest = None;
        for pair in folds.iter().filter(|p| p.lower.long_path == long_path) {
            count += 1;
            for path in [&pair.lower, &pair.upper] {
                off += usize::from(path.deviation.class == PathClass::OffGreatCircle);
            }
            let mean = |p: &Connection| landing(&p.hit, tx, Some(pair.mean_dbm1), &service, o.mhz);
            let low = mean(&pair.lower);
            if let Some(dbm) = low.signal_dbm {
                strongest = Some(strongest.map_or(dbm, |best| dbm.max(best)));
            }
            let label = format!(
                "Airy pair {count} · mean RX {} · fold offset {:.2} km",
                received(&service, low.signal_dbm),
                pair.reference_offset_km
            );
            self.connection(&pair.lower, &format!("{label} · low"), low)?;
            self.connection(
                &pair.upper,
                &format!("{label} · high"),
                mean(&pair.upper),
            )?;
        }
        if count == 0 {
            if volume {
                let limit = if limited {
                    " The search was incomplete."
                } else {
                    ""
                };
                return Err(format!("No isolated fold found on the 3D {arc_name} arc. J needs two verified rays near a skip edge, both meeting the route and terrain filters.{route_hint}{limit}"));
            }
            return Err("No isolated fold found. J needs two verified rays near a skip edge. Try a different endpoint, frequency or finer search.".into());
        }
        Ok(format!(
            "Airy pairs {count} · strongest mean RX {}{}{}",
            received(&service, strongest),
            route_summary(off, 2 * count),
            if limited { " · search limited" } else { "" }
        ))
    }

    fn connection(
        &mut self,
        path: &Connection,
        name: &str,
        metrics: RayMetrics,
    ) -> Result<(), String> {
        let h = &path.hit;
        let gains = pattern_gains(&metrics);
        let route = if self.volume {
            path.deviation
                .peak_km
                .map(|km| route_label(path.deviation.class, km, h.launch.az_deg))
        } else {
            None
        };
        let mut start = 0.;
        for (i, leg) in h.legs.iter().enumerate() {
            let mut label = format!(
                "{name}{gains} · {:.2}° · hop {}/{} · {:.2} ms · miss {:.2} m",
                h.launch.el_deg,
                i + 1,
                h.hops,
                h.delay_ms(),
                path.miss_km * 1000.
            );
            if let Some(route) = &route {
                label.push_str(" · ");
                label.push_str(route);
            }
            let mode = h.history[i];
            if mode != Mode::Scalar {
                label.push_str(&format!(" · {:?}", h.history));
            }
            start = self.leg(
                leg,
                start,
                mode,
                &label,
                RayMetrics {
                    hop: i + 1,
                    arrival_miss_km: self.volume.then_some(path.miss_km),
                    off_circle: Some(self.volume && path.deviation.class == PathClass::OffGreatCircle),
                    ..metrics
                },
            )?;
        }
        Ok(())
    }

    /// Unwrap signed angular increments along the selected great circle.
    /// An unsigned distance from A folds long paths back at the antipode.
    fn leg(
        &mut self,
        leg: &Leg,
        km: f64,
        mode: Mode,
        label: &str,
        metrics: RayMetrics,
    ) -> Result<f64, String> {
        self.project(&leg.path, km, mode, label, metrics)
    }

    /// Apply identical signed projection and endpoint clipping to stored and live paths.
    pub(super) fn project(
        &mut self,
        path: &[Vec3],
        mut km: f64,
        mode: Mode,
        label: &str,
        metrics: RayMetrics,
    ) -> Result<f64, String> {
        const EPS: f64 = 1e-7;
        let mut points = vec![];
        let save = |points: &mut Vec<_>, rays: &mut Vec<Ray>| {
            if points.len() >= 2 {
                rays.push(Ray {
                    ionosphere: None,
                    mode,
                    metrics,
                    label: label.to_owned(),
                    points: std::mem::take(points),
                });
            }
        };
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let x = km;
            // Measure the signed angle between the projections onto the
            // section plane. A 3D ground track can be longer than its
            // along-slice distance, even when it lands precisely at B.
            let along = a.dot(b) - self.normal.dot(a) * self.normal.dot(b);
            km += EARTH * self.normal.dot(a.cross(b)).atan2(along);
            if !km.is_finite() || !a.finite() || !b.finite() {
                return Err("The raytracer returned invalid coordinates.".into());
            }
            if x.max(km) < -EPS || x.min(km) > self.max_km + EPS {
                continue;
            }
            // Interpolate where an edge cuts through a segment. Split at
            // exits instead of drawing artificial lines along the boundary.
            let sample = |p: Vec3| {
                let cross = if self.volume {
                    cross_track_km(self.normal, p)
                } else {
                    0.
                };
                (p.norm(), cross)
            };
            let clip = |t: f64, p: Vec3| {
                let s = t.clamp(0., self.max_km);
                let (radius, cross_km) = if (s - t).abs() <= EPS {
                    sample(p)
                } else {
                    let f = (s - x) / (km - x);
                    let (ra, ca) = sample(a);
                    let (rb, cb) = sample(b);
                    (ra + f * (rb - ra), ca + f * (cb - ca))
                };
                RayPoint {
                    distance_km: s,
                    height_km: (radius - EARTH).max(0.),
                    cross_km,
                }
            };
            self.remaining = self
                .remaining
                .checked_sub(if points.is_empty() { 2 } else { 1 })
                .ok_or("Too many ray samples. Reduce hops or increase the elevation interval.")?;
            if points.is_empty() {
                points.push(clip(x, a));
            }
            points.push(clip(km, b));
            if km < -EPS || km > self.max_km + EPS {
                save(&mut points, &mut self.rays);
            }
        }
        save(&mut points, &mut self.rays);
        Ok(km)
    }
}

#[cfg(test)]
mod tests {
    use super::super::RunMode;
    use super::*;
    use crate::geo::LatLon;
    use hf_raytracers::{Chapman, Geo};

    fn trace(o: Options, km: f64) -> Result<Output, String> {
        let at = Geo::new(0., 175.);
        run(
            Section {
                center: LatLon::new(at.lat, at.lon),
                az_deg: 90.,
                max_km: km,
            },
            &o,
            &Chapman::default(),
            &Station::at(at),
            &Station::at(at.destination(90., km)),
            &Control::default(),
        )
    }

    #[test]
    fn fan_azimuths_straddle_north_include_edges_and_preserve_elevations() {
        let mut o = Options { min_deg: 10., max_deg: 15., step_deg: 5., ..Options::default() };
        o.fan_azimuths.half_deg = 2.5;
        assert_eq!(launches(359., &o).unwrap().len(), 2); // great-circle only
        o.off_gc.policy = hf_raytracers::PathPolicy::Automatic;
        let fan = launches(359., &o).unwrap();
        let azimuths = [356.5, 357., 358., 359., 0., 1., 1.5];
        assert_eq!(fan.len(), azimuths.len() * 2);
        for (pair, az) in fan.chunks_exact(2).zip(azimuths) {
            assert_eq!((pair[0].az_deg, pair[1].az_deg), (az, az));
            assert_eq!((pair[0].el_deg, pair[1].el_deg), (10., 15.));
        }
        o.fan_azimuths.step_deg = 3.;
        assert_eq!(launches(359., &o).unwrap().len(), 6);
        o.fan_azimuths.half_deg = 0.;
        assert_eq!(launches(359., &o).unwrap().len(), 2);
        o.fan_azimuths.step_deg = 0.;
        assert!(launches(359., &o).is_err());
    }

    #[test]
    fn volume_fan_keeps_the_reference_plane_and_real_launch_bearings() {
        let mut o = Options { min_deg: 12., max_deg: 12., max_hops: 1, ..Options::default() };
        o.off_gc.policy = hf_raytracers::PathPolicy::Automatic;
        o.fan_azimuths.half_deg = 4.;
        o.fan_azimuths.step_deg = 4.;
        let result = trace(o, 5000.).unwrap();
        for (az, sign) in [(86., 1.), (94., -1.)] {
            assert!(result.rays.iter().any(|r| {
                r.metrics.launch_az_deg == Some(az)
                    && r.points.iter().any(|p| p.cross_km * sign > 10.)
            }));
        }
        assert!(result.rays.iter().any(|r| r.metrics.launch_az_deg == Some(90.)));
    }

    #[test]
    fn default_slice_and_radial_g_homing_report_their_backend() {
        let fan = trace(Options::default(), 5000.).unwrap();
        assert!(fan.summary.contains("CPU tracing") || fan.summary.contains("GPU-assisted fan"));
        let home = trace(
            Options {
                method: Method::G,
                mode: RunMode::Homing,
                ..Options::default()
            },
            1700.,
        )
        .unwrap();
        // G supports the GPU spherical integrator as well as CPU tracing.
        let cpu = home.summary.contains("CPU tracing");
        let gpu = home.summary.contains("GPU-assisted search and paths");
        assert!(cpu ^ gpu, "{}", home.summary);
        if super::super::ray_backend() == hf_raytracers::Backend::Cpu {
            assert!(cpu);
        }
    }

    #[test]
    #[ignore = "requires a physical compute adapter"]
    fn gpu_default_volume_fan_keeps_plotted_points() {
        for volume in [false, true] {
            for method in [Method::C, Method::D, Method::E, Method::I, Method::K] {
                let mut options = Options {
                    method,
                    ..Options::default()
                };
                if volume {
                    options.off_gc.policy = hf_raytracers::PathPolicy::Automatic;
                }
                let fan = trace(options, 5000.).unwrap();
                eprintln!("{method:?} {}", fan.summary);
                assert!(fan.summary.contains("GPU-assisted fan"), "{}", fan.summary);
                assert!(!fan.rays.is_empty());
                assert!(fan.rays.iter().all(|r| r.points.len() >= 2));
            }
        }
    }

    #[test]
    #[ignore = "requires a physical compute adapter"]
    fn gpu_plotted_k_fan_and_section_homing() {
        let fan = trace(
            Options {
                method: Method::K,
                ..Options::default()
            },
            5000.,
        )
        .unwrap();
        eprintln!("K {}", fan.summary);
        assert!(fan.summary.contains("GPU-assisted fan"), "{}", fan.summary);
        assert!(fan.rays.iter().all(|r| r.points.len() >= 2));
        for method in [Method::C, Method::F, Method::J] {
            let result = trace(
                Options {
                    method,
                    mode: RunMode::Homing,
                    max_hops: 1,
                    ..Options::default()
                },
                1238.18115646,
            )
            .unwrap();
            eprintln!("{method:?} {}", result.summary);
            assert!(
                result.summary.contains(if method == Method::J {
                    "GPU-assisted search, CPU-verified paths"
                } else {
                    "GPU-assisted search and paths"
                }),
                "{method:?}: {}",
                result.summary
            );
        }
    }

    #[test]
    fn all_methods_return_section_paths() {
        for method in Method::ALL {
            // One known low/high pair near the Chapman skip edge.
            let endpoint = matches!(method, Method::F | Method::J);
            let km = if endpoint { 1238.18115646 } else { 5000. };
            let result = trace(
                Options {
                    method,
                    max_hops: if endpoint { 1 } else { 2 },
                    min_deg: 12.,
                    max_deg: 12.,
                    step_deg: 1.,
                    branch_floor: 0.,
                    ..Options::default()
                },
                km,
            )
            .unwrap_or_else(|e| panic!("{method:?}: {e}"));
            let expected = match method {
                m if m.splits_modes(Geometry::Section) && m != Method::I => 4,
                Method::I => 6,
                _ => 2,
            };
            assert_eq!(result.rays.len(), expected, "{method:?}");
            for ray in result.rays {
                assert!(ray
                    .points
                    .iter()
                    .all(|p| (0.0..=km).contains(&p.distance_km)
                        && p.height_km >= 0.
                        && p.cross_km == 0.));
                assert!(ray.points.iter().any(|p| p.height_km > 100.));
                if endpoint {
                    assert!((ray.points.last().unwrap().distance_km - km).abs() <= 0.5);
                }
            }
            if method == Method::J {
                assert!(result.summary.contains("Airy"));
            }
        }
    }

    #[test]
    fn homing_recovers_verified_paths_and_polarization_for_all_methods() {
        // This reference endpoint supports both an Airy pair and O/X returns.
        let km = 1238.18115646;
        for method in Method::ALL {
            let result = trace(
                Options {
                    method,
                    mode: RunMode::Homing,
                    max_hops: 1,
                    // Fan controls must not constrain the endpoint search.
                    min_deg: 85.,
                    max_deg: 85.,
                    step_deg: 20.,
                    ..Options::default()
                },
                km,
            )
            .unwrap_or_else(|e| panic!("{method:?}: {e}"));
            assert!(!result.rays.is_empty());
            for ray in &result.rays {
                let end = ray.points.last().unwrap().distance_km;
                assert!((end - km).abs() <= 0.5, "{method:?}");
                assert!(ray.label.contains("miss") && ray.label.contains(" dBm"));
                let metrics = ray.metrics;
                assert_eq!(metrics.hop, 1);
                assert!(metrics.elevation_deg > 0.);
                assert!(metrics.absorption_db.is_some_and(f64::is_finite));
                assert!(metrics.delay_ms.is_some_and(|delay| delay > 0.));
                // The default transmitter emits 100 W (50 dBm).
                assert!(
                    (metrics.signal_dbm.unwrap() + metrics.loss_db.unwrap() - 50.).abs() < 1e-9
                );
            }
            if method.splits_modes(Geometry::Section) {
                assert!(result.rays.iter().any(|r| r.mode == Mode::O));
                assert!(result.rays.iter().any(|r| r.mode == Mode::X));
            }
        }
    }

    #[test]
    fn watts_scale_fan_homed_and_airy_signals_without_moving_rays() {
        for (method, mode) in [
            (Method::C, RunMode::Fan),
            (Method::C, RunMode::Homing),
            (Method::J, RunMode::Homing),
        ] {
            let run_at = |power_w| {
                trace(
                    Options {
                        method,
                        mode,
                        power_w,
                        max_hops: 1,
                        min_deg: 12.,
                        max_deg: 12.,
                        ..Options::default()
                    },
                    1238.18115646,
                )
                .unwrap()
            };
            let dbm = |output: &Output| {
                let (before, _) = output.rays[0].label.split_once(" dBm").unwrap();
                before
                    .split_whitespace()
                    .last()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            let one = run_at(1.);
            let high = run_at(100.);
            let zero = run_at(0.);
            assert!((dbm(&high) - dbm(&one) - 20.).abs() < 1e-6);
            assert!(zero.rays[0].label.contains("silent"));
            let reference = one.rays[0].metrics;
            let loud = high.rays[0].metrics;
            let silent = zero.rays[0].metrics;
            assert!((loud.signal_dbm.unwrap() - reference.signal_dbm.unwrap() - 20.).abs() < 1e-9);
            assert_eq!(silent.signal_dbm, None);
            assert!(reference.loss_db.is_some());
            assert_eq!(reference.loss_db, loud.loss_db);
            assert_eq!(reference.loss_db, silent.loss_db);
            if method == Method::J {
                assert_eq!(reference.signal_dbm, one.rays[1].metrics.signal_dbm);
                assert_eq!(reference.loss_db, one.rays[1].metrics.loss_db);
            }
            assert_eq!(one.rays[0].points, high.rays[0].points);
            assert_eq!(one.rays[0].points, zero.rays[0].points);
        }
    }

    #[test]
    fn fan_metrics_accumulate_to_each_landing() {
        let result = trace(
            Options {
                min_deg: 12.,
                max_deg: 12.,
                max_hops: 2,
                ..Options::default()
            },
            5000.,
        )
        .unwrap();
        let first = result.rays[0].metrics;
        let second = result.rays[1].metrics;
        assert_eq!((first.hop, second.hop), (1, 2));
        assert_eq!((first.elevation_deg, second.elevation_deg), (12., 12.));
        assert!(second.delay_ms.unwrap() > first.delay_ms.unwrap());
        assert!(second.absorption_db.unwrap() > first.absorption_db.unwrap());
        assert!(second.loss_db.unwrap() > first.loss_db.unwrap());
        assert!(second.signal_dbm.unwrap() < first.signal_dbm.unwrap());
    }

    #[test]
    fn homing_finds_a_narrow_return_before_escape_and_respects_the_receiver_horizon() {
        let tx = Station::at(Geo::new(0., 175.));
        // The coarse fan turns short at 2.5° and escapes at 3.5°.
        // A one-hop return near 3.35° reaches this receiver.
        let section = Section {
            center: LatLon::new(tx.at.lat, tx.at.lon),
            az_deg: 90.,
            max_km: 4598.87,
        };
        let mut rx = Station::at(tx.at.destination(section.az_deg, section.max_km));
        let o = Options {
            method: Method::G,
            mode: RunMode::Homing,
            max_hops: 1,
            ..Options::default()
        };
        let field = Chapman {
            fo_mhz: 4.19,
            ..Chapman::default()
        };
        let solve = |rx: &Station| run(section, &o, &field, &tx, rx, &Control::default());
        let found = solve(&rx).unwrap();
        assert!(found.rays.iter().any(|r| {
            let end = r.points.last().unwrap();
            (end.distance_km - section.max_km).abs() <= o.miss_km && end.height_km < 0.1
        }));
        rx.horizon = Some(vec![10.0; 4].into());
        assert!(solve(&rx).err().unwrap().contains("terrain blocked"));
    }

    #[test]
    fn homing_explains_overshoot_and_no_ground_returns() {
        let options = Options {
            method: Method::G,
            mode: RunMode::Homing,
            max_hops: 1,
            ..Options::default()
        };
        let overshoot = trace(options.clone(), 500.).err().unwrap();
        assert!(
            overshoot.contains("beyond the 500.0 km target"),
            "{overshoot}"
        );
        let empty = trace(
            Options {
                mhz: 50.,
                ..options
            },
            1700.,
        )
        .err()
        .unwrap();
        assert!(empty.contains("No sampled ray returned"), "{empty}");
    }

    #[test]
    fn homing_keeps_only_the_selected_arc_and_never_falls_back_to_a_fan() {
        let options = Options {
            method: Method::G,
            mode: RunMode::Homing,
            ..Options::default()
        };
        // A short-arc hit exists here, but the long arc needs more hops.
        let km = 2. * PI * EARTH - 1700.;
        let error = trace(options.clone(), km).err().unwrap();
        assert!(
            error.contains("No homed path") && error.contains("short of"),
            "{error}"
        );
        let long = trace(
            Options {
                max_hops: 10,
                ..options
            },
            22500.,
        )
        .unwrap();
        assert!(long
            .rays
            .iter()
            .any(|r| r.points.last().unwrap().distance_km > 22499.));
        assert!(long
            .rays
            .iter()
            .all(|r| r.points.last().unwrap().distance_km > r.points[0].distance_km));
        // A homed leg shares the complete transfer to B with its siblings.
        let first = long.rays[0].metrics;
        let second = long.rays[1].metrics;
        assert_eq!((first.hop, second.hop), (1, 2));
        assert_eq!(first.signal_dbm, second.signal_dbm);
        assert_eq!(first.loss_db, second.loss_db);
        assert_eq!(first.absorption_db, second.absorption_db);
        assert_eq!(first.delay_ms, second.delay_ms);
    }

    #[test]
    fn volume_arrival_is_measured_before_clipping_and_survives_serialization() {
        let mut o = Options {
            method: Method::C,
            min_deg: 12.,
            max_deg: 12.,
            max_hops: 1,
            ..Options::default()
        };
        o.off_gc.policy = hf_raytracers::PathPolicy::Automatic;
        let full = trace(o.clone(), 5000.).unwrap();
        let distance = full.rays[0].points.last().unwrap().distance_km;
        let clipped = trace(o, 500.).unwrap();
        let ray = &clipped.rays[0];
        assert_eq!(ray.points.last().unwrap().distance_km, 500.);
        let restored: Ray = serde_json::from_slice(&serde_json::to_vec(ray).unwrap()).unwrap();
        let miss = restored.metrics.arrival_miss_km.unwrap();
        assert!(miss > 100.);
        assert!((miss - (distance - 500.)).abs() < 0.001);
    }

    #[test]
    fn clips_overshooting_hop_and_preserves_escape() {
        let result = trace(
            Options {
                min_deg: 12.,
                max_deg: 85.,
                step_deg: 73.,
                max_hops: 1,
                ..Options::default()
            },
            500.,
        )
        .unwrap();
        assert_eq!(result.rays.len(), 2);
        assert_eq!(result.rays[0].points.last().unwrap().distance_km, 500.);
        assert!(result.rays[0].metrics.signal_dbm.is_some());
        assert!(result.rays[1].points.last().unwrap().height_km > 900.);
        let exit = result.rays[1].metrics;
        assert_eq!((exit.elevation_deg, exit.hop), (85., 1));
        assert!(exit.signal_dbm.is_none() && exit.loss_db.is_none());
        assert!(exit.absorption_db.is_none() && exit.delay_ms.is_none());
        assert!(result.summary.contains("escaped"));
    }

    #[test]
    fn projection_measures_along_the_slice_even_far_out_of_plane() {
        let mut plot = Plot {
            volume: true,
            normal: Vec3(0., 0., 1.),
            max_km: 25000.,
            rays: vec![],
            remaining: 100,
        };
        // An equatorial slice beginning near the date line. The middle
        // samples are 20° off plane, and the last one is past the antipode.
        let mut leg = Leg::default();
        let coords = [(0_f64, 0_f64), (20., 45.), (-20., 120.), (0., 200.)];
        leg.path = coords
            .into_iter()
            .map(|(lat, d)| Geo::new(lat, 175. + d).ecef(200.))
            .collect();
        plot.leg(&leg, 0., Mode::Scalar, "3D", RayMetrics::default())
            .unwrap();
        assert_eq!(plot.rays.len(), 1);
        for (p, (lat, angle)) in plot.rays[0].points.iter().zip(coords) {
            assert!((p.distance_km - EARTH * angle.to_radians()).abs() < 1e-7);
            assert!((p.height_km - 200.).abs() < 1e-7);
            assert!((p.cross_km - EARTH * lat.to_radians()).abs() < 1e-7);
        }
    }

    #[test]
    fn clipped_endpoints_interpolate_both_height_and_signed_offset() {
        let mut plot = Plot {
            volume: true,
            normal: Vec3(0., 0., 1.),
            max_km: 1000.,
            rays: vec![],
            remaining: 2,
        };
        // A single segment spans both ends of the slice. One quarter of
        // the segment lies outside each end and it crosses the slice halfway.
        let mut leg = Leg::default();
        leg.path = [-1_f64, 1.]
            .into_iter()
            .map(|s| {
                Geo::new(
                    (s * 20. / EARTH).to_degrees(),
                    (s * 1000. / EARTH).to_degrees(),
                )
                .ecef(200. + s * 100.)
            })
            .collect();
        plot.leg(&leg, -500., Mode::Scalar, "3D", RayMetrics::default())
            .unwrap();
        let points = &plot.rays[0].points;
        assert_eq!(points.len(), 2);
        for (p, (d, h, c)) in points.iter().zip([(0., 150., -10.), (1000., 250., 10.)]) {
            assert_eq!(p.distance_km, d);
            assert!((p.height_km - h).abs() < 1e-7);
            assert!((p.cross_km - c).abs() < 1e-7);
        }
    }

    #[test]
    fn unwraps_antipode_and_splits_at_boundaries() {
        let mut plot = Plot {
            volume: false,
            normal: Vec3(0., 0., 1.),
            max_km: 24000.,
            rays: vec![],
            remaining: 100,
        };
        let mut leg = Leg::default();
        leg.path = [0., 12000., 21000., 25000., 23000., 23000.]
            .into_iter()
            .enumerate()
            .map(|(i, x)| Geo::new(0., 175.).destination(90., x).ecef(i as f64 * 100.))
            .collect();
        let metrics = RayMetrics {
            hop: 3,
            ..RayMetrics::default()
        };
        plot.leg(&leg, 0., Mode::Scalar, "test", metrics).unwrap();
        assert_eq!(plot.rays.len(), 2);
        assert!(plot.rays.iter().all(|r| r.metrics.hop == 3));
        let end = plot.rays[0].points.last().unwrap();
        assert_eq!(end.distance_km, 24000.);
        assert!((end.height_km - 275.).abs() < 1e-6);
        let end = plot.rays[1].points.last().unwrap();
        assert!((end.distance_km - 23000.).abs() < 1e-6);
        assert!((end.height_km - 500.).abs() < 1e-6);
    }

    #[test]
    fn rejects_dense_launches_and_does_not_invent_folds() {
        assert!(launches(
            90.,
            &Options {
                step_deg: 0.01,
                ..Options::default()
            }
        )
        .is_err());
        let no_pair = trace(
            Options {
                method: Method::J,
                max_hops: 1,
                ..Options::default()
            },
            200.,
        );
        assert!(no_pair.err().unwrap().contains("No isolated fold"));
    }
}
