use super::super::medium;
use super::metrics::Accum;
use super::radio::Radio;
use super::*;
use chrono::{DateTime, Utc};
use hf_raytracers::{Geo, Medium, Station};

fn check(ctl: &Control) -> Result<(), String> {
    if ctl.cancelled() {
        Err("Raytrace cancelled.".into())
    } else {
        Ok(())
    }
}

fn note(notes: &mut Vec<String>, s: String) {
    if !notes.contains(&s) {
        notes.push(s);
    }
}

fn receiver_noise(
    noise: &ReceiverNoise,
    time: DateTime<Utc>,
    mhz: f64,
    grid: &Grid,
    origin: Geo,
) -> Vec<f64> {
    (0..grid.columns * grid.ranges)
        .map(|i| {
            noise.figure_db(
                grid.point(origin, i / grid.ranges, i % grid.ranges),
                time,
                mhz,
            )
        })
        .collect()
}

fn stations(
    a: Geo,
    resources: &Resources,
    use_terrain: bool,
    ctl: &Control,
) -> Result<Vec<Station>, String> {
    let mut sites = vec![];
    for (_, height) in &resources.antennas {
        check(ctl)?;
        let mut site = Station::at(a);
        if let Some(t) = resources
            .terrain
            .as_ref()
            .filter(|t| use_terrain && !t.horizon_angle_deg.is_empty())
        {
            let adjusted;
            let profile = if (*height - t.height_agl_m).abs() < 1e-6 {
                t.as_ref()
            } else {
                adjusted = t.at_height(*height);
                &adjusted
            };
            site.horizon = Some(Arc::from(profile.horizon_angle_deg.as_slice()));
        }
        sites.push(site);
    }
    if sites.is_empty() {
        return Err("Missing station A.".into());
    }
    Ok(sites)
}

impl Request {
    #[cfg(test)]
    pub(super) fn compute(
        self,
        id: u64,
        resources: Resources,
        ctl: &Control,
        progress: &Mutex<Progress>,
    ) -> Result<Maps, String> {
        self.compute_shared(id, resources, ctl, progress, &mut Default::default())
    }

