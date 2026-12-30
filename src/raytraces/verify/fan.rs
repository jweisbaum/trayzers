//! Sample the coverage of a transmitter's fan at the actual stations.
//! No receiver powers, measured outcomes or fit parameters enter the survey.
use super::{Prediction, MISS_KM, STEP_KM};
use hf_raytracers::{Control, Engine, FrequencyBatch, Geo, Geometry, Hit, Launch, Station, Trace};

const VOLUME_ELEVATIONS: [f64; 17] = [
    0.2, 1., 2.5, 4., 6., 8., 11., 14., 18., 23., 29., 36., 45., 55., 67., 80., 89.9,
];

fn compatible(a: &Hit, b: &Hit) -> bool {
    // Match the discontinuity guards used by the coverage-map projector.
    a.history == b.history
        && a.hops == b.hops
        && (a.surface_km - b.surface_km).abs() <= 2000. * a.hops as f64
        && a.legs
            .iter()
            .zip(&b.legs)
            .all(|(x, y)| (x.apex.norm() - y.apex.norm()).abs() <= 85.)
}
fn spans(a: f64, b: f64, x: f64) -> bool {
    a.min(b) - MISS_KM <= x && x <= a.max(b) + MISS_KM
}

fn covers(fan: &[Trace], km: f64) -> bool {
    fan.iter()
        .any(|t| t.hits.iter().any(|h| (km - h.surface_km).abs() <= MISS_KM))
        || fan.windows(2).any(|p| {
            p[0].hits.iter().any(|a| {
                p[1].hits
                    .iter()
                    .any(|b| compatible(a, b) && spans(a.surface_km, b.surface_km, km))
            })
        })
}

struct Radial {
    az: f64,
    join_next: bool,
    traces: Vec<Trace>,
}
struct Plan {
    targets: Vec<(f64, f64, usize)>,
    radials: Vec<Radial>,
}
const START: [f64; 13] = [
    0.05, 2., 4., 7., 10., 14., 19., 25., 33., 43., 56., 72., 89.9,
];

impl Plan {
    fn new(tx: &Station, receivers: &[Geo]) -> Self {
        let mut targets: Vec<_> = receivers
            .iter()
            .enumerate()
            .map(|(i, &p)| (tx.at.bearing(p).rem_euclid(360.), tx.at.distance(p), i))
            .collect();
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let radials = Self::radials(&targets);
        Self { targets, radials }
    }

    fn radials(targets: &[(f64, f64, usize)]) -> Vec<Radial> {
        // Keep the longest path at each bearing for the interpolation bound.
        let mut bearings: Vec<_> = targets
            .chunk_by(|a, b| a.0 == b.0)
            .map(|group| {
                (
                    group[0].0,
                    group.iter().map(|t| t.1).fold(STEP_KM, f64::max),
                )
            })
            .collect();
        if bearings.is_empty() {
            return Vec::new();
        }
        // Cut the circle at the largest empty gap, so a cluster can span north.
        let gap = |i: usize| {
            let prev = (i + bearings.len() - 1) % bearings.len();
            (bearings[i].0 - bearings[prev].0).rem_euclid(360.)
        };
        let start = (0..bearings.len())
            .max_by(|&a, &b| gap(a).total_cmp(&gap(b)))
            .unwrap();
        bearings.rotate_left(start);

        let mut radials = Vec::new();
        let mut i = 0;
        while i < bearings.len() {
            let (az, mut km) = bearings[i];
            let mut end = i;
            for &(next, distance) in &bearings[i + 1..] {
                // In the fan's azimuth/range plane, bound the gap between a
                // constant-range arc and its chord by the receiver tolerance.
                // Use one integration step as the minimum radius for short links.
                let width = (next - az).rem_euclid(360.).to_radians();
                km = km.max(distance);
                if km * (1. - (0.5 * width).cos()) > MISS_KM {
                    break;
                }
                end += 1;
            }
            // Both ends are real listeners. An isolated station has no strip
            // to the next fan, even if a 3D ray bends out of its launch plane.
            radials.push(Radial {
                az,
                join_next: end > i,
                traces: vec![],
            });
            i = end.max(i + 1);
        }
        radials.sort_by(|a, b| a.az.total_cmp(&b.az));
        radials
    }

