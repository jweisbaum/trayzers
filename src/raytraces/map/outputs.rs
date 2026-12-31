//! Small, copyable catalogue keys. The completed runs own the cell values.
use super::{Geometry, Maps, Method, Metric, Raster, State};
use crate::{
    geo::LatLon,
    raster::{Gradient, ValueRange},
};
use chrono::{DateTime, Utc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Output {
    // Match the menu limit of 32 Unicode characters without borrowing a run.
    pub(crate) name: arrayvec::ArrayString<128>,
    run: u64,
    python_label: arrayvec::ArrayString<128>,
    method: Method,
    metric: Metric,
    volume: bool,
    long_path: bool,
    carrier_hz: Option<u32>,
    sweep: bool,
    pub empty: bool,
}

impl Output {
    pub fn parameter(self) -> &'static str {
        match self.metric {
            Metric::DBw => "Received power",
            Metric::TerrainPct => "Failures · Terrain",
            Metric::IonoPct => "Failures · No path",
            Metric::SignalPct => "Failures · Signal",
            _ => self.metric.label(),
        }
    }

    pub fn unit(self) -> &'static str {
        self.metric.unit()
    }

    pub fn dataset(self) -> String {
        let geometry = if self.volume { "3D" } else { "2.5D" };
        let method = if !matches!(self.method, Method::External(..)) || self.python_label.is_empty() {
            super::super::ui::method_name(self.method)
        } else {
            self.python_label.to_string()
        };
        let arc = if self.long_path {
            "Long Path"
        } else {
            "Short Path"
        };
        let frequency = match self.carrier_hz {
            Some(hz) => format!(" · {} MHz", f64::from(hz) / 1e6),
            None if self.sweep => format!(" · {}", crate::i18n::tr("Sweep")),
            None => String::new(),
        };
        super::super::named(&self.name, format!(
            "{geometry} Raytrace #{}, {method} · {}{frequency}",
            self.run,
            crate::i18n::tr(arc)
        ))
    }
}

pub(super) struct Entry {
    output: Output,
    position: (u64, usize, usize),
    center: LatLon,
    valid: DateTime<Utc>,
    bounds: Option<ValueRange>,
}

impl State {
    pub(super) fn install(&mut self, maps: Maps, valid: DateTime<Utc>) {
        let id = maps.id;
        let selected = self.current_output(maps.center, true);
        self.record(maps, valid);
        self.editor = None;
        // Only a rerun of the selected job can affect the displayed raster.
        // Resolve it by output key in case the metrics changed order or disappeared.
        if self.current.is_some_and(|(run, _, _)| run == id) {
            self.texture = None;
            self.select(selected);
        }
    }

    // Imports use the usual catalogue indexing without changing the map or editor.
    fn record(&mut self, mut maps: Maps, valid: DateTime<Utc>) {
        maps.valid = Some(valid);
        let id = maps.id;
        self.entries.retain(|entry| entry.output.run != id);
        let mut name = arrayvec::ArrayString::new();
        for ch in maps.settings.options.name.chars().take(32) {
            name.push(ch);
        }
        let mut python_label = arrayvec::ArrayString::new();
        for ch in maps.settings.options.python_label.chars() {
            if python_label.try_push(ch).is_err() { break; }
        }
        for (m, (method, rasters)) in maps.methods.iter().enumerate() {
            for (r, raster) in rasters.iter().enumerate() {
                let bounds = ValueRange::of_values(&raster.values);
                let output = Output {
                    name,
                    python_label,
                    run: id,
                    method: *method,
                    metric: raster.metric,
                    volume: maps.settings.geometry == Geometry::Volume,
                    carrier_hz: raster.carrier_hz.or_else(|| {
                        (!maps.settings.scanned())
                            .then(|| (maps.settings.options.mhz * 1e6).round() as u32)
                    }),
                    sweep: maps.settings.scanned(),
                    long_path: maps.settings.long_path,
                    empty: bounds.is_none(),
                };
                self.entries.push(Entry {
                    output,
                    position: (id, m, r),
                    center: maps.center,
                    valid,
                    bounds,
                });
            }
        }
        if let Some(old) = self.runs.iter_mut().find(|r| r.id == id) {
            *old = maps;
        } else {
            self.next_id = self.next_id.max(id);
            self.runs.push(maps);
        }
        self.revision += 1;
    }

