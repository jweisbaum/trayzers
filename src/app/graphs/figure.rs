//! Build immutable plot geometry away from the frame loop.
use super::{data::*, schema::*};
use crate::geo::{self, LatLon, EARTH_RADIUS_KM as R};
use egui::Color32 as Color;

pub type Point = [f64; 3];
pub const PURPLE: Color = Color::from_rgb(190, 132, 255);
pub const BLUE: Color = Color::from_rgb(58, 154, 255);
pub const RED: Color = Color::from_rgb(250, 86, 84);
pub const GOLD: Color = Color::from_rgb(255, 194, 82);
pub fn color(i: usize) -> Color {
    [
        Color::from_rgb(53, 204, 191),
        GOLD,
        BLUE,
        RED,
        Color::from_rgb(175, 213, 78),
        Color::from_rgb(240, 112, 183),
        PURPLE,
    ][i % 7]
}
#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Line,
    Dot,
    Cross,
    Circle,
    Bar(f64),
    Right,
    Reflection,
    Mesh,
    Coast,
}
pub struct Series {
    pub label: String,
    pub color: Color,
    pub mark: Mark,
    pub points: Vec<Point>,
}
pub struct Heat {
    pub name: String,
    pub unit: String,
    pub range: [f64; 2],
    pub extent: [f64; 4],
    pub nx: usize,
    pub ny: usize,
    pub data: Vec<f32>,
    pub categories: Vec<String>,
    pub diverging: bool,
    pub white: bool,
}
impl Heat {
    pub fn new(
        name: &str,
        unit: &str,
        extent: [f64; 4],
        nx: usize,
        ny: usize,
        data: Vec<f32>,
    ) -> Self {
        let mut range = [f64::INFINITY, f64::NEG_INFINITY];
        for &v in &data {
            if v.is_finite() {
                range[0] = range[0].min(v as f64);
                range[1] = range[1].max(v as f64)
            }
        }
        Self {
            name: name.into(),
            unit: unit.into(),
            range,
            extent,
            nx,
            ny,
            data,
            categories: vec![],
            diverging: false,
            white: false,
        }
    }
    pub fn value(&self, x: f64, y: f64) -> Option<String> {
        let [l, r, b, t] = self.extent;
        if x < l || x > r || y < b || y > t {
            return None;
        }
        let i = (((x - l) / (r - l) * self.nx as f64) as usize).min(self.nx - 1);
        let j = (((y - b) / (t - b) * self.ny as f64) as usize).min(self.ny - 1);
        let &v = self.data.get(j * self.nx + i)?;
        if !v.is_finite() {
            return None;
        }
        if let Some(label) = self.categories.get(v as usize) {
            return Some(label.clone());
        }
        Some(format!("{}  {v} {}", self.name, self.unit))
    }
}
pub struct Panel {
    pub title: String,
    pub axes: [String; 3],
    pub series: Vec<Series>,
    pub legend: Vec<(String, Color)>,
    pub scene: Option<super::render::Scene>,
    pub heat: Option<Heat>,
    pub curved: bool,
    pub bounds: [[f64; 2]; 3],
    pub right: f64,
    pub wedges: Vec<[f64; 4]>,
    pub notes: Vec<String>,
    pub guide: Option<f64>,
    pub link: usize,
    pub geo: bool,
    pub polar: Option<(LatLon, f64)>,
}
impl Panel {
    pub fn new(title: &str, x: &str, y: &str) -> Self {
        Self {
            title: title.into(),
            axes: [x.into(), y.into(), String::new()],
            series: vec![],
            legend: vec![],
            scene: None,
            heat: None,
            curved: false,
            bounds: [[f64::INFINITY, f64::NEG_INFINITY]; 3],
            right: 0.,
            wedges: vec![],
            notes: vec![],
            guide: None,
            link: 0,
            geo: false,
            polar: None,
        }
    }
    fn three(mut self, z: &str) -> Self {
        self.axes[2] = z.into();
        self
    }
    pub fn is3(&self) -> bool {
        !self.axes[2].is_empty()
    }
    pub fn extend(&mut self, p: Point) {
        for (r, v) in self.bounds.iter_mut().zip(p) {
            if v.is_finite() {
                r[0] = r[0].min(v);
                r[1] = r[1].max(v)
            }
        }
    }
    pub fn add(&mut self, label: &str, c: Color, mark: Mark, points: Vec<Point>) {
        if points.is_empty() {
            return;
        }
        for &p in &points {
            if mark == Mark::Right {
                self.right = self.right.max(p[1]).max(1e-6);
                continue;
            }
            if mark == Mark::Coast {
                continue;
            }
            if let Mark::Bar(w) = mark {
                self.extend([p[0] - w * 0.5, 0., 0.]);
                self.extend([p[0] + w * 0.5, p[1], 0.])
            }
            self.extend(p);
        }
        self.series.push(Series {
            label: label.into(),
            color: c,
            mark,
            points,
        })
    }
    pub fn image(&mut self, h: Heat) {
        let [a, b, c, d] = h.extent;
        self.extend([a, c, 0.]);
        self.extend([b, d, 0.]);
        self.heat = Some(h)
    }
    fn finish(&mut self) {
        for (i, b) in self.bounds.iter_mut().enumerate() {
            if !b[0].is_finite() {
                *b = [0., 1.];
                continue;
            }
            let pad = if b[1] == b[0] {
                (b[0].abs() * 0.05).max(0.5)
            } else if self.heat.is_some() {
                0.
            } else if !self.wedges.is_empty() {
                (b[1] - b[0]) * 0.12
            } else {
                (b[1] - b[0]) * 0.04
            };
            let axis = &self.axes[i];
            if i > 0 && b[0] >= 0. && axis.starts_with("Altitude") {
                b[0] = 0.
            } else if b[0] >= 0.
                && (axis.contains("frequency (MHz)")
                    || axis == "Frequency (MHz)"
                    || axis == "Cases (%)"
                    || axis == "Cells (%)"
                    || axis == "Ground range (km)"
                    || axis == "Ground distance (km)")
            {
                b[0] = (b[0] - pad).max(0.);
            } else {
                b[0] -= pad
            }
            b[1] += pad;
        }
        if self.right > 0. {
            self.right *= 1.06
        }
    }
    fn coastlines(&mut self) {
        let [[x0, x1], [y0, y1], _] = self.bounds;
        let mid = (x0 + x1) * 0.5;
        let mut points = vec![];
        // The land-boundary asset contains only inland borders. Country
        // rings include coastlines and islands as well.
        let rings = crate::places::COUNTRIES
            .iter()
            .filter_map(|(name, _, _)| crate::borders::country_outline(name))
            .flatten();
        for chain in rings {
            let mut last = None;
            let mut line: Vec<Point> = vec![];
            for p in chain {
                let (x, y) = if let Some((center, radius)) = self.polar {
                    let r = geo::angular_distance(center, *p) * R;
                    if r > radius {
                        if line.len() > 1 {
                            points.push(std::mem::take(&mut line))
                        }
                        line.clear();
                        last = None;
                        continue;
                    }
                    let a = geo::bearing(center, *p).to_radians();
                    (r * a.sin(), r * a.cos())
                } else {
                    (mid + geo::normalize_lon(p.lon - mid), p.lat)
                };
                if x < x0
                    || x > x1
                    || y < y0
                    || y > y1
                    || last.is_some_and(|v: f64| (x - v).abs() > (x1 - x0) * 0.5)
                {
                    if line.len() > 1 {
                        points.push(std::mem::take(&mut line))
                    }
                    line.clear();
                    last = None;
                    continue;
                }
                if line.last().is_none_or(|v| {
                    (x - v[0]).abs() > (x1 - x0) / 2400. || (y - v[1]).abs() > (y1 - y0) / 1400.
                }) {
                    line.push([x, y, 0.]);
                }
                last = Some(x);
            }
            if line.len() > 1 {
                points.push(line)
            }
        }
        for p in points {
            self.add("", Color::from_gray(155), Mark::Coast, p)
        }
    }
}
pub fn xy(x: f64, y: f64) -> Point {
    [x, y, 0.]
}
pub struct Figure {
    pub panels: Vec<Panel>,
    pub cols: usize,
}
impl Figure {
    pub fn build(g: &Graph) -> Result<Self, String> {
        use Kind::*;
        let o = &g.options;
        o.validate(&g.inputs.iter().map(|s| s.meta.clone()).collect::<Vec<_>>())?;
        let mut panels = match o.kind {
            Section | Curved | Local3 | Geo3 | Ortho | Iso | Coast => rays(g)?,
            Map | Distribution | Errors | MufDiff | Polar | Muf | Wedges | Metrics => {
                super::compare::panels(g)?
            }
            _ => super::soundings::panels(g)?,
        };
        panels.retain(|p| p.heat.is_some() || !p.series.is_empty() || !p.wedges.is_empty());
        if panels.is_empty() {
            return Err(
                "No usable samples for these axes. Check coverage and selected sources.".into(),
            );
        }
        for p in &mut panels {
            p.finish()
        }
        // Group comparisons share scales, including image panels and histogram bins.
        for i in 0..panels.len() {
            if panels[i].link == 0 {
                continue;
            }
            if let Some(first) = (0..i).find(|&j| panels[j].link == panels[i].link) {
                panels[i].bounds = panels[first].bounds;
                continue;
            }
            for j in i + 1..panels.len() {
                if panels[i].link == panels[j].link {
                    let bounds = panels[j].bounds;
                    for (b, other) in panels[i].bounds.iter_mut().zip(bounds) {
                        b[0] = b[0].min(other[0]);
                        b[1] = b[1].max(other[1]);
                    }
                }
            }
        }
        // Only clip outlines once the shared extent of linked views is known.
        for p in &mut panels {
            if p.geo {
                p.coastlines();
            }
            // Geometry and the legend depend on the final shared bounds, not the camera.
            let mut seen = std::collections::HashSet::new();
            for s in &p.series {
                if matches!(s.mark, Mark::Reflection | Mark::Coast) { continue; }
                let label = s.label.split('\n').next().unwrap_or_default();
                let label = label.split(if p.right > 0. { " · " } else { " · hop " }).next().unwrap_or_default();
                if seen.insert((label, s.color)) { p.legend.push((label.to_owned(), s.color)); }
            }
            if matches!(o.kind, Local3 | Geo3 | Ortho | Iso | Coast) {
                p.scene = super::render::Scene::build(p);
            }
        }
        let cols = match o.kind {
            Stacked | Time | Section | Curved => 1,
            Ortho | Metrics | Coast => 2,
            Errors => panels.len() / 2,
            _ => o.cols,
        }
        .clamp(1, panels.len());
        Ok(Self { panels, cols })
    }
}
pub fn mode_color(mode: hf_raytracers::Mode) -> Color {
    use hf_raytracers::Mode::*;
    match mode {
        O => BLUE,
        X => RED,
        Scalar => Color::from_rgb(71, 203, 121),
    }
}
fn rays(g: &Graph) -> Result<Vec<Panel>, String> {
    use Kind::*;
    let o = &g.options;
    let sets: Vec<_> = g
        .inputs
        .iter()
        .filter_map(|s| {
            if let Data::Paths(p) = &s.data {
                Some((s.meta.name.as_str(), p))
            } else {
                None
            }
        })
        .collect();
    let section = matches!(o.kind, Section | Curved);
    let lon0 = sets.first().map_or(0., |s| s.1.tx().lon);
    let split = (o.split || o.kind == Iso) && o.kind != Ortho;
    let mut panels = vec![];
    for j in 0..if split { sets.len().max(1) } else { 1 } {
        let title = if split && !sets.is_empty() {
            sets[j].0
        } else {
            ""
        };
        let geo3 = || Panel::new(title, "Longitude (°)", "Latitude (°)").three("Altitude (km)");
        let mut parts =
            match o.kind {
                Ortho => vec![
                    Panel::new("Plan", "Longitude (°)", "Latitude (°)"),
                    geo3(),
                    Panel::new("East–west", "Longitude (°)", "Altitude (km)"),
                    Panel::new("North–south", "Latitude (°)", "Altitude (km)"),
                ],
                Section | Curved => vec![Panel::new(title, "Ground range (km)", "Altitude (km)")],
                Local3 => vec![Panel::new(title, "Ground range (km)", "Cross range (km)")
                    .three("Altitude (km)")],
                _ => vec![geo3()],
            };
        parts[0].curved = o.kind == Curved;
        if split {
            parts[0].link = 1
        }
        for p in &mut parts {
            p.geo = p.axes[1] == "Latitude (°)"
        }
        for src in &g.inputs {
            match &src.data {
                Data::Slice(f) if section => {
                    let values = f
                        .values
                        .iter()
                        .map(|&n| if o.plasma { plasma(n as f64) as f32 } else { n })
                        .collect();
                    let x = f.step[0] * (f.nx - 1) as f64;
                    let y = f.step[1] * (f.ny - 1) as f64;
                    let mut heat = Heat::new(
                        if o.plasma {
                            "Plasma frequency"
                        } else {
                            "Electron density"
                        },
                        if o.plasma { "MHz" } else { "el/m³" },
                        [0., x, 0., y],
                        f.nx,
                        f.ny,
                        values,
                    );
                    if !o.plasma {
                        heat.name = "Electron density".into()
                    }
                    parts[0].image(heat)
                }
                Data::Bands(bands) if section => {
                    for (k, c) in [(1, GOLD), (2, BLUE), (3, BLUE)] {
                        let mut line = vec![];
                        for band in bands.iter().chain(std::iter::once(&None)) {
                            if let Some(v) = band {
                                line.push(xy(v[0], v[k]))
                            } else {
                                parts[0].add(
                                    &src.meta.name,
                                    c,
                                    Mark::Line,
                                    std::mem::take(&mut line),
                                )
                            }
                        }
                    }
                }
                Data::Surfaces(fields) if o.kind == Iso => {
                    for (k, f) in fields.iter().enumerate() {
                        let fmhz = [o.low, o.high][k];
                        for transpose in [false, true] {
                            for row in 0..f.ny {
                                let mut line = vec![];
                                for col in 0..=f.nx {
                                    let i = if transpose {
                                        col * f.nx + row
                                    } else {
                                        row * f.nx + col
                                    };
                                    if col == f.nx || !f.values[i].is_finite() {
                                        parts[0].add(
                                            &format!("{fmhz} MHz"),
                                            [GOLD, BLUE][k],
                                            Mark::Mesh,
                                            std::mem::take(&mut line),
                                        );
                                        continue;
                                    }
                                    let p = f.point(i);
                                    line.push([
                                        lon0 + geo::normalize_lon(p[0] - lon0),
                                        p[1],
                                        f.values[i] as f64,
                                    ]);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let mut num = 0;
        for (i, &(label, paths)) in sets.iter().enumerate() {
            if split && i != j {
                continue;
            }
            for ray in &paths.rays {
                let mode = match ray.mode {
                    _ if ray.metrics.unreported_mode => "Mode unavailable",
                    hf_raytracers::Mode::Scalar => "Scalar",
                    hf_raytracers::Mode::O => "O",
                    hf_raytracers::Mode::X => "X",
                };
                let c = if o.by_mode && ray.metrics.unreported_mode {
                    Color::from_gray(180)
                } else if o.by_mode {
                    mode_color(ray.mode)
                } else if i == 0 {
                    PURPLE
                } else {
                    color(i - 1)
                };
                let label = if o.by_mode {
                    format!("{label} · {mode}")
                } else {
                    label.to_owned()
                };
                let label = if ray.label.is_empty() {
                    label
                } else {
                    format!("{label}\n{}", ray.label)
                };
                let coords = |p: &crate::raytraces::RayPoint| {
                    let at = paths.location(p);
                    [
                        lon0 + geo::normalize_lon(at.lon - lon0),
                        at.lat,
                        p.height_km,
                    ]
                };
                let points: Vec<_> = ray
                    .points
                    .iter()
                    .map(|p| {
                        if section {
                            xy(p.distance_km, p.height_km)
                        } else if o.kind == Local3 {
                            [p.distance_km, p.cross_km, p.height_km]
                        } else {
                            coords(p)
                        }
                    })
                    .collect();
                if o.kind == Ortho {
                    parts[0].add(
                        &label,
                        c,
                        Mark::Line,
                        points.iter().map(|p| xy(p[0], p[1])).collect(),
                    );
                    parts[2].add(
                        &label,
                        c,
                        Mark::Line,
                        points.iter().map(|p| xy(p[0], p[2])).collect(),
                    );
                    parts[3].add(
                        &label,
                        c,
                        Mark::Line,
                        points.iter().map(|p| xy(p[1], p[2])).collect(),
                    );
                    parts[1].add(&label, c, Mark::Line, points)
                } else {
                    parts[0].add(&label, c, Mark::Line, points);
                }
                if o.kind == Iso {
                    if let Some(p) = apex(ray) {
                        num += 1;
                        let point = coords(p);
                        let h = if vertical(ray) {
                            format!("{:.1}", ray.metrics.delay_ms.unwrap() * C / 2.)
                        } else {
                            "—".into()
                        };
                        parts[0].notes.push(format!(
                            "{num:>3}   {mode}   {:.3}°   {:.3}°   {:.1} km   {h}",
                            point[0], point[1], point[2]
                        ));
                        parts[0].add(&num.to_string(), c, Mark::Reflection, vec![point]);
                    }
                }
            }
        }
        panels.extend(parts);
    }
    if o.kind == Coast {
        panels.push(super::soundings::profile(g, true))
    }
    Ok(panels)
}