    fn launches(&self, elevations: &[f64]) -> Vec<Launch> {
        self.radials
            .iter()
            .flat_map(|r| elevations.iter().map(move |&el| Launch::new(r.az, el)))
            .collect()
    }

    fn append(&mut self, shots: &[Launch], traces: Vec<Trace>) -> Result<(), String> {
        // Use the *requested* launch in survey order. Receivers can have
        // nearly identical azimuths, and returned angles can be normalized.
        if traces.len() != shots.len() {
            return Err("Incomplete fan".into());
        }
        for (shot, t) in shots.iter().zip(traces) {
            let i = self
                .radials
                .binary_search_by(|r| r.az.total_cmp(&shot.az_deg))
                .map_err(|_| "Unmatched fan bearing")?;
            self.radials[i].traces.push(t);
        }
        Ok(())
    }

    fn refine(&self) -> Vec<Launch> {
        let mut extra = vec![];
        // A skip minimum can lie just before the last returning ray. Sample
        // both sides of that ray as well as discontinuities and range extrema.
        for radial in &self.radials {
            let fan = &radial.traces;
            let changes = |a: &Trace, b: &Trace| {
                a.hits
                    .iter()
                    .any(|p| !b.hits.iter().any(|q| compatible(p, q)))
            };
            for (i, pair) in fan.windows(2).enumerate() {
                let (a, b) = (&pair[0], &pair[1]);
                let turn = i > 0
                    && a.hits.iter().any(|h| {
                        let range = |t: &Trace| {
                            t.hits
                                .iter()
                                .find(|x| compatible(h, x))
                                .map(|x| x.surface_km - h.surface_km)
                        };
                        matches!((range(&fan[i-1]), range(b)), (Some(x), Some(y)) if x*y>0.)
                    });
                let edge = !a.hits.is_empty()
                    && (b.hits.is_empty() || fan.get(i + 2).is_some_and(|t| t.hits.is_empty()));
                if edge || turn || changes(a, b) || changes(b, a) {
                    let divisions = if edge { 3 } else { 2 };
                    for k in 1..divisions {
                        extra.push(Launch::new(
                            radial.az,
                            a.launch.el_deg
                                + (b.launch.el_deg - a.launch.el_deg) * k as f64 / divisions as f64,
                        ));
                    }
                }
            }
        }
        extra
    }

    fn finish(mut self) -> Vec<Prediction> {
        let mut out = vec![Prediction::default(); self.targets.len()];
        for r in &mut self.radials {
            r.traces
                .sort_by(|a, b| a.launch.el_deg.total_cmp(&b.launch.el_deg));
            let first = self.targets.partition_point(|p| p.0 < r.az);
            let limited = r.traces.iter().any(|t| !t.complete());
            for &(_, km, i) in self.targets[first..].iter().take_while(|p| p.0 == r.az) {
                out[i].reached = covers(&r.traces, km);
                out[i].limited = limited && !out[i].reached;
            }
        }
        for (index, l) in self.radials.iter().enumerate() {
            if !l.join_next {
                continue;
            }
            let r = &self.radials[(index + 1) % self.radials.len()];
            let a = self.targets.partition_point(|t| t.0 <= l.az);
            let b = self.targets.partition_point(|t| t.0 < r.az);
            let mut score = |targets: &[(f64, f64, usize)]| {
                if targets.is_empty() {
                    return;
                }
                let limited = l.traces.iter().chain(&r.traces).any(|t| !t.complete());
                strip(l, r, targets, &mut out, |h| (h.launch.az_deg, h.surface_km));
                for &(_, _, id) in targets {
                    out[id].limited = limited && !out[id].reached;
                }
            };
            if a <= b {
                score(&self.targets[a..b]);
            } else {
                score(&self.targets[a..]);
                score(&self.targets[..b]);
            }
        }
        out
    }
    fn finish_volume(mut self, tx: &Station) -> Vec<Prediction> {
        let mut out = vec![Prediction::default(); self.targets.len()];
        let xy = |h: &Hit| (tx.at.bearing(h.at).rem_euclid(360.), tx.at.distance(h.at));
        let mut limited = false;
        for r in &mut self.radials {
            r.traces
                .sort_by(|a, b| a.launch.el_deg.total_cmp(&b.launch.el_deg));
            limited |= r.traces.iter().any(|t| !t.complete());
            // Also cover the trace itself when there is just one bearing.
            for pair in r.traces.windows(2) {
                for a in &pair[0].hits {
                    for b in pair[1].hits.iter().filter(|b| compatible(a, b)) {
                        project([xy(a), xy(b), xy(a)], &self.targets, &mut out);
                    }
                }
            }
        }
        for (i, l) in self.radials.iter().enumerate() {
            let r = &self.radials[(i + 1) % self.radials.len()];
            if l.join_next {
                strip(l, r, &self.targets, &mut out, xy);
            }
        }
        for p in &mut out {
            p.limited = limited && !p.reached;
        }
        out
    }
}

