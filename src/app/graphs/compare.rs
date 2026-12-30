use super::{data::*, figure::*, schema::*};
use crate::geo::{self, EARTH_RADIUS_KM as R};
use std::collections::BTreeMap;

fn quantity(s: &Sample) -> (&str, &str) {
    match &s.meta.schema {
        Schema::Map { quantity, unit, .. } => (quantity, unit),
        Schema::Volume => ("Electron density", "el/m³"),
        _ => ("Error", "%"),
    }
}
fn shared_range(sets: &[(String, Vec<f64>)]) -> Result<[f64; 2], String> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in sets.iter().flat_map(|(_, values)| values) {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v)
        }
    }
    if !lo.is_finite() {
        return Err("No common valid samples for this comparison.".into());
    }
    if hi == lo {
        let step = lo.abs().max(1.) * 0.05;
        lo -= step;
        hi += step
    }
    Ok([lo, hi])
}
fn histogram(
    p: &mut Panel,
    label: &str,
    index: usize,
    values: &[f64],
    range: [f64; 2],
    bins: usize,
    bars: bool,
) {
    if values.is_empty() {
        return;
    }
    let step = (range[1] - range[0]) / bins as f64;
    let mut counts = vec![0u64; bins];
    for v in values {
        counts[(((v - range[0]) / step) as usize).min(bins - 1)] += 1
    }
    let mut pts = vec![];
    for (i, count) in counts.into_iter().enumerate() {
        let x = range[0] + step * i as f64;
        let y = count as f64 * 100. / values.len() as f64;
        if bars {
            pts.push(xy(x + step / 2., y))
        } else {
            pts.extend([xy(x, y), xy(x + step, y)])
        }
    }
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    p.add(
        &format!("{label} · n={} · mean {mean:.3}", values.len()),
        color(index),
        if bars { Mark::Bar(step) } else { Mark::Line },
        pts,
    )
}

pub fn percent(value: f64, reference: f64) -> Option<f64> {
    if reference == 0. {
        return None;
    }
    let d = (value - reference) / reference * 100.;
    d.is_finite().then_some(d)
}
fn map_panel(
    s: &Sample,
    f: &Field,
    reference: Option<&Field>,
    polar: bool,
) -> Result<Panel, String> {
    let (name, unit) = if reference.is_some() {
        ("Error", "%")
    } else {
        quantity(s)
    };
    let (nx, ny, extent) = if polar {
        let layout = f
            .polar()
            .ok_or("Polar coverage requires a transmitter site.")?;
        let r = layout.radius_deg.to_radians() * R;
        (460, 460, [-r, r, -r, r])
    } else if let Some(layout) = f.polar().filter(|p| p.radius_deg < 80.) {
        // A global half-degree preview can miss a regional run entirely.
        let rad = layout.radius_deg;
        let site = layout.center;
        let width = if site.lat.abs() + rad >= 90. {
            180.
        } else {
            (rad.to_radians().sin() / site.lat.to_radians().cos())
                .min(1.)
                .asin()
                .to_degrees()
        };
        (
            720,
            540,
            [
                site.lon - width,
                site.lon + width,
                (site.lat - rad).max(-90.),
                (site.lat + rad).min(90.),
            ],
        )
    } else {
        (720, 360, [-180., 180., -90., 90.])
    };
    let mut p = if polar {
        Panel::new(&s.meta.name, "East (km)", "North (km)")
    } else {
        Panel::new(&s.meta.name, "Longitude (°)", "Latitude (°)")
    };
    p.geo = true;
    if polar {
        p.polar = f.polar().map(|v| (v.center, extent[1]))
    }
    let sample = |i: usize| -> Option<f64> {
        let x = extent[0] + (extent[1] - extent[0]) * ((i % nx) as f64 + 0.5) / nx as f64;
        let y = extent[2] + (extent[3] - extent[2]) * ((i / nx) as f64 + 0.5) / ny as f64;
        let (x, y) = if let Some((site, _)) = p.polar {
            let loc = geo::destination(site, x.atan2(y).to_degrees(), x.hypot(y) / R);
            if x.hypot(y) > extent[1] {
                return None;
            }
            (loc.lon, loc.lat)
        } else {
            (x, y)
        };
        let v = f.at(x, y)?;
        if let Some(r) = reference {
            percent(v, r.at(x, y)?)
        } else {
            Some(v)
        }
    };
    let vals = (0..nx * ny)
        .map(|i| sample(i).unwrap_or(f64::NAN) as f32)
        .collect();
    let mut heat = Heat::new(name, unit, extent, nx, ny, vals);
    if !heat.range[0].is_finite() {
        return Err(format!("{} has no valid cells in this view.", s.meta.name));
    }
    if reference.is_some() {
        heat.range = [-40., 40.];
        heat.diverging = true
    }
    heat.categories = f.labels.clone();
    heat.white = polar;
    p.image(heat);
    Ok(p)
}

