//! Receiver outcomes for completed model/tracer pairs. Aggregate on the worker
//! so moving the mouse never needs to scan the individual WSPR comparisons.
use super::{data::Point, Data, ResultRow, Score, ALL};
use crate::i18n::tr;
use egui::{vec2, Color32, Painter, Pos2, Rect, Sense, TextureHandle, Ui, Vec2};
use std::collections::{BTreeMap, HashMap};

struct SiteScore {
    latest: (i64, Point),
    score: Score,
}

#[derive(Default)]
pub(super) struct Breakdown(HashMap<(usize, usize), SiteScore>);
impl Breakdown {
    pub(super) fn record(
        &mut self,
        row: &super::data::Case,
        location: Point,
        p: super::Prediction,
    ) {
        let at = (row.slot, location);
        let site = self
            .0
            .entry((row.band, row.rx))
            .or_insert_with(|| SiteScore {
                latest: at,
                score: Score::default(),
            });
        site.latest = site.latest.max(at);
        site.score.add(row.heard, p);
    }
}

const OUTCOMES: [(&str, &str, Color32); 4] = [
    ("TP", "True positives", Color32::from_rgb(57, 212, 157)),
    ("TN", "True negatives", Color32::from_rgb(87, 162, 255)),
    ("FP", "False positives", Color32::from_rgb(255, 100, 104)),
    ("FN", "False negatives", Color32::from_rgb(255, 193, 68)),
];

fn counts(score: Score) -> [usize; 4] {
    [score.tp, score.tn, score.fp, score.missed]
}

struct Marker {
    receiver: usize,
    uv: Vec2,
    counts: [usize; 4],
    offset: Vec2,
}

#[derive(Default)]
struct Summary {
    markers: Vec<Marker>,
    totals: [usize; 4],
}

impl Summary {
    fn collect(rows: &[ResultRow], order: &[usize], band: usize) -> Self {
        // Use the latest included location for a callsign, even if it reported
        // at different grid precision on another band. Scoring still uses the
        // location from the actual slot.
        let mut receivers = HashMap::new();
        let mut summary = Self::default();
        for &index in order {
            for (&(b, rx), site) in &rows[index].receivers.0 {
                if band != ALL && b != band {
                    continue;
                }
                let (at, entry) = receivers.entry(rx).or_insert((site.latest, [0; 4]));
                *at = (*at).max(site.latest);
                for (i, n) in counts(site.score).into_iter().enumerate() {
                    entry[i] += n;
                    summary.totals[i] += n;
                }
            }
        }
        // Callsigns sharing a grid square still get independent pies.
        let by_site: BTreeMap<_, _> = receivers
            .into_iter()
            .map(|(rx, ((_, point), counts))| ((point, rx), counts))
            .collect();
        let mut sites = by_site.into_iter().peekable();
        while let Some(&((point, _), _)) = sites.peek() {
            let first = summary.markers.len();
            let geo = point.geo();
            while let Some(((_, receiver), counts)) = sites.next_if(|((p, _), _)| *p == point) {
                summary.markers.push(Marker {
                    receiver,
                    counts,
                    offset: Vec2::ZERO,
                    uv: vec2(
                        ((geo.lon + 180.) / 360.) as f32,
                        ((90. - geo.lat) / 180.) as f32,
                    ),
                });
            }
            let n = summary.markers.len() - first;
            if n > 1 {
                let radius = 1.1 / (std::f32::consts::PI / n as f32).sin();
                for (i, m) in summary.markers[first..].iter_mut().enumerate() {
                    m.offset = Vec2::angled(std::f32::consts::TAU * i as f32 / n as f32) * radius;
                }
            }
        }
        summary
    }
}

pub(super) struct ReceiverMap {
    pub(super) expanded: bool,
    texture: Option<TextureHandle>,
    center: Vec2,
    zoom: f32,
    band: usize,
    included: Vec<usize>,
    summary: Summary,
}

impl Default for ReceiverMap {
    fn default() -> Self {
        Self {
            expanded: false,
            texture: None,
            center: Vec2::splat(0.5),
            zoom: 1.,
            band: ALL,
            included: Vec::new(),
            summary: Summary::default(),
        }
    }
}