fn strip(
    l: &Radial,
    r: &Radial,
    targets: &[(f64, f64, usize)],
    out: &mut [Prediction],
    xy: impl Fn(&Hit) -> (f64, f64),
) {
    // Walk up both fans, forming a strip of triangles. Midpoints
    // added to one side need not appear on the other side.
    let (mut i, mut j) = (0, 0);
    while i + 1 < l.traces.len() || j + 1 < r.traces.len() {
        let (u, v) = (&l.traces[i], &r.traces[j]);
        let left = j + 1 == r.traces.len()
            || (i + 1 < l.traces.len()
                && l.traces[i + 1].launch.el_deg <= r.traces[j + 1].launch.el_deg);
        let w = if left {
            i += 1;
            &l.traces[i]
        } else {
            j += 1;
            &r.traces[j]
        };
        footprint([u, v, w], targets, out, &xy);
    }
}

// Submit complete sets across carriers together, including retries and
// later hops. Bound memory by releasing each group before starting the next.
pub(super) fn sweeps<'a>(
    batch: &FrequencyBatch<'a>,
    stations: &[(&Engine<'a>, &Station, Vec<Geo>)],
    ctl: &Control,
) -> Result<Vec<Vec<Prediction>>, String> {
    let mut plans: Vec<_> = stations
        .iter()
        .map(|(_, tx, targets)| Plan::new(tx, targets))
        .collect();
    for refine in [false, true] {
        let shots: Vec<_> = plans
            .iter()
            .map(|p| {
                if refine {
                    p.refine()
                } else {
                    p.launches(&START)
                }
            })
            .collect();
        let mut ids = vec![];
        let mut jobs = vec![];
        for (i, (e, tx, _)) in stations.iter().enumerate() {
            if !shots[i].is_empty() {
                ids.push(i);
                jobs.push((*e, *tx, shots[i].as_slice()));
            }
        }
        if jobs.is_empty() {
            break;
        }
        let surveys = batch.surveys(&jobs, ctl).map_err(|e| e.to_string())?;
        for (i, s) in ids.into_iter().zip(surveys) {
            if s.cancelled {
                return Err("Incomplete fan".into());
            }
            plans[i].append(&shots[i], s.traces)?;
        }
    }
    Ok(plans.into_iter().map(Plan::finish).collect())
}

fn footprint(
    traces: [&Trace; 3],
    targets: &[(f64, f64, usize)],
    out: &mut [Prediction],
    xy: impl Fn(&Hit) -> (f64, f64),
) {
    let [a, b, c] = traces;
    for p in &a.hits {
        let (Some(q), Some(r)) = (
            b.hits.iter().find(|q| compatible(p, q)),
            c.hits.iter().find(|q| compatible(p, q)),
        ) else {
            continue;
        };
        if compatible(q, r) {
            project([xy(p), xy(q), xy(r)], targets, out);
        }
    }
}

// Project a footprint directly onto the sorted receiver bearings. The
// angular seam is periodic. Intersecting with the receiver radial first
// lets us apply the same range tolerance as in the sparse case.
fn project(triangle: [(f64, f64); 3], targets: &[(f64, f64, usize)], out: &mut [Prediction]) {
    // Bearing roundoff at a shared edge (especially 0°/360°) must not
    // exclude a listener before the triangle intersection is tested.
    const EPS: f64 = 1e-8;
    let ref_az = triangle[0].0;
    let t = triangle.map(|(az, km)| (ref_az + (az - ref_az + 180.).rem_euclid(360.) - 180., km));
    let lo = t.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let hi = t.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    if hi - lo > 108. {
        return;
    }
    for shift in [-360., 0., 360.] {
        if hi + shift < -EPS || lo + shift >= 360. + EPS {
            continue;
        }
        let start = targets.partition_point(|x| x.0 < lo + shift - EPS);
        for &(az, km, i) in &targets[start..] {
            if az > hi + shift + EPS {
                break;
            }
            if out[i].reached {
                continue;
            }
            let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
            for j in 0..3 {
                let (a, r) = t[j];
                let (b, s) = t[(j + 1) % 3];
                if (a - b).abs() < EPS {
                    if (az - shift - a).abs() < EPS {
                        min = min.min(r.min(s));
                        max = max.max(r.max(s));
                    }
                    continue;
                }
                let f = (az - shift - a) / (b - a);
                if (-1e-9..=1.000000001).contains(&f) {
                    let range = r + f * (s - r);
                    min = min.min(range);
                    max = max.max(range);
                }
            }
            if min <= max && spans(min, max, km) {
                out[i].reached = true;
            }
        }
    }
}

pub(super) fn external(
    engine: &Engine<'_>,
    tx: &Station,
    targets: &[Geo],
    ctl: &Control,
) -> Result<Vec<Prediction>, String> {
    let volume = engine.settings().geometry == Geometry::Volume;
    let mut plan = Plan::new(tx, targets);
    let elevations: &[f64] = if volume { &VOLUME_ELEVATIONS } else { &START };
    for refine in [false, true] {
        let shots = if refine {
            plan.refine()
        } else {
            plan.launches(elevations)
        };
        // Section solvers require one launch plane per submission.
        let mut remaining = shots.as_slice();
        while !remaining.is_empty() {
            let count = if volume {
                remaining.len()
            } else {
                remaining.partition_point(|s| s.az_deg == remaining[0].az_deg)
            };
            let (rays, rest) = remaining.split_at(count);
            let s = engine.survey(tx, rays, ctl).map_err(|e| e.to_string())?;
            if s.cancelled {
                return Err("Incomplete fan".into());
            }
            plan.append(rays, s.traces)?;
            remaining = rest;
        }
    }
    if !volume {
        return Ok(plan.finish());
    }
    Ok(plan.finish_volume(tx))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sectors_only_use_listener_bearings_and_narrow_with_range() {
        let plan = |km| {
            let targets = [
                (1., km, 0),
                (5., km, 1),
                (9., km, 2),
                (9., km, 3),
                (130., km, 4),
            ];
            Plan::radials(&targets)
                .into_iter()
                .map(|r| (r.az, r.join_next))
                .collect::<Vec<_>>()
        };
        assert_eq!(plan(1000.), [(1., true), (9., false), (130., false)]);
        assert_eq!(
            plan(8000.),
            [(1., true), (5., true), (9., false), (130., false)]
        );
        assert!(Plan::radials(&[]).is_empty());
    }

    #[test]
    fn grouping_wraps_north_and_leaves_empty_sectors_unconnected() {
        let targets = [
            (0., 1800., 0),
            (1., 1800., 1),
            (180., 1800., 2),
            (359., 1800., 3),
        ];
        let radials = Plan::radials(&targets);
        assert_eq!(
            radials
                .iter()
                .map(|r| (r.az, r.join_next))
                .collect::<Vec<_>>(),
            [(1., false), (180., false), (359., true)]
        );
    }

    #[test]
    fn fan_scores_both_sides_of_north() {
        use hf_raytracers::{Backend, Chapman, Settings};
        let field = Chapman::default();
        let tx = Station::at(Geo::new(45., -61.));
        let batch = FrequencyBatch::new(&field, Backend::Cpu);
        let engine = batch
            .engine(Settings {
                mhz: 14.,
                geometry: Geometry::Sweep,
                paths: false,
                ..Default::default()
            })
            .unwrap();
        let targets = [0.5, 359.5, 0., 0.25, 359.75]
            .into_iter()
            .flat_map(|az| [tx.at.destination(az, 100.), tx.at.destination(az, 1800.)])
            .collect::<Vec<_>>();
        let plan = Plan::new(&tx, &targets);
        assert_eq!(plan.radials.len(), 2);
        let result = sweeps(&batch, &[(&engine, &tx, targets)], &Control::default()).unwrap();
        for pair in result[0].chunks_exact(2) {
            assert!(!pair[0].reached);
            assert!(pair[1].reached);
        }
    }

    #[test]
    fn isolated_bearing_covers_the_same_ranges_in_section_and_volume() {
        use hf_raytracers::{Backend, Chapman, Settings};
        let field = Chapman::default();
        let tx = Station::at(Geo::new(45., -61.));
        let batch = FrequencyBatch::new(&field, Backend::Cpu);
        let targets = [100., 1800.].map(|km| tx.at.destination(90., km));
        for geometry in [Geometry::Section, Geometry::Volume] {
            let engine = batch
                .engine(Settings {
                    geometry,
                    paths: false,
                    ..Default::default()
                })
                .unwrap();
            let result = external(&engine, &tx, &targets, &Control::default()).unwrap();
            assert!(!result[0].reached);
            assert!(result[1].reached);
        }
    }

    #[test]
    fn dense_and_isolated_bearings_share_the_same_skip_edge() {
        use hf_raytracers::{Backend, Chapman, Settings};
        let tx = Station::at(Geo::new(44., -65.));
        let field = Chapman::default();
        let batch = FrequencyBatch::new(&field, Backend::Cpu);
        let engine = batch
            .engine(Settings {
                mhz: 14.,
                geometry: Geometry::Sweep,
                paths: false,
                max_hops: 3,
                ..Default::default()
            })
            .unwrap();
        let targets: Vec<_> = [0., 1., 2., 3., 4., 5., 5.00000000001, 90., 359.]
            .into_iter()
            .flat_map(|a| [tx.at.destination(a, 100.), tx.at.destination(a, 1800.)])
            .collect();
        let plan = Plan::new(&tx, &targets);
        assert!(plan.radials.len() < targets.len() / 2);
        let result = sweeps(&batch, &[(&engine, &tx, targets)], &Control::default()).unwrap();
        for pair in result[0].chunks_exact(2) {
            assert!(!pair[0].reached);
            assert!(pair[1].reached);
        }
    }

    #[test]
    fn skip_minimum_can_precede_the_final_return() {
        use hf_raytracers::{Backend, Chapman, Settings};
        let field = Chapman::default();
        let tx = Station::at(Geo::new(45., -61.));
        let batch = FrequencyBatch::new(&field, Backend::Cpu);
        let engine = batch
            .engine(Settings {
                mhz: 21.,
                geometry: Geometry::Sweep,
                paths: false,
                max_hops: 3,
                step_km: 40.,
                tolerance: 1e-4,
                ..Default::default()
            })
            .unwrap();
        let targets = vec![tx.at.destination(90., 2100.), tx.at.destination(90., 2200.)];
        let result = sweeps(&batch, &[(&engine, &tx, targets)], &Control::default()).unwrap();
        assert!(!result[0][0].reached);
        assert!(result[0][1].reached);
    }

    #[test]
    fn footprint_wraps_north_without_filling_the_skip_zone() {
        let targets = [
            (0., 150., 0),
            (0., 300., 1),
            (180., 300., 2),
            (359., 300., 3),
        ];
        let mut out = [Prediction::default(); 4];
        project([(358., 200.), (2., 200.), (358., 600.)], &targets, &mut out);
        assert_eq!(out.map(|p| p.reached), [false, true, false, true]);
    }
}
