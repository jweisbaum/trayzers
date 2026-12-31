//! Time-series charts for the space-weather panel below the map.
//!
//! Each chart is drawn into a rectangle with the egui painter: a title, a
//! value axis on the left (linear or log) and optionally a second one on the
//! right, a shared time axis, optional shaded bands and threshold lines, one
//! or more series as lines, bars or signed areas, the latest value of each
//! series in the title row and a hover crosshair with a readout.

use crate::layers;
use crate::realtime::{flare_class, Series};
use chrono::{DateTime, Datelike, TimeZone, Timelike, Utc};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

/// How long a window the panel shows, ending now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Window {
    H6,
    H24,
    D3,
    D7,
    D30,
}

impl Window {
    pub const ALL: [Window; 5] = [Window::H6, Window::H24, Window::D3, Window::D7, Window::D30];

    /// Parse a command-line name such as `24h` or `7d`.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|w| w.label().replace(' ', "") == s.trim().to_lowercase())
    }

    pub fn label(self) -> &'static str {
        match self {
            Window::H6 => "6 h",
            Window::H24 => "24 h",
            Window::D3 => "3 d",
            Window::D7 => "7 d",
            Window::D30 => "30 d",
        }
    }

    pub fn seconds(self) -> i64 {
        match self {
            Window::H6 => 6 * 3600,
            Window::H24 => 24 * 3600,
            Window::D3 => 3 * 86_400,
            Window::D7 => 7 * 86_400,
            Window::D30 => 30 * 86_400,
        }
    }

    /// Spacing of labelled time ticks.
    fn tick_seconds(self) -> i64 {
        match self {
            Window::H6 => 3600,
            Window::H24 => 4 * 3600,
            Window::D3 => 12 * 3600,
            Window::D7 => 86_400,
            Window::D30 => 5 * 86_400,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Scale {
    Linear {
        min: f32,
        max: f32,
    },
    /// Fit the data, padded, with a floor on the span and optional zero inclusion.
    Auto {
        min_span: f32,
        include_zero: bool,
    },
    Log {
        min: f32,
        max: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Line,
    /// Bars from zero, each `width_s` wide, coloured per value via `bar_color`.
    Bars {
        width_s: i64,
    },
    /// Line with the area between the curve and zero filled: `pos` above zero, `neg` below.
    SignedArea {
        pos: Color32,
        neg: Color32,
    },
}

pub struct Trace<'a> {
    pub series: &'a Series,
    pub color: Color32,
    pub label: &'static str,
    pub mark: Mark,
    /// Plot against the right-hand axis (`ChartSpec::right`).
    pub right: bool,
    /// A value that stands until the next one (a daily index): the line is
    /// drawn in from the sample before the window and carried on from the
    /// last sample to the window's end, so a short window shows a line, not
    /// a lone dot or nothing.
    pub held: bool,
}

impl<'a> Trace<'a> {
    pub fn line(series: &'a Series, color: Color32, label: &'static str) -> Self {
        Self {
            series,
            color,
            label,
            mark: Mark::Line,
            right: false,
            held: false,
        }
    }
    pub fn held(mut self) -> Self {
        self.held = true;
        self
    }
    /// Samples to draw in a window: those inside it and, for a held trace,
    /// one either side.
    fn window(&self, t0: i64, t1: i64) -> std::ops::Range<usize> {
        let r = self.series.range(t0, t1);
        if self.held {
            r.start.saturating_sub(1)..(r.end + 1).min(self.series.t.len())
        } else {
            r
        }
    }
    pub fn on_right(mut self) -> Self {
        self.right = true;
        self
    }
    pub fn with_mark(mut self, mark: Mark) -> Self {
        self.mark = mark;
        self
    }
}

pub struct Band {
    pub from: f32,
    pub to: f32,
    pub color: Color32,
    pub label: &'static str,
}

/// A value axis: how to scale it and how to print its ticks.
#[derive(Clone, Copy)]
pub struct AxisSpec {
    pub scale: Scale,
    pub fmt: fn(f32) -> String,
}

pub struct ChartSpec<'a> {
    pub title: &'static str,
    pub unit: &'static str,
    pub traces: Vec<Trace<'a>>,
    pub left: AxisSpec,
    /// Optional second axis for traces marked `right`.
    pub right: Option<AxisSpec>,
    pub bands: Vec<Band>,
    /// Horizontal threshold lines on the left axis: value, colour, label.
    pub lines: Vec<(f32, Color32, &'static str)>,
    /// Format a value for the title row and hover readouts.
    pub fmt: fn(f32) -> String,
    /// Colour of each bar for `Mark::Bars`.
    pub bar_color: Option<fn(f32) -> Color32>,
    /// Latest value older than this is flagged stale in the title row.
    pub stale_after_s: i64,
}

/// Layout shared by the charts of one panel so their time axes line up.
#[derive(Clone, Copy, Debug)]
pub struct TimeAxis {
    pub t0: i64,
    pub t1: i64,
    pub window: Window,
    /// Shift (seconds) added to UTC for the tick labels; 0 for UTC.
    pub utc_offset_s: i64,
}

pub const LEFT_MARGIN: f32 = 68.0;
pub const RIGHT_MARGIN: f32 = 80.0;
const TITLE_H: f32 = 22.0;
const AXIS_H: f32 = 21.0;
/// Vertical room one axis label needs.
const LABEL_H: f32 = 19.0;

impl TimeAxis {
    pub fn plot_x(&self, rect: &Rect, t: i64) -> f32 {
        let f = (t - self.t0) as f64 / (self.t1 - self.t0).max(1) as f64;
        rect.left() + LEFT_MARGIN + f as f32 * (rect.width() - LEFT_MARGIN - RIGHT_MARGIN)
    }

    pub fn time_at(&self, rect: &Rect, x: f32) -> i64 {
        let f = ((x - rect.left() - LEFT_MARGIN) / (rect.width() - LEFT_MARGIN - RIGHT_MARGIN))
            .clamp(0.0, 1.0) as f64;
        self.t0 + (f * (self.t1 - self.t0) as f64) as i64
    }
}

/// Value-to-pixel mapping for one axis.
struct YMap {
    log: bool,
    lo: f32,
    hi: f32,
    top: f32,
    bottom: f32,
}

impl YMap {
    fn new(scale: Scale, traces: &[&Trace], axis: &TimeAxis, plot: &Rect) -> Self {
        let (lo, hi, log) = match scale {
            Scale::Linear { min, max } => (min, max, false),
            Scale::Log { min, max } => (min.log10(), max.log10(), true),
            Scale::Auto {
                min_span,
                include_zero,
            } => {
                let mut lo = f32::INFINITY;
                let mut hi = f32::NEG_INFINITY;
                for tr in traces {
                    let r = tr.window(axis.t0, axis.t1);
                    for &v in &tr.series.v[r] {
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
                if !lo.is_finite() {
                    lo = 0.0;
                    hi = min_span;
                }
                let (dlo, dhi) = (lo, hi);
                if include_zero {
                    lo = lo.min(0.0);
                    hi = hi.max(0.0);
                }
                // Widen to the minimum span away from zero when the data sits on one side of it.
                if hi - lo < min_span {
                    if dlo >= 0.0 {
                        hi = lo + min_span;
                    } else if dhi <= 0.0 {
                        lo = hi - min_span;
                    } else {
                        let mid = 0.5 * (lo + hi);
                        lo = mid - 0.5 * min_span;
                        hi = mid + 0.5 * min_span;
                    }
                }
                // Pad, but never push the axis past zero when the data stays on one side of it.
                let pad = 0.08 * (hi - lo);
                let plo = if dlo >= 0.0 {
                    (lo - pad).max(0.0)
                } else {
                    lo - pad
                };
                let phi = if dhi <= 0.0 {
                    (hi + pad).min(0.0)
                } else {
                    hi + pad
                };
                (plo, phi, false)
            }
        };
        Self {
            log,
            lo,
            hi,
            top: plot.top(),
            bottom: plot.bottom(),
        }
    }

    fn y(&self, v: f32) -> f32 {
        let f = if self.log {
            (v.max(1e-30).log10() - self.lo) / (self.hi - self.lo)
        } else {
            (v - self.lo) / (self.hi - self.lo)
        };
        self.bottom - f.clamp(-0.05, 1.05) * (self.bottom - self.top)
    }

    fn value_at(&self, y: f32) -> f32 {
        let f = (self.bottom - y) / (self.bottom - self.top);
        let v = self.lo + f * (self.hi - self.lo);
        if self.log {
            10f32.powf(v)
        } else {
            v
        }
    }

    /// Tick values that fit the plot height without overlapping labels.
    fn ticks(&self) -> Vec<f32> {
        let max_labels = ((self.bottom - self.top) / LABEL_H).floor().max(1.0) as usize;
        if self.log {
            let a = self.lo.ceil() as i32;
            let b = self.hi.floor() as i32;
            let decades = (b - a + 1).max(1) as usize;
            let every = decades.div_ceil(max_labels).max(1) as i32;
            (a..=b)
                .filter(|e| (e - a) % every == 0)
                .map(|e| 10f32.powi(e))
                .collect()
        } else {
            nice_ticks(self.lo, self.hi, max_labels.clamp(2, 8))
        }
    }
}

/// Draw one chart; `hover` is the pointer position for the crosshair.
pub fn draw(
    painter: &Painter,
    rect: Rect,
    spec: &ChartSpec,
    axis: &TimeAxis,
    hover: Option<Pos2>,
    bottom_axis_labels: bool,
) {
    let small = FontId::proportional(crate::MIN_FONT_PT);
    let tiny = FontId::proportional(crate::MIN_FONT_PT);
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + LEFT_MARGIN, rect.top() + TITLE_H),
        Pos2::new(
            rect.right() - RIGHT_MARGIN,
            rect.bottom() - if bottom_axis_labels { AXIS_H } else { 4.0 },
        ),
    );
    if plot.height() < 10.0 || plot.width() < 20.0 {
        return;
    }
    painter.rect_filled(plot, 0.0, Color32::from_rgb(16, 18, 24));

    let left_traces: Vec<&Trace> = spec.traces.iter().filter(|t| !t.right).collect();
    let right_traces: Vec<&Trace> = spec.traces.iter().filter(|t| t.right).collect();
    let ym = YMap::new(spec.left.scale, &left_traces, axis, &plot);
    let ym_right = spec
        .right
        .filter(|_| !right_traces.is_empty())
        .map(|a| YMap::new(a.scale, &right_traces, axis, &plot));

    // Bands and threshold lines (left axis).
    for b in &spec.bands {
        let y0 = ym.y(b.to).max(plot.top());
        let y1 = ym.y(b.from).min(plot.bottom());
        if y1 > y0 {
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(plot.left(), y0), Pos2::new(plot.right(), y1)),
                0.0,
                b.color,
            );
            if !b.label.is_empty() && y1 - y0 > 9.0 && ym_right.is_none() {
                painter.text(
                    Pos2::new(plot.right() + 3.0, 0.5 * (y0 + y1)),
                    Align2::LEFT_CENTER,
                    b.label,
                    tiny.clone(),
                    Color32::from_gray(150),
                );
            }
        }
    }
    for &(v, color, label) in &spec.lines {
        let y = ym.y(v);
        if y >= plot.top() && y <= plot.bottom() {
            painter.add(Shape::dashed_line(
                &[Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
                Stroke::new(0.8, color),
                4.0,
                3.0,
            ));
            if !label.is_empty() && ym_right.is_none() {
                painter.text(
                    Pos2::new(plot.right() + 3.0, y),
                    Align2::LEFT_CENTER,
                    label,
                    tiny.clone(),
                    color,
                );
            }
        }
    }

    // Value grid and axis labels.
    let grid = Stroke::new(0.5, Color32::from_rgba_unmultiplied(255, 255, 255, 28));
    for v in ym.ticks() {
        let y = ym.y(v);
        if y < plot.top() - 0.5 || y > plot.bottom() + 0.5 {
            continue;
        }
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            grid,
        );
        painter.text(
            Pos2::new(plot.left() - 4.0, y),
            Align2::RIGHT_CENTER,
            (spec.left.fmt)(v),
            tiny.clone(),
            Color32::from_gray(160),
        );
    }
    if let (Some(ymr), Some(ax)) = (&ym_right, spec.right) {
        let color = right_traces
            .first()
            .map(|t| t.color)
            .unwrap_or(Color32::from_gray(160));
        for v in ymr.ticks() {
            let y = ymr.y(v);
            if y < plot.top() - 0.5 || y > plot.bottom() + 0.5 {
                continue;
            }
            painter.line_segment(
                [Pos2::new(plot.right(), y), Pos2::new(plot.right() + 3.0, y)],
                Stroke::new(0.8, color),
            );
            painter.text(
                Pos2::new(plot.right() + 5.0, y),
                Align2::LEFT_CENTER,
                (ax.fmt)(v),
                tiny.clone(),
                color,
            );
        }
    }

    // Time grid.
    let step = axis.window.tick_seconds();
    let first = (axis.t0 + axis.utc_offset_s).div_euclid(step) * step - axis.utc_offset_s + step;
    let mut t = first;
    while t <= axis.t1 {
        let x = axis.plot_x(&rect, t);
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            grid,
        );
        if bottom_axis_labels {
            painter.text(
                Pos2::new(x, plot.bottom() + 2.0),
                Align2::CENTER_TOP,
                time_label(t, axis),
                tiny.clone(),
                Color32::from_gray(160),
            );
        }
        t += step;
    }
    painter.rect_stroke(
        plot,
        0.0,
        Stroke::new(0.6, Color32::from_gray(70)),
        egui::StrokeKind::Outside,
    );

    // Traces.
    let px_per_s = plot.width() as f64 / (axis.t1 - axis.t0).max(1) as f64;
    for tr in &spec.traces {
        let m = if tr.right {
            ym_right.as_ref().unwrap_or(&ym)
        } else {
            &ym
        };
        let r = if tr.held {
            tr.window(axis.t0, axis.t1)
        } else {
            tr.series.range(axis.t0 - 3600, axis.t1)
        };
        if r.is_empty() {
            continue;
        }
        let r_end = r.end;
        let ts = &tr.series.t[r.clone()];
        let vs = &tr.series.v[r];
        match tr.mark {
            Mark::Bars { width_s } => {
                let w = ((width_s as f64 * px_per_s) as f32 - 1.0).max(1.0);
                let zero = m.y(0.0).min(plot.bottom());
                for (&t, &v) in ts.iter().zip(vs) {
                    let x0 = axis.plot_x(&rect, t).max(plot.left());
                    let x1 = (axis.plot_x(&rect, t) + w).min(plot.right());
                    if x1 <= x0 {
                        continue;
                    }
                    let color = spec.bar_color.map(|f| f(v)).unwrap_or(tr.color);
                    let y = m.y(v).clamp(plot.top(), plot.bottom());
                    painter.rect_filled(
                        Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, zero)),
                        0.0,
                        color,
                    );
                }
            }
            Mark::Line | Mark::SignedArea { .. } => {
                let pts = decimate(ts, vs, |t| axis.plot_x(&rect, t), plot.width() as usize * 2);
                if let Mark::SignedArea { pos, neg } = tr.mark {
                    let zero = m.y(0.0).clamp(plot.top(), plot.bottom());
                    let mut mesh = egui::Mesh::default();
                    for w in pts.windows(2) {
                        let (xa, va) = w[0];
                        let (xb, vb) = w[1];
                        if xb < plot.left() || xa > plot.right() {
                            continue;
                        }
                        let ya = m.y(va).clamp(plot.top(), plot.bottom());
                        let yb = m.y(vb).clamp(plot.top(), plot.bottom());
                        let color = if 0.5 * (va + vb) >= 0.0 { pos } else { neg };
                        let k = mesh.vertices.len() as u32;
                        mesh.colored_vertex(Pos2::new(xa.max(plot.left()), ya), color);
                        mesh.colored_vertex(Pos2::new(xb.min(plot.right()), yb), color);
                        mesh.colored_vertex(Pos2::new(xa.max(plot.left()), zero), color);
                        mesh.colored_vertex(Pos2::new(xb.min(plot.right()), zero), color);
                        mesh.add_triangle(k, k + 1, k + 2);
                        mesh.add_triangle(k + 1, k + 3, k + 2);
                    }
                    painter.add(Shape::mesh(mesh));
                }
                let line: Vec<Pos2> = if tr.held {
                    let mut pts = pts.clone();
                    // The last value stands until the window's end.
                    if let (Some(&(x, v)), true) = (pts.last(), tr.series.t.len() == r_end) {
                        if x < plot.right() {
                            pts.push((plot.right(), v));
                        }
                    }
                    clip_x(&pts, plot.left(), plot.right())
                        .into_iter()
                        .map(|(x, v)| {
                            Pos2::new(x, m.y(v).clamp(plot.top() - 1.0, plot.bottom() + 1.0))
                        })
                        .collect()
                } else {
                    pts.iter()
                        .filter(|(x, _)| *x >= plot.left() - 1.0 && *x <= plot.right() + 1.0)
                        .map(|&(x, v)| {
                            Pos2::new(x, m.y(v).clamp(plot.top() - 1.0, plot.bottom() + 1.0))
                        })
                        .collect()
                };
                if line.len() >= 2 {
                    painter.add(Shape::line(line, Stroke::new(1.2, tr.color)));
                } else if let Some(p) = line.first() {
                    painter.circle_filled(*p, 1.5, tr.color);
                }
            }
        }
        // Mark the latest sample.
        if let Some((t, v)) = tr.series.last() {
            if t >= axis.t0 {
                painter.circle_filled(
                    Pos2::new(
                        axis.plot_x(&rect, t),
                        m.y(v).clamp(plot.top(), plot.bottom()),
                    ),
                    2.0,
                    tr.color,
                );
            }
        }
    }

    // Title row: name, unit, latest value of each trace.
    let mut x = rect.left() + 4.0;
    let title_y = rect.top() + TITLE_H * 0.5;
    let title = if spec.unit.is_empty() {
        spec.title.to_owned()
    } else {
        format!("{} ({})", spec.title, spec.unit)
    };
    let g = painter.layout_no_wrap(title, small.clone(), Color32::from_gray(220));
    painter.galley(
        Pos2::new(x, title_y - g.size().y * 0.5),
        g.clone(),
        Color32::from_gray(220),
    );
    x += g.size().x + 10.0;
    for tr in &spec.traces {
        let Some((t, v)) = tr.series.last() else {
            continue;
        };
        let stale = axis.t1 - t > spec.stale_after_s;
        let txt = format!(
            "{} {}{}",
            tr.label,
            (spec.fmt)(v),
            if stale { " (stale)" } else { "" }
        );
        let g = painter.layout_no_wrap(txt, tiny.clone(), tr.color);
        painter.galley(
            Pos2::new(x, title_y - g.size().y * 0.5),
            g.clone(),
            tr.color,
        );
        x += g.size().x + 10.0;
    }

    // Hover crosshair and readout.
    if let Some(p) = hover {
        if plot.expand2(Vec2::new(0.0, TITLE_H)).contains(p) {
            let t = axis.time_at(&rect, p.x);
            let x = axis.plot_x(&rect, t);
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(0.7, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
            );
            let mut parts = vec![time_label_full(t, axis)];
            for tr in &spec.traces {
                let m = if tr.right {
                    ym_right.as_ref().unwrap_or(&ym)
                } else {
                    &ym
                };
                if let Some((ts, v)) = tr.series.at(t) {
                    if t - ts <= 2 * 86_400 {
                        painter.circle_filled(
                            Pos2::new(
                                axis.plot_x(&rect, ts).max(plot.left()),
                                m.y(v).clamp(plot.top(), plot.bottom()),
                            ),
                            2.5,
                            tr.color,
                        );
                        parts.push(format!("{} {}", tr.label, (spec.fmt)(v)));
                    }
                }
            }
            if plot.contains(p) {
                parts.push(format!("cursor {}", (spec.left.fmt)(ym.value_at(p.y))));
            }
            let txt = parts.join("   ");
            let anchor = if x > plot.center().x {
                Align2::RIGHT_TOP
            } else {
                Align2::LEFT_TOP
            };
            let pos = Pos2::new(
                if x > plot.center().x {
                    x - 6.0
                } else {
                    x + 6.0
                },
                plot.top() + 3.0,
            );
            layers::label(painter, pos, anchor, &txt, &small, Color32::WHITE);
        }
    }
}

