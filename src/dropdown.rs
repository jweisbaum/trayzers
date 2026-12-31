//! Single-choice popup rows. Scrolling is local to the popup's own scroll area.
use egui::{style::ScrollAnimation, Align, IntoAtoms, Response, Ui};

/// The popup layer survives between passes while open, even if the user
/// changes a search query. Only position the list on its first pass.
pub(crate) fn reveal_selected(row: &Response, selected: bool) {
    // A short list may overflow by just a few pixels. Avoid hiding its
    // first or last entry when the current choice is already in view.
    if selected
        && (row.interact_rect.top() > row.rect.top()
            || row.interact_rect.bottom() < row.rect.bottom())
        && !row
            .ctx
            .memory(|m| m.areas().visible_last_frame(&row.layer_id))
    {
        row.scroll_to_me_animation(Some(Align::Center), ScrollAnimation::none());
        row.ctx.request_discard("Show the selected dropdown row");
    }
}

pub(crate) trait DropdownUi {
    fn dropdown_value<'a, T: PartialEq>(
        &mut self,
        current: &mut T,
        choice: T,
        text: impl IntoAtoms<'a>,
    ) -> Response;

    fn dropdown_label<'a>(&mut self, selected: bool, text: impl IntoAtoms<'a>) -> Response;
}

impl DropdownUi for Ui {
    fn dropdown_value<'a, T: PartialEq>(
        &mut self,
        current: &mut T,
        choice: T,
        text: impl IntoAtoms<'a>,
    ) -> Response {
        let selected = *current == choice;
        let row = self.selectable_value(current, choice, text);
        reveal_selected(&row, selected);
        row
    }

    fn dropdown_label<'a>(&mut self, selected: bool, text: impl IntoAtoms<'a>) -> Response {
        let row = self.selectable_label(selected, text);
        reveal_selected(&row, selected);
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{ComboBox, Context, Popup};

    #[test]
    fn reopens_at_current_value_and_allows_scrolling_away() {
        let ctx = Context::default();
        let frame = |mut selected: usize, move_to_top: bool| {
            let mut popup = None;
            let mut visible = Vec::new();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                visible.clear();
                let combo = ComboBox::from_id_salt("long list")
                    .height(116.)
                    .selected_text(selected.to_string())
                    .show_ui(ui, |ui| {
                        for i in 0..80 {
                            let row = ui.dropdown_value(&mut selected, i, i.to_string());
                            if ui.clip_rect().contains_rect(row.rect) {
                                visible.push(i);
                            }
                            if move_to_top && i == 0 {
                                row.scroll_to_me_animation(
                                    Some(Align::TOP),
                                    ScrollAnimation::none(),
                                );
                            }
                        }
                    });
                popup = Some(Popup::default_response_id(&combo.response));
            });
            out.textures_delta.clear();
            (popup.unwrap(), visible)
        };
        let (id, _) = frame(4, false);
        Popup::open_id(&ctx, id);
        frame(4, false);
        let (_, visible) = frame(4, false);
        assert!(visible.contains(&0) && visible.contains(&4));
        Popup::close_all(&ctx);
        frame(63, false);
        Popup::open_id(&ctx, id);
        frame(63, false);
        assert!(frame(63, false).1.contains(&63));
        frame(63, true);
        // The scroll request is consumed at the end of a layout pass.
        frame(63, false);
        for _ in 0..3 {
            assert!(frame(63, false).1.contains(&0));
        }
        Popup::close_all(&ctx);
        frame(63, false);
        Popup::open_id(&ctx, id);
        frame(42, false);
        assert!(frame(42, false).1.contains(&42));
    }
}
