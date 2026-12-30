//! One method and frequency on a column-major bearing/range grid. Keep
//! individual arrivals until the arc, route and TX horizon have been applied.
use super::super::{build_engine, GpuBatches};
use super::failure::{FanRanges, Reason};
use super::paths::{Archive, Recorder, Source};
use super::{uses_fan, Profile, Settings};
use hf_raytracers::{
    plasma_ratio, special::UniformFold, AdaptiveSurvey, ArcProjection, Contribution, Control,
    Engine, FoldResult, Geo, Geometry, Grid, Hit, Medium, Method, PathClass, PathDeviation, Search,
    Service, Station, EARTH,
};
use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub(super) struct Path {
    pub class: PathClass,
    pub dbm1: f64,
    pub second_dbm1: Option<f64>,
    pub takeoff: f64,
    pub arrival: f64,
    pub gain: f64,
    pub hops: usize,
    pub mode: String,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Cell {
    pub best: Option<Path>,
    pub blocked: bool,
    pub miss: Reason,
    pub opposite_dbm1: Option<f64>,
    pub antenna: Option<usize>,
}

impl Cell {
    pub fn no_path_reason(&self) -> Reason {
        if self.blocked {
            Reason::Terrain
        } else if matches!(
            self.miss,
            Reason::Route | Reason::Elevation | Reason::Limited
        ) {
            self.miss
        } else if self.opposite_dbm1.is_some() {
            Reason::OtherArc
        } else {
            self.miss
        }
    }
}

#[derive(Default)]
pub(super) struct Frame {
    pub paths: Option<Archive>,
    pub recorder: Option<Recorder>,
    pub cells: Vec<Cell>,
    pub ground: Vec<f32>,
    pub sky: Vec<f32>,
    pub incomplete: bool,
    pub extra_launches: usize,
    pub gpu_fan: GpuBatches,
    pub gpu_homing: GpuBatches,
    pub gpu_connections: usize,
    pub gpu_retries: usize,
    pub gpu_unresolved: usize,
}

impl Frame {
    fn empty(n: usize) -> Self {
        Self {
            cells: vec![Cell::default(); n],
            ground: vec![0.; n],
            sky: vec![0.; n],
            ..Default::default()
        }
    }
}

// Build the list before homing so newly recovered cells don't initiate
// another round of searches. Bearings wrap around north, ranges do not.
fn refinement_cells(
    grid: &Grid,
    cells: &[Cell],
    landings: &[[bool; 2]],
    opposite: bool,
) -> Vec<usize> {
    let known = |i: usize| {
        if opposite {
            cells[i].opposite_dbm1.is_some()
        } else {
            cells[i].best.is_some()
        }
    };
    let rows = grid.ranges;
    let n = cells.len();
    (0..n)
        .filter(|&i| {
            if known(i) || cells[i].blocked || (opposite && cells[i].best.is_none()) {
                return false;
            }
            let r = i % rows;
            landings[i][usize::from(opposite)]
                || (r > 0 && known(i - 1))
                || (r + 1 < rows && known(i + 1))
                || known((i + n - rows) % n)
                || known((i + rows) % n)
        })
        .collect()
}

// Distinguish a separate delayed arrival from coincident polarization modes.
fn strongest<T>(
    paths: &[T],
    score: impl Fn(&T) -> (f64, f64, PathClass),
) -> Option<(&T, Option<f64>, PathClass)> {
    let best = paths
        .iter()
        .filter(|p| score(p).0.is_finite())
        .max_by(|a, b| score(a).0.total_cmp(&score(b).0))?;
    let (power, delay, mut class) = score(best);
    let mut second = None;
    for (dbm, ms, route) in paths.iter().map(score) {
        if dbm == power && route != class {
            class = PathClass::Indeterminate;
        }
        if dbm.is_finite() && (ms - delay).abs() >= 0.3 && Some(dbm) > second {
            second = Some(dbm);
        }
    }
    Some((best, second, class))
}

// The E/F classification uses the apex of each hop. Hit.history describes
// magnetoionic polarization and cannot determine the reflecting layer.
fn mode(hops: usize, (low, high): (f64, f64)) -> String {
    if high < 150. {
        format!("{hops}E")
    } else if low >= 150. {
        format!("{hops}F2")
    } else {
        "Mixed".into()
    }
}

fn projected(paths: &[Contribution], tx: &Station) -> Option<Path> {
    let (best, second_dbm1, class) = strongest(paths, |p| (p.dbm, p.delay, p.class))?;
    Some(Path {
        class,
        dbm1: best.dbm,
        second_dbm1,
        takeoff: best.launch.el_deg,
        arrival: best.arrival,
        gain: tx.gain(best.launch, best.tx_h)?,
        hops: best.hops,
        mode: mode(best.hops, best.apex_span_km),
    })
}

fn top_power(paths: &[Contribution]) -> Option<f64> {
    paths
        .iter()
        .map(|p| p.dbm)
        .filter(|p| p.is_finite())
        .max_by(f64::total_cmp)
}

fn check(ctl: &Control) -> Result<(), String> {
    if ctl.cancelled() {
        Err("Raytrace cancelled.".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn trace(
    field: &dyn Medium,
    cfg: &Settings,
    method: Method,
    mhz: f64,
    grid: &Grid,
    tx: &Station,
    alternatives: &[Station],
    compare_arcs: bool,
    ctl: &Control,
) -> Result<Frame, String> {
    trace_group(
        field,
        cfg,
        method,
        mhz,
        grid,
        tx,
        alternatives,
        compare_arcs,
        ctl,
        None,
        &Profile::default(),
    )
}

pub(super) fn trace_group<'a>(
    field: &'a dyn Medium,
    cfg: &Settings,
    method: Method,
    mhz: f64,
    grid: &Grid,
    tx: &Station,
    alternatives: &[Station],
    compare_arcs: bool,
    ctl: &Control,
    group: Option<&hf_raytracers::Ensemble<'a>>,
    profile: &Profile,
) -> Result<Frame, String> {
    check(ctl)?;
    let o = &cfg.options;
    let n = grid
        .columns
        .checked_mul(grid.ranges)
        .filter(|n| (1..=4_000_000).contains(n) && (1.0..=PI * EARTH).contains(&grid.radius_km))
        .ok_or("Invalid map dimensions.")?;
    let fan = uses_fan(method);
    let engine = build_engine(
        field,
        hf_raytracers::Settings {
            method,
            geometry: cfg.geometry,
            mhz,
            max_hops: o.max_hops,
            step_km: o.step_km,
            tolerance: o.tolerance,
            max_legs: if method == Method::I {
                o.max_legs
            } else {
                2 * o.max_hops
            },
            branch_floor: o.branch_floor,
            // Request complete paths for fan launches AND verified endpoints.
            paths: true,
            ..Default::default()
        },
        group,
        profile.backend,
    )?;
    // Compact map readback omits trajectory samples and cannot be used
    // for interactive ray maps.
    let mut clear = tx.clone();
    clear.horizon = None;
    let tx = if o.terrain { tx } else { &clear };
    let task = Task {
        profile,
        field,
        engine,
        cfg,
        grid,
        tx,
        clear: &clear,
        alternatives,
        compare_arcs,
        ctl,
        service: Service {
            watts: 1.,
            bandwidth_hz: o.bandwidth_hz,
            ..Default::default()
        },
    };
    let mut frame = Frame::empty(n);
    frame.recorder = Some(
        Recorder::new(method, mhz, super::super::solve::service(o, None)).map_err(storage_error)?,
    );
    let mut before_homing = GpuBatches::default();
    let homing = if fan {
        let landings = task.fan(&mut frame);
        let stats = task.engine.acceleration_stats();
        profile.traced(&stats);
        let landings = landings?;
        before_homing = GpuBatches::from_stats(&stats);
        if stats.gpu_legs > 0 {
            frame.gpu_fan = before_homing;
        }
        if cfg.refine {
            task.home(&mut frame, Some(&landings))
        } else {
            Ok(())
        }
    } else {
        task.home(&mut frame, None)
    };
    let stats = task.engine.acceleration_stats();
    profile.traced(&stats);
    homing?;
    check(ctl)?;
    frame.gpu_unresolved += stats.gpu_unresolved;
    frame.gpu_retries += stats.gpu_retries;
    frame.gpu_connections += stats.gpu_connections;
    if stats.fermat_batches > 0 || stats.homing_launches > 0 {
        frame.gpu_homing = GpuBatches::from_stats(&stats).since(before_homing);
    }
    frame.paths = frame
        .recorder
        .take()
        .map(Recorder::finish)
        .transpose()
        .map_err(storage_error)?;
    Ok(frame)
}

fn storage_error(e: std::io::Error) -> String {
    format!("Could not retain geographic ray paths. {e}")
}

struct Task<'a> {
    profile: &'a Profile,
    field: &'a dyn Medium,
    engine: Engine<'a>,
    cfg: &'a Settings,
    grid: &'a Grid,
    tx: &'a Station,
    clear: &'a Station,
    alternatives: &'a [Station],
    compare_arcs: bool,
    ctl: &'a Control,
    service: Service,
}

impl Task<'_> {
    // An unassigned station uses isotropic gain for the link budget. Keep
    // the reference out of a comparison when real placements are available.
    fn include_reference(&self) -> bool {
        !self.alternatives.is_empty() && (self.tx.antenna.is_some() || self.alternatives.len() == 1)
    }

    fn index(&self, at: Geo) -> Option<usize> {
        let grid = self.grid;
        let dist = self.tx.at.distance(at);
        if !(0.0..=grid.radius_km).contains(&dist) {
            return None;
        }
        let col = (self.tx.at.bearing(at) * grid.columns as f64 / 360.) as usize % grid.columns;
        let row = (dist * grid.ranges as f64 / grid.radius_km) as usize;
        Some(col * grid.ranges + row.min(grid.ranges - 1))
    }

    fn bounces(
        &self,
        frame: &mut Frame,
        hit: &Hit,
        seen: &mut HashSet<(*const hf_raytracers::Leg, bool)>,
    ) {
        // Hits from a single launch can share their entire prefix. Count
        // each actual turn only once, and exclude each path's terminal RX.
        for (i, leg) in hit.legs.iter().enumerate() {
            let key = Arc::as_ptr(leg);
            if seen.insert((key, true)) {
                if let Some(j) = self.index(Geo::from_ecef(leg.apex)) {
                    frame.sky[j] += 1.;
                }
            }
            if i + 1 < hit.legs.len() && seen.insert((key, false)) {
                if let Some(j) = self.index(Geo::from_ecef(leg.end)) {
                    frame.ground[j] += 1.;
                }
            }
        }
    }

    fn fan(&self, frame: &mut Frame) -> Result<Vec<[bool; 2]>, String> {
        let grid = self.grid;
        let mut landings = if self.cfg.refine {
            vec![[false; 2]; frame.cells.len()]
        } else {
            vec![]
        };
        let mut deviations = Vec::new();
        let mut has_opposite = false;
        let mut ranges = FanRanges::new(grid.columns);
        let mut filtered = false;
        // Preserve the launch grid even where a vertex is terrain-blocked.
        // The projector checks the horizon at each interpolated look.
        let volume = self.cfg.geometry == Geometry::Volume;
        let batch_len = self.engine.launch_batch_size();
        let sampling = self.cfg.sampling(grid);
        let tracing = self.profile.raytrace();
        let mut write_error = None;
        let selected = self
            .engine
            .survey_adaptive_batched(self.clear, grid, &sampling, self.ctl, batch_len, |trace| {
                if write_error.is_none() {
                    if let Some(recorder) = &mut frame.recorder {
                        write_error = recorder.fan(trace, self.tx).err();
                    }
                }
                frame.incomplete |= !trace.complete();
                let mut seen = HashSet::new();
                let mut route = Vec::new();
                for h in &trace.hits {
                    let (long, class) = if volume {
                        let (long, deviation) = PathDeviation::measure(
                            self.tx.at,
                            h.at,
                            h,
                            self.cfg.off_gc.threshold_km,
                        );
                        route.push((long, deviation.peak_km.unwrap_or(f64::NAN).abs()));
                        (long, deviation.class)
                    } else {
                        (h.surface_km > PI * EARTH, PathClass::GreatCircle)
                    };
                    has_opposite |= long != self.cfg.long_path;
                    let accepted = self.cfg.off_gc.policy.accepts(class);
                    filtered |= !accepted;
                    // Match the projector's bearing coordinates. A long path
                    // reaches the receiver from the opposite side of Earth.
                    if long == self.cfg.long_path {
                        let (bearing, km) = if volume {
                            let d = self.tx.at.distance(h.at);
                            (
                                self.tx.at.bearing(h.at),
                                if long { 2. * PI * EARTH - d } else { d },
                            )
                        } else {
                            (h.launch.az_deg + if long { 180. } else { 0. }, h.surface_km)
                        };
                        let column = (bearing.rem_euclid(360.) * grid.columns as f64 / 360.)
                            as usize
                            % grid.columns;
                        ranges.record(column, km);
                    }
                    // Count real bounce events using each sampled ray's own
                    // classification. Projected paths are classified per pixel.
                    if accepted && (volume || h.surface_km <= 2. * PI * EARTH) {
                        if let Some(i) = self.index(h.at) {
                            let opposite = long != self.cfg.long_path;
                            if self.cfg.refine {
                                landings[i][usize::from(opposite)] = true;
                            }
                            if !opposite && self.tx.clears_terrain(h.launch) {
                                self.bounces(frame, h, &mut seen);
                            }
                        }
                    }
                }
                if volume {
                    deviations.push(route);
                }
            })
            .map_err(|e| e.to_string())?;
        drop(tracing);
        if let Some(e) = write_error {
            return Err(storage_error(e));
        }
        frame.extra_launches = selected.added();

        let arc = ArcProjection {
            long_path: self.cfg.long_path,
            off_gc: self.cfg.off_gc,
            deviations: &deviations,
        };
        let primary = selected
            .deposit_arc_paths(&self.engine, self.tx, &self.service, arc, self.ctl, |p| {
                projected(p, self.tx)
            })
            .map_err(|e| e.to_string())?;
        let misses = ranges.misses(grid, arc.long_path, has_opposite, frame.incomplete);
        for ((cell, best), miss) in frame.cells.iter_mut().zip(primary).zip(misses) {
            cell.best = best;
            if cell.best.is_none() {
                cell.miss = miss;
            }
            if cell.best.is_some() && self.include_reference() {
                cell.antenna = Some(0);
            }
        }
        if self.tx.horizon.is_some() {
            for (cell, open) in frame
                .cells
                .iter_mut()
                .zip(self.powers(self.clear, &selected, arc)?)
            {
                cell.blocked = open.is_some() && cell.best.is_none();
            }
        }
        // Verify exclusions at the actual receiver, not at a nearby launch
        // vertex. Reuse this survey's triangles without tracing more rays.
        if self.compare_arcs
            && filtered
            && frame.cells.iter().any(|c| !c.blocked && c.best.is_none())
        {
            let mut both = arc;
            both.off_gc.policy = hf_raytracers::PathPolicy::Automatic;
            let open = self.powers(self.tx, &selected, both)?;
            for (cell, power) in frame.cells.iter_mut().zip(open) {
                if power.is_some() && cell.best.is_none() && !cell.blocked {
                    cell.miss = Reason::Route;
                }
            }
        }
        if self.compare_arcs && has_opposite {
            let other = ArcProjection {
                long_path: !arc.long_path,
                ..arc
            };
            for (cell, power) in frame
                .cells
                .iter_mut()
                .zip(self.powers(self.tx, &selected, other)?)
            {
                cell.opposite_dbm1 = power;
            }
        }
        if self.alternatives.len() > 1 {
            let mut scores: Vec<_> = frame
                .cells
                .iter()
                .map(|c| c.antenna.and_then(|_| c.best.as_ref().map(|p| p.dbm1)))
                .collect();
            for (i, alt) in self.alternatives.iter().enumerate().skip(1) {
                let station = self.with_pattern(alt);
                for (j, power) in self
                    .powers(&station, &selected, arc)?
                    .into_iter()
                    .enumerate()
                {
                    if power > scores[j] {
                        scores[j] = power;
                        frame.cells[j].antenna = Some(i);
                    }
                }
            }
        }
        Ok(landings)
    }

    fn with_pattern(&self, alt: &Station) -> Station {
        Station {
            antenna: alt.antenna.clone(),
            orientation_deg: alt.orientation_deg,
            horizon: if self.cfg.options.terrain {
                alt.horizon.clone()
            } else {
                None
            },
            ..self.tx.clone()
        }
    }

    fn powers(
        &self,
        tx: &Station,
        selected: &AdaptiveSurvey,
        arc: ArcProjection<'_>,
    ) -> Result<Vec<Option<f64>>, String> {
        check(self.ctl)?;
        selected
            .deposit_arc_paths(&self.engine, tx, &self.service, arc, self.ctl, top_power)
            .map_err(|e| e.to_string())
    }

    fn home(&self, frame: &mut Frame, landings: Option<&[[bool; 2]]>) -> Result<(), String> {
        for opposite in [false, true] {
            if opposite && !self.compare_arcs {
                break;
            }
            let indices = match landings {
                Some(raw) => refinement_cells(self.grid, &frame.cells, raw, opposite),
                None => (0..frame.cells.len()).collect(),
            };
            self.home_arc(frame, self.cfg.long_path != opposite, &indices)?;
        }
        Ok(())
    }

    // Keep comparisons independent of the selected arc's seed cap, pilot
    // bearings and refinement. A sweep only compares arcs on operating carriers.
    fn home_arc(
        &self,
        frame: &mut Frame,
        long_path: bool,
        indices: &[usize],
    ) -> Result<(), String> {
        let o = &self.cfg.options;
        let search = Search {
            long_path,
            elevation_deg: None,
            step_deg: o.search_step_deg,
            max_seeds: o.max_seeds,
            miss_km: o.miss_km,
            off_gc: self.cfg.off_gc,
        };
        let grid = self.grid;
        let mhz = self.engine.settings().mhz;
        // Radial order lets the batch solver share pilot fans along a bearing.
        for chunk in indices.chunks(self.engine.receiver_batch_size(search)) {
            check(self.ctl)?;
            let targets: Vec<_> = chunk
                .iter()
                .map(|&i| grid.point(self.tx.at, i / grid.ranges, i % grid.ranges))
                .collect();
            if self.engine.settings().method == Method::J {
                let receivers: Vec<_> = targets.iter().copied().map(Station::at).collect();
                let tracing = self.profile.raytrace();
                let rows = self
                    .engine
                    .diffraction_arc_batch(
                        self.clear,
                        &receivers,
                        &self.service,
                        o.width_km,
                        search,
                        self.ctl,
                    )
                    .map_err(|e| e.to_string())?;
                drop(tracing);
                for (i, (at, (pairs, limited))) in targets.iter().zip(rows).enumerate() {
                    check(self.ctl)?;
                    frame.incomplete |= limited;
                    if long_path == self.cfg.long_path && pairs.is_empty() {
                        frame.cells[chunk[i]].miss = if limited {
                            Reason::Limited
                        } else {
                            Reason::Pair
                        };
                    }
                    if let Some(recorder) = &mut frame.recorder {
                        for pair in &pairs {
                            recorder
                                .endpoint(&pair.lower.hit, self.tx, Source::Lower)
                                .map_err(storage_error)?;
                            recorder
                                .endpoint(&pair.upper.hit, self.tx, Source::Upper)
                                .map_err(storage_error)?;
                        }
                    }
                    let candidates = pairs.iter().map(|pair| {
                        let support = if pair.lower.hit.dbm1(self.clear, None, mhz)
                            >= pair.upper.hit.dbm1(self.clear, None, mhz)
                        {
                            &pair.lower
                        } else {
                            &pair.upper
                        };
                        Candidate {
                            hit: &support.hit,
                            class: support.deviation.class,
                            pair: Some(pair),
                            dbm1: pair.mean_dbm1,
                        }
                    });
                    self.receiver(frame, chunk[i], *at, long_path, candidates);
                }
            } else {
                let tracing = self.profile.raytrace();
                let batch = self
                    .engine
                    .connect_arc_batch(self.clear, &targets, search, self.ctl)
                    .map_err(|e| e.to_string())?;
                drop(tracing);
                for (i, set) in batch.iter().enumerate() {
                    frame.incomplete |= set.limited;
                    if let Some(recorder) = &mut frame.recorder {
                        for connection in &set.paths {
                            recorder
                                .endpoint(&connection.hit, self.tx, Source::Home)
                                .map_err(storage_error)?;
                        }
                    }
                    let fan = uses_fan(self.engine.settings().method);
                    let in_range = |el: f64| {
                        !fan || (grid.elevations[0]..=grid.elevations[grid.elevations.len() - 1])
                            .contains(&el)
                    };
                    if long_path == self.cfg.long_path {
                        let cell = &mut frame.cells[chunk[i]];
                        if !set.paths.is_empty()
                            && set.paths.iter().all(|p| !in_range(p.hit.launch.el_deg))
                        {
                            cell.miss = Reason::Elevation;
                        } else if set.limited && cell.miss != Reason::Route {
                            cell.miss = Reason::Limited;
                        } else if !fan && set.paths.is_empty() {
                            cell.miss = Reason::Stationary;
                        }
                    }
                    let candidates = set.paths.iter().filter_map(|p| {
                        if !in_range(p.hit.launch.el_deg) {
                            return None;
                        }
                        Some(Candidate {
                            hit: &p.hit,
                            class: p.deviation.class,
                            pair: None,
                            dbm1: p.hit.dbm1(self.clear, None, mhz)?,
                        })
                    });
                    self.receiver(frame, chunk[i], targets[i], long_path, candidates);
                }
            }
        }
        Ok(())
    }

    fn receiver<'h>(
        &self,
        frame: &mut Frame,
        i: usize,
        at: Geo,
        long_path: bool,
        candidates: impl Iterator<Item = Candidate<'h>>,
    ) {
        if long_path != self.cfg.long_path {
            frame.cells[i].opposite_dbm1 = candidates
                .filter(|c| c.clears(self.tx) && c.dbm1.is_finite())
                .map(|c| c.dbm1)
                .max_by(f64::total_cmp);
            return;
        }
        let mut selected = vec![];
        let mut clear = vec![];
        let mut seen = HashSet::new();
        for c in candidates {
            // Keep even a blocked path for other placements at station A.
            selected.push(c);
            if c.clears(self.tx) {
                // A refinement supplements receiver estimates only. Keep
                // fan bounce counts tied to the original launch survey.
                if !uses_fan(self.engine.settings().method) {
                    if let Some(pair) = c.pair {
                        self.bounces(frame, &pair.lower.hit, &mut seen);
                        self.bounces(frame, &pair.upper.hit, &mut seen);
                    } else {
                        self.bounces(frame, c.hit, &mut seen);
                    }
                }
                clear.push(c);
            }
        }
        let cell = &mut frame.cells[i];
        cell.blocked = !selected.is_empty() && clear.is_empty();
        if let Some((best, second_dbm1, class)) =
            strongest(&clear, |p| (p.dbm1, p.hit.delay_ms(), p.class))
        {
            let h = best.hit;
            let span = h
                .legs
                .iter()
                .map(|l| l.apex.norm() - EARTH)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                });
            cell.best = Some(Path {
                class,
                dbm1: best.dbm1,
                second_dbm1,
                takeoff: h.launch.el_deg,
                arrival: h.arrival.el_deg,
                gain: self.tx.gain(h.launch, h.tx_h).unwrap_or_default(),
                hops: h.hops,
                mode: mode(h.hops, span),
            });
        }
        if !self.alternatives.is_empty() {
            let mut score = f64::NEG_INFINITY;
            if self.include_reference() {
                if let Some(path) = &cell.best {
                    score = path.dbm1;
                    cell.antenna = Some(0);
                }
            }
            for (idx, alt) in self.alternatives.iter().enumerate().skip(1) {
                let station = self.with_pattern(alt);
                for c in selected.iter().filter(|c| c.clears(&station)) {
                    if let Some(power) = self
                        .rescore(c, at, &station)
                        .filter(|v| v.is_finite() && *v > score)
                    {
                        score = power;
                        cell.antenna = Some(idx);
                    }
                }
            }
        }
    }

    fn rescore(&self, c: &Candidate<'_>, at: Geo, tx: &Station) -> Option<f64> {
        let f = self.engine.settings().mhz;
        let Some(pair) = c.pair else {
            return c.hit.dbm1(tx, None, f);
        };
        // Repeat diffraction's residual phase correction with the same
        // geometric pair. Only the two pattern-weighted powers change.
        let l = &pair.lower.hit;
        let h = &pair.upper.hit;
        let phase = |p: &Hit| {
            let end = p.at.ecef(0.);
            let n = (1. - plasma_ratio(self.field.ne(end), f)).sqrt();
            p.phase_km + n * p.legs.last().unwrap().direction.dot(at.ecef(0.) - end)
        };
        let powers = [l.dbm1(tx, None, f)?, h.dbm1(tx, None, f)?].map(|db| 10f64.powf(db / 10.));
        let fold = UniformFold::from_pair(f, [phase(l), phase(h)], powers)?;
        let power = fold.mean_power(
            1.,
            self.cfg.options.width_km / pair.reference_offset_km,
            self.service.bandwidth_hz,
        );
        Some(10. * power.log10())
    }
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    hit: &'a Hit,
    class: PathClass,
    pair: Option<&'a FoldResult>,
    dbm1: f64,
}