/// Keep at most about `max_pts` points: per bucket of equal width the min and
/// the max in time order, so spikes survive.
fn decimate(ts: &[i64], vs: &[f32], x_of: impl Fn(i64) -> f32, max_pts: usize) -> Vec<(f32, f32)> {
    if ts.len() <= max_pts {
        return ts.iter().zip(vs).map(|(&t, &v)| (x_of(t), v)).collect();
    }
    let x_first = x_of(ts[0]);
    let x_last = x_of(ts[ts.len() - 1]);
    let buckets = (max_pts / 2).max(1);
    let bw = ((x_last - x_first) / buckets as f32).max(1e-3);
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(max_pts + 2);
    let mut i = 0;
    while i < ts.len() {
        let b = ((x_of(ts[i]) - x_first) / bw).floor();
        let mut j = i;
        let (mut imin, mut imax) = (i, i);
        while j < ts.len() && ((x_of(ts[j]) - x_first) / bw).floor() == b {
            if vs[j] < vs[imin] {
                imin = j;
            }
            if vs[j] > vs[imax] {
                imax = j;
            }
            j += 1;
        }
        let (a, c) = if imin < imax {
            (imin, imax)
        } else {
            (imax, imin)
        };
        for k in [a, c] {
            if out.is_empty() || out.last().map(|p| p.0) != Some(x_of(ts[k])) {
                out.push((x_of(ts[k]), vs[k]));
            }
        }
        i = j;
    }
    out
}