    pub(super) fn compute_shared(
        self,
        id: u64,
        resources: Resources,
        ctl: &Control,
        progress: &Mutex<Progress>,
        shared: &mut medium::SharedField,
    ) -> Result<Maps, String> {
        let profile = progress.lock().unwrap().profile.clone();
        let _worker = profile.worker();
        let settings = &self.settings;
        let o = &settings.options;
        let grid = settings.grid(self.radius_deg)?;
        let n = grid.columns * grid.ranges;
        let freqs = settings.frequencies()?;
        let best = settings.best_frequency();
        let methods = o.methods();
        let total = settings.pass_count(freqs.len());
        let mut paths = Vec::new();
        let mut done = 0;
        let update = |done, task| {
            let mut status = progress.lock().unwrap();
            status.done = status.index * total + done;
            status.total = status.jobs.max(1) * total;
            status.task = task;
        };
        update(done, "Preparing geographic electron density…".into());
        let r = &resources;
        let mut field = shared.get(|| medium::prepare_map(
            &self.input,
            &r.drivers,
            &r.env,
            r.ground.clone(),
            o.soil,
            settings.spacing_deg,
            ctl,
        ))?;
        if !o.ensemble {
            field.python = super::super::python::Session::start(
                o.method,
                settings.geometry,
                &field,
                &profile,
                ctl,
                r.drivers.time.timestamp(),
                o.max_hops,
            )?;
        }
        profile.phase(Phase::Sites);
        let time = r.drivers.time;
        let origin = Geo::new(self.center.lat, self.center.lon);
        let receivers = ReceiverNoise {
            profile: None,
            voa: r.noise.voa.clone(),
        };
        let sites = stations(origin, r, o.terrain, ctl)?;
        let has_terrain = sites[0].horizon.is_some();
        let mut names = vec![String::new(); sites.len()];
        let mut warnings = vec![field.provenance()];
        let sweep = settings.sweep_label();
        if settings.scanned() {
            let samples = freqs.iter().filter(|&&f| settings.is_sample(f)).count();
            let scope = if best {
                "Each cell uses its highest-SNR frequency for the link budget.".into()
            } else if samples < freqs.len() {
                format!(
                    "The fixed {} MHz carrier is tested separately and excluded from sweep statistics.",
                    crate::layers::fmt_deg(o.mhz)
                )
            } else {
                format!(
                    "The sweep includes the fixed {} MHz carrier.",
                    crate::layers::fmt_deg(o.mhz)
                )
            };
            warnings.push(format!("{sweep} · {samples} samples. {scope}"));
        } else {
            warnings.push(format!(
                "{sweep} · Fixed carrier at {} MHz.",
                crate::layers::fmt_deg(o.mhz)
            ));
        }
        if !grid.elevations.is_empty() {
            let refinement = if settings.refine {
                " · Gap refinement enabled"
            } else {
                ""
            };
            warnings.push(format!(
                "Ray density · {} launch bearings × {} elevations{refinement}",
                grid.bearings,
                grid.elevations.len()
            ));
        }
        if settings.geometry == Geometry::Volume && methods.contains(&Method::G) {
            warnings.push("G uses method C in a geographically varying 3D field.".into());
        }
        if !has_terrain {
            warnings.push("No station A horizon applied. Terrain blockage is unavailable.".into());
        }
        let mut results: Vec<_> = methods.iter().map(|&m| (m, Accum::new(n))).collect();
        let batch = hf_raytracers::FrequencyBatch::new(&field, profile.backend);
        // Budget each carrier's live cells, projection data and antenna patterns.
        let raster = n.saturating_mul(std::mem::size_of::<engine::Cell>() + 16);
        let patterns = sites
            .len()
            .saturating_mul(361 * 91 * std::mem::size_of::<f64>());
        let width =
            hf_raytracers::BatchResources::current().parallel_jobs(raster.saturating_add(patterns));
        for window in freqs.chunks(width) {
            profile.phase(Phase::Sites);
            let mut jobs = Vec::with_capacity(window.len());
            for &mhz in window {
                check(ctl)?;
                update(done, format!("Antenna patterns · {mhz} MHz"));
                let operating = best || mhz == o.mhz;
                let mut alternatives = vec![];
                let mut indices = vec![];
                for (i, ((endpoint, height), mut station)) in
                    r.antennas.iter().zip(sites.iter().cloned()).enumerate()
                {
                    if !operating && i > 0 {
                        break;
                    }
                    check(ctl)?;
                    match endpoint.apply(&mut station, mhz) {
                        Ok(name) => {
                            names[i] = format!("{name} · {height} m");
                            alternatives.push(station);
                            indices.push(i);
                        }
                        Err(e) if i == 0 => return Err(format!("Station A. {e}")),
                        Err(e) => note(
                            &mut warnings,
                            format!("Excluded an alternative antenna. {e}"),
                        ),
                    }
                }
                let noises = receiver_noise(&receivers, time, mhz, &grid, origin);
                let home_noise = r.noise.figure_db(origin, time, mhz);
                jobs.push((mhz, operating, alternatives, indices, noises, home_noise));
            }
            let solo =
                (window.len() == 1 && o.ensemble).then(|| hf_raytracers::Ensemble::new(&field));
            for (method, accum) in &mut results {
                check(ctl)?;
                if accum.failed.is_some() {
                    done += jobs.len();
                    continue;
                }
                let label = if window.len() == 1 {
                    format!("{} MHz", window[0])
                } else {
                    format!("{}–{} MHz", window[0], window[window.len() - 1])
                };
                update(
                    done,
                    format!(
                        "{} · {label} · Coverage",
                        super::super::ui::short_name(*method)
                    ),
                );
                let method = *method;
                profile.phase(Phase::Processing);
                let frames = batch.map(&jobs, |group, (mhz, operating, alternatives, _, _, _)| {
                    let compare = if *operating { &alternatives[..] } else { &[] };
                    let group = if window.len() > 1 {
                        Some(group)
                    } else {
                        solo.as_ref()
                    };
                    engine::trace_group(
                        &field,
                        settings,
                        method,
                        *mhz,
                        &grid,
                        &alternatives[0],
                        compare,
                        *operating,
                        ctl,
                        group,
                        &profile,
                    )
                });
                if let Some(session) = &field.python {
                    session.check()?;
                }
                profile.phase(Phase::Score);
                // Reduce strictly in frequency order for MUF/LUF intervals,
                // best-path ties and selection of a separate fixed carrier.
                for ((mhz, _, _, indices, noises, home_noise), result) in jobs.iter().zip(frames) {
                    check(ctl)?;
                    match result {
                        Ok(mut frame) => {
                            if let Some(archive) = frame.paths.take() {
                                paths.push(archive);
                            }
                            for cell in &mut frame.cells {
                                cell.antenna = cell.antenna.and_then(|i| indices.get(i).copied());
                            }
                            let radio = Radio::for_run(&field, *mhz, ctl, &profile)?;
                            if let Some(one) = accum.add(settings, &radio, frame, noises, *home_noise)? {
                                let mut single = settings.clone();
                                single.sweep = Sweep::Off;
                                single.options.mhz = *mhz;
                                single.options.plan = crate::raytraces::FrequencyPlan::Single;
                                let mut layers = one.finish(&single, has_terrain, &names);
                                for raster in &mut layers {
                                    raster.carrier_hz = Some((*mhz * 1e6).round() as u32);
                                }
                                accum.carriers.extend(layers);
                            }
                        }
                        Err(e) => {
                            accum.failed = Some(e);
                            break;
                        }
                    }
                }
                done += jobs.len();
            }
        }
        if freqs.len() > 1 {
            log::debug!(
                "Map sweep GPU submissions (total, mixed-frequency) {:?}",
                batch.submissions()
            );
        }
        check(ctl)?;
        if results.iter().all(|(_, a)| a.failed.is_some()) {
            return Err(results[0].1.failed.clone().unwrap());
        }
        profile.phase(Phase::Layers);
        update(done, "Building raster layers…".into());
        let mut outputs = vec![];
        for (m, accum) in results {
            let label = super::super::ui::short_name(m);
            if let Some(reason) = accum.failed {
                warnings.push(format!("{label} unavailable. {reason}"));
                continue;
            }
            if accum.incomplete {
                warnings.push(format!("{label} reached a search, propagation or branch limit. Some paths may be missing."));
            }
            if accum.extra_launches > 0 {
                warnings.push(format!(
                    "{label} · Adaptive sampling added {} launches across all passes.",
                    accum.extra_launches
                ));
            }
            if accum.gpu_unresolved > 0 || accum.gpu_retries > 0 {
                warnings.push(format!(
                    "{label} · {} GPU retries, {} unresolved legs including search probes.",
                    accum.gpu_retries, accum.gpu_unresolved
                ));
            }
            let mut gpu = Vec::new();
            for (batches, task) in [
                (accum.gpu_fan, "approximate fan tracing"),
                (
                    accum.gpu_homing,
                    if accum.gpu_connections > 0 {
                        "receiver search and traced paths"
                    } else {
                        "receiver search"
                    },
                ),
                (accum.gpu_radio, "signal calculations"),
            ] {
                if let Some(backend) = batches.label() {
                    gpu.push(format!("{task} ({backend})"));
                }
            }
            warnings.push(if let Some(session) = &field.python {
                let mut line = format!("{label} · {} tracing", session.device_label());
                if !gpu.is_empty() {
                    line.push_str(&format!(" · GPU used for {}", gpu.join(", ")))
                }
                line
            } else if gpu.is_empty() {
                format!("{label} · CPU only")
            } else {
                format!("{label} · GPU used for {}", gpu.join(", "))
            });
            profile.phase(Phase::Raster);
            let layers = accum.finish(settings, has_terrain, &names);
            profile.phase(Phase::Layers);
            if !layers
                .iter()
                .any(|r| r.metric == Metric::Snr && r.values.iter().any(|v| v.is_finite()))
            {
                warnings.push(format!(
                    "{label} found no usable arrival. Check the path, hop limit and search settings."
                ));
            }
            outputs.push((m, layers));
        }
        let geometry = if settings.geometry == Geometry::Volume {
            match settings.off_gc.policy {
                PathPolicy::GreatCircleOnly => "3D · great-circle",
                PathPolicy::OffGreatCircleOnly => "3D · non-great-circle",
                PathPolicy::Automatic => "3D · Great-Circle or Non-GC",
            }
        } else {
            "2.5D"
        };
        let path = if settings.long_path { "long" } else { "short" };
        let mode = if best {
            "Best frequency per cell".into()
        } else {
            format!("{} MHz", crate::layers::fmt_deg(o.mhz))
        };
        warnings.push(format!(
            "TX · {} · {} bearings × {} ranges · {}% target · {} dB required SNR",
            names[0], grid.columns, grid.ranges, o.ranges.target_pct, o.ranges.required_snr_db
        ));
        let caption = format!(
            "{geometry} · {path} · {mode} · {} W · {} UTC",
            o.power_w,
            time.format("%d %b %H:%M")
        );
        // Failed ensemble members have no corresponding exported method.
        paths.retain(|a| outputs.iter().any(|(m, _)| *m == a.method));
        Ok(Maps {
            elapsed: None,
            valid: None,
            method_ids: Vec::new(),
            path_samples: None,
            paths,
            id,
            center: self.center,
            radius_deg: self.radius_deg,
            settings: self.settings,
            caption,
            methods: outputs,
            warnings,
        })
    }
}
