//! Manage the local bindings without loading any Python until explicit trust.
use super::{persist, Control, Registration, REGISTRY};
use crate::i18n::tr;
use egui::{ScrollArea, Ui};
use std::thread::JoinHandle;

struct Probe {
    control: Control,
    worker: JoinHandle<Result<(Registration, String), String>>,
}

#[derive(Default)]
pub(crate) struct Manager {
    draft: Option<Registration>,
    pending: Option<Probe>,
    notice: Option<Result<String, String>>,
}

impl Manager {
    pub(crate) fn editing(&self) -> bool {
        self.draft.is_some()
    }

    fn cancel(&mut self) {
        if let Some(probe) = self.pending.take() {
            probe.control.cancel();
        }
        self.draft = None;
        self.notice = None;
    }

    fn check(&mut self) {
        let Some(mut draft) = self.draft.clone() else {
            return;
        };
        draft.label = draft.label.trim().to_owned();
        draft.python = draft.python.trim().to_owned();
        draft.source = draft.source.trim().to_owned();
        draft.factory = draft.factory.trim().to_owned();
        let control = Control::default();
        let ctl = control.clone();
        self.notice = None;
        let worker = std::thread::Builder::new()
            .name("python-raytracer-check".into())
            .spawn(move || {
                crate::priority::retry(|| {
                    if ctl.cancelled() {
                        return Err("Check cancelled.".into());
                    }
                    let activity = crate::job_log::Job::start("Python raytracer check");
                    let result = draft.clone().probe(&ctl);
                    activity.complete(&result, ctl.cancelled() || crate::priority::active());
                    result
                })
            });
        match worker {
            Ok(worker) => self.pending = Some(Probe { control, worker }),
            Err(e) => {
                self.notice = Some(Err(format!(
                    "Could not start the Python raytracer check. {e}"
                )))
            }
        }
    }

    pub(crate) fn poll(&mut self, ctx: &egui::Context) {
        let Some(probe) = &self.pending else { return };
        if !probe.worker.is_finished() {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
            return;
        }
        let probe = self.pending.take().unwrap();
        let checked = probe.worker.join().unwrap_or_else(|_| {
            Err("The Python check thread stopped unexpectedly before saving.".into())
        });
        self.notice = Some(checked.and_then(|(registration, summary)| {
            let mut rows = REGISTRY.read().unwrap().clone();
            if let Some(row) = rows.iter_mut().find(|r| r.key == registration.key) {
                *row = registration;
            } else {
                rows.push(registration);
            }
            persist(rows)?;
            self.draft = None;
            Ok(summary)
        }));
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        if self.editing() {
            self.editor(ui);
        } else {
            self.list(ui);
        }
    }