/// Round tick positions for a linear axis.
fn nice_ticks(lo: f32, hi: f32, n: usize) -> Vec<f32> {
    let span = (hi - lo).abs().max(1e-6);
    let raw = span / n as f32;
    let mag = 10f32.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let first = (lo / step).ceil();
    let mut v = Vec::new();
    let mut k = first;
    while k * step <= hi + 1e-6 {
        v.push(k * step);
        k += 1.0;
    }
    v
}

fn local(t: i64, axis: &TimeAxis) -> DateTime<Utc> {
    Utc.timestamp_opt(t + axis.utc_offset_s, 0)
        .single()
        .unwrap_or_default()
}

fn time_label(t: i64, axis: &TimeAxis) -> String {
    let d = local(t, axis);
    let z = if axis.utc_offset_s == 0 { "Z" } else { "" };
    match axis.window {
        Window::H6 | Window::H24 => format!("{:02}:{:02}{z}", d.hour(), d.minute()),
        Window::D3 => {
            if d.hour() == 0 {
                format!("{} {}", month(d.month()), d.day())
            } else {
                format!("{:02}{z}", d.hour())
            }
        }
        Window::D7 | Window::D30 => format!("{} {}", month(d.month()), d.day()),
    }
}

fn time_label_full(t: i64, axis: &TimeAxis) -> String {
    let d = local(t, axis);
    let z = if axis.utc_offset_s == 0 {
        "Z"
    } else {
        " local"
    };
    format!(
        "{} {} {:02}:{:02}{z}",
        month(d.month()),
        d.day(),
        d.hour(),
        d.minute()
    )
}

