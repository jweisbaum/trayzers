//! One electron density background. A model change replaces the background
//! without touching the raytraces, comparison lines or other slice layers.
use super::TrayzersApp;
use crate::ionoconfig::{IonoConfig, ModelType};
use crate::ionomodel::config_label;
use crate::raytraces::Section;
use crate::slice::density::Layer;
use crate::slice_density::{self, Grid, Input};
use crate::wamipe;
use egui::{Context, Ui};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::time::Duration;

#[derive(Default, Clone, PartialEq, Eq, Debug)]
enum Source {
    #[default]
    WamIpe,
    Config(String),
}

impl Source {
    fn label(&self, configs: &[IonoConfig]) -> String {
        match self {
            Self::WamIpe => "WAM-IPE".into(),
            Self::Config(id) => configs
                .iter()
                .find(|c| c.id == *id)
                .map(config_label)
                .unwrap_or_else(|| "Unavailable".into()),
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub enabled: bool,
    source: Source,
    current: Option<Current>,
}

struct Current {
    section: Section,
    input: Arc<Input>,
    work: Work,
}

enum Work {
    Sampling(mpsc::Receiver<Result<Grid, String>>, Arc<AtomicBool>),
    Ready(Layer),
    Error(String),
}

impl Drop for Current {
    fn drop(&mut self) {
        if let Work::Sampling(_, cancel) = &self.work {
            cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl Current {
    fn start(section: Section, input: Input) -> Self {
        let input = Arc::new(input);
        let model = Arc::clone(&input);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        let (tx, rx) = mpsc::channel();
        rayon::spawn(move || {
            if !stop.load(Ordering::Relaxed) {
                let _ = tx.send(slice_density::sample(section, &model, &stop));
            }
        });
        Self {
            section,
            input,
            work: Work::Sampling(rx, cancel),
        }
    }

    fn poll(&mut self, ctx: &Context) {
        let Work::Sampling(rx, _) = &self.work else {
            return;
        };
        let grid = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(40));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("Density sampling stopped.".into()),
        };
        self.work = match grid {
            Ok(grid) => {
                let (name, valid) = match self.input.as_ref() {
                    Input::WamIpe(w) => ("WAM-IPE".to_owned(), w.valid),
                    Input::Config(c, d, _) => (config_label(c), d.time),
                };
                let label = format!("{name} · {} UTC", valid.format("%d %b %H:%M"));
                Work::Ready(Layer::new(ctx, label, grid))
            }
            Err(e) => Work::Error(e),
        };
    }
}

impl State {
    pub(super) fn select(&mut self, name: &str, configs: &[IonoConfig]) -> bool {
        self.source = if name.eq_ignore_ascii_case("wamipe") || name.eq_ignore_ascii_case("wam-ipe")
        {
            Source::WamIpe
        } else if let Some(c) = configs
            .iter()
            .find(|c| c.name == name && slice_density::supports(c))
        {
            Source::Config(c.id.clone())
        } else {
            return false;
        };
        self.enabled = true;
        true
    }

    pub(super) fn uses_wam(&self) -> bool {
        self.enabled && self.source == Source::WamIpe
    }

    pub(super) fn sampling(&self) -> bool {
        self.enabled
            && matches!(
                self.current.as_ref().map(|c| &c.work),
                Some(Work::Sampling(..))
            )
    }

    pub(super) fn layer(&self) -> Option<&Layer> {
        if !self.enabled {
            return None;
        }
        match &self.current.as_ref()?.work {
            Work::Ready(layer) => Some(layer),
            _ => None,
        }
    }

    pub(super) fn active_label(&self, configs: &[IonoConfig]) -> Option<String> {
        self.enabled
            .then(|| format!("Electron density · {}", self.source.label(configs)))
    }

    /// The checkbox follows the other slice bands. Selecting a source also
    /// turns it on. A single colour scale represents one model at a time.
    pub(super) fn row(
        &mut self,
        ui: &mut Ui,
        configs: &[IonoConfig],
        matches: impl Fn(&str) -> bool,
        open: &mut bool,
    ) -> bool {
        let choices = configs.iter().filter(|c| c.model != ModelType::Nedm);
        let search = |name: &str| matches(&format!("Electron density Ne {name}"));
        if !search("WAM-IPE wamipe") && !choices.clone().any(|c| search(&config_label(c))) {
            return false;
        }
        if ui.checkbox(&mut self.enabled, "Electron density")
            .on_hover_text("Show electron density by distance and altitude. Hover over the slice to read electrons per cubic metre.")
            .changed() && self.enabled {
            *open = true;
        }
        let width = (ui.available_width() - 4.).max(120.);
        egui::ComboBox::from_id_salt("slice_density_source")
            .width(width)
            .truncate()
            .selected_text(self.source.label(configs))
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut self.source, Source::WamIpe, "WAM-IPE")
                    .on_hover_text("Use the app’s shared WAM-IPE nowcast.")
                    .clicked()
                {
                    self.enabled = true;
                    *open = true;
                }
                for c in choices {
                    let ready = slice_density::supports(c);
                    let source = Source::Config(c.id.clone());
                    let row = egui::Button::selectable(self.source == source, config_label(c));
                    if ui
                        .add_enabled(ready, row)
                        .on_disabled_hover_text(if c.model == ModelType::Sami3 {
                            "Generate this SAMI3 model in the Library first."
                        } else if matches!(c.model, ModelType::Archive(_)) {
                            "The saved archive grid is missing or unreadable."
                        } else if c.model == ModelType::WamCapture {
                            "This capture file is missing or unreadable."
                        } else {
                            "Enable electron density in this IRI configuration first."
                        })
                        .clicked()
                    {
                        self.source = source;
                        self.enabled = true;
                        *open = true;
                    }
                }
            });
        if self.enabled {
            match self.current.as_ref().map(|c| &c.work) {
                Some(Work::Error(e)) => {
                    ui.colored_label(ui.visuals().warn_fg_color, e);
                }
                Some(Work::Sampling(..)) => {
                    ui.small("Sampling electron density…");
                }
                None if self.uses_wam() && *open => {
                    ui.small("Waiting for the shared WAM-IPE profile.");
                }
                _ => {}
            }
        }
        true
    }

