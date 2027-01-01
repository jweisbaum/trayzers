//! One native viewport per detached workspace pane. The app still owns the
//! view state, including the pane's enabled flag and its place in the layout.
use super::{expand_control, Expanded, TrayzersApp, ViewKind};
use crate::{
    i18n::{logical, tr},
    slice,
};
use egui::{Context, Event, Key, PointerButton, Pos2, Ui, Vec2, ViewportBuilder, ViewportId};

#[derive(Clone, Copy)]
struct Window {
    pane: Expanded,
    position: Option<Pos2>,
    size: Vec2,
}

#[derive(Default)]
pub(super) struct ViewWindows {
    open: Vec<Window>,
    pressed: Option<Expanded>,
}

impl Expanded {
    fn title(self) -> &'static str {
        match self {
            Self::Map(ViewKind::Azimuth) => "Azimuth view",
            Self::Map(ViewKind::Interactive) => "Interactive view",
            Self::Map(ViewKind::Location) => "Location view",
            Self::Slice => "Slice Panel",
            Self::Charts => "Timeseries Panel",
            Self::Prediction => "Prediction",
        }
    }

    pub(super) fn viewport_id(self) -> ViewportId {
        ViewportId::from_hash_of(("workspace_view", self))
    }
}

impl Window {
    fn builder(self) -> ViewportBuilder {
        let builder = ViewportBuilder::default()
            .with_title(format!(
                "{} — {}",
                logical(self.pane.title()),
                crate::identity::NAME
            ))
            .with_inner_size(self.size)
            .with_min_inner_size([360., 240.]);
        match self.position {
            Some(pos) => builder.with_position(pos),
            None => builder,
        }
    }
}

impl ViewWindows {
    pub(super) fn contains(&self, pane: Expanded) -> bool {
        self.open.iter().any(|w| w.pane == pane)
    }

    pub(super) fn has_map(&self) -> bool {
        self.open.iter().any(|w| matches!(w.pane, Expanded::Map(_)))
    }

    fn restore(&mut self, pane: Expanded) {
        self.open.retain(|w| w.pane != pane);
    }

    pub(super) fn restore_all(&mut self) {
        self.open.clear();
    }

    // Handle the release before laying out either window, so even a quick
    // flick (movement and release in one frame) draws the view exactly once.
    fn begin_frame(&mut self, ctx: &Context) -> Option<Expanded> {
        let pane = self.pressed?;
        let drop = ctx.input(|i| {
            if !i.focused || i.key_pressed(Key::Escape) {
                self.pressed = None;
                return None;
            }
            let release = i.events.iter().find_map(|e| match *e {
                Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed: false,
                    pos,
                    ..
                } => Some(pos),
                _ => None,
            });
            if !i.pointer.primary_down() || release.is_some() {
                self.pressed = None;
            }
            let pos = release?;
            if i.viewport_rect().contains(pos) {
                return None;
            }
            let viewport = i.viewport();
            let screen = viewport.inner_rect.map(|rect| rect.min + pos.to_vec2());
            if screen
                .zip(viewport.outer_rect)
                .is_some_and(|(p, rect)| rect.contains(p))
            {
                return None;
            }
            let preferred = match pane {
                Expanded::Map(_) => Vec2::new(800., 700.),
                _ => Vec2::new(980., 480.),
            };
            let size = preferred.min(viewport.monitor_size.unwrap_or(preferred * 2.) * 0.85);
            let position = screen.map(|p| {
                let mut origin = p - Vec2::new(size.x / 2., 16.);
                // Leave the title bar reachable near a display edge. Keep
                // negative desktop coordinates for monitors left of or above it.
                if let Some(monitor) = viewport.monitor_size {
                    if (0.0..=monitor.x).contains(&p.x) {
                        origin.x = origin.x.clamp(0., (monitor.x - size.x).max(0.));
                    }
                    if (0.0..=monitor.y).contains(&p.y) {
                        origin.y = origin.y.clamp(0., (monitor.y - size.y - 32.).max(0.));
                    }
                }
                origin
            });
            Some(Window {
                pane,
                size,
                position,
            })
        });
        let window = drop.filter(|_| !self.contains(pane))?;
        self.open.push(window);
        // Draw all the maps before the detached slice, so their hover
        // indicators can be painted before its native frame is submitted.
        self.open.sort_by_key(|w| w.pane == Expanded::Slice);
        ctx.request_repaint();
        Some(pane)
    }

    pub(super) fn expand_pane(
        &mut self,
        ui: &mut Ui,
        expanded: &mut Option<Expanded>,
        pane: Expanded,
        at: Option<Pos2>,
    ) {
        let separate = self.contains(pane);
        let response = expand_control(ui, separate || *expanded == Some(pane), at, !separate);
        if response.clicked() {
            if separate {
                self.restore(pane);
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            } else {
                pane.toggle(expanded);
            }
            ui.ctx().request_repaint();
        }
        if !separate
            && response.is_pointer_button_down_on()
            && ui.input(|i| i.pointer.primary_pressed())
        {
            self.pressed = Some(pane);
        }
        if !separate && response.dragged_by(PointerButton::Primary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            if let Some(pos) = ui.ctx().pointer_interact_pos() {
                let painter = ui
                    .ctx()
                    .layer_painter(egui::LayerId::new(egui::Order::Tooltip, response.id));
                let label = painter.layout_no_wrap(
                    tr(pane.title()).into(),
                    egui::FontId::proportional(15.),
                    egui::Color32::WHITE,
                );
                let rect = egui::Rect::from_min_size(
                    pos + Vec2::splat(12.),
                    label.size() + Vec2::new(20., 10.),
                );
                painter.rect_filled(rect, 5., ui.visuals().selection.bg_fill);
                painter.galley(rect.min + Vec2::new(10., 5.), label, egui::Color32::WHITE);
            }
        }
    }
}

