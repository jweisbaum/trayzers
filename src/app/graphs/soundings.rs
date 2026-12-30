use super::{data::*, figure::*, schema::*};
use std::collections::BTreeMap;

fn density(s: &Sample) -> &[[f64; 2]] {
    if let Data::Profile(v) = &s.data {
        v
    } else {
        &[]
    }
}
pub fn profile(g: &Graph, log: bool) -> Panel {
    let mut p = Panel::new(
        "Vertical profile",
        if log {
            "log10 density (el/m³)"
        } else {
            "Electron density (el/m³)"
        },
        "Altitude (km)",
    );
    for (i, s) in g.inputs.iter().enumerate() {
        p.add(
            &s.meta.name,
            color(i),
            Mark::Line,
            density(s)
                .iter()
                .filter_map(|&[z, n]| {
                    if log && n <= 0. {
                        None
                    } else {
                        Some(xy(if log { n.log10() } else { n }, z))
                    }
                })
                .collect(),
        )
    }
    p
}

// Vertical incidence, collisionless and unmagnetized. Integrate 1/n over
// layers of linearly varying Ne, including the integrable turning point.
// Below the first measured level use vacuum travel time.
pub fn vertical_curve(v: &[[f64; 2]]) -> Vec<Point> {
    let Some(&[base, n0]) = v.first() else {
        return vec![];
    };
    let peak = v.iter().map(|p| p[1]).fold(0_f64, f64::max);
    let mut pts = vec![];
    for i in 1..=256 {
        let f = plasma(peak) * i as f64 / 256.;
        let target = (f / 8.97866e-6).powi(2);
        if target <= n0 {
            continue;
        }
        let mut h = base;
        for pair in v.windows(2) {
            let [[z0, a], [z1, b]] = [pair[0], pair[1]];
            if z1 <= z0 {
                continue;
            }
            let dz = if b >= target {
                (z1 - z0) * (target - a) / (b - a)
            } else {
                z1 - z0
            };
            let n1 = (1. - a / target).max(0.).sqrt();
            let n2 = (1. - b / target).max(0.).sqrt();
            if n1 + n2 <= 0. {
                break;
            }
            h += 2. * dz / (n1 + n2);
            if b >= target {
                pts.push(xy(f, h));
                break;
            }
        }
    }
    pts
}

fn sounding(p: &mut Panel, s: &Sample, delay: bool) -> Result<(), String> {
    let label = &s.meta.name;
    let mut modes: [Vec<Point>; 3] = Default::default();
    match &s.data {
        Data::Paths(paths) => {
            for ray in &paths.rays {
                let Some(ms) = ray.metrics.delay_ms else {
                    continue;
                };
                if !delay && !vertical(ray) {
                    continue;
                }
                let index = match ray.mode {
                    hf_raytracers::Mode::O => 1,
                    hf_raytracers::Mode::X => 2,
                    _ => 0,
                };
                modes[index].push(xy(paths.mhz, if delay { ms } else { ms * C / 2. }));
            }
        }
        _ => {
            let v = density(s);
            p.add(
                &format!("Plasma frequency · {label}"),
                GOLD,
                Mark::Line,
                v.iter().map(|r| xy(plasma(r[1]), r[0])).collect(),
            );
            p.add(
                &format!("Vertical scalar · {label}"),
                PURPLE,
                Mark::Dot,
                vertical_curve(v),
            );
        }
    }
    for (i, points) in modes.into_iter().enumerate() {
        let (m, c, mark) = [
            ("Scalar", PURPLE, Mark::Circle),
            ("O", BLUE, Mark::Dot),
            ("X", RED, Mark::Cross),
        ][i];
        p.add(&format!("{m} · {label}"), c, mark, points);
    }
    Ok(())
}
fn ionograms(g: &Graph) -> Result<Vec<Panel>, String> {
    let o = &g.options;
    let make = |title: &str| {
        let mut p = Panel::new(
            title,
            "Frequency (MHz)",
            if o.delay {
                "Group delay (ms)"
            } else {
                "Virtual height (km)"
            },
        );
        p.guide = o.muf;
        p.link = 1;
        p
    };
    let mut rows = BTreeMap::<String, Panel>::new();
    for s in &g.inputs {
        let key = match o.kind {
            Kind::Grid => {
                if s.stamp.is_empty() {
                    return Err("Each grid panel needs a timestamp.".into());
                }
                s.stamp.clone()
            }
            _ => String::new(),
        };
        let p = rows.entry(key.clone()).or_insert_with(|| make(&key));
        sounding(p, s, o.delay)?;
    }
    Ok(rows.into_values().collect())
}

