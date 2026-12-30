use crate::i18n::tr;
use super::*;
use chrono::{Datelike, Timelike};
use egui::{ComboBox, Ui};
use std::collections::BTreeSet;

enum Listing {
    Dates(catalog::Days),
    Times(NaiveDate, Vec<Selection>),
}

#[derive(Default)]
pub struct Picker {
    source: Option<Source>,
    days: catalog::Days,
    date: Option<NaiveDate>,
    minute: Option<u32>,
    listing: Option<JoinHandle<Result<Listing, String>>>,
    error: Option<String>,
}

impl Picker {
    fn refresh(&mut self, source: Source) {
        self.source = Some(source);
        self.date = None;
        self.minute = None;
        self.days.clear();
        self.error = None;
        self.listing = Some(std::thread::spawn(move || {
            crate::job_log::run(format!("{} archive dates", source.label()), || {
                catalog::load(source).map(Listing::Dates)
            })
        }));
    }

    fn poll(&mut self) {
        if self.listing.as_ref().is_some_and(|j| j.is_finished()) {
            match self
                .listing
                .take()
                .unwrap()
                .join()
                .unwrap_or_else(|_| Err("Could not read archive listing.".into()))
            {
                Ok(Listing::Dates(days)) => self.days = days,
                Ok(Listing::Times(date, slots)) => {
                    self.days.insert(date, slots);
                }
                Err(e) => self.error = Some(e),
            }
        }
    }