    fn update_wam(&mut self, section: Section, density: Option<&Arc<wamipe::Density>>) {
        let Some(density) = density else {
            self.current = None;
            return;
        };
        if !self.current.as_ref().is_some_and(|c| {
            c.section == section
                && matches!(c.input.as_ref(), Input::WamIpe(d) if Arc::ptr_eq(d, density))
        }) {
            self.current = Some(Current::start(section, Input::WamIpe(Arc::clone(density))));
        }
    }
}

impl TrayzersApp {
    pub(super) fn sync_slice_density(&mut self, ctx: &Context) {
        let config = match &self.slice_density.source {
            Source::WamIpe => None,
            Source::Config(id) => match self
                .iono_configs
                .items()
                .iter()
                .find(|c| c.id == *id && slice_density::supports(c))
            {
                Some(c) => Some(c),
                None => {
                    // A deleted or incompatible config must never silently
                    // switch an active density layer to another model.
                    self.slice_density = State::default();
                    return;
                }
            },
        };
        if !self.slice_density.enabled || !self.slice_open || self.coincident_stations() {
            self.slice_density.current = None;
            return;
        }
        let (az_deg, max_km) = self.slice_path();
        let section = Section {
            center: self.center,
            az_deg,
            max_km,
        };
        if let Some(c) = config {
            let drivers = self.config_drivers(c);
            let unchanged = self.slice_density.current.as_ref().is_some_and(|prev| {
                prev.section == section
                    && matches!(prev.input.as_ref(),
                    Input::Config(old, d, _) if old == c && *d == drivers)
            });
            if !unchanged {
                let env = self.model_env(&drivers);
                let input = Input::Config(c.clone(), drivers, env);
                self.slice_density.current = Some(Current::start(section, input));
            }
        } else {
            let profiles = self.wamipe_profiles();
            self.slice_density
                .update_wam(section, profiles.as_ref().and_then(|p| p.density.as_ref()));
        }
        if let Some(current) = self.slice_density.current.as_mut() {
            current.poll(ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geo::LatLon;
    use crate::ionoconfig::IonoConfigStore;
    use crate::realtime::LatLonGrid;

    #[test]
    fn density_choices_require_saved_usable_profiles() {
        let mut store = IonoConfigStore::open(None);
        for (name, kind) in [
            ("Quiet", ModelType::NeQuick2),
            ("Reference", ModelType::Iri2026),
            ("Pending", ModelType::Sami3),
            ("Peak only", ModelType::Nedm),
        ] {
            store.create(name, kind, &kind.defaults()).unwrap();
        }
        let mut state = State::default();
        assert!(state.select("WAM-IPE", &[]));
        assert!(state.uses_wam());
        assert!(!state.select("Quiet", &[]));
        assert!(state.select("Reference", store.items()));
        assert!(state.select("Quiet", store.items()));
        assert!(!state.select("Pending", store.items()));
        assert!(!state.select("Peak only", store.items()));
        assert!(state
            .active_label(store.items())
            .unwrap()
            .contains("Quiet (NeQuick 2)"));
    }

    #[test]
    fn density_workers_follow_the_exact_snapshot_and_section() {
        let section = Section {
            center: LatLon::new(40., -75.),
            az_deg: 90.,
            max_km: 2000.,
        };
        let snapshot = || {
            Arc::new(wamipe::Density {
                label: "wrs 12z".into(),
                valid: chrono::DateTime::UNIX_EPOCH,
                heights: vec![90., 1000.],
                levels: [1e10, 1e12]
                    .into_iter()
                    .map(|n| LatLonGrid {
                        nlat: 3,
                        nlon: 4,
                        lat0: -90.,
                        dlat: 90.,
                        lon0: 0.,
                        dlon: 90.,
                        values: vec![n; 12],
                    })
                    .collect(),
            })
        };
        let w = snapshot();
        let mut state = State::default();
        state.select("wamipe", &[]);
        state.update_wam(section, Some(&w));
        let old = Arc::clone(&state.current.as_ref().unwrap().input);
        state.update_wam(section, Some(&w));
        assert!(Arc::ptr_eq(&old, &state.current.as_ref().unwrap().input));
        // A replacement can have the same UTC but come from a different run.
        let next = snapshot();
        state.update_wam(section, Some(&next));
        let new = Arc::clone(&state.current.as_ref().unwrap().input);
        assert!(!Arc::ptr_eq(&old, &new));
        state.update_wam(
            Section {
                az_deg: 45.,
                ..section
            },
            Some(&next),
        );
        assert!(!Arc::ptr_eq(&new, &state.current.as_ref().unwrap().input));
        state.update_wam(section, None);
        assert!(state.current.is_none());
    }
}
