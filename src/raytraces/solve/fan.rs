//! A free fan has no fixed receiver. Its reference plane is the selected
//! slice bearing, including for rays that escape or cross the antipode.
use super::*;
use hf_raytracers::{PathPolicy, Trace};

struct Branch<'a> {
    leg: &'a Leg,
    hit: Option<&'a Hit>,
    parent: Option<usize>,
    // Signed peak on the complete route through this leg.
    peak: f64,
    // A later qualifying hop also needs its prefix drawn exactly once.
    continuation: Option<f64>,
    arrival_miss_km: Option<f64>,
    end_km: f64,
}

fn peak_cross_track(normal: Vec3, leg: &Leg, prior: f64) -> f64 {
    let mut peak = prior;
    for p in leg.path.iter().chain([&leg.apex, &leg.end]) {
        let km = cross_track_km(normal, *p);
        if km.abs() > peak.abs() {
            peak = km;
        }
    }
    peak
}

fn branches<'a>(trace: &'a Trace, normal: Vec3, o: &Options) -> Vec<Branch<'a>> {
    let mut legs: Vec<Branch<'a>> = Vec::with_capacity(trace.hits.len() + trace.exits.len());
    for hit in &trace.hits {
        let Some((last, prior)) = hit.legs.split_last() else {
            continue;
        };
        let parent = prior
            .last()
            .and_then(|leg| legs.iter().position(|b| std::ptr::eq(b.leg, leg.as_ref())));
        legs.push(Branch {
            leg: last,
            hit: Some(hit),
            parent,
            peak: 0.,
            continuation: None,
            arrival_miss_km: None,
            end_km: 0.,
        });
    }
    // Escaping legs have no mode history. Match the previous ground bounce.
    for exit in &trace.exits {
        let Some(&origin) = exit.path.first() else {
            continue;
        };
        let parent = legs
            .iter()
            .position(|b| b.hit.is_some() && (b.leg.end - origin).norm() < 1e-6);
        legs.push(Branch {
            leg: exit,
            hit: None,
            parent,
            peak: 0.,
            continuation: None,
            arrival_miss_km: None,
            end_km: 0.,
        });
    }
    if o.volume() {
        for i in 0..legs.len() {
            let prior = legs[i].parent.map_or(0., |j| legs[j].peak);
            legs[i].peak = peak_cross_track(normal, legs[i].leg, prior);
        }
        if o.off_gc.policy == PathPolicy::OffGreatCircleOnly {
            for i in (0..legs.len()).rev() {
                let Some(j) = legs[i].parent else { continue };
                let peak = legs[i].continuation.unwrap_or(legs[i].peak);
                if peak.abs() >= o.off_gc.threshold_km
                    && legs[j].continuation.is_none_or(|k| k.abs() < peak.abs())
                {
                    legs[j].continuation = Some(peak);
                }
            }
        }
    }
    legs
}

