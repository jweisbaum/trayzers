//! Keep measurement units visible while the numeric part is being edited.
//! Preserve the input response for drag, focus, validation and hover handling.
pub(crate) trait WithUnit: egui::Widget + Sized {
    fn with_unit(self, unit: &str) -> impl egui::Widget {
        move |ui: &mut egui::Ui| {
            if unit.trim().is_empty() {
                return ui.add(self);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.;
                let label = egui::Label::new(unit.trim()).extend();
                if ui.layout().main_dir() == egui::Direction::RightToLeft {
                    ui.add(label);
                    ui.add(self)
                } else {
                    let response = ui.add(self);
                    ui.add(label);
                    response
                }
            })
            .inner
        }
    }
}

impl<W: egui::Widget> WithUnit for W {}

/// Shrink the rail in nested panels before cutting into the label. Keep the
/// value, its unit and the description together, including while editing.
pub(crate) fn slider(
    ui: &mut egui::Ui,
    widget: egui::Slider<'_>,
    unit: &'static str,
    label: &str,
) -> egui::Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.;
        let width = |s: &str| {
            ui.painter()
                .layout_no_wrap(
                    s.to_owned(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    egui::Color32::WHITE,
                )
                .size()
                .x
        };
        let fixed = width(label) + width(unit) + ui.spacing().interact_size.x + 20.;
        ui.spacing_mut().slider_width = ui
            .spacing()
            .slider_width
            .min((ui.available_width() - fixed).max(46.));
        let response = ui.add(widget.text(unit));
        let description = ui.add(egui::Label::new(label).truncate());
        response.labelled_by(description.id)
    })
    .inner
}

#[cfg(test)]
mod tests {
    #[test]
    fn units_are_separate_to_the_right_in_either_layout() {
        use super::WithUnit;
        let ctx = egui::Context::default();
        crate::app::configure_style(&ctx);
        for layout in [
            egui::Layout::left_to_right(egui::Align::Center),
            egui::Layout::right_to_left(egui::Align::Center),
        ] {
            let mut rect = egui::Rect::NOTHING;
            let mut value = 14.1;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.set_width(240.);
                ui.with_layout(layout, |ui| {
                    rect = ui
                        .add(egui::DragValue::new(&mut value).with_unit(" MHz"))
                        .rect;
                });
            });
            output.textures_delta.clear();
            let label = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "MHz" => {
                        Some(t.visual_bounding_rect())
                    }
                    _ => None,
                })
                .unwrap();
            assert!(label.left() >= rect.right());
            assert!((label.center().y - rect.center().y).abs() < 4.);
        }
    }
}