// Never draw a line between two modes, elevations or hops merely because
// both returns occur at the same frequency. Join matching series only.
fn dual(g: &Graph) -> Result<Vec<Panel>, String> {
    let mut groups: BTreeMap<i64, Vec<&Paths>> = BTreeMap::new();
    for s in &g.inputs {
        if let Data::Paths(p) = &s.data {
            groups
                .entry((p.mhz * 1e6).round() as i64)
                .or_default()
                .push(p)
        }
    }
    let mut panels = BTreeMap::new();
    for group in groups.values() {
        let a = group[0];
        let mut reference = BTreeMap::new();
        for r in &a.rays {
            if let Some(ms) = r.metrics.delay_ms.filter(|v| *v > 0.) {
                reference
                    .entry(return_key(a.mhz, r))
                    .and_modify(|value| *value = None)
                    .or_insert(Some(ms));
            }
        }
        for (i, b) in group.iter().skip(1).enumerate() {
            let title = format!("{} vs {} · {}", b.solver, a.solver, i + 1);
            let curves = panels.entry(title).or_insert_with(BTreeMap::new);
            let mut count = 0;
            for r in &b.rays {
                let key = return_key(b.mhz, r);
                let (Some(&Some(x)), Some(y)) = (reference.get(&key), r.metrics.delay_ms) else {
                    continue;
                };
                let tag = format!(
                    "{:?} · {}° · hop {} · {}°",
                    r.mode,
                    r.metrics.elevation_deg,
                    r.metrics.hop,
                    r.metrics.launch_az_deg.unwrap_or_else(|| b.azimuth())
                );
                curves
                    .entry(tag)
                    .or_insert_with(Vec::new)
                    .push([b.mhz, x, y]);
                count += 1;
            }
            if count == 0 {
                return Err(format!("No unambiguous matching returns at {} MHz.", b.mhz));
            }
        }
    }
    let mut out = vec![];
    for (title, curves) in panels {
        let mut p = Panel::new(&title, "Frequency (MHz)", "Group delay (ms)");
        for (tag, rows) in curves {
            p.add(
                &format!("Reference · {tag}"),
                RED,
                Mark::Line,
                rows.iter().map(|r| xy(r[0], r[1])).collect(),
            );
            p.add(
                &format!("Test · {tag}"),
                BLUE,
                Mark::Line,
                rows.iter().map(|r| xy(r[0], r[2])).collect(),
            );
            p.add(
                &format!("Error · {tag}"),
                GOLD,
                Mark::Right,
                rows.iter()
                    .filter_map(|r| Some(xy(r[0], super::compare::percent(r[2], r[1])?.abs())))
                    .collect(),
            );
        }
        out.push(p)
    }
    Ok(out)
}
pub fn panels(g: &Graph) -> Result<Vec<Panel>, String> {
    use Kind::*;
    let o = &g.options;
    let mut v = match o.kind {
        Profile => return Ok(vec![profile(g, o.log)]),
        Dual => return dual(g),
        Ionogram | Grid => return ionograms(g),
        Group => vec![
            Panel::new("Oblique", "Oblique frequency (MHz)", "Group path (km)"),
            Panel::new(
                "Vertical",
                "Vertical frequency (MHz)",
                "Virtual height (km)",
            ),
        ],
        Heights => vec![Panel::new("", "Frequency (MHz)", "Height (km)")],
        Absorption => vec![Panel::new("", "Time of day (UTC hours)", "Absorption (dB)")],
        Scatter => vec![Panel::new("", o.x.label(), o.y.label())],

        _ => return Err("Unsupported plot.".into()),
    };
    for (i, s) in g.inputs.iter().enumerate() {
        let name = &s.meta.name;
        let c = color(i);
        match o.kind {
            Group | Heights => {
                let height = usize::from(o.kind == Group);
                let d = density(s);
                if !d.is_empty() {
                    if o.kind == Heights {
                        v[0].add(
                            &format!("Real · {name}"),
                            c,
                            Mark::Line,
                            d.iter().map(|r| xy(plasma(r[1]), r[0])).collect(),
                        )
                    }
                    v[height].add(
                        &format!("Virtual · {name}"),
                        color(i + 2),
                        Mark::Line,
                        vertical_curve(d),
                    )
                } else if let Data::Paths(p) = &s.data {
                    for r in &p.rays {
                        let Some(ms) = r.metrics.delay_ms else {
                            continue;
                        };
                        if vertical(r) {
                            v[height].add(name, c, Mark::Dot, vec![xy(p.mhz, ms * C / 2.)])
                        } else if o.kind == Group && r.metrics.elevation_deg < 89.99999 {
                            v[0].add(name, c, Mark::Dot, vec![xy(p.mhz, ms * C)])
                        }
                    }
                }
            }
            Scatter => {
                if let Data::Paths(p) = &s.data {
                    v[0].add(
                        name,
                        c,
                        Mark::Dot,
                        p.rays
                            .iter()
                            .filter_map(|r| Some(xy(o.x.value(r)?, o.y.value(r)?)))
                            .collect(),
                    )
                }
            }
            Absorption => match &s.data {
                Data::Paths(p) => {
                    if let Some(t) = p.time {
                        let hour = t.rem_euclid(86400) as f64 / 3600.;
                        v[0].add(
                            name,
                            c,
                            Mark::Cross,
                            p.rays
                                .iter()
                                .filter_map(|r| Some(xy(hour, r.metrics.absorption_db?)))
                                .collect(),
                        );
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(v)
}