fn month(m: u32) -> &'static str {
    [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(m as usize).clamp(1, 12) - 1]
}

// ---- Formatting and colour helpers for the standard charts -----------------

pub fn fmt_plain(v: f32) -> String {
    if v.abs() >= 100.0 {
        format!("{v:.0}")
    } else if v.abs() >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

pub fn fmt_1(v: f32) -> String {
    format!("{v:.1}")
}

pub fn fmt_int(v: f32) -> String {
    format!("{v:.0}")
}

pub fn fmt_signed(v: f32) -> String {
    format!("{v:+.1}")
}

pub fn fmt_kp(v: f32) -> String {
    format!("{v:.2}")
}

/// Flare class for readouts (B4.1, M2.0).
pub fn fmt_xray(v: f32) -> String {
    flare_class(v as f64)
}

/// Power of ten for log axes (1e-6).
pub fn fmt_pow10(v: f32) -> String {
    format!("1e{}", v.max(1e-30).log10().round() as i32)
}

pub fn fmt_log(v: f32) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 1.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// NOAA G-scale colouring for Kp bars.
pub fn kp_color(kp: f32) -> Color32 {
    if kp < 4.0 {
        Color32::from_rgb(90, 180, 90)
    } else if kp < 5.0 {
        Color32::from_rgb(220, 200, 60)
    } else if kp < 6.0 {
        Color32::from_rgb(240, 150, 40)
    } else if kp < 7.0 {
        Color32::from_rgb(230, 90, 40)
    } else {
        Color32::from_rgb(220, 40, 60)
    }
}

/// Flare-class bands for the X-ray chart (A to X, dim to bright).
pub fn xray_bands() -> Vec<Band> {
    let b = |from: f32, to: f32, a: u8, label: &'static str| Band {
        from,
        to,
        color: Color32::from_rgba_unmultiplied(255, 120, 40, a),
        label,
    };
    vec![
        b(1e-9, 1e-7, 0, "A"),
        b(1e-7, 1e-6, 8, "B"),
        b(1e-6, 1e-5, 16, "C"),
        b(1e-5, 1e-4, 28, "M"),
        b(1e-4, 1e-2, 44, "X"),
    ]
}