    fn date_ui(&mut self, ui: &mut Ui, source: Source) -> Option<Selection> {
        let first = *self.days.keys().next()?;
        let last = *self.days.keys().next_back()?;
        ui.label(crate::i18n::msg("{0} through {1} UTC", &[&first, &last]));
        let prev = self.date;
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Date"));
            let mut year = prev.unwrap_or(last).year();
            let mut month = prev.unwrap_or(last).month();
            let mut day = prev.unwrap_or(last).day();
            let year_set: BTreeSet<_> = self.days.keys().map(|d| d.year()).collect();
            let mut changed = false;
            ComboBox::from_id_salt("year")
                .width(78.)
                .selected_text(year.to_string())
                .show_ui(ui, |ui| {
                    for y in year_set.into_iter().rev() {
                        changed |= ui.selectable_value(&mut year, y, y.to_string()).clicked();
                    }
                });
            let months: BTreeSet<_> = self
                .days
                .keys()
                .filter(|d| d.year() == year)
                .map(|d| d.month())
                .collect();
            if !months.contains(&month) {
                month = *months.first().unwrap();
            }
            ComboBox::from_id_salt("month")
                .width(65.)
                .selected_text(format!("{month:02}"))
                .show_ui(ui, |ui| {
                    for m in months {
                        changed |= ui
                            .selectable_value(&mut month, m, format!("{m:02}"))
                            .clicked();
                    }
                });
            let dates: Vec<_> = self
                .days
                .keys()
                .filter(|d| d.year() == year && d.month() == month)
                .copied()
                .collect();
            if !dates.iter().any(|d| d.day() == day) {
                day = dates[0].day();
            }
            let text = if prev.is_none() && !changed {
                "Day".to_owned()
            } else {
                format!("{day:02}")
            };
            ComboBox::from_id_salt("day")
                .width(58.)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for d in dates {
                        changed |= ui
                            .selectable_value(&mut day, d.day(), format!("{:02}", d.day()))
                            .clicked();
                    }
                });
            if changed {
                self.date = NaiveDate::from_ymd_opt(year, month, day);
            }
            if ui.button(tr("Latest date")).clicked() {
                self.date = Some(last);
            }
        });
        let date = self.date?;
        let times = self.days.get(&date)?;
        if prev != Some(date) {
            self.error = None;
            self.minute = None;
            if source == Source::Gis && times.is_empty() {
                self.listing = Some(std::thread::spawn(move || {
                    crate::job_log::run(format!("GIS archive times · {date}"), || {
                        catalog::gis_slots(date).map(|s| Listing::Times(date, s))
                    })
                }));
            }
        }
        if times.is_empty() {
            return None;
        }
        let minute = |s: &Selection| s.valid.hour() * 60 + s.valid.minute();
        let current = |m: Option<u32>| times.iter().find(|t| Some(minute(t)) == m);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Valid time"));
            ComboBox::from_id_salt("time")
                .selected_text(
                    current(self.minute)
                        .map(catalog::time_label)
                        .unwrap_or_else(|| "Choose UTC time".into()),
                )
                .show_ui(ui, |ui| {
                    for t in times {
                        ui.selectable_value(
                            &mut self.minute,
                            Some(minute(t)),
                            catalog::time_label(t),
                        );
                    }
                });
            if let Some(s) = current(self.minute) {
                ui.small(&s.label);
            }
        });
        current(self.minute).cloned()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        store: &mut IonoConfigStore,
        source: Source,
        name: &str,
        saved: Option<&IonoConfig>,
    ) {
        ui.strong(source.full_name());
        ui.label(source.about());
        ui.small(source.sources());
        ui.add_space(8.);
        if let Some(c) = saved {
            if let Some(a) = c.archive.as_ref() {
                ui.strong(a.description());
                ui.label(crate::i18n::msg("Original file · {0} MB", &[&format_args!("{:.1}", a.bytes as f64 / 1e6)]));
                ui.small(&a.origin);
                if let Ok(dir) = store.archive_path(&c.id) {
                    ui.label(tr("Saved files"));
                    ui.monospace(dir.display().to_string());
                    if ui.button(tr("Copy folder path")).clicked() {
                        ui.ctx().copy_text(dir.to_string_lossy().to_string());
                    }
                }
                ui.small(tr("This snapshot stays fixed. Add a new config for a different time."));
            } else {
                ui.colored_label(ui.visuals().warn_fg_color,tr("The saved archive is missing or unreadable. Restore its folder or download a new copy."));
            }
            return;
        }
        if self.source != Some(source) {
            self.refresh(source);
        }
        self.poll();
        let mut pick = None;
        ui.add_enabled_ui(self.listing.is_none(), |ui| {
            pick = self.date_ui(ui, source);
        });
        if self.listing.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Checking archive availability…"));
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(150));
        }
        let can_start = !store.downloads.busy() && !name.trim().is_empty();
        let reuse = pick
            .as_ref()
            .filter(|_| source == Source::Icon)
            .and_then(|s| {
                store.items().iter().find_map(|c| {
                    let a = c.archive.as_ref()?;
                    if a.source != source || a.origin != s.url {
                        return None;
                    }
                    let path = store.archive_path(&c.id).ok()?.join(source.raw_name());
                    path.is_file().then_some(path)
                })
            });
        ui.horizontal_wrapped(|ui| {
            let button = if reuse.is_some() {
                "Use downloaded day"
            } else {
                "Download"
            };
            if ui
                .add_enabled(can_start && pick.is_some(), egui::Button::new(button))
                .clicked()
            {
                self.error = store.start_archive(name, pick.unwrap(), reuse).err();
            }
            if ui
                .add_enabled(self.listing.is_none(), egui::Button::new(tr("Refresh dates")))
                .clicked()
            {
                self.refresh(source);
            }
            if source == Source::Wam
                && ui
                    .add_enabled(can_start, egui::Button::new(tr("Import ipe10")))
                    .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Import ipe10", &["nc"])
                    .pick_file()
                {
                    self.error = catalog::local_ipe10(&path)
                        .and_then(|selection| store.start_archive(name, selection, Some(path)))
                        .err();
                }
            }
        });
        if name.trim().is_empty() {
            ui.small(tr("Enter a config name first."));
        }
        ui.small(tr("Download saves a new model config after validating the full file. Imported files use their embedded UTC time."));
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().warn_fg_color, e);
        }
    }
}

#[cfg(test)]
#[test]
fn archive_picker_requires_a_date_and_a_time() {
    let mut store = IonoConfigStore::open(None);
    let mut picker = Picker {
        source: Some(Source::Gis),
        days: [(NaiveDate::from_ymd_opt(2025, 1, 1).unwrap(), Vec::new())].into(),
        ..Picker::default()
    };
    let ctx = egui::Context::default();
    let mut labels = Vec::new();
    for _ in 0..5 {
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(720., 900.),
                )),
                ..Default::default()
            },
            |ui| picker.show(ui, &mut store, Source::Gis, "Test", None),
        );
        frame.textures_delta.clear();
        labels = frame
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        if labels.iter().any(|s| s == "Day") {
            break;
        }
    }
    assert!(labels.iter().any(|s| s == "Day"), "{labels:?}");
    assert!(labels.iter().any(|s| s == "Download"));
    assert!(!store.downloads.busy());
    assert!(store.items().is_empty());
}
