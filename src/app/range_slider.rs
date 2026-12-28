//! Horizontal range sliders with a draggable selection between the handles.
use egui::emath::{Numeric, Rangef};
use std::ops::RangeInclusive;

/// Use the rail and values at the start of the gesture. This avoids accumulating
/// rounding errors and lets a drag reverse after hitting a limit.
#[derive(Clone, Copy)]
struct BandDrag {
    start: [f64; 2],
    bounds: [f64; 2],
    track: Rangef,
    origin: f32,
}

impl BandDrag {
    fn moved<T: Numeric>(self, x: f32, logarithmic: bool) -> [T; 2] {
        let [min, max] = self.bounds;
        let [low, high] = self.start;
        // Translate in data units. On a log rail the pixel width changes even
        // though the selected number of kilometres stays the same.
        let value = |x| {
            let t = egui::remap_clamp(x, self.track, 0.0..=1.0) as f64;
            if logarithmic {
                min * (max / min).powf(t)
            } else {
                min + (max - min) * t
            }
        };
        let delta = value(x) - value(self.origin);
        let delta = if T::INTEGRAL { delta.round() } else { delta };
        let delta = delta.clamp(min - low, max - high);
        [T::from_f64(low + delta), T::from_f64(high + delta)]
    }
}

pub(super) fn show<T: Numeric>(
    ui: &mut egui::Ui,
    low: &mut T,
    high: &mut T,
    range: RangeInclusive<T>,
    logarithmic: bool,
    show_values: bool,
) {
    let id = ui.next_auto_id().with("range_band");
    let bounds = [range.start().to_f64(), range.end().to_f64()];
    // Apply motion before painting the rail and number fields. A live feed
    // can change the bounds mid-gesture, invalidating the original scale.
    if let Some(drag) = ui.data(|data| data.get_temp::<BandDrag>(id)) {
        let active =
            ui.ctx().read_response(id).filter(|_| ui.is_enabled() && bounds == drag.bounds);
        if active.as_ref().is_some_and(|r| r.dragged() || r.drag_stopped()) {
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                [*low, *high] = drag.moved(pos.x, logarithmic);
            }
        }
        if !active.is_some_and(|r| r.dragged()) {
            ui.data_mut(|data| data.remove::<BandDrag>(id));
        }
    }
    let slider = ui.add(
        egui::RangeSlider::new(low, high, range)
            .handle_shape(egui::style::HandleShape::Circle)
            .show_value(show_values)
            .logarithmic(logarithmic),
    );
    // Use the native focus rectangles so the hit area follows the handles
    // and leaves both endpoints independently draggable.
    let rect = |id| ui.ctx().read_response(id).map(|r| r.rect);
    let (Some(rail), Some(left), Some(right)) =
        (rect(slider.id), rect(slider.id.with("low")), rect(slider.id.with("high")))
    else {
        return;
    };
    let radius = left.width() / 2.;
    let (left, right) = (left.center().x, right.center().x);
    if right <= left {
        return;
    }
    let inset = radius.min((right - left) / 4.);
    let band = egui::Rect::from_x_y_ranges(left + inset..=right - inset, rail.y_range());
    let response = ui.interact(band, id, egui::Sense::DRAG).on_hover_cursor(egui::CursorIcon::Grab);
    if response.drag_started() {
        if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
            let drag = BandDrag {
                start: [low.to_f64(), high.to_f64()],
                bounds,
                track: rail.x_range().shrink(radius),
                origin: origin.x,
            };
            ui.data_mut(|data| data.insert_temp(id, drag));
        }
    }
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}