    fn message(&self, ui: &mut Ui) {
        match &self.notice {
            Some(Ok(summary)) => {
                ui.label(summary);
            }
            Some(Err(error)) => {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
            None => {}
        }
    }

    fn list(&mut self, ui: &mut Ui) {
        let mut rows = REGISTRY.read().unwrap().clone();
        if ui.button(tr("Add Python raytracer")).clicked() {
            self.draft = Some(Registration {
                factory: "Solver".into(),
                ..Default::default()
            });
            self.notice = None;
        }
        self.message(ui);
        ui.separator();
        let mut remove = None;
        let mut changed = false;
        ScrollArea::vertical()
            .id_salt("python_raytracers")
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.label(tr("No saved Python raytracers."));
                }
                for row in &mut rows {
                    ui.push_id(row.key, |ui| {
                        crate::app::action_row(ui, |ui| {
                            if ui
                                .button(tr("Remove"))
                                .on_hover_text(tr(
                                    "Remove this registration and keep the Python files.",
                                ))
                                .clicked()
                            {
                                remove = Some(row.key);
                            }
                            if ui.button(tr("Edit")).clicked() {
                                self.draft = Some(row.clone());
                                self.notice = None;
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                changed |= ui.checkbox(&mut row.enabled, &row.label)
                                    .on_hover_text(&row.label).changed();
                            });
                        });
                        ui.small(format!(
                            "{} {}  ·  {}  ·  {}  ·  {}",
                            row.spec.id,
                            row.spec.version,
                            row.spec.geometries.join(", "),
                            row.spec.modes.join(", "),
                            row.spec.backends.join(", ")
                        ))
                        .on_hover_text(format!("{}\n{}", row.python, row.source));
                        if row.spec.multi || !row.spec.shared_fields.is_empty() {
                            let mut features = vec![];
                            if row.spec.multi {
                                features.push("trace_paths");
                            }
                            features.extend(row.spec.shared_fields.iter().map(|field| {
                                if field == "field" { "B ≈ 2°" } else { "Ne" }
                            }));
                            ui.small(format!("pytrazers v2 · {}", features.join(" · ")));
                        }
                        ui.separator();
                    });
                }
            });
        if changed || remove.is_some() {
            rows.retain(|r| Some(r.key) != remove);
            self.notice = persist(rows).err().map(Err);
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let mut cancel = false;
        let mut check = false;
        let busy = self.pending.is_some();
        let draft = self.draft.as_mut().unwrap();
        ui.horizontal(|ui| {
            cancel = crate::app::back_arrow(ui);
            ui.heading(tr(if draft.key == 0 {
                "Add Python raytracer"
            } else {
                "Edit Python raytracer"
            }));
        });
        ui.separator();
        ScrollArea::vertical().id_salt("python_raytracer_form").show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                ui.label(tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut draft.label)
                    .hint_text(tr("Leave blank to use the solver name")).desired_width(f32::INFINITY));
                for (label, value, hint) in [
                    ("Python path", &mut draft.python, "/path/to/.venv/bin/python"),
                    ("Solver file or entry:name", &mut draft.source, "/path/to/solver.py  ·  entry:snell"),
                ] {
                    ui.add_space(6.);
                    ui.label(tr(label));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Browse…")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_file() {
                                *value = p.display().to_string();
                            }
                        }
                        ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(f32::INFINITY));
                    });
                }
                if !draft.source.trim().starts_with("entry:") {
                    ui.add_space(6.);
                    ui.label(tr("Class Name"));
                    ui.add(egui::TextEdit::singleline(&mut draft.factory).desired_width(f32::INFINITY));
                }
                ui.add_space(12.);
                ui.label(tr("Choose a Python environment with pytrazers installed. A trusted solver runs with your user permissions."));
            });
            ui.horizontal_wrapped(|ui| {
                check = ui.add_enabled(!busy, egui::Button::new(tr("Trust, check and save"))).clicked();
                cancel |= ui.button(tr("Cancel")).clicked();
                if busy {
                    ui.spinner();
                    ui.label(tr("Checking interpreter and solver…"));
                }
            });
            if let Some(Err(error)) = &self.notice {
                ui.colored_label(ui.visuals().warn_fg_color, error);
            }
        });
        if cancel {
            self.cancel();
        } else if check {
            self.check();
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Shape};
    use std::time::{Duration, Instant};

    fn click(manager: &mut Manager, label: &str) {
        let ctx = Context::default();
        let mut draw = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100., 840.),
                    )),
                    ..Default::default()
                },
                |ui| manager.show(ui),
            );
            out.textures_delta.clear();
            out
        };
        let frame = draw(vec![]);
        let pos = frame
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        for pressed in [true, false] {
            let _ = draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: Default::default(),
                },
            ]);
        }
    }

    fn submit(manager: &mut Manager) {
        click(manager, "Trust, check and save");
        let ctx = Context::default();
        let start = Instant::now();
        while manager.pending.is_some() {
            manager.poll(&ctx);
            assert!(start.elapsed() < Duration::from_secs(60));
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn new_and_cancel_do_not_start_an_interpreter() {
        let mut manager = Manager::default();
        click(&mut manager, "Add Python raytracer");
        assert!(manager.editing() && manager.pending.is_none());
        click(&mut manager, "Cancel");
        assert!(!manager.editing() && manager.pending.is_none());
    }

    #[test]
    #[ignore = "requires PYTRAZERS_PYTHON with pytrazers installed"]
    fn python_registration_errors_and_edit_enable_remove() {
        // Both the settings file and the active registry are process-wide.
        const CHILD: &str = "TRAYZERS_PYTHON_MANAGER_TEST";
        if std::env::var_os(CHILD).is_none() {
            let dir = tempfile::tempdir().unwrap();
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "raytraces::python::manager::tests::python_registration_errors_and_edit_enable_remove"])
                .env(CHILD, "1")
                .env("TRAYZERS_CONFIG_DIR", dir.path())
                .env("TRAYZERS_CACHE_DIR", dir.path().join("cache"))
                .status().unwrap();
            assert!(result.success());
            return;
        }
        let mut manager = Manager::default();
        click(&mut manager, "Add Python raytracer");
        submit(&mut manager);
        let error = |m: &Manager| m.notice.as_ref().unwrap().as_ref().unwrap_err().clone();
        assert!(error(&manager).contains("Python path"));
        let draft = manager.draft.as_mut().unwrap();
        draft.python = std::env::var("PYTRAZERS_PYTHON").unwrap();
        draft.source = "entry:unknown-trayzers-test-solver".into();
        submit(&mut manager);
        assert!(
            error(&manager).contains("pytrazers.raytracers"),
            "{}",
            error(&manager)
        );
        let draft = manager.draft.as_mut().unwrap();
        draft.source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/python_solver.py")
            .display()
            .to_string();
        draft.factory = "BadClass".into();
        submit(&mut manager);
        assert!(error(&manager).contains("BadClass"));
        assert!(super::super::registered().is_empty());
        let draft = manager.draft.as_mut().unwrap();
        draft.label = "Fixture".into();
        draft.factory = "Solver".into();
        submit(&mut manager);
        assert!(!manager.editing(), "{:?}", manager.notice);
        let saved = super::super::registered()[0].clone();
        let maps = crate::raytraces::map::State::test_paths_with_method(
            hf_raytracers::Geometry::Volume,
            saved.method(),
        );
        click(&mut manager, "Fixture");
        assert!(super::super::registered().is_empty());
        click(&mut manager, "Edit");
        manager.draft.as_mut().unwrap().label = "Renamed".into();
        submit(&mut manager);
        assert!(!manager.editing() && super::super::registered().is_empty());
        click(&mut manager, "Renamed");
        let updated = super::super::registered();
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].key, saved.key);
        click(&mut manager, "Remove");
        assert!(REGISTRY.read().unwrap().is_empty());
        assert_eq!(
            maps.graph_paths().next().unwrap().solver(),
            "Python · Fixture"
        );
        assert!(maps
            .graph_outputs()
            .next()
            .unwrap()
            .0
            .dataset()
            .contains("Python · Fixture"));
        let path = crate::locations::config_dir()
            .unwrap()
            .join("settings.json");
        let settings: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(settings["pytrazers"], serde_json::json!([]));
    }
}
