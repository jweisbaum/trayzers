//! A single method and an ensemble use the same solver and layer pipeline.
use super::{ranges, solve, Layer, LayerId, Method, Options, Phase, Progress, Run, RunMode, Sites};
use chrono::{DateTime, Utc};
use hf_raytracers::{Geo, Medium, Station};
use rayon::prelude::*;
use std::sync::atomic::Ordering;

impl Options {
    pub(super) fn route_summary(&self) -> String {
        let route = self.route_label();
        if self.volume() {
            format!(
                "3D · {route} · {} km threshold",
                crate::layers::fmt_deg(self.off_gc.threshold_km)
            )
        } else {
            format!("2D · {route}")
        }
    }
}

impl Run {
    pub(super) fn solve(
        mut self,
        field: &dyn Medium,
        time: DateTime<Utc>,
        sites: Sites,
        progress: &Progress,
    ) -> Result<Self, String> {
        progress.profile.phase(Phase::Sites);
        let path = if self.from_b {
            self.section.reversed()
        } else {
            self.section
        };
        let mut a = Station::at(Geo::new(self.section.center.lat, self.section.center.lon));
        let mut b = Station::at(a.at.destination(self.section.az_deg, self.section.max_km));
        [a.horizon, b.horizon] = sites.horizons;
        let ctl = &progress.control;
        let options = &self.options;
        let scanning = options.mode() == RunMode::Ranges;
        let frequencies = if options.plan.multiple() {
            options.plan.samples(options)?
        } else if scanning {
            options.ranges.frequencies()?
        } else {
            vec![options.mhz]
        };
        let mut members: Vec<_> = options
            .methods()
            .iter()
            .map(|&method| {
                let mut o = options.for_method(method);
                if scanning {
                    o.mode = RunMode::Homing;
                    o.power_w = o.ranges.max_w;
                }
                (o, ranges::Sweep::default())
            })
            .collect();
        let mut solutions = Vec::with_capacity(members.len());
        // A slice can retain dense antenna grids and plots at both ends.
        // Bound that memory while letting different carriers share GPU waves.
        let batch = hf_raytracers::FrequencyBatch::new(field, progress.profile.backend);
        let from_b = self.from_b;
        // Two station gain grids, plot histories and the homing seed fan.
        let resources = hf_raytracers::BatchResources::current();
        let gains = 2 * 361 * 91 * std::mem::size_of::<f64>();
        let histories = options
            .max_seeds
            .saturating_mul(options.max_hops)
            .saturating_mul(2 * 256 * std::mem::size_of::<hf_raytracers::Vec3>());
        let width = resources.parallel_jobs(histories.saturating_add(gains));
        for window in frequencies.chunks(width) {
            progress.profile.phase(Phase::Sites);
            let mut jobs = Vec::with_capacity(window.len());
            for &mhz in window {
                if ctl.cancelled() {
                    return Err("Raytrace cancelled.".into());
                }
                let (mut a, mut b) = (a.clone(), b.clone());
                let a_name = sites.antennas[0]
                    .apply(&mut a, mhz)
                    .map_err(|e| format!("Station A. {e}"));
                if ctl.cancelled() {
                    return Err("Raytrace cancelled.".into());
                }
                let b_name = if options.ensemble || options.is_homing() {
                    sites.antennas[1]
                        .apply(&mut b, mhz)
                        .map_err(|e| format!("Station B. {e}"))
                } else {
                    Ok(String::new())
                };
                let (tx, rx, direction) = if from_b {
                    (b, a, "B → A")
                } else {
                    (a, b, "A → B")
                };
                let noise = if scanning {
                    sites.noise.figure_db(rx.at, time, mhz)
                } else {
                    0.
                };
                let fan = a_name
                    .as_ref()
                    .map(|a| format!("A {a} · isotropic receivers at each landing"))
                    .map_err(Clone::clone);
                let home =
                    a_name.and_then(|a| b_name.map(|b| format!("{direction} · A {a} · B {b}")));
                jobs.push((mhz, tx, rx, noise, fan, home));
            }
            progress.profile.phase(Phase::Processing);
            let solo = (window.len() == 1 && options.ensemble)
                .then(|| hf_raytracers::Ensemble::new(field));
            let solve_member = |(o, sweep): &mut (Options, ranges::Sweep)| {
                if ctl.cancelled() {
                    return None;
                }
                let outputs = batch.map(&jobs, |group, (mhz, tx, rx, _, fan, home)| {
                    if ctl.cancelled() {
                        return Err("Raytrace cancelled.".into());
                    }
                    let mut config = o.clone();
                    config.mhz = *mhz;
                    let group = if window.len() > 1 {
                        Some(group)
                    } else {
                        solo.as_ref()
                    };
                    let names = if config.is_homing() { home } else { fan };
                    let result = names.clone().and_then(|names| {
                        solve::run_group(path, &config, field, tx, rx, ctl, group, &progress.profile)
                            .map(|out| (out, names))
                    });
                    if !ctl.cancelled() {
                        progress.completed.fetch_add(1, Ordering::Relaxed);
                    }
                    result
                });
                if ctl.cancelled() {
                    return None;
                }
                for ((mhz, _, _, noise, _, _), result) in jobs.iter().zip(outputs) {
                    o.mhz = *mhz;
                    if scanning {
                        sweep.push(o, result, *noise);
                    } else if options.plan.multiple() {
                        sweep.retained.push((*mhz, result));
                    } else {
                        return Some(result.map(|(out, names)| (out, names, None)));
                    }
                }
                None
            };
            if window.len() == 1 && members.len() > 1 {
                let group_size = members.len().div_ceil(width);
                let layers: Vec<_> = members
                    .par_iter_mut()
                    .with_min_len(group_size)
                    .map(solve_member)
                    .collect();
                solutions.extend(layers.into_iter().flatten());
            } else {
                solutions.extend(members.iter_mut().filter_map(solve_member));
            }
            if ctl.cancelled() {
                return Err("Raytrace cancelled.".into());
            }
        }
        progress.profile.phase(Phase::Layers);
        if scanning {
            log::debug!(
                "Slice sweep GPU submissions (total, mixed-frequency) {:?}",
                batch.submissions()
            );
        }
        let mut carriers = Vec::new();
        for (o, sweep) in &mut members {
            for (mhz, result) in sweep.retained.drain(..) {
                carriers.push((o.method, mhz, result.map(|(out, names)| (out, names, None))));
            }
        }
        if scanning {
            solutions.extend(members.into_iter().map(|(_, sweep)| {
                sweep
                    .finish()
                    .map(|(out, names, report)| (out, names, Some(report)))
            }));
        }

        let provenance = field.provenance();
        let primary = options.methods().iter().zip(solutions).map(|(&m, s)| (m, options.mhz, s));
        for (index, (method, carrier, solution)) in primary.chain(carriers).enumerate() {
            let (mut output, antennas, report) = match solution {
                Ok(result) => result,
                Err(reason) => {
                    let reason = if !scanning && options.plan.multiple() {
                        format!("{carrier} MHz · {reason}")
                    } else { reason };
                    self.failures.push((method, reason));
                    continue;
                }
            };
            if self.from_b {
                // Keep the slice origin at A. Cross-track signs and hop
                // numbering stay relative to TX, just like the route label.
                for p in output.rays.iter_mut().flat_map(|r| &mut r.points) {
                    p.distance_km = self.section.max_km - p.distance_km;
                }
            }
            let (peak_km, cross_km) = output
                .rays
                .iter()
                .flat_map(|r| &r.points)
                .fold((0_f64, 0_f64), |(height, cross), p| {
                    (height.max(p.height_km), cross.max(p.cross_km.abs()))
                });
            let peak_cross_km = (options.volume()
                && output.rays.iter().any(|r| r.points.len() > 1))
            .then_some(cross_km);
            let id = self.id;
            let (mhz, watts) = match &report {
                Some(r) => (r.best().mhz, options.ranges.max_w),
                None if scanning => (carrier, options.ranges.max_w),
                None => (carrier, options.power_w),
            };
            let run_mode = options.for_method(method).mode();
            let mode = match run_mode {
                RunMode::Ranges => "Homing Ranges",
                RunMode::Homing => "Homing",
                RunMode::Fan => "Ray fan",
            };
            let tag = if report.is_some() {
                " ranges"
            } else if options.ensemble
                && !options.is_homing()
                && matches!(method, Method::F | Method::J)
            {
                " endpoint"
            } else {
                ""
            };
            let dimension = if options.volume() { " 3D" } else { "" };
            let name = options.named(format!(
                "{}{tag}{dimension} · {} MHz  #{id}",
                super::ui::short_name(method),
                mhz
            ));
            let hue = 0.52 + (id - 1) as f32 * 0.618_034 + index as f32 / Method::ALL.len() as f32;
            let color = egui::ecolor::Hsva::new(hue.fract(), 0.68, 1.0, 1.0).into();
            let route = options.route_summary();
            let mut details = format!(
                "{mode} · {} W · {:.1}° · {:.1} km · {} UTC\n{route}\n{antennas}\n{provenance}\n{}",
                crate::layers::fmt_deg(watts),
                path.az_deg,
                path.max_km,
                time.format("%Y-%m-%d %H:%M"),
                output.summary
            );
            if run_mode != RunMode::Fan {
                details.push_str(&format!(
                    "\nHoming elevations · {}°–{}° · {}° increment",
                    options.search_min_deg, options.search_max_deg, options.search_step_deg
                ));
            }
            if let Some(report) = &report {
                let noise = if sites.noise.profile.is_some() {
                    "station profile"
                } else {
                    "rural fallback"
                };
                details.push_str(&format!(
                    "\n{} frequencies · RX noise from {noise}",
                    report.samples.len()
                ));
            }
            self.layers.push(Layer {
                utc: Some(time.timestamp()),
                id: LayerId {
                    projected: false,
                    run: id,
                    method,
                    carrier_hz: options.plan.multiple().then(|| (mhz*1e6).round() as u32),
                },
                name,
                color,
                domain: Default::default(),
                rays: output.rays,
                peak_km,
                peak_cross_km,
                from_b: self.from_b,
                enabled: true,
                details,
                report,
            });
        }
        if self.layers.is_empty() {
            if self.failures.len() == 1 {
                return Err(self.failures.pop().unwrap().1);
            }
            return Err(format!(
                "No ensemble method returned a usable trace.\n{}",
                self.failure_details()
            ));
        }
        Ok(self)
    }

    pub(super) fn failure_details(&self) -> String {
        self.failures
            .iter()
            .map(|(m, reason)| format!("{m:?} · {reason}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
pub(super) mod tests;
