//! Station order here is independent of the A/B assignments used for propagation.
use super::find::{self, Reveal};
use crate::{
    clocks::{self, Flags, Kind, SunEvents, Zone},
    geo::LatLon,
    i18n::{msg, tr},
    wmm::DipoleFrame,
};
use chrono::{DateTime, Utc};
use egui::{pos2, vec2, Align, Label, Rect, RichText, Ui};

const MAX_ROWS: usize = 3;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct TimePanel {
    enabled: bool,
    show_utc: bool,
    swapped: bool,
    columns: [Column; 2],
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Column {
    flags: Flags,
    #[serde(skip)]
    events: SunEvents,
    #[serde(skip)]
    last: Option<(i64, LatLon, Flags)>,
    #[serde(skip)]
    zone: String,
    #[serde(skip)]
    rows: Vec<(Kind, String)>,
}

impl TimePanel {
    pub(super) fn new(show_utc: bool) -> Self {
        let columns = std::array::from_fn(|_| {
            let mut column = Column::default();
            column.flags[Kind::Civil.index()] = true;
            column
        });
        Self {
            enabled: true,
            show_utc,
            swapped: false,
            columns,
        }
    }

    fn has_clock(&self, has_b: bool) -> bool {
        self.show_utc
            || self.columns[0].flags.contains(&true)
            || (has_b && self.columns[1].flags.contains(&true))
    }

    pub(super) fn visible(&self, has_b: bool) -> bool {
        self.enabled && self.has_clock(has_b)
    }

    pub(super) fn set_visible(&mut self, visible: bool, has_b: bool) {
        self.enabled = visible;
        // An empty panel takes up no space. Give an explicit Show command
        // something to display without replacing either station's clocks.
        if visible && !self.has_clock(has_b) {
            self.show_utc = true;
        }
    }

    pub(super) fn switches(&mut self, ui: &mut Ui, has_b: bool) {
        let mut visible = self.visible(has_b);
        if find::check(ui, &mut visible, "Show time panel").changed() {
            self.set_visible(visible, has_b);
        }
        find::check(ui, &mut self.show_utc, "UTC");
        egui::Grid::new("time_switches")
            .num_columns(3)
            .spacing([10.0, 2.0])
            .show(ui, |ui| {
                ui.label("");
                ui.label(egui::RichText::new("A").strong());
                ui.label(egui::RichText::new("B").strong())
                    .on_hover_text(if has_b {
                        tr("Station B")
                    } else {
                        tr("Station B is not set")
                    });
                ui.end_row();
                for kind in Kind::ALL {
                    let i = kind.index();
                    ui.label(tr(kind.label()))
                        .reveal(kind.label())
                        .on_hover_text(tr(kind.hint()));
                    ui.checkbox(&mut self.columns[0].flags[i], "");
                    ui.checkbox(&mut self.columns[1].flags[i], "");
                    ui.end_row();
                }
            });
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        now: DateTime<Utc>,
        points: [Option<LatLon>; 2],
        frame: &DipoleFrame,
    ) {
        if !self.visible(points[1].is_some()) { return; }
        for (column, point) in self.columns.iter_mut().zip(points) {
            column.update(now, point, frame);
        }
        let rows = self
            .columns
            .iter()
            .map(|c| c.rows.len())
            .max()
            .unwrap()
            .min(MAX_ROWS);
        if rows == 0 && !self.show_utc {
            return;
        }

        let line = ui
            .text_style_height(&egui::TextStyle::Monospace)
            .max(ui.text_style_height(&egui::TextStyle::Small))
            .ceil()
            .max(16.)
            + 2.;
        let header = line.max(19.);
        let body = if rows == 0 {
            0.
        } else {
            (line * rows as f32).max(24.)
        };
        let margin = egui::Margin::symmetric(8, 4);
        let panel = egui::Frame::side_top_panel(ui.style()).inner_margin(margin);
        egui::Panel::bottom("station_times")
            .frame(panel)
            .resizable(false)
            .exact_size(header + body + margin.sum().y)
            .show(ui, |ui| {
                let area = ui.available_rect_before_wrap();
                let mid = area.center().x;
                let top = area.top();
                let mut gap = 44.;
                if self.show_utc {
                    let utc = format!("{} UTC", now.format("%H:%M:%S"));
                    let font = egui::TextStyle::Monospace.resolve(ui.style());
                    let galley =
                        ui.painter()
                            .layout_no_wrap(utc, font, ui.visuals().strong_text_color());
                    gap = galley.size().x + 12.;
                    ui.painter().galley(
                        pos2(
                            mid - galley.size().x / 2.,
                            top + (header - galley.size().y) / 2.,
                        ),
                        galley,
                        ui.visuals().strong_text_color(),
                    );
                }
                if rows == 0 {
                    return;
                }

                let button =
                    Rect::from_center_size(pos2(mid, top + header + body / 2.), vec2(34., 22.));
                if swap_button(ui, button) {
                    self.swapped = !self.swapped;
                }

                let width = ((area.width() - gap) * 0.5).max(0.);
                for side in 0..2 {
                    let slot = if self.swapped { 1 - side } else { side };
                    let left = if side == 0 {
                        area.left()
                    } else {
                        area.right() - width
                    };
                    let bounds = Rect::from_min_size(pos2(left, top), vec2(width, header + body));
                    self.columns[slot].draw(ui, slot, bounds, header, line);
                }
            });
    }
}

impl Column {
    fn update(&mut self, now: DateTime<Utc>, point: Option<LatLon>, frame: &DipoleFrame) {
        let Some(p) = point.filter(|_| self.flags.contains(&true)) else {
            self.last = None;
            self.rows.clear();
            return;
        };
        // Avoid resolving time zones and recomputing the ephemeris on every map frame.
        let key = (now.timestamp(), p, self.flags);
        if self.last == Some(key) {
            return;
        }
        self.last = Some(key);
        if [
            Kind::NextSunset,
            Kind::NextSunrise,
            Kind::SunsetCountdown,
            Kind::SunriseCountdown,
        ]
        .iter()
        .any(|k| self.flags[k.index()])
        {
            self.events.update(now, p);
        }
        let zone = Zone::at(p);
        self.zone = zone.name();
        self.rows = clocks::lines(
            &self.flags,
            now,
            p,
            &zone,
            &self.events,
            frame,
            crate::sun::subsolar_point(now),
        );
    }

    fn draw(&self, ui: &mut Ui, slot: usize, bounds: Rect, header: f32, line: f32) {
        if !self.flags.contains(&true) || bounds.width() < 1. {
            return;
        }
        let mut title = bounds;
        title.set_height(header);
        if self.rows.is_empty() {
            ui.place(
                title,
                Label::new(RichText::new(tr("Station B is not set")).weak().small()).truncate(),
            );
            return;
        }
        let station = if slot == 0 { "A" } else { "B" };
        let name = msg("Station {0} · {1}", &[&station, &self.zone]);
        ui.place(
            title,
            Label::new(RichText::new(name).strong().small()).truncate(),
        );
        let body = Rect::from_min_max(bounds.left_top() + vec2(0., header), bounds.right_bottom());
        let mut column = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body)
                .id_salt(("clock_column", slot)),
        );
        // Key the scroll offset to the station so it travels with the readings.
        egui::ScrollArea::vertical()
            .id_salt(("station_clocks", slot))
            .min_scrolled_height(0.)
            .auto_shrink([false, false])
            .show(&mut column, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let row_height = if self.rows.len() == 1 {
                    body.height()
                } else {
                    line
                };
                for (kind, value) in &self.rows {
                    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), row_height));
                    let mut job = egui::text::LayoutJob::default();
                    RichText::new(format!("{}  ", tr(kind.short())))
                        .small()
                        .weak()
                        .append_to(&mut job, ui.style(), Default::default(), Align::Center);
                    RichText::new(value).monospace().append_to(
                        &mut job,
                        ui.style(),
                        Default::default(),
                        Align::Center,
                    );
                    ui.place(rect, Label::new(job).truncate().halign(Align::Center))
                        .on_hover_text(format!("{} · {value}", tr(kind.label())));
                }
            });
    }
}

