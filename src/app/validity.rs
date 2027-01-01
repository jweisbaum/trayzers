//! Validity refers to the instant represented by the data, not when it was fetched.
use super::{map_rays::Key, Expanded, LayerSource, Raster, SliceLayer, TrayzersApp};
use crate::{i18n::tr, raytraces::Section};
use chrono::{DateTime, Datelike, Months, TimeDelta, Utc};

fn outside_window(time: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    (time - now).abs() > TimeDelta::minutes(30)
}

fn offset(time: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let (start, end, sign) = if time < now {
        (time, now, '-')
    } else {
        (now, time, '+')
    };
    // Count whole calendar months, including short months and leap years.
    let mut months =
        ((end.year() - start.year()) * 12 + end.month() as i32 - start.month() as i32) as u32;
    if start + Months::new(months) > end {
        months -= 1;
    }
    let rest = end - (start + Months::new(months));
    let parts = [
        (i64::from(months / 12), "yr"),
        (i64::from(months % 12), "mo"),
        (rest.num_days(), "d"),
        (rest.num_hours() % 24, "h"),
        (rest.num_minutes() % 60, "min"),
    ];
    let units = parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .take(2)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect::<Vec<_>>();
    format!("{sign}{}", units.join(" "))
}

impl TrayzersApp {
    pub(super) fn layer_time_warning(&self, ui: &mut egui::Ui) {
        if self.library.open
            || self.settings_open
            || self.benchmark.open
            || self.job_log.open
            || self.graphs.open
            || self.live_verify.open
        {
            return;
        }
        let now = Utc::now();
        let mut alerts = Vec::new();
        let mut check = |name: &str, time: Option<DateTime<Utc>>| {
            if let Some(t) = time.filter(|&t| outside_window(t, now)) {
                let offset = offset(t, now);
                let line = format!("{offset} · {name} · {} UTC", t.format("%Y-%m-%d %H:%M"));
                if !alerts.contains(&line) {
                    alerts.push(line);
                }
            }
        };
        let mut rasters = Vec::new();
        if matches!(self.expanded, None | Some(Expanded::Map(_))) || self.view_windows.has_map() {
            rasters = self.map_rasters.visible_sources();
            if !self.map_rasters.ray_field() {
                if let Some(k) = self.ray_maps.visible_output(self.center, self.tx_is_a) {
                    rasters.push(Raster::Raytrace(k));
                }
            }
            for key in self.map_rays.visible_keys() {
                match key {
                    Key::Slice(id) => {
                        if let Some((_, layer, _, _)) = self
                            .raytraces
                            .graph_layers()
                            .find(|(_, l, _, _)| l.id == id)
                        {
                            check(
                                &layer.name,
                                layer.utc.and_then(|t| DateTime::from_timestamp(t, 0)),
                            );
                        }
                    }
                    Key::Map(id) => {
                        if let Some(m) = self.ray_maps.graph_paths().find(|m| m.id() == id) {
                            check(
                                &format!("{} #{} · {} MHz", tr("Raytrace"), m.run, m.archive.mhz),
                                DateTime::from_timestamp(m.utc, 0),
                            );
                        }
                    }
                }
            }
        }
        if self.pane_enabled(Expanded::Slice)
            && (matches!(self.expanded, None | Some(Expanded::Slice)) || self.view_windows.contains(Expanded::Slice))
        {
            let (az_deg, max_km) = self.slice_path();
            let section = Section {
                center: self.center,
                az_deg,
                max_km,
            };
            for layer in self.raytraces.visible(section) {
                let time = layer.utc.and_then(|t| DateTime::from_timestamp(t, 0));
                if time.is_some_and(|t| outside_window(t, now))
                    && self
                        .slice_rays
                        .get(&layer.id)
                        .map_or(!layer.rays.is_empty(), |cache| {
                            cache.any_visible(layer, max_km)
                        })
                {
                    check(&layer.name, time);
                }
            }
            rasters.extend(self.slice_extra.iter().copied());
            // The additional fields (including saved models) are already in slice_extra.
            use Raster::*;
            rasters.extend(
                [
                    Aurora,
                    Drap,
                    Tec,
                    Fof2,
                    Gim,
                    WamipeTec,
                    WamipeFof2,
                    SoilMoisture,
                    AnomGlotecCcir,
                    AnomGlotecUrsi,
                    AnomWamipeCcir,
                    AnomWamipeUrsi,
                    AnomSwpcTec,
                    AnomSwpcMuf,
                ]
                .into_iter()
                .filter(|r| r.is_on(&self.slice_l)),
            );
            let config_time = |id: &str| {
                self.iono_configs
                    .items()
                    .iter()
                    .find(|c| c.id == id)
                    .and_then(|c| c.snapshot_time())
            };
            check(tr("Electron density"), self.slice_density.valid());
            let bands = SliceLayer::ALL.into_iter().filter_map(|row| {
                let i = row.index();
                self.model.slice_layer_on[i]
                    .then_some((row, self.model.slice_layer_src[i].as_ref()?))
            });
            for (row, src) in bands.chain(self.slice_heights.iter().map(|(r, s)| (*r, s))) {
                let (name, t) = match src {
                    LayerSource::Config { id, .. } => ("Model", config_time(id)),
                    LayerSource::Glotec { .. } => ("GloTEC", self.raster_epoch(Raster::Fof2)),
                    LayerSource::Wamipe { .. } => {
                        let p = self
                            .wamipe_profiles()
                            .and_then(|p| p.now.as_ref().map(|f| f.valid));
                        if row == SliceLayer::F {
                            check("WAM-IPE F2", self.raster_epoch(Raster::WamipeFof2));
                        }
                        ("WAM-IPE", p)
                    }
                };
                check(&format!("{name} · {}", row.label()), t);
            }
        }
        for r in rasters {
            if let Some(t) = self.raster_epoch(r).filter(|&t| outside_window(t, now)) {
                check(&r.slice_title(), Some(t));
            }
        }
        warning_label(ui, &alerts);
    }
}