fn background(ctx: &egui::Context) -> TextureHandle {
    let land = crate::raster::LandMask::embedded();
    let (w, h) = (2048, 1024);
    let mut image = egui::ColorImage::filled([w, h], Color32::from_rgb(16, 28, 43));
    for y in 0..h {
        for x in 0..w {
            if land.is_land(
                90. - (y as f32 + 0.5) * 180. / h as f32,
                (x as f32 + 0.5) * 360. / w as f32 - 180.,
            ) {
                image[(x, y)] = Color32::from_rgb(61, 81, 96);
            }
        }
    }
    ctx.load_texture("live_verify_world", image, egui::TextureOptions::LINEAR)
}

fn pie(painter: &Painter, center: Pos2, r: f32, values: [usize; 4]) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    let total = values.iter().sum::<usize>();
    if total == 0 {
        return;
    }
    let mut angle = -FRAC_PI_2;
    let mut mesh = egui::Mesh::default();
    for (i, n) in values.into_iter().enumerate() {
        if n == 0 {
            continue;
        }
        let span = TAU * n as f32 / total as f32;
        let steps = (r * span / 2.).ceil().max(1.) as u32;
        let base = mesh.vertices.len() as u32;
        let color = OUTCOMES[i].2;
        mesh.colored_vertex(center, color);
        for k in 0..=steps {
            let a = angle + span * k as f32 / steps as f32;
            mesh.colored_vertex(center + Vec2::angled(a) * r, color);
            if k != 0 {
                mesh.add_triangle(base, base + k, base + k + 1);
            }
        }
        angle += span;
    }
    painter.add(mesh);
    painter.circle_stroke(center, r, (1., Color32::from_rgb(6, 14, 22)));
}

fn legend(ui: &mut Ui, totals: [usize; 4], vertical: bool) {
    for (i, (short, label, color)) in OUTCOMES.into_iter().enumerate() {
        ui.horizontal(|ui| {
            let (box_rect, _) = ui.allocate_exact_size(Vec2::splat(11.), Sense::hover());
            ui.painter().circle_filled(box_rect.center(), 5., color);
            ui.label(tr(label)).on_hover_text(short);
            ui.strong(totals[i].to_string());
        });
        if vertical {
            ui.add_space(3.);
        }
    }
}

