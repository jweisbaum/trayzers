//! Sample the coverage of a transmitter's fan at the actual stations.
//! No receiver powers, measured outcomes or fit parameters enter the survey.
use super::{Prediction, MISS_KM};
use hf_raytracers::{
    Adaptive, Control, Engine, FrequencyBatch, Geo, Geometry, Grid, Hit, Launch, Station, Trace,
};

const ELEVATIONS: [f64; 17] = [
    0.2, 1., 2.5, 4., 6., 8., 11., 14., 18., 23., 29., 36., 45., 55., 67., 80., 89.9,
];
const BEARINGS: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Azimuths {
    #[default]
    Adaptive,
    /// Zero launches a separate fan for each distinct listener bearing.
    Fixed(u8),
}

impl Azimuths {
    // Sweep and section rays stay in a vertical plane, so an empty sector
    // needs no computation. Volume rays can bend into neighboring sectors.
    fn bearings(self, targets: &[(f64, f64, usize)], volume: bool) -> Vec<f64> {
        let mut angles = Vec::new();
        match self {
            Self::Adaptive => {
                let mut i = 0;
                while i < targets.len() {
                    let az = targets[i].0;
                    angles.push(az);
                    let end = i + targets[i..].partition_point(|t| t.0 <= az + ARC);
                    i = if targets[end - 1].0 > az {
                        end - 1
                    } else {
                        end
                    };
                }
            }
            Self::Fixed(0) => {
                angles.extend(targets.iter().map(|t| t.0));
                angles.dedup();
            }
            Self::Fixed(step) => {
                let step = usize::from(step);
                let mut used = [false; 360];
                for &(az, _, _) in targets {
                    let lower = (az as usize / step) * step;
                    used[lower] = true;
                    if az > lower as f64 {
                        // The last sector can be shorter than the increment.
                        used[if lower + step < 360 { lower + step } else { 0 }] = true;
                    }
                }
                angles.extend(
                    (0..360)
                        .step_by(step)
                        .filter(|&i| volume || used[i])
                        .map(|i| i as f64),
                );
            }
        }
        angles
    }
}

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

// Adaptive coverage brackets each receiver with listener bearings at most ARC degrees apart.
struct Radial {
    az: f64,
    traces: Vec<Trace>,
}
struct Plan {
    targets: Vec<(f64, f64, usize)>,
    radials: Vec<Radial>,
}
const ARC: f64 = 6.;
const START: [f64; 13] = [
    0.05, 2., 4., 7., 10., 14., 19., 25., 33., 43., 56., 72., 89.9,
];

impl Plan {
    fn new(tx: &Station, receivers: &[Geo], azimuths: Azimuths, volume: bool) -> Self {
        let mut targets: Vec<_> = receivers
            .iter()
            .enumerate()
            .map(|(i, &p)| (tx.at.bearing(p).rem_euclid(360.), tx.at.distance(p), i))
            .collect();
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        let radials = azimuths
            .bearings(&targets, volume)
            .into_iter()
            .map(|az| Radial {
                az,
                traces: Vec::new(),
            })
            .collect();
        Self { targets, radials }
    }