fn warning_label(ui: &mut egui::Ui, alerts: &[String]) {
    let Some(first) = alerts.first() else { return };
    let width = (ui.available_width() * 0.67).min(420.);
    if width < 16. {
        return;
    }
    let suffix = if alerts.len() > 1 {
        format!(" (+{})", alerts.len() - 1)
    } else {
        String::new()
    };
    let text = format!("{}{} · {first}", tr("Valid time"), suffix);
    ui.allocate_ui_with_layout(
        egui::vec2(width, 22.),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .small()
                        .color(ui.visuals().error_fg_color),
                )
                .truncate()
                .show_tooltip_when_elided(false),
            )
            .on_hover_text(format!(
                "{} · ±30 min\n{}",
                tr("Valid time"),
                alerts.join("\n")
            ));
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_offsets_use_calendar_units_and_keep_short_warnings_precise() {
        let now: DateTime<Utc> = "2024-01-31T12:00:00Z".parse().unwrap();
        for (delta, text) in [(31, "31 min"), (90, "1 h 30 min"), (10175, "7 d 1 h")] {
            let end = now + TimeDelta::minutes(delta);
            assert_eq!(offset(end, now), format!("+{text}"));
            assert_eq!(offset(now, end), format!("-{text}"));
        }
        assert_eq!(offset(now + TimeDelta::days(29), now), "+1 mo");
        assert_eq!(offset(now + Months::new(14), now), "+1 yr 2 mo");
        assert_eq!(offset(now + TimeDelta::days(28), now), "+28 d");
    }
    #[test]
    fn a_truncated_warning_shows_only_the_detailed_tooltip() {
        let ctx = egui::Context::default();
        let alerts = vec!["-7 d 1 h · WAM-IPE Nowcast Capture · 2026-12-24 15:20 UTC".to_owned()];
        let mut pos = egui::Pos2::ZERO;
        let mut labels = vec![];
        for i in 0..12 {
            let input = egui::RawInput {
                time: Some(i as f64 * 0.25),
                events: if i == 1 {
                    vec![egui::Event::PointerMoved(pos)]
                } else {
                    vec![]
                },
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                ui.set_width(200.);
                pos = ui.next_widget_position() + egui::vec2(15., 10.);
                warning_label(ui, &alerts);
            });
            out.textures_delta.clear();
            labels = out
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((t.galley.text().to_owned(), t.galley.elided)),
                    _ => None,
                })
                .collect::<Vec<_>>();
        }
        assert!(labels.iter().any(|(_, elided)| *elided), "{labels:?}");
        let full = labels
            .iter()
            .filter(|(s, elided)| !elided && s.contains("WAM-IPE"))
            .collect::<Vec<_>>();
        assert_eq!(full.len(), 1, "{labels:?}");
        assert!(full[0].0.contains("±30 min"));
    }

    #[test]
    fn warn_only_beyond_thirty_minutes_in_either_direction() {
        let now = DateTime::from_timestamp(1_800_000_000, 0).unwrap();
        for sign in [-1, 1] {
            assert!(!outside_window(now + TimeDelta::seconds(1800 * sign), now));
            assert!(outside_window(now + TimeDelta::seconds(1801 * sign), now));
        }
    }
}
