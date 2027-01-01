use crate::dropdown::DropdownUi;
use super::*;
use crate::i18n::tr;
use chrono::Datelike;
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
    valid: Option<DateTime<Utc>>,
    listing: Option<JoinHandle<Result<Listing, String>>>,
    error: Option<String>,
}

impl Picker {
    fn refresh(&mut self, source: Source) {
        self.source = Some(source);
        self.date = None;
        self.valid = None;
        self.days.clear();
        self.error = None;
        self.listing = Some(std::thread::spawn(move || {
            crate::priority::run(format!("{} archive dates", source.label()), || {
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

    fn date_ui(&mut self, ui: &mut Ui, source: Source) {
        let Some(&last) = self.days.keys().next_back() else {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Date"));
                ui.add_enabled_ui(false, |ui| {
                    ComboBox::from_id_salt("pending_date")
                        .selected_text(tr("Choose date"))
                        .show_ui(ui, |_| {});
                });
            });
            return;
        };
        let first = *self.days.keys().next().unwrap();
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
                        changed |= ui.dropdown_value(&mut year, y, y.to_string()).clicked();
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
                            .dropdown_value(&mut month, m, format!("{m:02}"))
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
                tr("Day").to_owned()
            } else {
                format!("{day:02}")
            };
            ComboBox::from_id_salt("day")
                .width(58.)
                .selected_text(text)
                .show_ui(ui, |ui| {
                    for d in dates {
                        changed |= ui
                            .dropdown_value(&mut day, d.day(), format!("{:02}", d.day()))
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
        if prev != self.date {
            self.error = None;
            self.valid = None;
            let Some(date) = self.date else { return };
            if source == Source::Gis && self.days.get(&date).is_some_and(Vec::is_empty) {
                self.listing = Some(std::thread::spawn(move || {
                    crate::priority::run(format!("GIS archive times · {date}"), || {
                        catalog::gis_slots(date).map(|s| Listing::Times(date, s))
                    })
                }));
            }
        }
    }

    fn slots(&self) -> &[Selection] {
        self.date
            .and_then(|d| self.days.get(&d))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn selected(&self) -> Option<&Selection> {
        let valid = self.valid?;
        self.slots().iter().find(|s| s.valid == valid)
    }

    // Keep this row in place before a date is chosen and during the GIS
    // availability check. Never infer the desired epoch from the first slot.
    fn time_ui(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Valid time"));
            let mut valid = self.valid;
            ui.add_enabled_ui(!self.slots().is_empty(), |ui| {
                ComboBox::from_id_salt("archive_time")
                    .width(160.)
                    .selected_text(
                        self.selected()
                            .map(catalog::time_label)
                            .unwrap_or_else(|| tr("Choose UTC time").to_owned()),
                    )
                    .show_ui(ui, |ui| {
                        for slot in self.slots() {
                            ui.dropdown_value(
                                &mut valid,
                                Some(slot.valid),
                                catalog::time_label(slot),
                            );
                        }
                    });
            });
            self.valid = valid;
            if let Some(s) = self.selected() {
                ui.small(&s.label);
            }
        });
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
                ui.label(crate::i18n::msg(
                    "Original file · {0} MB",
                    &[&format_args!("{:.1}", a.bytes as f64 / 1e6)],
                ));
                ui.small(&a.origin);
                if let Ok(dir) = store.archive_path(&c.id) {
                    ui.label(tr("Saved files"));
                    ui.monospace(dir.display().to_string());
                    if ui.button(tr("Copy folder path")).clicked() {
                        ui.ctx().copy_text(dir.to_string_lossy().to_string());
                    }
                }
                ui.small(tr(
                    "This snapshot stays fixed. Add a new config for a different time.",
                ));
            } else {
                ui.colored_label(ui.visuals().warn_fg_color,tr("The saved archive is missing or unreadable. Restore its folder or download a new copy."));
            }
            return;
        }
        if self.source != Some(source) {
            self.refresh(source);
        }
        self.poll();
        ui.add_enabled_ui(self.listing.is_none(), |ui| {
            self.date_ui(ui, source);
        });
        self.time_ui(ui);
        let pick = self.selected().cloned();
        if self.listing.is_some() {
            ui.horizontal(|ui| {
                if crate::priority::active() {
                    ui.label(tr("Downloads paused"));
                } else {
                    ui.spinner();
                    ui.label(tr("Checking archive availability…"));
                }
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
                .add_enabled(can_start && pick.is_some(), egui::Button::new(tr(button)))
                .clicked()
            {
                self.error = store.start_archive(name, pick.unwrap(), reuse).err();
            }
            if ui
                .add_enabled(
                    self.listing.is_none(),
                    egui::Button::new(tr("Refresh dates")),
                )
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
    use egui::{Event, Pos2};
    for source in [Source::Gis, Source::Wam, Source::Icon] {
        let mut store = IonoConfigStore::open(None);
        let mut picker = Picker {
            source: Some(source),
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut frame = |picker: &mut Picker, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        Pos2::ZERO,
                        egui::vec2(720., 900.),
                    )),
                    events,
                    ..Default::default()
                },
                |ui| picker.show(ui, &mut store, source, "Test", None),
            );
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    )),
                    _ => None,
                })
                .collect::<std::collections::HashMap<_, _>>()
        };
        let labels = frame(&mut picker, vec![]);
        assert!(labels.contains_key("Valid time") && labels.contains_key("Choose UTC time"));
        let minute = if source == Source::Wam { 20 } else { 0 };
        let day = |d| NaiveDate::from_ymd_opt(2025, 1, d).unwrap();
        for date in [day(12), day(13)] {
            let times = [5, 13].map(|h| Selection {
                source,
                valid: date.and_hms_opt(h, minute, 0).unwrap().and_utc(),
                label: source.label().into(),
                url: format!("test/{date}"),
            });
            picker.days.insert(date, times.into());
        }
        let mut click = |picker: &mut Picker, label: &str| {
            let labels = frame(picker, vec![]);
            let pos = *labels
                .get(label)
                .unwrap_or_else(|| panic!("{source:?} {label}: {labels:?}"));
            for pressed in [true, false] {
                frame(
                    picker,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        click(&mut picker, "Latest date");
        assert_eq!(picker.date, Some(day(13)));
        assert!(picker.selected().is_none());
        click(&mut picker, "Download");
        assert!(picker.error.is_none());
        click(&mut picker, "Choose UTC time");
        click(&mut picker, &format!("13:{minute:02} UTC"));
        assert_eq!(
            picker.selected().unwrap().valid,
            day(13).and_hms_opt(13, minute, 0).unwrap().and_utc()
        );
        click(&mut picker, "13");
        click(&mut picker, "12");
        assert_eq!(picker.date, Some(day(12)));
        assert!(picker.valid.is_none() && picker.selected().is_none());
        assert!(!store.downloads.busy());
        assert!(store.items().is_empty());
    }
}