    fn launches(&self) -> Vec<Launch> {
        self.radials
            .iter()
            .flat_map(|r| START.map(|el| Launch::new(r.az, el)))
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
            let r = &self.radials[(index + 1) % self.radials.len()];
            let a = self.targets.partition_point(|t| t.0 <= l.az);
            let b = if index + 1 == self.radials.len() {
                self.targets.len()
            } else {
                self.targets.partition_point(|t| t.0 < r.az)
            };
            if a == b {
                continue;
            }
            let targets = &self.targets[a..b];
            let limited = l.traces.iter().chain(&r.traces).any(|t| !t.complete());
            strip(l, r, targets, &mut out, |h| (h.launch.az_deg, h.surface_km));
            for &(_, _, id) in targets {
                out[id].limited = limited && !out[id].reached;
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
            if (r.az - l.az).rem_euclid(360.) <= 90. {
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
    azimuths: Azimuths,
    ctl: &Control,
) -> Result<Vec<Vec<Prediction>>, String> {
    let mut plans: Vec<_> = stations
        .iter()
        .map(|(_, tx, targets)| Plan::new(tx, targets, azimuths, false))
        .collect();
    for refine in [false, true] {
        let shots: Vec<_> = plans
            .iter()
            .map(|p| if refine { p.refine() } else { p.launches() })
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
    let ref_az = triangle[0].0;
    let t = triangle.map(|(az, km)| (ref_az + (az - ref_az + 180.).rem_euclid(360.) - 180., km));
    let lo = t.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let hi = t.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    if hi - lo > 108. {
        return;
    }
    for shift in [-360., 0., 360.] {
        if hi + shift < 0. || lo + shift >= 360. {
            continue;
        }
        let start = targets.partition_point(|x| x.0 < lo + shift);
        for &(az, km, i) in &targets[start..] {
            if az > hi + shift {
                break;
            }
            if out[i].reached {
                continue;
            }
            let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
            for j in 0..3 {
                let (a, r) = t[j];
                let (b, s) = t[(j + 1) % 3];
                if a == b {
                    if (az - shift - a).abs() < 1e-8 {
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
    azimuths: Azimuths,
    ctl: &Control,
) -> Result<Vec<Prediction>, String> {
    let geometry = engine.settings().geometry;
    if geometry == Geometry::Section || azimuths != Azimuths::Adaptive {
        let volume = geometry == Geometry::Volume;
        let mut plan = Plan::new(tx, targets, azimuths, volume);
        for refine in [false, true] {
            let shots = if refine {
                plan.refine()
            } else {
                plan.launches()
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
        return Ok(plan.finish_volume(tx));
    }
    let grid = Grid {
        bearings: BEARINGS,
        elevations: ELEVATIONS.to_vec(),
        ..Default::default()
    };
    let sampling = Adaptive {
        max_extra: 240,
        max_rounds: 2,
        ..Default::default()
    };
    let survey = engine
        .survey_adaptive(tx, &grid, &sampling, ctl)
        .map_err(|e| e.to_string())?;
    let mut points: Vec<_> = targets
        .iter()
        .enumerate()
        .map(|(i, &p)| (tx.at.bearing(p).rem_euclid(360.), tx.at.distance(p), i))
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = vec![Prediction::default(); targets.len()];
    let xy = |h: &Hit| {
        if geometry == Geometry::Volume {
            (tx.at.bearing(h.at).rem_euclid(360.), tx.at.distance(h.at))
        } else {
            (h.launch.az_deg, h.surface_km)
        }
    };
    let traces = survey.traces();
    for &[a, b, c] in survey.triangles() {
        if ctl.cancelled() {
            return Err("Cancelled".into());
        }
        footprint([&traces[a], &traces[b], &traces[c]], &points, &mut out, xy);
    }
    // Volume rays may leave the launch plane.
    if traces.iter().any(|t| !t.complete()) {
        for p in &mut out {
            p.limited = !p.reached;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_bearings_bracket_receivers_and_wrap_the_last_sector() {
        let targets = [
            (15., 100., 0),
            (15., 200., 1),
            (28., 100., 2),
            (359., 300., 3),
        ];
        assert_eq!(
            Azimuths::Fixed(0).bearings(&targets, false),
            [15., 28., 359.]
        );
        assert_eq!(
            Azimuths::Fixed(70).bearings(&targets, false),
            [0., 70., 350.]
        );
        assert_eq!(
            Azimuths::Fixed(90).bearings(&targets, true),
            [0., 90., 180., 270.]
        );
        assert_eq!(Azimuths::Fixed(1).bearings(&targets, true).len(), 360);
    }

    #[test]
    fn fixed_fan_scores_both_sides_of_north() {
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
        for inc in [0, 1, 7, 70, 90] {
            let targets = [0.5, 359.5]
                .into_iter()
                .flat_map(|az| [tx.at.destination(az, 100.), tx.at.destination(az, 1800.)])
                .collect();
            let result = sweeps(
                &batch,
                &[(&engine, &tx, targets)],
                Azimuths::Fixed(inc),
                &Control::default(),
            )
            .unwrap();
            assert_eq!(
                result[0].iter().map(|p| p.reached).collect::<Vec<_>>(),
                [false, true, false, true]
            );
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
        let plan = Plan::new(&tx, &targets, Azimuths::Adaptive, false);
        assert!(plan.radials.len() < targets.len() / 2);
        let result = sweeps(
            &batch,
            &[(&engine, &tx, targets)],
            Azimuths::Adaptive,
            &Control::default(),
        )
        .unwrap();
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
        let result = sweeps(
            &batch,
            &[(&engine, &tx, targets)],
            Azimuths::Adaptive,
            &Control::default(),
        )
        .unwrap();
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