impl Candidate<'_> {
    fn clears(&self, tx: &Station) -> bool {
        if let Some(pair) = self.pair {
            tx.clears_terrain(pair.lower.hit.launch) && tx.clears_terrain(pair.upper.hit.launch)
        } else {
            tx.clears_terrain(self.hit.launch)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hf_raytracers::{Chapman, PathPolicy, Pattern, Vec3};

    fn tx(gain: f32) -> Station {
        let mut station = Station::at(Geo::new(0., 175.));
        station.antenna = Some(Arc::new(
            Pattern::new(14., 0, vec![gain; 360 * 91], None).unwrap(),
        ));
        station
    }

    fn grid() -> Grid {
        Grid {
            bearings: 12,
            columns: 12,
            ranges: 100,
            radius_km: 10000.,
            elevations: (3..=28).map(f64::from).collect(),
        }
    }

    #[test]
    fn unsupported_medium_keeps_cpu_coverage() {
        struct Host;
        impl Medium for Host {
            fn ne(&self, p: Vec3) -> f64 {
                Chapman::default().ne(p)
            }
        }
        let frame = trace(
            &Host,
            &Settings::default(),
            Method::C,
            14.,
            &grid(),
            &tx(0.),
            &[],
            false,
            &Control::default(),
        )
        .unwrap();
        assert!(frame.gpu_fan.label().is_none() && frame.gpu_homing.label().is_none());
        assert!(frame.cells.iter().any(|c| c.best.is_some()));
    }

    #[test]
    #[ignore = "requires a physical compute adapter"]
    fn gpu_map_sweep_and_volume_refinement() {
        let mut cfg = Settings::default();
        cfg.options.max_hops = 1;
        let run = |cfg: &Settings, g: &Grid, method| {
            trace(
                &Chapman::default(),
                cfg,
                method,
                14.,
                g,
                &tx(0.),
                &[],
                false,
                &Control::default(),
            )
            .unwrap()
        };
        let sweep = run(&cfg, &grid(), Method::C);
        eprintln!("Map fan {:?}", sweep.gpu_fan);
        assert!(sweep.gpu_fan.label().is_some() && sweep.gpu_homing.label().is_none());
        assert!(sweep.cells.iter().any(|c| c.best.is_some()));

        assert_eq!(sweep.extra_launches, 0);
        cfg.adaptive_launches = true;
        let mut wide = grid();
        wide.elevations.extend([45., 60., 75.]);
        for geometry in [Geometry::Sweep, Geometry::Volume] {
            cfg.geometry = geometry;
            for method in [Method::C, Method::D, Method::E, Method::I, Method::K] {
                let frame = run(&cfg, &wide, method);
                eprintln!(
                    "{geometry:?} {method:?} {:?}, {} extra launches",
                    frame.gpu_fan, frame.extra_launches
                );
                assert!(frame.gpu_fan.label().is_some());
                if method == Method::C {
                    // A second wave is required to trace the newly selected samples.
                    assert!(frame.gpu_fan.cubecl + frame.gpu_fan.wgpu > 1);
                }
                assert!((1..=cfg.sampling(&wide).max_extra).contains(&frame.extra_launches));
                assert!(frame.cells.iter().any(|c| c.best.is_some()));
                let legs = frame.paths.as_ref().unwrap().legs();
                let launches: HashSet<_> = legs
                    .iter()
                    .filter(|leg| leg.count >= 2)
                    .map(|leg| leg.launch)
                    .collect();
                assert_eq!(
                    launches.len(),
                    wide.bearings * wide.elevations.len() + frame.extra_launches,
                    "{method:?}"
                );
            }
        }
        cfg.adaptive_launches = false;
        cfg.refine = true;
        cfg.options.search_step_deg = 2.;
        let sparse = Grid {
            columns: 4,
            ranges: 4,
            radius_km: 4000.,
            elevations: vec![0.5, 10., 80.],
            ..grid()
        };
        let refined = run(&cfg, &sparse, Method::P);
        eprintln!("Map refinement {:?}", refined.gpu_homing);
        // P traces the sparse fan before homing the gaps with the same engine.
        assert!(refined.gpu_fan.label().is_some());
        assert!(refined.gpu_homing.label().is_some());
        assert!(refined.cells.iter().any(|c| c.best.is_some()));
    }

    #[test]
    fn refinement_targets_only_unblocked_gaps_and_wraps_at_north() {
        let grid = Grid {
            columns: 4,
            ranges: 4,
            ..grid()
        };
        let mut cells = vec![Cell::default(); 16];
        cells[0].best = Some(Path {
            class: PathClass::GreatCircle,
            dbm1: -100.,
            second_dbm1: None,
            takeoff: 20.,
            arrival: 20.,
            gain: 0.,
            hops: 1,
            mode: "1F2".into(),
        });
        cells[1].blocked = true;
        cells[12].opposite_dbm1 = Some(-140.);
        let mut landings = [[false; 2]; 16];
        landings[10] = [true, true];
        assert_eq!(
            refinement_cells(&grid, &cells, &landings, false),
            vec![4, 10, 12]
        );
        assert_eq!(refinement_cells(&grid, &cells, &landings, true), vec![0]);
        cells[0].opposite_dbm1 = Some(-130.);
        assert!(refinement_cells(&grid, &cells, &landings, true).is_empty());
    }

    #[test]
    fn refinement_recovers_sparse_returns_without_replacing_fan_or_recounting_bounces() {
        let mut cfg = Settings {
            geometry: Geometry::Sweep,
            ..Settings::default()
        };
        cfg.options.max_hops = 1;
        cfg.options.search_step_deg = 1.;
        let g = Grid {
            columns: 4,
            ranges: 4,
            radius_km: 4000.,
            elevations: vec![0.5, 10., 80.],
            ..grid()
        };
        let run = |cfg: &Settings| {
            trace(
                &Chapman::default(),
                cfg,
                Method::G,
                14.,
                &g,
                &tx(0.),
                &[tx(0.), tx(4.)],
                true,
                &Control::default(),
            )
            .unwrap()
        };
        let fan = run(&cfg);
        cfg.refine = true;
        let refined = run(&cfg);
        assert_eq!(fan.sky, refined.sky);
        assert_eq!(fan.ground, refined.ground);
        let mut preserved = 0;
        let mut recovered = 0;
        for (old, new) in fan.cells.iter().zip(&refined.cells) {
            if let Some(p) = &old.best {
                assert_eq!(p.dbm1, new.best.as_ref().unwrap().dbm1);
                preserved += 1;
            } else if new.best.is_some() {
                assert_eq!(new.antenna, Some(1));
                recovered += 1;
            }
            assert!(new.opposite_dbm1.is_none());
        }
        assert!(preserved > 0 && recovered > 0);

        cfg.adaptive_launches = true;
        let combined = run(&cfg);
        cfg.refine = false;
        let adaptive = run(&cfg);
        assert!(adaptive.extra_launches > 0);
        assert_eq!(combined.extra_launches, adaptive.extra_launches);
        assert_eq!(combined.sky, adaptive.sky);
        assert_eq!(combined.ground, adaptive.ground);
        for (old, new) in adaptive.cells.iter().zip(&combined.cells) {
            if let Some(p) = &old.best {
                assert_eq!(p.dbm1, new.best.as_ref().unwrap().dbm1);
            }
        }
    }

    #[test]
    fn fan_separates_terrain_from_missing_coverage_and_rescores_antennas() {
        let mut cfg = Settings::default();
        cfg.options.max_hops = 2;
        let g = grid();
        let mut a = tx(2.);
        let mut obstructed = tx(20.);
        obstructed.horizon = Some(vec![89.; 4].into());
        let run = |settings: &Settings, station: &Station| {
            trace(
                &Chapman::default(),
                settings,
                Method::G,
                14.,
                &g,
                station,
                &[station.clone(), tx(8.), obstructed.clone()],
                true,
                &Control::default(),
            )
            .unwrap()
        };
        let open = run(&cfg, &a);
        assert!(open.cells.iter().any(|c| c.best.is_some()));
        assert!(open.cells.iter().any(|c| c.best.is_none()));
        assert!(open.sky.iter().sum::<f32>() > open.ground.iter().sum::<f32>());
        assert!(open.ground.iter().sum::<f32>() > 0.);
        for c in &open.cells {
            if let Some(p) = &c.best {
                assert!((p.gain - 2.).abs() < 1e-8);
                assert_eq!(c.antenna, Some(1));
                assert_eq!(p.mode, format!("{}F2", p.hops));
                assert!(p.takeoff > 0. && p.arrival > 0.);
            }
        }
        cfg.long_path = true;
        let long = run(&cfg, &a);
        cfg.long_path = false;
        a.horizon = Some(vec![89.; 4].into());
        let blocked = run(&cfg, &a);
        assert!(blocked.sky.iter().all(|v| *v == 0.));
        for (i, c) in open.cells.iter().enumerate() {
            assert_eq!(c.best.is_some(), blocked.cells[i].blocked);
            assert!(blocked.cells[i].best.is_none());
            assert_eq!(c.antenna, blocked.cells[i].antenna);
            assert!(long.cells[i].best.is_none());
            assert_eq!(long.cells[i].opposite_dbm1, c.best.as_ref().map(|p| p.dbm1));
            if c.best.is_some() {
                assert_eq!(blocked.cells[i].no_path_reason(), Reason::Terrain);
                assert_eq!(long.cells[i].no_path_reason(), Reason::OtherArc);
            }
        }
    }

    #[test]
    fn narrow_tx_null_between_launch_bearings_matches_the_gain_layer() {
        let g = grid();
        // The first cell is at 15° between rays launched at 0° and 30°.
        let mut pattern = vec![0.; 360 * 91];
        for row in pattern.chunks_exact_mut(360) {
            row[345] = -30.;
        }
        let mut directional = tx(0.);
        directional.antenna = Some(Arc::new(Pattern::new(14., 0, pattern, None).unwrap()));
        let run = |a: &Station| {
            trace(
                &Chapman::default(),
                &Settings {
                    geometry: Geometry::Sweep,
                    ..Settings::default()
                },
                Method::G,
                14.,
                &g,
                a,
                &[a.clone(), tx(-5.)],
                false,
                &Control::default(),
            )
            .unwrap()
        };
        let isotropic = run(&tx(0.));
        let with_null = run(&directional);
        let mut checked = 0;
        for (reference, cell) in isotropic.cells.iter().zip(&with_null.cells).take(g.ranges) {
            if let Some(path) = &reference.best {
                let actual = cell.best.as_ref().unwrap();
                assert!((actual.gain + 30.).abs() < 1e-5);
                assert!((actual.dbm1 - path.dbm1 - actual.gain).abs() < 1e-5);
                assert_eq!(cell.antenna, Some(1));
                checked += 1;
            }
        }
        assert!(checked > 0);
    }

    #[test]
    fn shared_prefixes_and_mesh_edges_do_not_create_extra_bounces_or_echoes() {
        let g = Grid {
            elevations: vec![6., 7., 8.],
            ranges: 200,
            ..grid()
        };
        let mut cfg = Settings {
            geometry: Geometry::Sweep,
            ..Settings::default()
        };
        cfg.options.max_hops = 2;
        // All launches have two returns. The first turn appears in both
        // hits, and only the first ground contact is an actual reflection.
        let frame = trace(
            &Chapman::default(),
            &cfg,
            Method::G,
            14.,
            &g,
            &tx(0.),
            &[],
            false,
            &Control::default(),
        )
        .unwrap();
        let shots = (g.bearings * g.elevations.len()) as f32;
        assert_eq!(frame.sky.iter().sum::<f32>(), 2. * shots);
        assert_eq!(frame.ground.iter().sum::<f32>(), shots);
        let arrivals: Vec<_> = frame.cells.iter().filter_map(|c| c.best.as_ref()).collect();
        assert!(arrivals.iter().any(|p| p.hops == 1));
        assert!(arrivals.iter().any(|p| p.hops == 2));
        // In this monotone interval the two footprints do not overlap.
        assert!(arrivals.iter().all(|p| p.second_dbm1.is_none()));
    }

    #[test]
    fn unassigned_reference_cannot_beat_real_placements() {
        let a = Station::at(tx(0.).at);
        for method in [Method::G, Method::F] {
            let g = Grid {
                columns: 4,
                ranges: 1,
                radius_km: if method == Method::F {
                    2. * 1238.18115646
                } else {
                    4_000.
                },
                ..grid()
            };
            let mut cfg = Settings::default();
            cfg.options.max_hops = 1;
            let run = |alt: &[Station]| {
                trace(
                    &Chapman::default(),
                    &cfg,
                    method,
                    14.,
                    &g,
                    &a,
                    alt,
                    false,
                    &Control::default(),
                )
                .unwrap()
            };
            let reference = run(std::slice::from_ref(&a));
            let real = run(&[a.clone(), tx(-9.), tx(-6.)]);
            for (r, c) in reference.cells.iter().zip(&real.cells) {
                assert_eq!(r.antenna, Some(0));
                assert_eq!(c.antenna, Some(2));
                assert_eq!(r.best.as_ref().unwrap().dbm1, c.best.as_ref().unwrap().dbm1);
            }
        }
    }

    #[test]
    fn fans_keep_antipodal_brackets_and_reverse_the_launch_bearing() {
        let mut cfg = Settings::default();
        cfg.options.max_hops = 6;
        let g = Grid {
            radius_km: PI * EARTH,
            ranges: 200,
            elevations: vec![0.5, 3., 5.5],
            ..grid()
        };
        // A 6-hop return on each side of the antipode sits between two
        // sampled elevations whose endpoints land on opposite bearings.
        let mut tx = tx(0.);
        let mut pattern = vec![0.; 360 * 91];
        for row in pattern.chunks_exact_mut(360) {
            row[345] = 8.;
            row[165] = -8.;
        }
        tx.antenna = Some(Arc::new(Pattern::new(14., 0, pattern, None).unwrap()));
        for geometry in [Geometry::Sweep, Geometry::Volume] {
            cfg.geometry = geometry;
            let frame = trace(
                &Chapman::default(),
                &cfg,
                Method::G,
                14.,
                &g,
                &tx,
                &[],
                true,
                &Control::default(),
            )
            .unwrap();
            let cell = &frame.cells[g.ranges - 1];
            let best = cell.best.as_ref().unwrap();
            assert_eq!(best.hops, 6);
            // Volume projection recovers bearing from a landing near the
            // antipode. The f32 GPU endpoint can shift this steep antenna
            // pattern (8 dB per degree) by a fraction of a millidecibel.
            let tolerance_db = if geometry == Geometry::Volume && frame.gpu_fan.label().is_some() {
                0.001
            } else {
                1e-6
            };
            assert!(
                (best.gain - 8.).abs() < tolerance_db,
                "{geometry:?} {best:?}"
            );
            assert!((best.dbm1 - cell.opposite_dbm1.unwrap() - 16.).abs() < 0.5);
            assert!(best.second_dbm1.is_none());
        }
    }

    #[test]
    fn long_and_short_arcs_are_compared_at_the_same_receiver() {
        let mut cfg = Settings::default();
        cfg.options.max_hops = 14;
        let g = Grid {
            radius_km: PI * EARTH,
            ..grid()
        };
        let run = |settings: &Settings| {
            trace(
                &Chapman::default(),
                settings,
                Method::G,
                14.,
                &g,
                &tx(0.),
                &[],
                true,
                &Control::default(),
            )
            .unwrap()
        };
        let short = run(&cfg);
        cfg.long_path = true;
        let long = run(&cfg);
        assert!(long
            .cells
            .iter()
            .any(|c| c.best.is_some() && c.opposite_dbm1.is_some()));
        for (a, b) in short.cells.iter().zip(&long.cells) {
            assert_eq!(a.opposite_dbm1, b.best.as_ref().map(|p| p.dbm1));
            assert_eq!(b.opposite_dbm1, a.best.as_ref().map(|p| p.dbm1));
        }
    }

    #[test]
    fn capped_homing_finds_long_returns_without_changing_the_selected_arc() {
        let mut cfg = Settings {
            geometry: Geometry::Sweep,
            ..Settings::default()
        };
        cfg.options.max_hops = 16;
        cfg.options.search_step_deg = 1.;
        // Even the one-seed-per-hop guesses for the short arc would
        // exhaust this budget before reaching the first long-arc bracket.
        cfg.options.max_seeds = 4;
        let g = Grid {
            columns: 1,
            ranges: 1,
            radius_km: PI * EARTH,
            elevations: vec![0.1, 90.],
            ..grid()
        };
        let field = Chapman::default();
        let station = tx(0.);
        let ctl = Control::default();
        let run = |settings: &Settings, compare| {
            // Exercise G's targeted endpoint search independently of the
            // fan projection. Both arcs have an unprojected sample here.
            let task = Task {
                profile: &Profile::default(),
                field: &field,
                engine: Engine::new(
                    &field,
                    hf_raytracers::Settings {
                        method: Method::G,
                        geometry: settings.geometry,
                        mhz: 14.,
                        max_hops: settings.options.max_hops,
                        paths: false,
                        ..Default::default()
                    },
                )
                .unwrap(),
                cfg: settings,
                grid: &g,
                tx: &station,
                clear: &station,
                alternatives: &[],
                compare_arcs: compare,
                ctl: &ctl,
                service: Service::default(),
            };
            let mut frame = Frame::empty(1);
            task.home(&mut frame, Some(&[[true, true]])).unwrap();
            frame.cells.remove(0)
        };
        let short = run(&cfg, true);
        cfg.long_path = true;
        let long = run(&cfg, true);
        let selected_only = run(&cfg, false);
        let l = long.best.unwrap();
        assert!(l.hops > 4);
        assert_eq!(Some(l.dbm1), short.opposite_dbm1);
        assert_eq!(Some(short.best.unwrap().dbm1), long.opposite_dbm1);
        assert_eq!(selected_only.best.unwrap().dbm1, l.dbm1);
        assert!(selected_only.opposite_dbm1.is_none());
    }

    #[test]
    fn volume_fan_route_filters_partition_the_projected_arrivals() {
        struct Tilt;
        impl Medium for Tilt {
            fn ne(&self, p: Vec3) -> f64 {
                Chapman {
                    hm_km: 300. + 0.02 * p.2,
                    ..Chapman::default()
                }
                .ne(p)
            }
        }
        let mut cfg = Settings::default();
        cfg.geometry = Geometry::Volume;
        cfg.options.max_hops = 1;
        cfg.off_gc.policy = PathPolicy::OffGreatCircleOnly;
        cfg.off_gc.threshold_km = 5.;
        let run = |field: &dyn Medium, cfg: &Settings| {
            trace(
                field,
                cfg,
                Method::C,
                14.,
                &grid(),
                &tx(0.),
                &[],
                true,
                &Control::default(),
            )
            .unwrap()
        };
        assert!(run(&Chapman::default(), &cfg)
            .cells
            .iter()
            .all(|c| c.best.is_none()));
        for adaptive in [false, true] {
            cfg.adaptive_launches = adaptive;
            cfg.off_gc.policy = PathPolicy::OffGreatCircleOnly;
            let tilted = run(&Tilt, &cfg);
            assert_eq!(tilted.extra_launches > 0, adaptive);
            let launches: HashSet<_> = tilted
                .paths
                .as_ref()
                .unwrap()
                .legs()
                .iter()
                .filter(|r| r.source == Source::Fan && r.count >= 2)
                .map(|r| r.launch)
                .collect();
            assert_eq!(
                launches.len(),
                grid().bearings * grid().elevations.len() + tilted.extra_launches
            );
            assert!(tilted.cells.iter().any(|c| c.best.is_some()));
            assert!(tilted.ground.iter().all(|v| *v == 0.));
            assert!(tilted.sky.iter().any(|v| *v > 0.));
            cfg.off_gc.policy = PathPolicy::GreatCircleOnly;
            let direct = run(&Tilt, &cfg);
            cfg.off_gc.policy = PathPolicy::Automatic;
            let both = run(&Tilt, &cfg);
            let power = |c: &Cell| c.best.as_ref().map(|p| p.dbm1);
            assert!(direct.cells.iter().any(|c| c.best.is_some()));
            for (i, c) in both.cells.iter().enumerate() {
                let (a, b) = (power(&direct.cells[i]), power(&tilted.cells[i]));
                assert_eq!(power(c), if a > b { a } else { b });
                if let Some(best) = &c.best {
                    let expected = match a.partial_cmp(&b).unwrap() {
                        std::cmp::Ordering::Greater => PathClass::GreatCircle,
                        std::cmp::Ordering::Less => PathClass::OffGreatCircle,
                        std::cmp::Ordering::Equal => PathClass::Indeterminate,
                    };
                    assert_eq!(best.class, expected);
                }
                for filtered in [&direct.cells[i], &tilted.cells[i]] {
                    if filtered.best.is_none() {
                        assert_eq!(filtered.no_path_reason() == Reason::Route, c.best.is_some());
                    }
                }
            }
        }
    }

    #[test]
    fn volume_endpoint_solvers_keep_both_airy_supports_and_stationary_paths() {
        let mut cfg = Settings::default();
        cfg.options.max_hops = 1;
        cfg.options.search_step_deg = 1.;
        cfg.options.max_seeds = 96;
        cfg.options.miss_km = 0.5;
        let g = Grid {
            columns: 1,
            ranges: 1,
            radius_km: 2. * 1238.18115646,
            ..grid()
        };
        for method in [Method::F, Method::J] {
            let frame = trace(
                &Chapman::default(),
                &cfg,
                method,
                14.,
                &g,
                &tx(0.),
                &[],
                false,
                &Control::default(),
            )
            .unwrap();
            let archive = frame.paths.unwrap();
            let legs = archive.legs();
            assert!(!legs.is_empty(), "{method:?} {:?}", frame.cells);
            assert!(legs
                .iter()
                .all(|l| l.count > 1 && l.metrics.delay_ms.is_some()));
            if method == Method::J {
                assert!(legs.iter().any(|l| l.source == Source::Lower));
                assert_eq!(
                    legs.iter().filter(|l| l.source == Source::Lower).count(),
                    legs.iter().filter(|l| l.source == Source::Upper).count()
                );
            } else {
                assert!(legs.iter().all(|l| l.source == Source::Home));
            }
        }
    }

    #[test]
    fn stationary_and_airy_always_use_endpoint_searches() {
        let mut cfg = Settings {
            geometry: Geometry::Sweep,
            ..Settings::default()
        };
        cfg.options.max_hops = 1;
        cfg.options.search_step_deg = 1.;
        cfg.options.max_seeds = 96;
        cfg.options.miss_km = 0.5;
        let g = Grid {
            columns: 1,
            ranges: 1,
            radius_km: 2. * 1238.18115646,
            ..grid()
        };
        let a = tx(0.);
        let mut obstructed = tx(12.);
        obstructed.horizon = Some(vec![89.; 4].into());
        for method in [Method::F, Method::J] {
            let result = trace(
                &Chapman::default(),
                &cfg,
                method,
                14.,
                &g,
                &a,
                &[a.clone(), tx(6.), obstructed.clone()],
                false,
                &Control::default(),
            )
            .unwrap();
            let c = &result.cells[0];
            assert!(
                c.best
                    .as_ref()
                    .is_some_and(|p| p.hops == 1 && p.dbm1.is_finite()),
                "{method:?} {c:?}"
            );
            assert_eq!(c.antenna, Some(1));
            assert_eq!(result.ground[0], 0.);
            let blocked = trace(
                &Chapman::default(),
                &cfg,
                method,
                14.,
                &g,
                &obstructed,
                &[obstructed.clone(), a.clone()],
                false,
                &Control::default(),
            )
            .unwrap();
            assert!(blocked.cells[0].blocked && blocked.cells[0].best.is_none());
            assert_eq!(blocked.cells[0].antenna, Some(1));
        }
        cfg.options.max_seeds = 1;
        let limited = trace(
            &Chapman::default(),
            &cfg,
            Method::J,
            14.,
            &g,
            &a,
            &[],
            false,
            &Control::default(),
        )
        .unwrap();
        assert!(limited.incomplete && limited.cells[0].best.is_none());
        assert_eq!(limited.cells[0].no_path_reason(), Reason::Limited);
    }

    #[test]
    fn delayed_path_and_layer_classification() {
        let paths = [(-80., 1.), (-81., 1.1), (-90., 1.6), (-96., 2.)];
        let (_, second, _) = strongest(&paths, |p| (p.0, p.1, PathClass::GreatCircle)).unwrap();
        assert_eq!(second, Some(-90.));
        let tied = [
            (-80., 1., PathClass::GreatCircle),
            (-80., 1., PathClass::OffGreatCircle),
        ];
        assert_eq!(
            strongest(&tied, |p| *p).unwrap().2,
            PathClass::Indeterminate
        );
        assert_eq!(mode(1, (100., 100.)), "1E");
        assert_eq!(mode(2, (120., 300.)), "Mixed");
        assert_eq!(mode(2, (240., 310.)), "2F2");
    }
}
