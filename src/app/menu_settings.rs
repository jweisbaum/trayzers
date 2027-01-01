//! Only store UI preferences. Worker state, result IDs, clocks' computed
//! values, popup state and caches must never be carried into another session.
use super::{raster_picker::Choice, Raster, StationPick, TrayzersApp};
use crate::geo::LatLon;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Autosave {
    checked: Option<Instant>,
    saved: Value,
}

fn read<T: DeserializeOwned>(menu: &Value, key: &str) -> Option<T> {
    serde_json::from_value(menu.get(key)?.clone()).ok()
}

// JSON object keys must be strings. Use pairs for maps keyed by layer
// descriptors, and tolerate individual entries from older versions.
fn entries<K: Serialize, V: Serialize>(map: &HashMap<K, V>) -> Vec<(&K, &V)> {
    map.iter().collect()
}

fn restore_entries<K: DeserializeOwned + Eq + Hash, V: DeserializeOwned>(
    value: &Value,
    map: &mut HashMap<K, V>,
) {
    if let Some(entries) = value.as_array() {
        map.extend(
            entries
                .iter()
                .filter_map(|row| serde_json::from_value::<(K, V)>(row.clone()).ok()),
        );
    }
}

fn persistent(r: &Raster) -> bool {
    !matches!(r, Raster::Raytrace(_))
}

impl TrayzersApp {
    fn menu_snapshot(&self) -> Value {
        let mut algebra = self.algebra.clone();
        algebra.retain(persistent);
        let appearance: Vec<_> = self
            .map_rasters
            .appearance
            .iter()
            .filter(|(key, _)| !matches!(key, Choice::Layer(Some(Raster::Raytrace(_)))))
            .collect();
        let mut menu = json!({
            "stations": self.stations,
            "point_a": self.center_set.then_some(self.center),
            "point_b": self.slice_target,
            "raytracing": self.ray_panel.preferences(),
            "map_rays": self.map_rays.preferences,
            "algebra": algebra,
            "appearance": appearance,
            "density_ranges": entries(&self.raster_density.ranges),
            "derivative_heights": entries(&self.raster_density.derivative_heights),
            "frequency": self.model.f_mhz,
            "noise": self.model.noise,
            "slice_extra": self.slice_extra.iter().filter(|r| persistent(r)).collect::<Vec<_>>(),
            "slice_layers": self.model.slice_layer_on,
            "slice_sources": self.model.slice_layer_src,
            "slice_density": self.slice_density.enabled,
            "slice_density_source": self.slice_density.source,
        });
        macro_rules! save {
            ($($field:ident),*) => { $(menu[stringify!($field)] = json!(self.$field);)* };
        }
        save!(
            shortcuts,
            panel_open,
            right_panel_open,
            layers,
            search_mode,
            time_panel,
            chart_window,
            charts_on,
            tx_is_a,
            unsaved_height_m,
            adhoc_want,
            view_order,
            interactive,
            alt_globe,
            location_view,
            location_view_slot,
            ring_color,
            takeoff_min_deg,
            spot_cfg,
            top_az_deg,
            radius_deg,
            slice_open,
            slice_long_path,
            slice_height,
            slice_curved,
            slice_heights,
            slice_midpoints,
            slice_l,
            slice_soil,
            slice_soil_source,
            slice_mirror_hops,
            slice_terrain_a,
            slice_terrain_b,
            slice_borders
        );
        menu
    }