// Draw both arrows directly so the control works with every language's font.
fn swap_button(ui: &mut Ui, rect: Rect) -> bool {
    let label = tr("Swap time columns");
    let response = ui.place(rect, egui::Button::new("")).on_hover_text(label);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let stroke = egui::Stroke::new(1.5, ui.style().interact(&response).text_color());
    for sign in [-1., 1.] {
        let tip = rect.center() + vec2(9. * sign, -3. * sign);
        ui.painter()
            .line_segment([tip, tip - vec2(18. * sign, 0.)], stroke);
        ui.painter()
            .line_segment([tip, tip - vec2(4. * sign, 4. * sign)], stroke);
    }
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::layer_picker::input::click;
    use egui::{Context, Event, Pos2, RawInput, Shape};

    const A: LatLon = LatLon {
        lat: 40.71,
        lon: -74.01,
    };
    const B: LatLon = LatLon {
        lat: 51.5,
        lon: -0.12,
    };
    const WIDTH: f32 = 660.;
    const HEIGHT: f32 = 440.;

    struct Display {
        height: f32,
        labels: Vec<(String, Pos2)>,
    }

    impl Display {
        fn position(&self, prefix: &str) -> Pos2 {
            self.labels
                .iter()
                .find(|(label, _)| label.starts_with(prefix))
                .unwrap_or_else(|| panic!("Missing {prefix} in {:?}", self.labels))
                .1
        }
    }

    fn draw(
        ctx: &Context,
        panel: &mut TimePanel,
        b: Option<LatLon>,
        events: Vec<Event>,
    ) -> Display {
        let time = DateTime::from_timestamp(1735732800, 0).unwrap();
        let frame = DipoleFrame::new(LatLon::new(80., -72.));
        let mut height = 0.;
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, HEIGHT))),
                events,
                ..Default::default()
            },
            |ui| {
                let before = ui.available_height();
                panel.show(ui, time, [Some(A), b], &frame);
                height = before - ui.available_height();
            },
        );
        output.textures_delta.clear();
        let labels = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) if shape.clip_rect.contains(t.visual_bounding_rect().center()) => {
                    Some((
                        t.galley.text().to_owned(),
                        t.visual_bounding_rect().center(),
                    ))
                }
                _ => None,
            })
            .collect();
        Display { height, labels }
    }

    #[test]
    fn utc_stays_centered_and_the_arrow_swaps_only_the_clock_columns() {
        let ctx = Context::default();
        let mut panel = TimePanel::new(true);
        panel.columns[1].flags[Kind::Civil.index()] = false;
        panel.columns[1].flags[Kind::MeanSidereal.index()] = true;
        let initial = draw(&ctx, &mut panel, Some(B), vec![]);
        let mid = WIDTH / 2.;
        let utc = initial.position("12:00:00 UTC");
        let local = initial.position("civil");
        assert!((utc.x - mid).abs() < 2. && utc.y < local.y);
        assert!(initial.position("Station A").x < mid && local.x < mid);
        assert!(initial.position("Station B").x > mid && initial.position("LMST").x > mid);
        assert!(initial.height < 65.);
        let arrow = pos2(mid, local.y);
        for pressed in [true, false] {
            draw(&ctx, &mut panel, Some(B), click(arrow, pressed));
        }
        let swapped = draw(&ctx, &mut panel, Some(B), vec![]);
        assert!(panel.swapped);
        assert_eq!(swapped.position("12:00:00 UTC"), utc);
        assert!(swapped.position("Station A").x > mid && swapped.position("civil").x > mid);
        assert!(swapped.position("Station B").x < mid && swapped.position("LMST").x < mid);
        assert!(panel.columns[0].rows[0].1.starts_with("07:00:00"));
        assert_eq!(panel.columns[1].rows[0].0, Kind::MeanSidereal);
    }

    #[test]
    fn extra_clocks_scroll_independently() {
        let ctx = Context::default();
        let mut panel = TimePanel::new(true);
        for column in &mut panel.columns {
            column.flags.fill(true);
        }
        let first = draw(&ctx, &mut panel, Some(B), vec![]);
        assert!(!first.labels.iter().any(|(s, _)| s.starts_with("LAT")));
        let left = first.position("standard");
        let wheel = Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: vec2(0., -240.),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
            modifiers: egui::Modifiers::NONE,
        };
        draw(
            &ctx,
            &mut panel,
            Some(B),
            vec![Event::PointerMoved(left), wheel],
        );
        for _ in 0..12 {
            draw(&ctx, &mut panel, Some(B), vec![]);
        }
        let last = draw(&ctx, &mut panel, Some(B), vec![]);
        assert_eq!(first.height, last.height);
        assert!(last.position("sunrise in").x < WIDTH / 2.);
        assert!(last.position("civil").x > WIDTH / 2.);
    }

    #[test]
    fn hiding_the_panel_preserves_clock_selections_on_restart() {
        let ctx = Context::default();
        crate::app::configure_style(&ctx);
        let mut panel = TimePanel::new(true);
        panel.enabled = false;
        panel.swapped = true;
        panel.columns[1].flags.fill(true);
        let mut restored: TimePanel = serde_json::from_value(serde_json::to_value(panel).unwrap()).unwrap();
        assert_eq!(draw(&ctx, &mut restored, Some(B), vec![]).height, 0.);
        restored.enabled = true;
        let shown = draw(&ctx, &mut restored, Some(B), vec![]);
        assert!(shown.height > 0. && shown.height < 100.);
        assert!(restored.swapped && restored.show_utc);
        assert_eq!(restored.columns[1].rows.len(), Kind::ALL.len());
    }

    #[test]
    fn showing_an_empty_panel_uses_utc_and_preserves_station_clocks() {
        let ctx = Context::default();
        let mut panel = TimePanel::new(false);
        panel.columns[0].flags.fill(false);
        assert!(!panel.visible(false));
        panel.set_visible(true, false);
        assert!(panel.show_utc);
        assert_eq!(draw(&ctx, &mut panel, None, vec![]).labels.len(), 1);
        assert!(panel.columns[1].flags[Kind::Civil.index()]);
        panel.set_visible(false, true);
        assert_eq!(draw(&ctx, &mut panel, Some(B), vec![]).height, 0.);
        panel.show_utc = false;
        panel.set_visible(true, true);
        assert!(!panel.show_utc);
        assert!(draw(&ctx, &mut panel, Some(B), vec![]).height > 0.);
    }

    #[test]
    fn no_stale_station_b_and_height_tracks_only_the_visible_rows() {
        let ctx = Context::default();
        let mut panel = TimePanel::new(false);
        for c in &mut panel.columns {
            c.flags.fill(true);
        }
        let full = draw(&ctx, &mut panel, Some(B), vec![]);
        assert_eq!(panel.columns[1].rows.len(), Kind::ALL.len());
        assert!(full.height < 100., "{}", full.height);
        assert!(!full.labels.iter().any(|(s, _)| s.ends_with(" UTC")));
        for c in &mut panel.columns {
            c.flags[MAX_ROWS..].fill(false);
        }
        let capped = draw(&ctx, &mut panel, None, vec![]);
        assert_eq!(full.height, capped.height);
        assert!(panel.columns[1].rows.is_empty());
        assert!(capped.position("Station B is not set").x > WIDTH / 2.);
        panel.columns[0].flags.fill(false);
        panel.show_utc = true;
        let utc_only = draw(&ctx, &mut panel, None, vec![]);
        assert_eq!(utc_only.labels.len(), 1);
        assert!(utc_only.height < 35.);
        panel.show_utc = false;
        assert_eq!(draw(&ctx, &mut panel, None, vec![]).height, 0.);
    }
}