impl TrayzersApp {
    pub(super) fn begin_view_frame(&mut self, ctx: &Context) {
        if let Some(pane) = self.view_windows.begin_frame(ctx) {
            // Dragging a temporary full-screen view out explicitly adds it
            // to the layout. It must stay open when full screen ends.
            if self.expanded == Some(pane) {
                self.expanded = None;
                match pane {
                    Expanded::Map(ViewKind::Interactive) => self.interactive = true,
                    Expanded::Map(ViewKind::Location) => self.location_view = true,
                    Expanded::Slice => self.slice_open = true,
                    Expanded::Charts => self.layers.indices = true,
                    Expanded::Map(ViewKind::Azimuth) | Expanded::Prediction => {}
                }
            }
        }
    }

    pub(super) fn show_view_windows(&mut self, ctx: &Context, indicator: &mut slice::MapIndicator) {
        // A child can return itself to the main window while it is drawing.
        for window in self.view_windows.open.clone() {
            let pane = window.pane;
            if !self.pane_enabled(pane) {
                self.view_windows.restore(pane);
                continue;
            }
            let id = pane.viewport_id();
            ctx.show_viewport_immediate(id, window.builder(), |ui, class| {
                if class == egui::ViewportClass::Immediate
                    && ui.input(|i| i.viewport().close_requested())
                {
                    self.view_windows.restore(pane);
                    ctx.request_repaint_of(ViewportId::ROOT);
                    return;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ui, |ui| {
                        if self.benchmark.active() {
                            ui.centered_and_justified(|ui| ui.label(tr("Benchmark")));
                            return;
                        }
                        ui.push_id(id, |ui| match pane {
                            Expanded::Map(kind) => {
                                let rect = ui.available_rect_before_wrap();
                                self.map_view(ui, kind, rect, rect, indicator);
                            }
                            Expanded::Slice => {
                                self.slice_with_buttons(ui, indicator);
                                if let Some((_, data)) = &self.slice_cache {
                                    std::mem::take(indicator).paint(data, &self.style);
                                }
                            }
                            Expanded::Charts => self.charts_panel(ui),
                            Expanded::Prediction => self.models2_panel(ui),
                        });
                    });
            });
        }
    }
}

#[cfg(test)]
mod tests;