    pub(super) fn save_menu(&mut self, force: bool) {
        if self.screenshot.is_some()
            || (!force
                && self
                    .menu_save
                    .checked
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(10)))
        {
            return;
        }
        self.menu_save.checked = Some(Instant::now());
        let menu = self.menu_snapshot();
        if menu != self.menu_save.saved {
            if force && self.settings_open {
                self.settings_error = None;
            }
            match crate::compute::save_setting("menu", menu.clone()) {
                Ok(()) => self.menu_save.saved = menu,
                Err(error) if force && self.settings_open => self.settings_error = Some(error),
                Err(error) => log::warn!("{error}"),
            }
        }
    }

    pub(super) fn restore_menu(&mut self, startup: &crate::StartupOptions, menu: Value) {
        // Explicit launch flags have priority. Screenshot jobs are isolated
        // from the desktop preferences in both directions.
        if !menu.is_object() || startup.screenshot.is_some() {
            return;
        }
        macro_rules! load {
            ($($field:ident),*) => { $(if let Some(value) = read(&menu, stringify!($field)) {
                self.$field = value;
            })* };
        }
        load!(
            shortcuts,
            ring_color,
            takeoff_min_deg,
            view_order,
            location_view_slot,
            adhoc_want
        );
        self.takeoff_min_deg = self.takeoff_min_deg.clamp(0., 90.);
        self.location_view_slot = self.location_view_slot.min(1);
        if startup.clock.is_none() {
            load!(time_panel);
        }
        if startup.panel_open.is_none() {
            load!(panel_open, right_panel_open);
        }
        if startup.interactive.is_none() {
            load!(interactive, alt_globe);
        }
        if !startup.location_view {
            load!(location_view);
        }
        if startup.search.is_none() {
            load!(search_mode);
        }
        if startup.chart_window.is_none() {
            load!(chart_window);
        }
        if startup.charts.is_none() {
            load!(charts_on);
        }
        if startup.radius_deg.is_none() {
            load!(radius_deg);
            self.radius_deg = self
                .radius_deg
                .clamp(super::MIN_RADIUS_DEG, super::MAX_RADIUS_DEG);
        }
        if startup.top_az.is_none() {
            load!(top_az_deg);
        }
        if startup.layers.is_none() && startup.model_layer.is_none() {
            load!(layers, algebra);
            self.layers.density = self.layers.density.filter(|s| s.available());
            self.algebra.retain_available();
            self.algebra.h3_level = self.algebra.h3_level.min(6);
        }
        if startup.spots.is_empty()
            && startup.spots_window.is_none()
            && startup.spots_call.is_none()
        {
            load!(spot_cfg);
        }
        restore_entries(&menu["appearance"], &mut self.map_rasters.appearance);
        restore_entries(&menu["density_ranges"], &mut self.raster_density.ranges);
        restore_entries(
            &menu["derivative_heights"],
            &mut self.raster_density.derivative_heights,
        );
        if let Some(style) = read(&menu, "map_rays") {
            self.map_rays.preferences = style;
        }
        if let Some(mhz) = read::<f64>(&menu, "frequency") {
            self.model.f_mhz = mhz.clamp(0.1, 60.);
        }
        if let Some(noise) = read(&menu, "noise") {
            self.model.noise = noise;
        }
        self.ray_panel.restore(&menu["raytracing"]);

        if !startup.rx {
            load!(tx_is_a);
        }
        if startup.terrain_height_m.is_none() {
            load!(unsaved_height_m);
        }
        let [a, b] = read::<[Option<StationPick>; 2]>(&menu, "stations").unwrap_or_default();
        if startup.center.is_none() && startup.location.is_none() {
            if let Some(pick) = a {
                if self
                    .default_station_a
                    .as_ref()
                    .is_none_or(|id| id == &pick.location)
                {
                    self.use_station(0, pick.location, pick.placement);
                }
            } else if self.default_station_a.is_none() {
                if let Some(point) = read::<LatLon>(&menu, "point_a") {
                    self.set_station_a_point(point);
                }
            }
        }
        if startup.slice_target.is_none() && startup.second.is_none() && startup.slice_az.is_none()
        {
            if let Some(pick) = b {
                self.use_station(1, pick.location, pick.placement);
            } else if let Some(point) = read::<LatLon>(&menu, "point_b") {
                self.set_station_b_point(point);
            }
            load!(slice_open);
            self.slice_open &= self.slice_target.is_some();
        }
        if !startup.slice_flat {
            load!(slice_curved);
        }
        if !startup.slice_midpoints {
            load!(slice_midpoints);
        }
        if !startup.slice_long {
            load!(slice_long_path);
        }
        load!(slice_height);
        if startup.slice_layers.is_empty()
            && startup.slice_models.is_empty()
            && startup.slice_layer_srcs.is_empty()
        {
            load!(
                slice_extra,
                slice_heights,
                slice_l,
                slice_soil,
                slice_soil_source,
                slice_mirror_hops,
                slice_terrain_a,
                slice_terrain_b,
                slice_borders
            );
            if let Some(on) = read(&menu, "slice_layers") {
                self.model.slice_layer_on = on;
            }
            if let Some(src) = read(&menu, "slice_sources") {
                self.model.slice_layer_src = src;
            }
            if let Some(on) = read(&menu, "slice_density") {
                self.slice_density.enabled = on;
            }
            if let Some(src) = read(&menu, "slice_density_source") {
                self.slice_density.source = src;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_preferences_survive_restart_and_explicit_overrides() {
        // Config paths are process-wide. Exercise a real startup without
        // reading or writing the user's settings or affecting concurrent tests.
        if std::env::var_os("TRAYZERS_MENU_TEST_CHILD").is_none() {
            let folder = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "app::menu_settings::tests::desktop_preferences_survive_restart_and_explicit_overrides"])
                .env("TRAYZERS_CONFIG_DIR", folder.path())
                .env("TRAYZERS_CACHE_DIR", folder.path().join("cache"))
                .env("TRAYZERS_MENU_TEST_CHILD", "1")
                .status().unwrap();
            assert!(status.success());
            return;
        }

        let start = |startup| {
            let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
            let icon = egui::IconData {
                rgba: vec![255; 4],
                width: 1,
                height: 1,
            };
            TrayzersApp::new(&cc, startup, &icon)
        };
        let a = LatLon::new(41., -72.);
        let b = LatLon::new(48., 7.);
        let layer = Choice::Layer(Some(Raster::Fof2));
        {
            let mut app = start(Default::default());
            app.set_station_a_point(a);
            app.set_station_b_point(b);
            app.slice_open = false;
            app.slice_borders = true;
            app.slice_extra.push(Raster::Tec);
            app.layers.country_outlines = true;
            app.layers.fof2 = true;
            app.map_rasters.appearance.insert(layer, Default::default());
            app.spot_cfg.band = Some("20 m");
            app.spot_cfg.wspr = true;
            app.charts_on.kp = false;
            app.right_panel_open = false;
            app.save_menu(true);
        }
        {
            let app = start(Default::default());
            assert!(app.layers.country_outlines && app.layers.fof2);
            assert!(app.map_rasters.appearance.contains_key(&layer));
            assert!(app.spot_cfg.wspr);
            assert_eq!(app.spot_cfg.band, Some("20 m"));
            assert_eq!(app.center, a);
            assert_eq!(app.slice_target, Some(b));
            assert!(!app.slice_open && app.slice_borders);
            assert_eq!(app.slice_extra, vec![Raster::Tec]);
            assert!(!app.charts_on.kp && !app.right_panel_open);
        }
        let app = start(crate::StartupOptions {
            center: Some(b),
            layers: Some(super::super::Layers::none()),
            panel_open: Some(true),
            ..Default::default()
        });
        assert_eq!(app.center, b);
        assert!(!app.layers.country_outlines);
        assert!(app.right_panel_open);
    }
}