    pub(in crate::raytraces) fn import_result(
        &mut self,
        mut run: Maps,
        valid: DateTime<Utc>,
    ) -> u64 {
        let id = self.next_id + 1;
        run.id = id;
        self.record(run, valid);
        id
    }

    pub(in crate::raytraces) fn export_result(
        &self,
        id: u64,
        rays_only: bool,
    ) -> Option<(Maps, DateTime<Utc>)> {
        let run = self.runs.iter().find(|r| r.id == id)?;
        let valid = run.valid?;
        if !rays_only || run.methods.is_empty() {
            return Some((run.clone(), valid));
        }
        // Avoid cloning large raster grids just to discard them. Preserve
        // stream order, including all carriers for each solver.
        use super::super::transfer::methods::Id;
        let mut method_ids: Vec<Id> = Vec::new();
        for archive in &run.paths {
            if !method_ids.iter().any(|m| m.0 == archive.method) {
                method_ids.push(Id(archive.method));
            }
        }
        if method_ids.is_empty() {
            return None;
        }
        let settings = run.settings.without_rasters();
        Some((
            Maps {
                elapsed: run.elapsed,
                id,
                valid: Some(valid),
                settings,
                method_ids,
                methods: vec![],
                paths: run.paths.clone(),
                path_samples: run.path_samples.clone(),
                center: run.center,
                radius_deg: run.radius_deg,
                caption: run.caption.clone(),
                warnings: run.warnings.clone(),
            },
            valid,
        ))
    }

    pub(in crate::raytraces) fn first_output(&self, id: u64) -> Option<(LatLon, f64, Output)> {
        let run = self.runs.iter().find(|r| r.id == id)?;
        let first = self
            .entries
            .iter()
            .filter(|e| e.output.run == id)
            .min_by_key(|e| e.output.empty)?;
        Some((run.center, run.radius_deg, first.output))
    }