impl ReceiverMap {
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        data: &Data,
        rows: &[ResultRow],
        order: &[usize],
        band: usize,
    ) {
        if self.included != order || self.band != band {
            self.summary = Summary::collect(rows, order, band);
            self.included = order.to_vec();
            self.band = band;
        }
        if self.expanded {
            ui.horizontal_wrapped(|ui| {
                self.controls(ui);
                legend(ui, self.summary.totals, false);
            });
            let width = ui.available_width().min(2. * ui.available_height()).max(1.);
            ui.vertical_centered(|ui| self.canvas(ui, data, width));
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.expanded = false;
            }
            return;
        }
        egui::CollapsingHeader::new(egui::RichText::new(tr("Results map")).strong())
            .id_salt("verify_map")
            .default_open(true)
            .show(ui, |ui| {
                let width = ui.available_width();
                if width >= 815. {
                    let w = (width - 245.).min(930.);
                    ui.horizontal_top(|ui| {
                        self.canvas(ui, data, w);
                        ui.add_space(5.);
                        ui.vertical(|ui| {
                            self.controls(ui);
                            ui.add_space(8.);
                            legend(ui, self.summary.totals, true);
                            ui.separator();
                            ui.small(format!(
                                "{} · {}",
                                self.summary.markers.len(),
                                tr("Listeners")
                            ));
                            ui.small(format!(
                                "{} · {}",
                                order.len(),
                                tr("Model and raytracer pairs")
                            ));
                        });
                    });
                } else {
                    self.controls(ui);
                    self.canvas(ui, data, width);
                    ui.horizontal_wrapped(|ui| legend(ui, self.summary.totals, false));
                }
            });
    }

    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui
                .add_enabled(self.zoom > 1., egui::Button::new("−"))
                .on_hover_text(tr("Zoom out"))
                .clicked()
            {
                self.zoom /= 2.;
            }
            if ui
                .add_enabled(self.zoom < 64., egui::Button::new("+"))
                .on_hover_text(tr("Zoom in"))
                .clicked()
            {
                self.zoom *= 2.;
            }
            if ui.button(tr("Reset view")).clicked() {
                self.zoom = 1.;
            }
            ui.label(format!("{}×", self.zoom));
        });
    }

    fn canvas(&mut self, ui: &mut Ui, data: &Data, width: f32) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, width * 0.5), Sense::click_and_drag());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let world = self
            .texture
            .get_or_insert_with(|| background(ui.ctx()))
            .id();
        if response.dragged() {
            self.center -= response.drag_delta() / rect.size() / self.zoom;
        }
        if response.double_clicked() && self.zoom < 64. {
            if let Some(at) = response.interact_pointer_pos() {
                self.center += (at - rect.center()) / rect.size() / self.zoom;
                self.zoom *= 2.;
            }
        }
        let half = Vec2::splat(0.5 / self.zoom);
        self.center = self.center.clamp(half, Vec2::splat(1.) - half);
        let uv = Rect::from_min_max(
            (self.center - half).to_pos2(),
            (self.center + half).to_pos2(),
        );
        let painter = ui.painter_at(rect);
        painter.image(world, rect, uv, Color32::WHITE);
        let screen = |v: Vec2| rect.center() + (v - self.center) * self.zoom * rect.size();
        let line = (0.6, Color32::from_white_alpha(22));
        for i in 1..12 {
            let x = screen(vec2(i as f32 / 12., 0.)).x;
            painter.vline(x, rect.y_range(), line);
        }
        for i in 1..6 {
            let y = screen(vec2(0., i as f32 / 6.)).y;
            painter.hline(rect.x_range(), y, line);
        }
        let radius = 4.6 + self.zoom.log2() * 1.6;
        let pointer = response.hover_pos();
        let mut nearest = None;
        let mut distance = radius + 3.;
        for m in &self.summary.markers {
            let center = screen(m.uv) + m.offset * radius;
            if !rect.expand(radius).contains(center) {
                continue;
            }
            pie(&painter, center, radius, m.counts);
            if let Some(at) = pointer {
                let d = at.distance(center);
                if d < distance {
                    distance = d;
                    nearest = Some((m, center));
                }
            }
        }
        if let Some((marker, center)) = nearest {
            pie(&painter, center, radius + 1., marker.counts);
            painter.circle_stroke(center, radius + 1., (1.5, Color32::WHITE));
            response.on_hover_ui(|ui| {
                ui.strong(&data.calls[marker.receiver]);
                legend(ui, marker.counts, true);
            });
        }
        if crate::app::expand_button(ui, self.expanded, Some(rect.left_top() + Vec2::splat(6.))) {
            self.expanded = !self.expanded;
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{data, Prediction};
    use super::*;
    use std::time::Duration;
    #[test]
    fn one_pie_per_callsign_even_when_a_receiver_moves_or_shares_a_grid() {
        let mut d = data::sample();
        let location = d.routes[d
            .rows
            .iter()
            .find(|r| d.calls[r.rx] == "RX1")
            .unwrap()
            .route]
            .to;
        let moved = d.rows.iter_mut().find(|r| r.band == 8).unwrap();
        moved.slot += 120;
        std::sync::Arc::get_mut(&mut d.routes).unwrap()[moved.route].to = location;
        let row = ResultRow::new(
            "C".into(),
            0,
            &d,
            vec![Prediction::default(); d.routes.len()],
            Duration::ZERO,
        );
        let map = Summary::collect(&[row], &[0], ALL);
        assert_eq!(map.markers.len(), 2);
        assert_eq!(map.markers[0].uv, map.markers[1].uv);
        assert_ne!(map.markers[0].offset, map.markers[1].offset);
        assert_eq!(map.totals, [0, 2, 0, 3]);
    }

    #[test]
    fn pies_sum_one_vote_per_observation_for_each_included_pair() {
        let d = data::sample();
        let rows: Vec<_> = [true, false]
            .into_iter()
            .enumerate()
            .map(|(model, reached)| {
                ResultRow::new(
                    "C".into(),
                    model,
                    &d,
                    vec![
                        Prediction {
                            reached,
                            limited: false
                        };
                        d.routes.len()
                    ],
                    Duration::ZERO,
                )
            })
            .collect();
        let map = Summary::collect(&rows, &[0, 1], ALL);
        assert_eq!(map.markers.len(), 2);
        assert_eq!(map.totals, [3, 2, 2, 3]);
        let rx = map
            .markers
            .iter()
            .find(|m| d.calls[m.receiver] == "RX1")
            .unwrap();
        assert_eq!(rx.counts, [1, 1, 1, 1]);
        assert_eq!(Summary::collect(&rows, &[0], ALL).totals, [3, 0, 2, 0]);
        assert_eq!(Summary::collect(&rows, &[1], 5).totals, [0, 2, 0, 2]);
        assert_eq!(Summary::collect(&rows, &[0, 1], 8).totals, [1, 0, 0, 1]);
    }
}