impl Plot {
    pub(super) fn fan(
        &mut self,
        engine: &Engine<'_>,
        o: &Options,
        tx: &Station,
        az: f64,
        ctl: &Control,
        profile: &Profile,
    ) -> Result<String, String> {
        let fan = launches(az, o)?;
        let service = service(o, None);
        let (mut returns, mut escaped, mut blocked, mut limited, mut failed) = (0, 0, 0, 0, 0);
        let (mut approximate, mut substituted, mut pruned) = (0, 0, 0);
        let mut filtered = 0;
        let target = tx.at.destination(az, self.max_km);
        let mut near_target=0;
        // Release full ECEF histories between batches, particularly for I's
        // polarization branches. Each hit contains every preceding leg.
        let batch_len = engine.launch_batch_size();
        for batch in fan.chunks(batch_len) {
            check_cancelled(ctl)?;
            let tracing = profile.raytrace();
            let survey = engine.survey(tx, batch, ctl).map_err(|e| e.to_string())?;
            drop(tracing);
            check_cancelled(ctl)?;
            for trace in &survey.traces {
                let mut legs = branches(trace, self.normal, o);
                // A split fan can have several returns that share an earlier
                // hop. Propagate only toward the launch, never to siblings.
                if self.volume {
                    for i in (0..legs.len()).rev() {
                        let (prior, rest) = legs.split_at_mut(i);
                        let b = &mut rest[0];
                        let Some(hit) = b.hit else { continue };
                        if o.off_gc.policy != PathPolicy::OffGreatCircleOnly
                            || b.peak.abs() >= o.off_gc.threshold_km
                        {
                            let miss = hit.at.distance(target);
                            b.arrival_miss_km = Some(b.arrival_miss_km.map_or(miss, |d| d.min(miss)));
                        }
                        if let (Some(j), Some(miss)) = (b.parent, b.arrival_miss_km) {
                            let parent = &mut prior[j].arrival_miss_km;
                            *parent = Some(parent.map_or(miss, |d| d.min(miss)));
                        }
                    }
                }
                for i in 0..legs.len() {
                    let (prior, rest) = legs.split_at_mut(i);
                    let b = &mut rest[0];
                    let class = if b.peak.abs() >= o.off_gc.threshold_km {
                        PathClass::OffGreatCircle
                    } else {
                        PathClass::GreatCircle
                    };
                    let prefix = !o.off_gc.policy.accepts(class);
                    if prefix && b.continuation.is_none() {
                        filtered += 1;
                        continue;
                    }
                    let parent = b.parent.map(|j| &prior[j]);
                    let start = parent.map_or(0., |p| p.end_km);
                    let el = trace.launch.el_deg;
                    let (mode, mut label, metrics) = if let Some(hit) = b.hit {
                        if !prefix && hit.at.distance(target) <= o.miss_km {
                            near_target+=1;
                        }
                        let mode = *hit.history.last().unwrap_or(&Mode::Scalar);
                        let mut label =
                            format!("{el:.2}° · hop {} · {:.2} ms", hit.hops, hit.delay_ms());
                        if mode != Mode::Scalar {
                            label.push_str(&format!(" · {:?}", hit.history));
                        }
                        if let Some(spread) = hit.spreading_km {
                            label.push_str(&format!(" · spreading {spread:.1} km"));
                        }
                        let metrics = landing(hit, tx, hit.dbm1(tx, None, o.mhz), &service, o.mhz);
                        let signal = received(&service, metrics.signal_dbm);
                        let distance = if self.volume {
                            "ground track"
                        } else {
                            "ground return at"
                        };
                        label.push_str(&format!(
                            " · {distance} {:.1} km · {signal}",
                            hit.surface_km
                        ));
                        label.push_str(&pattern_gains(&metrics));
                        (mode, label, metrics)
                    } else {
                        let hop = parent.and_then(|p| p.hit).map_or(1, |h| h.hops + 1);
                        let label = format!("{el:.2}° · hop {hop} · {:?}", b.leg.stop);
                        (
                            Mode::Scalar,
                            label,
                            RayMetrics {
                                takeoff_gain_dbi: pattern_gain(tx, trace.launch, None),
                                launch_az_deg: Some(trace.launch.az_deg),
                                escaped: b.leg.stop == Stop::Escape,
                                unreported_mode: true,
                                elevation_deg: el,
                                hop,
                                ..RayMetrics::default()
                            },
                        )
                    };
                    if self.volume {
                        label.push_str(" · ");
                        if prefix {
                            label.push_str("part of ");
                            label.push_str(&route_label(
                                PathClass::OffGreatCircle,
                                b.continuation.unwrap(),
                                trace.launch.az_deg,
                            ));
                        } else {
                            label.push_str(&route_label(class, b.peak, trace.launch.az_deg));
                        }
                    }
                    let mut metrics = metrics;
                    metrics.arrival_miss_km = b.arrival_miss_km;
                    metrics.off_circle = Some(self.volume && (prefix || class == PathClass::OffGreatCircle));
                    b.end_km = self.leg(b.leg, start, mode, &label, metrics)?;
                    returns += usize::from(
                        b.hit.is_some() && !prefix && (0.0..=self.max_km).contains(&b.end_km),
                    );
                    approximate += usize::from(b.leg.approximate);
                    substituted += usize::from(b.leg.substituted);
                }
                pruned += usize::from(trace.omitted_fraction > 0.);
                for stop in &trace.stops {
                    match stop {
                        Stop::Ground => (),
                        Stop::Escape => escaped += 1,
                        Stop::Terrain => blocked += 1,
                        Stop::Limit => limited += 1,
                        _ => failed += 1,
                    }
                }
            }
        }
        let mut summary = format!("Launches {} · returns in view {returns}", fan.len());
        if self.volume && o.fan_azimuths.half_deg > 0. {
            summary.push_str(&format!(
                " · azimuth {az:.2}° ±{}° · {}° step",
                o.fan_azimuths.half_deg, o.fan_azimuths.step_deg
            ));
        }
        summary.push_str(&format!(" · {near_target} ground returns within {} km of the target", o.miss_km));
        for (count, note) in [
            (filtered, "legs outside the route filter"),
            (escaped, "escaped"),
            (blocked, "terrain blocked"),
            (limited, "limited"),
            (failed, "failed"),
            (approximate, "approximate legs"),
            (substituted, "C fallback legs"),
            (pruned, "launches with pruned branches"),
        ] {
            if count != 0 {
                summary.push_str(&format!(" · {count} {note}"));
            }
        }
        if filtered > 0 && self.rays.is_empty() {
            summary.push_str(&format!(". No visible ray met the {} km cross-track threshold. Try Great-Circle or Non-GC or a smaller threshold.", o.off_gc.threshold_km));
        }
        Ok(summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use hf_raytracers::{Chapman, Geo};

    struct Tilt;
    impl Medium for Tilt {
        fn ne(&self, p: Vec3) -> f64 {
            Chapman::default().ne(p) * (1. + 2. * p.unit().2).max(0.)
        }
    }

    #[test]
    fn a_later_off_plane_hop_keeps_its_prefix_without_inventing_a_return() {
        let tx = Station::at(Geo::new(0., 175.));
        let section = Section {
            center: LatLon::new(0., 175.),
            az_deg: 90.,
            max_km: 9000.,
        };
        let rx = Station::at(tx.at.destination(90., section.max_km));
        let ctl = Control::default();
        let mut o = Options {
            // This test follows a single scalar branch across two hops.
            method: Method::C,
            min_deg: 12.,
            max_deg: 12.,
            max_hops: 2,
            ..Options::default()
        };
        o.off_gc.policy = PathPolicy::Automatic;
        let solve = |o: &Options, env: &dyn Medium| run(section, o, env, &tx, &rx, &ctl);
        let fan = solve(&o, &Tilt).unwrap();
        let survey = Engine::new(
            &Tilt,
            Settings {
                method: o.method,
                geometry: Geometry::Volume,
                paths: true,
                mhz: o.mhz,
                max_hops: o.max_hops,
                step_km: o.step_km,
                tolerance: o.tolerance,
                ..Settings::default()
            },
        )
        .unwrap()
        .survey(&tx, &[Launch::new(90., 12.)], &ctl)
        .unwrap();
        let routes = branches(&survey.traces[0], Vec3(0., 0., 1.), &o);
        assert_eq!(routes.len(), 2);
        let (first, last) = (routes[0].peak.abs(), routes[1].peak.abs());
        assert!(first > 0. && last > first);
        o.off_gc.threshold_km = (first + last) / 2.;
        o.off_gc.policy = PathPolicy::OffGreatCircleOnly;
        let filtered = solve(&o, &Tilt).unwrap();
        assert_eq!(filtered.rays.len(), 2);
        let miss = routes[1].hit.unwrap().at.distance(rx.at);
        assert!(filtered.rays.iter().all(|r| r.metrics.arrival_miss_km == Some(miss)));
        assert!(filtered.rays[0].label.contains("part of Non-great-circle"));
        assert!(filtered.rays[1].label.contains("Non-great-circle"));
        assert!(filtered.summary.contains("returns in view 1"));
        let bounce = filtered.rays[0].points.last().unwrap();
        let next = filtered.rays[1].points[0];
        assert_eq!(bounce.distance_km, next.distance_km);
        assert!((bounce.cross_km - next.cross_km).abs() < 1e-6);
        assert!((bounce.cross_km.abs() - first).abs() < 1e-6);
        for (a, b) in filtered.rays.iter().zip(&fan.rays) {
            assert_eq!(a.points, b.points);
        }
        let err = solve(&o, &Chapman::default()).err().unwrap();
        assert!(err.contains("cross-track threshold"), "{err}");
        o.off_gc.policy = PathPolicy::Automatic;
        let straight = solve(&o, &Chapman::default()).unwrap();
        assert!(straight
            .rays
            .iter()
            .all(|r| r.label.contains("Great-circle · az")));
    }
}