    pub(in crate::raytraces) fn result_rows(
        &self,
    ) -> impl Iterator<Item = (u64, String, String, bool)> + '_ {
        self.runs.iter().map(|r| {
            let label = if r.settings.options.ensemble {
                crate::i18n::tr("Ensemble").to_owned()
            } else {
                r.settings.options.result_method(r.settings.options.method)
            };
            let center = r.center;
            let details = if r.paths.is_empty() {
                crate::i18n::tr("Raster only").to_owned()
            } else {
                let legs: usize = r.paths.iter().map(|a| a.legs().len()).sum();
                let kind = if r.methods.is_empty() {
                    crate::i18n::tr("Rays only")
                } else {
                    crate::i18n::tr("Rays and rasters")
                };
                format!(
                    "{kind} · {legs} ray legs · {} solver/frequency sets",
                    r.paths.len()
                )
            };
            (
                r.id,
                label,
                format!(
                    "{}   ·   A {:.4}°, {:.4}°   ·   {:.2}°   ·   {details}",
                    r.caption, center.lat, center.lon, r.radius_deg
                ),
                r.paths.iter().any(|a| !a.legs().is_empty()),
            )
        })
    }

    pub(super) fn remove(&mut self, id: u64) {
        self.runs.retain(|r| r.id != id);
        self.entries.retain(|e| e.output.run != id);
        self.revision += 1;
        if self.current.is_some_and(|(selected, _, _)| selected == id) {
            self.select(None);
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Include inactive results at other stations for the graph catalogue.
    pub(crate) fn graph_outputs(&self) -> impl Iterator<Item = (Output, LatLon)> + '_ {
        self.entries
            .iter()
            .filter(|e| !e.output.empty)
            .map(|e| (e.output, e.center))
    }

    // A .trz import assigns a new run number. Use the original run settings
    // and result identity to reconnect saved graphs independently of that number.
    pub(crate) fn graph_key(&self, o: Output) -> String {
        let caption = self
            .runs
            .iter()
            .find(|r| r.id == o.run)
            .map(|r| r.caption.as_str())
            .unwrap_or_default();
        let mut key = format!("{:?}/{:?}/{}/{caption}", o.method, o.metric, o.volume);
        if let (true, Some(hz)) = (o.sweep, o.carrier_hz) {
            key.push_str(&format!("/{hz}"));
        }
        key
    }

    pub fn outputs(&self, center: LatLon, tx_is_a: bool) -> impl Iterator<Item = Output> + '_ {
        self.entries
            .iter()
            .filter(move |e| tx_is_a && e.center == center)
            .map(|e| e.output)
    }

    pub(crate) fn visible_output(&self, center: LatLon, tx_is_a: bool) -> Option<Output> {
        self.visible(center, tx_is_a)?;
        self.current_output(center, tx_is_a)
    }

    pub fn current_output(&self, center: LatLon, tx_is_a: bool) -> Option<Output> {
        let position = self.current?;
        self.entries
            .iter()
            .find(|e| tx_is_a && e.center == center && e.position == position)
            .map(|e| e.output)
    }

    pub fn select(&mut self, output: Option<Output>) {
        let next = output.and_then(|key| self.entry(key)).map(|e| e.position);
        if self.current != next {
            self.current = next;
            self.threshold = None;
            self.opacity = None;
            self.gradient = Gradient::Native;
            self.texture = None;
        }
    }

    pub fn set_appearance(
        &mut self,
        opacity: f32,
        threshold: Option<ValueRange>,
        gradient: Gradient,
    ) {
        let opacity = 0.78 * opacity;
        if self.opacity.unwrap_or(0.78) != opacity
            || self.threshold != threshold
            || self.gradient != gradient
        {
            self.gradient = gradient;
            self.opacity = Some(opacity);
            self.threshold = threshold;
            self.texture = None;
        }
    }

    fn entry(&self, output: Output) -> Option<&Entry> {
        self.entries.iter().find(|e| e.output == output)
    }

    pub fn valid(&self, output: Output) -> Option<DateTime<Utc>> {
        Some(self.entry(output)?.valid)
    }

    pub fn bounds(&self, output: Output) -> Option<ValueRange> {
        self.entry(output)?.bounds
    }

    fn lookup(&self, output: Output) -> Option<(&Maps, &Raster)> {
        let (id, m, r) = self.entry(output)?.position;
        let run = self.runs.iter().find(|run| run.id == id)?;
        Some((run, &run.methods[m].1[r]))
    }

    pub fn categories(&self, output: Output) -> &[String] {
        self.lookup(output)
            .map_or(&[], |(_, raster)| &raster.categories)
    }

    pub fn grid(&self, output: Output) -> Option<crate::raster::Grid> {
        let (run, raster) = self.lookup(output)?;
        let layout = crate::raster::Polar {
            center: run.center,
            radius_deg: run.radius_deg,
            columns: run.settings.columns,
            ranges: run.settings.ranges,
        };
        Some(crate::raster::Grid::Polar(
            layout,
            raster.values.as_slice().into(),
        ))
    }

    pub fn details(&self, output: Output) -> Option<String> {
        let (run, raster) = self.lookup(output)?;
        Some(format!("{}\n{}", run.caption, raster.note))
    }
}

// A Pytrazers custom sweep includes its end even when the final step is
// shorter, and optionally one fixed carrier. Test candidate omissions in
// linear time without expanding a possibly very fine frequency grid.
fn legacy_sweep(hz: &[u32]) -> Option<(u32, u32, u32, Option<u32>)> {
    let step = hz.get(1)?.checked_sub(hz[0])?;
    let irregular = hz
        .windows(2)
        .position(|pair| pair[1] - pair[0] != step)
        .map(|i| i + 1);
    // If the extra carrier is among the first two, it changes the step.
    // Otherwise it is the first deviation, or follows a short final step.
    'candidate: for skip in [None, Some(0), Some(1), irregular, Some(hz.len() - 1)] {
        let extra = skip.map(|i| hz[i]);
        let mut samples = hz.iter().copied().filter(|&f| Some(f) != extra);
        let first = samples.next()?;
        let mut last = samples.next()?;
        let step = last - first;
        let mut samples = samples.peekable();
        while let Some(next) = samples.next() {
            let delta = next - last;
            if delta > step || (delta < step && samples.peek().is_some()) {
                continue 'candidate;
            }
            last = next;
        }
        return Some((first, last, step, extra));
    }
    None
}