// Co-register at physical coordinates, ignoring missing and zero reference
// cells. Plot and histogram both describe the comparison grid.
fn paired(f: &Field, r: &Field, diff: bool) -> Vec<f64> {
    f.values
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| {
            if !v.is_finite() {
                return None;
            }
            let [x, y] = f.point(i);
            let reference = r.at(x, y)?;
            if diff {
                Some(v as f64 - reference)
            } else {
                percent(v as f64, reference)
            }
        })
        .collect()
}
fn metrics(p: &Paths) -> BTreeMap<ReturnKey, [f64; 4]> {
    let mut out = BTreeMap::new();
    let mut duplicate = std::collections::BTreeSet::new();
    for ray in &p.rays {
        if ray.metrics.hop != 1 {
            continue;
        }
        let (Some(delay), Some(ground), Some(a)) =
            (ray.metrics.delay_ms, ray.metrics.surface_km, apex(ray))
        else {
            continue;
        };
        let key = return_key(p.mhz, ray);
        let along = if p.from_b {
            p.section.max_km - a.distance_km
        } else {
            a.distance_km
        };
        if out
            .insert(key, [delay * C, ground, along, a.height_km])
            .is_some()
        {
            duplicate.insert(key);
        }
    }
    for k in duplicate {
        out.remove(&k);
    }
    out
}
fn metric_panels(g: &Graph) -> Result<Vec<Panel>, String> {
    let mut result = vec![];
    let first = if let Data::Paths(p) = &g.inputs[0].data {
        Some(metrics(p))
    } else {
        None
    };
    for (i, name) in [
        "Group path",
        "Ground path",
        "Horizontal apex",
        "Vertical apex",
    ]
    .iter()
    .enumerate()
    {
        let mut sets = vec![];
        for s in g.inputs.iter().skip(usize::from(first.is_some())) {
            let v: Vec<f64> = match &s.data {
                Data::Paths(p) => metrics(p)
                    .into_iter()
                    .filter_map(|(k, v)| percent(v[i], first.as_ref()?.get(&k)?[i]))
                    .collect(),
                _ => continue,
            };
            if v.is_empty() {
                return Err(format!(
                    "{} has no paired {name} samples. Match frequency, mode and launch elevation.",
                    s.meta.name
                ));
            }
            sets.push((s.meta.name.clone(), v))
        }
        let range = shared_range(&sets)?;
        let mut p = Panel::new(name, "Error (%)", "Cases (%)");
        for (j, (label, v)) in sets.iter().enumerate() {
            histogram(&mut p, label, j, v, range, g.options.bins, false)
        }
        result.push(p)
    }
    Ok(result)
}
pub fn panels(g: &Graph) -> Result<Vec<Panel>, String> {
    use Kind::*;
    let o = &g.options;
    if o.kind == Metrics {
        return metric_panels(g);
    }
    let mut out = vec![];
    let mut hist = vec![];
    let mut scatter = Panel::new("", "Ground distance (km)", "MUF (MHz)");
    let mut wedges: BTreeMap<String, BTreeMap<(i64, i64, usize), f64>> = BTreeMap::new();
    let reference = match (&g.inputs[0].data, o.kind) {
        (Data::Map(f), Errors | MufDiff) => Some(f),
        _ => None,
    };
    for (i, s) in g
        .inputs
        .iter()
        .enumerate()
        .skip(usize::from(reference.is_some()))
    {
        let label = &s.meta.name;
        let (name, _) = quantity(s);
        match o.kind {
            Map | Polar | Errors => {
                let mut p = match &s.data {
                    Data::Map(f) => {
                        if let Some(r) = reference {
                            let values = paired(f, r, false);
                            if values.is_empty() {
                                return Err(format!("No overlap with the reference in {label}."));
                            }
                            hist.push((label.clone(), values));
                        }
                        map_panel(s, f, reference, o.kind == Polar)?
                    }
                    _ => continue,
                };
                if name == "Electron density" {
                    p.title.push_str(&format!(" · {} km", o.alt))
                }
                out.push(p)
            }
            Distribution => {
                if let Data::Map(f) = &s.data {
                    hist.push((
                        label.clone(),
                        f.values
                            .iter()
                            .filter(|v| v.is_finite())
                            .map(|&v| v as f64)
                            .collect(),
                    ))
                }
            }
            MufDiff => {
                let values: Vec<f64> = match &s.data {
                    Data::Map(f) => paired(f, reference.unwrap(), true),
                    _ => continue,
                };
                if values.is_empty() {
                    return Err("No overlapping MUF cells.".into());
                }
                hist.push((label.clone(), values))
            }
            Muf => {
                let pts = match &s.data {
                    Data::Map(f) => {
                        let p = f.polar().ok_or("MUF needs a transmitter site.")?;
                        f.values
                            .iter()
                            .enumerate()
                            .filter(|(_, v)| v.is_finite())
                            .map(|(i, &v)| {
                                xy(
                                    (i % p.ranges) as f64 * f.step[0].to_radians() * R
                                        + 0.5 * f.step[0].to_radians() * R,
                                    v as f64,
                                )
                            })
                            .collect()
                    }
                    _ => continue,
                };
                scatter.add(label, color(i), Mark::Dot, pts)
            }
            Wedges => {
                let algorithm = if let Data::Paths(p) = &s.data {
                    format!("{} · {} MHz", p.solver, p.mhz)
                } else {
                    label.clone()
                };
                let bins = wedges.entry(algorithm).or_default();
                let mut record = |x: f64, y: f64, az: f64, el: f64| {
                    let key = (
                        (x * 1e6).round() as i64,
                        (y * 1e6).round() as i64,
                        ((az + 22.5) / 45.).floor() as usize % 8,
                    );
                    bins.entry(key).and_modify(|v| *v = v.min(el)).or_insert(el);
                };
                match &s.data {
                    Data::Paths(p) => {
                        for r in &p.rays {
                            if r.metrics.hop == 1 && r.metrics.escaped {
                                record(
                                    p.tx().lon,
                                    p.tx().lat,
                                    r.metrics
                                        .launch_az_deg
                                        .unwrap_or_else(|| p.azimuth())
                                        .rem_euclid(360.),
                                    r.metrics.elevation_deg,
                                )
                            }
                        }
                    }

                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !wedges.is_empty() {
        for (name, bins) in wedges {
            let mut p = Panel::new(&name, "Longitude (°)", "Latitude (°)");
            p.link = 1;
            p.geo = true;
            for ((x, y, k), el) in bins {
                let (x, y) = (x as f64 / 1e6, y as f64 / 1e6);
                p.wedges.push([x, y, k as f64 * 45., el]);
                p.extend(xy(x, y));
            }
            out.push(p)
        }
    }
    if o.kind == Muf {
        out.push(scatter)
    }
    if !hist.is_empty() {
        let [lo, hi] = shared_range(&hist)?;
        if o.kind == Distribution {
            let (name, unit) = quantity(&g.inputs[0]);
            let mut p = Panel::new("", &format!("{name} ({unit})"), "Cells (%)");
            for (i, (label, v)) in hist.iter().enumerate() {
                histogram(&mut p, label, i, v, [lo, hi], o.bins, false)
            }
            out.push(p)
        } else {
            let diff = o.kind == MufDiff;
            let range = if diff {
                [
                    (lo * 2.).floor() * 0.5 - 0.25,
                    (hi * 2.).ceil() * 0.5 + 0.25,
                ]
            } else {
                [lo, hi]
            };
            let bins = if diff {
                ((range[1] - range[0]) * 2.).round() as usize
            } else {
                o.bins
            };
            if bins > 10000 {
                return Err("Check the MHz values in your MUF input.".into());
            }
            for (i, (label, v)) in hist.iter().enumerate() {
                let mut p = Panel::new(
                    label,
                    if diff {
                        "MUF difference (MHz)"
                    } else {
                        "Error (%)"
                    },
                    "Cases (%)",
                );
                histogram(&mut p, label, i, v, range, bins, true);
                p.link = 2;
                out.push(p);
            }
        }
    }
    Ok(out)
}
