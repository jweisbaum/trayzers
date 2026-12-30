//! Small, copyable catalogue keys. The completed runs own the cell values.
use super::{Geometry, Maps, Method, Metric, Raster, State};
use crate::{
    geo::LatLon,
    raster::{Gradient, ValueRange},
};
use chrono::{DateTime, Utc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Output {
    run: u64,
    method: Method,
    metric: Metric,
    volume: bool,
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
        let method = super::super::ui::method_name(self.method);
        format!("{geometry} Raytrace #{}, {method}", self.run)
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
        self.record(maps, valid);
        self.current = Some((id, 0, 0));
        self.texture = None;
        self.editor = None;
        self.threshold = None;
        self.opacity = None;
        self.gradient = Gradient::Native;
    }

    // Imports use the usual catalogue indexing without changing the map or editor.
    fn record(&mut self, maps: Maps, valid: DateTime<Utc>) {
        let id = maps.id;
        self.entries.retain(|entry| entry.output.run != id);
        for (m, (method, rasters)) in maps.methods.iter().enumerate() {
            for (r, raster) in rasters.iter().enumerate() {
                let bounds = ValueRange::of_values(&raster.values);
                let output = Output {
                    run: id,
                    method: *method,
                    metric: raster.metric,
                    volume: maps.settings.geometry == Geometry::Volume,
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

    pub(in crate::raytraces) fn export_result(&self, id: u64) -> Option<(Maps, DateTime<Utc>)> {
        let time = self.entries.iter().find(|e| e.output.run == id)?.valid;
        Some((self.runs.iter().find(|r| r.id == id)?.clone(), time))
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
    ) -> impl Iterator<Item = (u64, String, String)> + '_ {
        self.runs.iter().map(|r| {
            let label = if r.settings.options.ensemble {
                crate::i18n::tr("Ensemble").to_owned()
            } else {
                super::super::ui::method_name(r.settings.options.method)
            };
            let center = r.center;
            let details = if r.paths.is_empty() {
                "Raster only".to_owned()
            } else {
                let legs: usize = r.paths.iter().map(|a| a.legs().len()).sum();
                format!("{legs} ray legs · {} solver/frequency sets", r.paths.len())
            };
            (
                r.id,
                label,
                format!(
                    "{}   ·   A {:.4}°, {:.4}°   ·   {:.2}°   ·   {details}",
                    r.caption, center.lat, center.lon, r.radius_deg
                ),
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
        self.entries.iter().filter(|e| !e.output.empty).map(|e| (e.output, e.center))
    }

    // A .trz import assigns a new run number. Use the original run settings
    // and result identity to reconnect saved graphs independently of that number.
    pub(crate) fn graph_key(&self, o: Output) -> String {
        let caption = self.runs.iter().find(|r| r.id == o.run).map(|r| r.caption.as_str()).unwrap_or_default();
        format!("{:?}/{:?}/{}/{caption}", o.method, o.metric, o.volume)
    }

    pub fn outputs(&self, center: LatLon, tx_is_a: bool) -> impl Iterator<Item = Output> + '_ {
        self.entries
            .iter()
            .filter(move |e| tx_is_a && e.center == center)
            .map(|e| e.output)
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

impl Maps {
    pub(in crate::raytraces) fn validate_result(&self) -> Result<(), String> {
        let s = &self.settings;
        if !super::super::transfer::valid_center(self.center)
            || !matches!(s.geometry, Geometry::Sweep | Geometry::Volume)
            || !(4..=360).contains(&s.columns)
            || !(1..=240).contains(&s.ranges)
            || !(0.0..=180.).contains(&self.radius_deg)
            || !(1..=super::Method::ALL.len()).contains(&self.methods.len())
        {
            return Err("Invalid raytrace map dimensions or location.".into());
        }
        s.grid(self.radius_deg)?;
        let mut seen = std::collections::HashSet::new();
        for (method, rasters) in &self.methods {
            let mut metrics = std::collections::HashSet::new();
            if !s.options.methods().contains(method)
                || !seen.insert(method)
                || rasters.is_empty()
                || rasters.iter().any(|r| {
                    !metrics.insert(r.metric)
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