impl super::Settings {
    fn without_rasters(&self) -> Self {
        let mut s = self.clone();
        s.columns = 0;
        s.ranges = 0;
        // Pytrazers infers carriers from the original sweep fields. A list
        // entered in the desktop editor can have unrelated, stale range inputs.
        // Retain the exact plan and fill its older equivalent when one exists.
        if let super::super::FrequencyPlan::List(hz) = &s.options.plan {
            let mhz = |v| f64::from(v) / 1e6;
            if let &[one] = hz.as_slice() {
                s.sweep = super::Sweep::Off;
                s.best_frequency = false;
                s.options.mhz = mhz(one);
            } else if hz.iter().copied().map(mhz).eq(super::HF_BANDS_MHZ) {
                s.sweep = super::Sweep::HfBands;
                s.best_frequency = true;
            } else if let Some((start, stop, step, extra)) = legacy_sweep(hz) {
                let r = &mut s.options.ranges;
                r.start_mhz = mhz(start);
                r.stop_mhz = mhz(stop);
                r.step_mhz = mhz(step);
                s.best_frequency = extra.is_none();
                if let Some(fixed) = extra {
                    s.options.mhz = mhz(fixed);
                }
            }
        }
        s
    }
}

impl Maps {
    pub(in crate::raytraces) fn validate_result(&self) -> Result<(), String> {
        let s = &self.settings;
        if !super::super::transfer::valid_center(self.center)
            || !matches!(s.geometry, Geometry::Sweep | Geometry::Volume)
            || !(0.0..=180.).contains(&self.radius_deg)
            || self.radius_deg.to_radians() * crate::geo::EARTH_RADIUS_KM < 1.
        {
            return Err("Invalid raytrace grid dimensions or location.".into());
        }
        if !self.method_ids.is_empty() {
            let mut seen = std::collections::HashSet::new();
            if !self.methods.is_empty()
                || s.columns != 0
                || s.ranges != 0
                || self
                    .method_ids
                    .iter()
                    .any(|m| !s.options.methods().contains(&m.0) || !seen.insert(m.0))
            {
                return Err("Invalid or duplicate method in ray-only result.".into());
            }
            s.elevations()?;
            return Ok(());
        }
        if !(4..=720).contains(&s.columns)
            || !(1..=240).contains(&s.ranges)
            || !(1..=super::Method::ALL.len()).contains(&self.methods.len())
        {
            return Err("Invalid raytrace grid dimensions or location.".into());
        }
        s.grid(self.radius_deg)?;
        let samples = s.options.plan.samples(&s.options)?;
        let mut seen = std::collections::HashSet::new();
        for (method, rasters) in &self.methods {
            let mut metrics = std::collections::HashSet::new();
            if !s.options.methods().contains(method)
                || !seen.insert(method)
                || rasters.is_empty()
                || rasters.iter().any(|r| {
                    !metrics.insert((r.carrier_hz, r.metric))
                        || r.carrier_hz.is_some_and(|hz| {
                            !s.options.plan.multiple()
                                || samples
                                    .binary_search_by(|m| m.total_cmp(&(f64::from(hz) / 1e6)))
                                    .is_err()
                        })
                        || r.values.len() != s.columns * s.ranges
                        || r.values.iter().any(|v| v.is_infinite())
                })
            {
                return Err("Invalid raytrace method or raster cells.".into());
            }
        }
        Ok(())
    }
}

#[test]
fn ray_exports_keep_list_frequencies_for_current_and_legacy_readers() {
    use super::super::FrequencyPlan;
    for mhz in [
        vec![7.1],
        super::HF_BANDS_MHZ.to_vec(),
        vec![7.1, 14.1, 21.2],
        vec![7., 8., 9., 9.5],
        vec![7., 8., 8.75, 9., 10., 10.5],
        vec![4.25, 7., 8., 9., 10., 11.],
        vec![7., 7.25, 8., 9., 10., 11.],
    ] {
        let mut s = super::Settings::default();
        s.sweep = super::Sweep::Custom;
        s.best_frequency = true;
        s.options.plan =
            FrequencyPlan::List(mhz.iter().map(|&m| (m * 1e6_f64).round() as u32).collect());
        let mut saved = s.without_rasters();
        assert_eq!(saved.frequencies().unwrap(), mhz);
        saved.options.plan = FrequencyPlan::Single;
        assert_eq!(saved.frequencies().unwrap(), mhz);
    }
    assert!(legacy_sweep(&[1, 3, 9, 27, 81, 243]).is_none());
}