/// The part of a polyline of (x, value) points, x ascending, that lies
/// between `left` and `right`: segments crossing an edge are cut there.
fn clip_x(pts: &[(f32, f32)], left: f32, right: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(pts.len() + 2);
    let at = |a: (f32, f32), b: (f32, f32), x: f32| {
        let k = if b.0 > a.0 {
            (x - a.0) / (b.0 - a.0)
        } else {
            0.0
        };
        (x, a.1 + (b.1 - a.1) * k)
    };
    for (i, &p) in pts.iter().enumerate() {
        let inside = p.0 >= left && p.0 <= right;
        if let Some(&prev) = i.checked_sub(1).map(|j| &pts[j]) {
            if prev.0 < left && p.0 > left {
                out.push(at(prev, p, left));
            }
            if prev.0 < right && p.0 > right {
                out.push(at(prev, p, right));
            }
        }
        if inside {
            out.push(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_traces_reach_across_a_short_window() {
        // A line through a window that holds none of its points.
        assert_eq!(
            clip_x(&[(0.0, 10.0), (100.0, 20.0)], 40.0, 60.0),
            vec![(40.0, 14.0), (60.0, 16.0)]
        );
        // Cut at the left, kept inside, nothing beyond the last point.
        assert_eq!(
            clip_x(&[(0.0, 0.0), (50.0, 50.0), (80.0, 20.0)], 25.0, 100.0),
            vec![(25.0, 25.0), (50.0, 50.0), (80.0, 20.0)]
        );
        assert!(clip_x(&[(0.0, 1.0), (10.0, 2.0)], 40.0, 60.0).is_empty());
        // A held trace takes one sample either side of the window.
        let s = Series {
            t: vec![0, 100, 200, 300],
            v: vec![1.0, 2.0, 3.0, 4.0],
        };
        let plain = Trace::line(&s, Color32::WHITE, "x");
        assert_eq!(plain.window(120, 180), 2..2);
        assert_eq!(plain.window(90, 210), 1..3);
        let held = Trace::line(&s, Color32::WHITE, "x").held();
        assert_eq!(held.window(120, 180), 1..3);
        assert_eq!(held.window(250, 400), 2..4);
        assert_eq!(held.window(0, 50), 0..2);
    }

    #[test]
    fn nice_ticks_cover_range() {
        let t = nice_ticks(-37.0, 12.0, 5);
        assert_eq!(t, vec![-30.0, -20.0, -10.0, 0.0, 10.0]);
        let t = nice_ticks(0.0, 9.0, 5);
        assert_eq!(t, vec![0.0, 2.0, 4.0, 6.0, 8.0]);
    }

    #[test]
    fn log_ticks_thin_to_fit() {
        let plot = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 40.0)); // room for 3 labels
        let axis = TimeAxis {
            t0: 0,
            t1: 1,
            window: Window::H6,
            utc_offset_s: 0,
        };
        let ym = YMap::new(
            Scale::Log {
                min: 1e-9,
                max: 1e-2,
            },
            &[],
            &axis,
            &plot,
        );
        let t = ym.ticks();
        assert!(t.len() <= 3, "{t:?}");
        assert_eq!(t[0], 1e-9);
        let tall = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 400.0));
        let ym = YMap::new(
            Scale::Log {
                min: 1e-9,
                max: 1e-2,
            },
            &[],
            &axis,
            &tall,
        );
        assert_eq!(ym.ticks().len(), 8);
    }

    #[test]
    fn auto_scale_respects_zero() {
        let plot = Rect::from_min_size(Pos2::ZERO, Vec2::new(100.0, 100.0));
        let axis = TimeAxis {
            t0: 0,
            t1: 100,
            window: Window::H6,
            utc_offset_s: 0,
        };
        let s = Series {
            t: vec![10, 20, 30],
            v: vec![0.3, 1.2, 4.0],
        };
        let tr = Trace::line(&s, Color32::WHITE, "d");
        let ym = YMap::new(
            Scale::Auto {
                min_span: 5.0,
                include_zero: true,
            },
            &[&tr],
            &axis,
            &plot,
        );
        assert_eq!(ym.lo, 0.0);
        assert!(ym.hi >= 5.0);
        let neg = Series {
            t: vec![10, 20],
            v: vec![-30.0, -5.0],
        };
        let tr = Trace::line(&neg, Color32::WHITE, "dst");
        let ym = YMap::new(
            Scale::Auto {
                min_span: 60.0,
                include_zero: true,
            },
            &[&tr],
            &axis,
            &plot,
        );
        assert_eq!(ym.hi, 0.0);
        assert!(ym.lo <= -60.0);
    }

    #[test]
    fn decimation_keeps_extremes() {
        let ts: Vec<i64> = (0..10_000).collect();
        let mut vs: Vec<f32> = ts.iter().map(|&t| (t as f32 * 0.01).sin()).collect();
        vs[4242] = 50.0;
        vs[7777] = -50.0;
        let pts = decimate(&ts, &vs, |t| t as f32 * 0.05, 400);
        assert!(pts.len() <= 420, "{}", pts.len());
        assert!(pts.iter().any(|p| p.1 == 50.0));
        assert!(pts.iter().any(|p| p.1 == -50.0));
        assert!(pts.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn time_axis_round_trips() {
        let axis = TimeAxis {
            t0: 1_000_000,
            t1: 1_086_400,
            window: Window::H24,
            utc_offset_s: 0,
        };
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 100.0));
        let x = axis.plot_x(&rect, 1_043_200);
        assert!((axis.time_at(&rect, x) - 1_043_200).abs() <= 200);
        assert_eq!(time_label(0, &axis), "00:00Z");
        assert_eq!(fmt_pow10(1e-6), "1e-6");
    }
}
