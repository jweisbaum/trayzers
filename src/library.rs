//! The Library window: saved locations with their antenna placements, and
//! the antenna library (import, rename, delete, far-field views).
//!
//! The window owns only UI state. Stores are borrowed for the duration of
//! [`Library::show`], which hands back [`Action`]s for the app to apply
//! (choosing a station, fetching terrain), so the window never reaches into
//! the map state.

use crate::dropdown::DropdownUi;
use crate::units::WithUnit;
use crate::i18n::tr;
use crate::antenna::store::{AntennaStore, SolveQueue};
use crate::antenna::view::{self, Orientation, View3d};
use crate::antenna::Pattern;
use crate::antenna::{catalog, formats};
use crate::geo::{self, LatLon};
use crate::ionoconfig::{self, IonoConfigStore, ModelType};
use crate::ionomodel::wam::Capture;
use crate::layers::fmt_deg;
use crate::locations::{self, LocationStore, Placement};
use crate::osm::TileStore;
use crate::slippy::SlippyMap;
use egui::{Color32, Pos2, Rect, Sense, Vec2};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Locations,
    Antennas,
    IonoModels,
    Python,
}

/// What the window asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Download the terrain profile of a location (by id) in the background.
    FetchTerrain(String),
    /// Download the terrain for the position a location (by id) is being
    /// moved to; it is kept aside until the move is saved.
    FetchTerrainAt {
        id: String,
        center: LatLon,
        height_m: f64,
    },
    /// The antenna library changed in a way the stations may notice
    /// (an antenna was deleted, so placements were removed).
    PlacementsChanged,
}

/// Terrain state of one location, for the status line.
#[derive(Clone, Debug, PartialEq)]
pub enum TerrainState {
    Saved,
    Fetching(String),
    Queued,
    Missing,
    /// The last download did not finish.
    Failed,
}

fn download_progress(ui: &mut egui::Ui, label: &str) {
    if crate::priority::active() {
        ui.small(tr("Downloads paused"));
    } else {
        ui.spinner();
        ui.small(tr(label));
    }
}

/// Everything the window borrows from the app while it is shown.
pub struct Shared<'a> {
    pub locations: &'a mut LocationStore,
    pub antennas: &'a mut AntennaStore,
    pub solver: &'a SolveQueue,
    /// The saved ionosphere model configs.
    pub iono: &'a mut IonoConfigStore,
    pub wam: &'a crate::realtime::Feed<crate::wamipe::WamIpe>,
    pub indices: Option<std::sync::Arc<crate::realtime::Indices>>,
    pub peaks: ionoconfig::peaks::Feeds,
    pub tiles: &'a TileStore,
    pub map_center: LatLon,
    /// Terrain state per location id.
    pub terrain_state: &'a dyn Fn(&str) -> TerrainState,
    /// Background SoilGrids lookups.
    pub soil_fetch: &'a crate::soil::SoilFetch,
    /// Background noise-dataset lookups.
    pub noise_fetch: &'a crate::noise::NoiseFetch,
    /// Background downloads of the elevation around locations.
    pub dem: &'a crate::dem::DemFetch,
}

/// Where the elevation tiles are kept: in the cache, for every location.
pub fn dem_dir(_locations: &LocationStore) -> Option<PathBuf> {
    crate::cache::dir("dem")
}

/// Download the elevation around `center` for the 3-D views, unless it is
/// saved already.
pub fn fetch_dem(locations: &LocationStore, dem: &crate::dem::DemFetch, center: LatLon, ctx: &egui::Context) {
    if let Some(dir) = dem_dir(locations) {
        let ctx = ctx.clone();
        dem.start(&dir, center, false, move || ctx.request_repaint());
    }
}

/// What a location's viewer needs of the app.
pub struct ViewCtx<'a> {
    pub locations: &'a LocationStore,
    pub antennas: &'a AntennaStore,
    pub tiles: &'a TileStore,
    pub dem: &'a crate::dem::DemFetch,
}

/// The location a viewer in the main window shows.
pub enum StationTarget {
    /// A saved location, by id.
    Saved(String),
    /// A point that is not saved, with the terrain analysed for it if any.
    Point(LatLon, Option<std::sync::Arc<crate::terrain::TerrainResult>>),
}

/// The elevation around a viewer's location, ready to draw.
struct DemView {
    at: (u64, u64),
    patch: std::sync::Arc<crate::dem::Patch>,
    points: std::sync::Arc<crate::cloud3d::Points>,
}

/// What a location's viewer shows, and what it keeps between frames.
pub struct ViewState {
    layers: ViewLayers,
    /// Placements (by id) that are unticked.
    hidden: std::collections::HashSet<String>,
    /// Terrain of the location, for the horizon.
    terrain: Option<PlacementTerrain>,
    dem: Option<DemView>,
    dem_renderer: std::sync::Arc<std::sync::Mutex<crate::cloud3d::Renderer>>,
}

impl Default for ViewState {
    fn default() -> Self {
        Self {
            layers: ViewLayers {
                rays: true,
                map: true,
                ring: true,
                noise: true,
                lidar: true,
                terrain: true,
                dem: false,
                flat: false,
            },
            hidden: Default::default(),
            terrain: None,
            dem: None,
            dem_renderer: Default::default(),
        }
    }
}

impl ViewState {
    /// The saved elevation around `center`, read once.
    fn dem_for(&mut self, dir: &std::path::Path, center: LatLon) -> Option<&DemView> {
        let at = (center.lat.to_bits(), center.lon.to_bits());
        if self.dem.as_ref().map(|d| d.at) != Some(at) {
            self.dem = crate::dem::Patch::load(dir, center).map(|patch| DemView {
                at,
                points: std::sync::Arc::new(patch.points(center)),
                patch: std::sync::Arc::new(patch),
            });
        }
        self.dem.as_ref()
    }
}

/// Starting camera of the placement's 3-D view: looking north, like the
/// north-up plot beside it.
const PLACEMENT_VIEW: View3d = View3d {
    yaw_deg: 0.0,
    pitch_deg: 32.0,
    zoom: 1.0,
};

/// The map on which a location's noise sources are drawn.
struct NoiseMap {
    loc_id: String,
    map: SlippyMap,
    /// Kind offered in the Add box.
    add_kind: crate::noise::Kind,
    /// Kind being placed by clicks on the map, if any.
    tool: Option<crate::noise::Kind>,
    /// Points of the line being drawn.
    line: Vec<LatLon>,
    selected: Option<usize>,
    /// Frequency the list's levels are shown for, MHz: the one last
    /// clicked in the spectrum.
    probe_mhz: f64,
    /// Lay the location's point cloud over the map.
    show_lidar: bool,
    /// Point of a source being dragged: (source, point).
    drag: Option<(usize, usize)>,
}

/// A location's saved terrain profile and its horizon at one antenna height.
struct PlacementTerrain {
    /// Location id, profile file and position the profile was read for.
    key: (String, String, u64, u64),
    raw: crate::terrain::TerrainResult,
    height_agl_m: f64,
    /// Horizon angle per whole degree of true bearing (the highest within
    /// half a degree either side), degrees.
    horizon: Vec<f32>,
}

fn horizon_by_degree(t: &crate::terrain::TerrainResult) -> Vec<f32> {
    use crate::terrain::N_AZ;
    let per = (N_AZ / 360) as i32;
    (0..360)
        .map(|b| {
            (b * per - per / 2..=b * per + per / 2)
                .map(|i| t.horizon_angle_deg[i.rem_euclid(N_AZ as i32) as usize])
                .fold(f32::MIN, f32::max)
        })
        .collect()
}

/// Which position box of the location form was typed in last.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PosField {
    LatLon,
    Grid,
    H3,
}

/// The form that adds a location or edits an existing one: a name and one
/// position shown four ways (latitude, longitude, grid square, H3 index).
/// Typing in any box, or clicking the map, fills in the others.
struct LocForm {
    /// Id of the location being edited; None adds a new one.
    editing: Option<String>,
    name: String,
    lat: String,
    lon: String,
    grid: String,
    h3: String,
    map: SlippyMap,
    cloud: CloudForm,
    /// Default antenna height on a location's page, metres.
    height: f64,
    /// A position chosen on a location's page and not yet saved.
    moved: Option<LatLon>,
    /// The name on a location's page is being typed.
    renaming: bool,
    /// Put the keyboard in the name box on the next frame.
    focus_name: bool,
    /// The soil and noise settings and the antenna placements as shown on
    /// a location's page; Save writes them.
    soil: crate::soil::Soil,
    noise: crate::noise::Noise,
    placements: Vec<Placement>,
}

/// The point-cloud part of the location form. Nothing is written until the
/// form is saved.
#[derive(Default)]
struct CloudForm {
    /// Path typed for an import.
    path: String,
    job: Option<crate::pointcloud::ImportJob>,
    /// The cloud shown on the map: the saved one, or a new import.
    view: Option<CloudView>,
    /// The edited location's saved cloud has been looked for.
    checked: bool,
    /// The edited location has a saved cloud.
    saved: bool,
    /// Dragging the map moves the cloud, not the map.
    move_mode: bool,
    /// How strongly the cloud is drawn over the map, 0–1; 0 until set.
    opacity: f32,
    error: Option<String>,
    /// File the running import reads.
    job_path: Option<PathBuf>,
    /// Show the points in 3-D in place of the map.
    show_3d: bool,
    /// Camera of the 3-D view; None until the points are first shown.
    cam: Option<crate::cloud3d::OrbitCam>,
    /// Point size of the 3-D view, relative to the point spacing; 0 until set.
    point_scale: f32,
    /// The saved scan's points could not be read for the 3-D view.
    no_points: bool,
}

/// Which layers a location's view shows.
#[derive(Clone, Copy)]
struct ViewLayers {
    rays: bool,
    /// The street map as the ground of the 3-D view.
    map: bool,
    ring: bool,
    noise: bool,
    lidar: bool,
    /// The terrain horizon around the position.
    terrain: bool,
    /// The elevation around the position, in 3-D.
    dem: bool,
    /// The point cloud laid flat on the map, its heights ignored.
    flat: bool,
}

/// An antenna placement as a location's view draws it.
struct PlacementMark {
    color: Color32,
    /// Gain per degree of model azimuth, the gain on the outer ring and
    /// the true bearing of the model's +x axis.
    cut: Option<(Vec<f32>, f32, f64)>,
    height_m: f64,
    label: String,
}

/// What a location's view lays around the position.
struct GroundLayers<'a> {
    /// Radius of the azimuth ring, metres; the placements' patterns and
    /// the terrain horizon are drawn to its scale.
    radius_m: f64,
    ring: bool,
    marks: &'a [PlacementMark],
    /// Terrain horizon angle per whole degree of true bearing, degrees.
    horizon: Option<&'a [f32]>,
    noise: &'a [crate::noise::Source],
}

/// What the 3-D view shows besides the points.
struct Scene<'a> {
    bottom_inset: f32,
    rays: Option<&'a mut crate::app::MapRays>,
    lidar: bool,
    /// The scan's points laid flat on the map.
    flat: bool,
    map: Option<(&'a mut SlippyMap, &'a TileStore)>,
    /// The elevation around the position and what draws it.
    dem: Option<(&'a DemView, &'a std::sync::Arc<std::sync::Mutex<crate::cloud3d::Renderer>>)>,
    ground: GroundLayers<'a>,
}

/// The point `d` metres from `origin` on true bearing `bearing_deg`.
fn offset_point(origin: LatLon, bearing_deg: f64, d: f64) -> LatLon {
    const M_PER_DEG: f64 = 111_320.0;
    let (sin, cos) = bearing_deg.to_radians().sin_cos();
    LatLon::new(
        (origin.lat + d * cos / M_PER_DEG).clamp(-89.9, 89.9),
        geo::normalize_lon(origin.lon + d * sin / (M_PER_DEG * origin.lat.to_radians().cos().max(0.01))),
    )
}

/// Draw a line through the points that are in view, broken where one is not.
fn broken_line(painter: &egui::Painter, pts: &[Option<Pos2>], stroke: egui::Stroke) {
    let mut run: Vec<Pos2> = Vec::new();
    for p in pts.iter().chain(std::iter::once(&None)) {
        match p {
            Some(p) => run.push(*p),
            None => {
                if run.len() >= 2 {
                    painter.add(egui::Shape::line(std::mem::take(&mut run), stroke));
                }
                run.clear();
            }
        }
    }
}

/// The azimuth ring, the placements' azimuth patterns, the terrain horizon
/// and the noise sources around `position`. `to_screen` maps a place on the
/// ground to the view; `lift` maps (true bearing, distance m, height m)
/// from the position, and ignores the height in a flat view (`flat`).
fn draw_ground_layers(
    painter: &egui::Painter,
    clip: Rect,
    to_screen: &dyn Fn(LatLon) -> Option<Pos2>,
    lift: &dyn Fn(f64, f64, f64) -> Option<Pos2>,
    flat: bool,
    layers: &GroundLayers,
) {
    let dark = Color32::from_black_alpha(200);
    for s in layers.noise {
        let [r, g, b] = s.kind.color();
        let color = Color32::from_rgb(r, g, b);
        let pts: Vec<Option<Pos2>> = s.points.iter().map(|p| to_screen(*p)).collect();
        if pts.len() >= 2 {
            broken_line(painter, &pts, egui::Stroke::new(5.5, dark));
            broken_line(painter, &pts, egui::Stroke::new(3.0, color));
        } else if let Some(Some(at)) = pts.first() {
            painter.circle(*at, 5.5, color, egui::Stroke::new(1.5, dark));
        }
    }
    let radius = layers.radius_m;
    let gold = Color32::from_rgb(255, 200, 80);
    let font = egui::FontId::proportional(crate::MIN_FONT_PT);
    let at = |bearing: f64, frac: f64| lift(bearing, radius * frac, 0.0);
    if layers.ring {
        for (frac, width) in [(1.0, 2.0), (0.5, 1.0)] {
            let circle: Vec<Option<Pos2>> = (0..=120).map(|k| at(k as f64 * 3.0, frac)).collect();
            if width > 1.5 {
                broken_line(painter, &circle, egui::Stroke::new(width + 2.0, dark));
            }
            broken_line(painter, &circle, egui::Stroke::new(width, gold));
        }
        for k in 0..36 {
            let bearing = k as f64 * 10.0;
            let main = k % 3 == 0;
            let tick = [at(bearing, if main { 0.93 } else { 0.97 }), at(bearing, 1.0)];
            broken_line(painter, &tick, egui::Stroke::new(if main { 2.0 } else { 1.0 }, gold));
            if main {
                if let Some(p) = at(bearing, 1.1) {
                    let text = match k {
                        0 => "N".to_owned(),
                        9 => "E".to_owned(),
                        18 => "S".to_owned(),
                        27 => "W".to_owned(),
                        _ => format!("{bearing:.0}"),
                    };
                    let galley = painter.layout_no_wrap(text, font.clone(), gold);
                    let back = egui::Align2::CENTER_CENTER.anchor_size(p, galley.size()).expand(2.0);
                    painter.rect_filled(back, 2.0, Color32::from_black_alpha(150));
                    painter.galley(back.min + Vec2::splat(2.0), galley, gold);
                }
            }
        }
    }
    // The terrain horizon: in 3-D a wall on the ring whose top is at the
    // horizon's angle (made taller to be seen); flat, a band outside it.
    if let Some(h) = layers.horizon.filter(|h| h.len() >= 360) {
        let brown = Color32::from_rgb(214, 150, 90);
        let (lo, hi) = h
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), a| (lo.min(*a), hi.max(*a)));
        let steepest = h
            .iter()
            .map(|a| (*a as f64).to_radians().tan().abs())
            .fold(0.0, f64::max);
        let tall = if steepest > 1e-6 { (0.3 / steepest).max(1.0) } else { 1.0 };
        let top = |deg: usize| {
            let a = h[deg % 360] as f64;
            if flat {
                let span = (hi - lo).max(0.1) as f64;
                lift(deg as f64, radius * (1.18 + 0.22 * (a - lo as f64) / span), 0.0)
            } else {
                lift(deg as f64, radius, radius * a.to_radians().tan() * tall)
            }
        };
        let line: Vec<Option<Pos2>> = (0..=360).map(top).collect();
        broken_line(painter, &line, egui::Stroke::new(4.0, dark));
        broken_line(painter, &line, egui::Stroke::new(2.0, brown));
        let foot = if flat { 1.18 } else { 1.0 };
        for deg in (0..360).step_by(10) {
            broken_line(
                painter,
                &[at(deg as f64, foot), top(deg)],
                egui::Stroke::new(1.0, brown.gamma_multiply(0.7)),
            );
        }
        if flat {
            let base: Vec<Option<Pos2>> = (0..=120).map(|k| at(k as f64 * 3.0, foot)).collect();
            broken_line(painter, &base, egui::Stroke::new(1.0, brown.gamma_multiply(0.7)));
        }
    }
    // Each placement: a mast to its height and its azimuth pattern there.
    for m in layers.marks {
        let height = if flat { 0.0 } else { m.height_m };
        if !flat {
            if let (Some(a), Some(b)) = (lift(0.0, 0.0, 0.0), lift(0.0, 0.0, height)) {
                painter.line_segment([a, b], egui::Stroke::new(3.0, dark));
                painter.line_segment([a, b], egui::Stroke::new(1.5, m.color));
                painter.circle_filled(b, 3.5, m.color);
            }
        }
        if let Some((cut, top, x_bearing)) = &m.cut {
            let n = cut.len().max(1);
            let lobe: Vec<Option<Pos2>> = (0..=n)
                .map(|k| {
                    let phi = (k % n) as f64 * 360.0 / n as f64;
                    let frac = view::radius_frac(cut[k % n], *top) as f64;
                    lift((x_bearing - phi).rem_euclid(360.0), radius * frac.max(0.01), height)
                })
                .collect();
            broken_line(painter, &lobe, egui::Stroke::new(4.5, dark));
            broken_line(painter, &lobe, egui::Stroke::new(2.5, m.color));
            // The model's +x axis.
            let axis = [lift(0.0, 0.0, height), lift(*x_bearing, radius, height)];
            broken_line(painter, &axis, egui::Stroke::new(1.0, m.color.gamma_multiply(0.8)));
        }
    }
    // Antenna placement legend in the top right corner.
    let mut y = clip.top() + 8.0;
    for m in layers.marks {
        let galley = painter.layout_no_wrap(m.label.clone(), font.clone(), Color32::WHITE);
        let size = galley.size() + Vec2::new(22.0, 6.0);
        let back = Rect::from_min_size(Pos2::new(clip.right() - 8.0 - size.x, y), size);
        painter.rect_filled(back, 3.0, Color32::from_black_alpha(170));
        painter.line_segment(
            [back.left_center() + Vec2::new(4.0, 0.0), back.left_center() + Vec2::new(16.0, 0.0)],
            egui::Stroke::new(2.5, m.color),
        );
        painter.galley(back.min + Vec2::new(19.0, 3.0), galley, Color32::WHITE);
        y += size.y + 3.0;
    }
}

struct CloudView {
    meta: crate::pointcloud::CloudRef,
    /// The grid of a new import and the file it came from, written and
    /// copied when the form is saved.
    new: Option<(crate::pointcloud::Grid, PathBuf)>,
    /// Points for the 3-D view, and the job reading them for a saved cloud.
    points: Option<std::sync::Arc<crate::cloud3d::Points>>,
    points_job: Option<crate::pointcloud::ImportJob>,
    /// Picture of the grid, until it has been made a texture.
    image: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
}

/// Ground metres per screen pixel of a slippy map at `lat`.
fn map_m_per_px(map: &SlippyMap, lat: f64) -> f64 {
    40_075_016.686 * lat.to_radians().cos() / (256.0 * 2f64.powf(map.zoom))
}

/// "20.3 million", "412 thousand", "950".
fn count_text(n: u64) -> String {
    match n {
        1_000_000.. => format!("{:.1} million", n as f64 / 1e6),
        10_000.. => format!("{:.0} thousand", n as f64 / 1e3),
        _ => n.to_string(),
    }
}

/// One line describing a point cloud.
fn cloud_summary(c: &crate::pointcloud::CloudRef) -> String {
    let (w, h) = c.size_m();
    format!(
        "{} · {} points · {w:.0} × {h:.0} m · {}",
        c.source,
        count_text(c.n_points),
        c.crs
            .as_deref()
            .unwrap_or("no coordinate system read from the file")
    )
}

impl CloudForm {
    /// Show the whole cloud in the map.
    fn fit(&self, map: &mut SlippyMap) {
        if let Some(v) = &self.view {
            let c = v.meta.align.center;
            let (w, h) = v.meta.size_m();
            map.center = c;
            map.zoom = 1.0;
            // About 560 px across for the longer side.
            map.zoom_by((map_m_per_px(map, c.lat) * 560.0 / w.max(h).max(1.0)).log2());
        }
    }

    /// Take a finished import, placing it from its own coordinate system
    /// or else at `fallback`.
    fn poll(&mut self, fallback: LatLon, map: &mut SlippyMap) {
        let Some(result) = self.job.as_ref().and_then(|j| j.take()) else {
            return;
        };
        self.job = None;
        let path = self.job_path.take().unwrap_or_default();
        match result {
            Ok(imp) => {
                let align = imp.georef.unwrap_or(crate::pointcloud::Align {
                    center: fallback,
                    rotation_deg: 0.0,
                    m_per_unit: 1.0,
                });
                self.view = Some(CloudView {
                    meta: crate::pointcloud::CloudRef {
                        file: String::new(),
                        source: imp.source,
                        n_points: imp.n_points,
                        crs: imp.crs,
                        align,
                        georef: imp.georef,
                        width: imp.grid.width(),
                        height: imp.grid.height(),
                        raw: None,
                    },
                    new: Some((imp.grid, path)),
                    points: Some(std::sync::Arc::new(imp.points)),
                    points_job: None,
                    image: Some(imp.image),
                    texture: None,
                });
                self.error = None;
                self.cam = None;
                self.no_points = false;
                // A scan with no georeference has to be moved into place.
                self.move_mode = imp.georef.is_none();
                self.fit(map);
            }
            Err(e) if e == "cancelled" => {}
            Err(e) => self.error = Some(format!("Could not import: {e}")),
        }
    }

    fn start(&mut self, path: PathBuf, ctx: &egui::Context) {
        if let Some(job) = &self.job {
            job.cancel();
        }
        let ctx = ctx.clone();
        self.error = None;
        self.job_path = Some(path.clone());
        self.job = Some(crate::pointcloud::ImportJob::start(path, move || {
            ctx.request_repaint()
        }));
    }

    /// The form's point-cloud rows.
    fn section(&mut self, ui: &mut egui::Ui, position: Option<LatLon>) {
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr("Point cloud")).strong());
        if self.import_rows(ui) {
            if let Some(v) = &self.view {
                ui.small(cloud_summary(&v.meta));
            }
            self.controls(ui, position, true);
        }
        self.error_row(ui);
    }

    /// The import progress, or the row that starts an import when there
    /// is no point cloud. True when there is one to show.
    fn import_rows(&mut self, ui: &mut egui::Ui) -> bool {
        if self.opacity <= 0.0 {
            self.opacity = 0.75;
        }
        if self.point_scale <= 0.0 {
            self.point_scale = 1.0;
        }
        if let Some(job) = &self.job {
            ui.horizontal(|ui| {
                ui.add(
                    egui::ProgressBar::new(job.progress())
                        .desired_width(260.0)
                        .show_percentage(),
                );
                ui.small(tr("reading the scan…"));
                if ui.button(tr("Cancel")).clicked() {
                    job.cancel();
                }
            });
            return false;
        }
        if self.view.is_some() {
            return true;
        }
        let mut go = false;
        let mut picked: Option<PathBuf> = None;
        ui.horizontal(|ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.path)
                    .hint_text(tr("path to a .laz file"))
                    .desired_width(300.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui
                .button(tr("Open…"))
                .on_hover_text(tr("Browse for a .laz or .las file and import it"))
                .clicked()
            {
                picked = rfd::FileDialog::new()
                    .set_title(tr("Choose a LiDAR scan"))
                    .add_filter("LiDAR scan", &["laz", "las", "LAZ", "LAS"])
                    .pick_file();
            }
            go = (ui.button(tr("Import")).clicked() || enter) && !self.path.trim().is_empty();
            if self.saved && ui.button(tr("Keep the saved one")).clicked() {
                // Look the saved cloud up again.
                self.checked = false;
            }
        });
        if let Some(path) = picked {
            self.start(path, ui.ctx());
            self.path.clear();
        } else if go {
            let path = expand_home(self.path.trim());
            self.start(path, ui.ctx());
            self.path.clear();
        }
        ui.small(if self.saved {
            tr("This location's point cloud will be deleted when you save. Import another to replace it.")
        } else {
            tr("A LiDAR scan as a .laz (or .las) file; one per location. A file dropped on the window is imported too. After the import, line it up with the map and save.")
        });
        false
    }

    fn error_row(&self, ui: &mut egui::Ui) {
        if let Some(e) = &self.error {
            ui.small(egui::RichText::new(e).color(Color32::from_rgb(255, 140, 120)));
        }
    }

    /// Take the point cloud off the form; the saved one goes on Save.
    fn delete(&mut self) {
        self.view = None;
        self.move_mode = false;
        self.show_3d = false;
    }

    /// The 2D / 3D choice and the rows that line the cloud up with the map.
    fn controls(&mut self, ui: &mut egui::Ui, position: Option<LatLon>, with_delete: bool) {
        if self.view.is_none() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            self.view_choice(ui, true);
            if self.show_3d {
                crate::i18n::small(ui, "drag to orbit · Shift-drag or right-drag to slide · scroll to zoom · double-click to reset");
            }
        });
        self.align_rows(ui, position, with_delete);
    }

    /// "View 2D 3D" and, for 3-D, its camera and point-size controls.
    fn view_choice(&mut self, ui: &mut egui::Ui, points: bool) {
        ui.label(tr("View"));
        ui.selectable_value(&mut self.show_3d, false, "2D")
            .on_hover_text(tr("The map seen from above"));
        ui.selectable_value(&mut self.show_3d, true, "3D")
            .on_hover_text(tr("The map and the scan's points in 3-D, with the location's position marked"));
        if self.show_3d {
            if ui.button(tr("Reset view")).clicked() {
                self.cam = None;
            }
            if points {
                ui.label(tr("Point size"));
                ui.add(egui::Slider::new(&mut self.point_scale, 0.3..=4.0).show_value(false));
            }
        }
    }

    /// The rows that line the cloud up with the map.
    fn align_rows(&mut self, ui: &mut egui::Ui, position: Option<LatLon>, with_delete: bool) {
        let mut delete = false;
        let Some(v) = &mut self.view else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.move_mode, tr("Move the point cloud"))
                .on_hover_text(tr("When ticked, dragging on the map moves the point cloud and Shift-dragging turns it. Untick to pan the map."));
            ui.label(tr("Turn"));
            ui.add(
                egui::DragValue::new(&mut v.meta.align.rotation_deg)
                    .speed(0.05)
                    .range(-360.0..=360.0)
                    .fixed_decimals(2)
                    .with_unit("°"),
            )
            .on_hover_text(tr("Bearing of the scan's northing axis, clockwise from true north"));
            ui.label(tr("Scale"));
            ui.add(
                egui::DragValue::new(&mut v.meta.align.m_per_unit)
                    .speed(0.0005)
                    .range(0.001..=1000.0)
                    .fixed_decimals(4)
                    .with_unit(tr(" m/unit")),
            )
            .on_hover_text(tr("Metres on the ground per unit of the file: 1 for metres, 0.3048 for feet"));
            ui.label(tr("Opacity"));
            ui.add(egui::Slider::new(&mut self.opacity, 0.1..=1.0).show_value(false));
            if let Some(g) = v.meta.georef {
                if ui
                    .add_enabled(v.meta.align != g, egui::Button::new(tr("Use the file's position")))
                    .on_hover_text(tr("Put the scan back where its own coordinate system places it"))
                    .clicked()
                {
                    v.meta.align = g;
                }
            }
            if let Some(p) = position {
                if ui
                    .button(tr("Centre on the position"))
                    .on_hover_text(tr("Move the middle of the scan to the location's position"))
                    .clicked()
                {
                    v.meta.align.center = p;
                }
            }
            if with_delete && ui.button(tr("Delete point cloud")).clicked() {
                delete = true;
            }
        });
        let hint = match (v.new.is_some(), v.meta.georef.is_some()) {
            (true, true) => "Placed from the file's coordinate system. Check that buildings and roads match the map, adjust if they do not, then Save.",
            (true, false) => "The file's coordinate system was not read, so the scan was put at the position. Drag it onto the map's buildings and roads (Shift-drag turns it), then Save.",
            (false, _) => "Saved with this location. Changes to its place on the map are kept when you Save.",
        };
        ui.small(tr(hint));
        if delete {
            self.delete();
        }
    }

    /// The scan's points for the 3-D view, read from `saved_scan` on first
    /// use for a saved cloud. Err holds what to say while there are none.
    fn points_for_3d(
        &mut self,
        ui: &egui::Ui,
        saved_scan: Option<PathBuf>,
    ) -> Result<Arc<crate::cloud3d::Points>, String> {
        let Some(v) = &mut self.view else {
            return Err(String::new());
        };
        if let Some(points) = &v.points {
            return Ok(Arc::clone(points));
        }
        if self.no_points {
            return Err("The scan's points could not be read.".into());
        }
        match v.points_job.as_ref().map(|j| (j.take(), j.progress())) {
            None => match saved_scan {
                Some(path) => {
                    let ctx = ui.ctx().clone();
                    v.points_job = Some(crate::pointcloud::ImportJob::start(path, move || {
                        ctx.request_repaint()
                    }));
                    Err("reading the scan…".into())
                }
                None => {
                    Err("The saved copy of the scan is missing; import the file again to see it in 3D.".into())
                }
            },
            Some((Some(Ok(imp)), _)) => {
                let points = Arc::new(imp.points);
                v.points = Some(Arc::clone(&points));
                v.points_job = None;
                Ok(points)
            }
            Some((Some(Err(e)), _)) => {
                v.points_job = None;
                self.error = Some(format!("Could not read the saved scan: {e}"));
                self.no_points = true;
                Err("The scan's points could not be read.".into())
            }
            Some((None, progress)) => Err(format!("reading the scan… {:.0} %", progress * 100.0)),
        }
    }

    /// The 3-D view in `rect`, orbited, slid and zoomed with the pointer:
    /// the street map as the ground, the scan's points, the azimuth ring
    /// and noise sources, and the position marked. `saved_scan` is the kept
    /// copy of a saved cloud's file.
    fn view_3d(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        renderer: &std::sync::Arc<std::sync::Mutex<crate::cloud3d::Renderer>>,
        saved_scan: Option<PathBuf>,
        position: Option<LatLon>,
        scene: Scene,
    ) {
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(14, 16, 20));
        // The scene: metres east, north and up of the position (or, with
        // none yet, of the scan's middle).
        let Some(origin) = position.or(self.view.as_ref().map(|v| v.meta.align.center)) else {
            return;
        };
        let frame = crate::pointcloud::Align {
            center: origin,
            rotation_deg: 0.0,
            m_per_unit: 1.0,
        };
        // Where the scan lies in the scene, and its footprint.
        let scan = self.view.as_ref().map(|v| {
            let a = v.meta.align;
            let (e0, n0) = frame.offset_m(a.center);
            let (sin, cos) = a.rotation_deg.to_radians().sin_cos();
            let u = a.m_per_unit;
            let model = [
                (cos * u) as f32, (-sin * u) as f32, 0.0, 0.0,
                (sin * u) as f32, (cos * u) as f32, 0.0, 0.0,
                0.0, 0.0, u as f32, 0.0,
                e0 as f32, n0 as f32, 0.0, 1.0,
            ];
            let (w, h) = v.meta.size_m();
            (model, u as f32, a.center, v.meta.corners(), (w.hypot(h) / 2.0) as f32)
        });
        let radius = scan.as_ref().map_or(300.0, |s| s.4).max(1.0);
        let mut note = None;
        let points = if scene.lidar && self.view.is_some() {
            match self.points_for_3d(ui, saved_scan) {
                Ok(points) => Some(points),
                Err(text) => {
                    note = Some(text);
                    None
                }
            }
        } else {
            None
        };
        // The camera looks at the position.
        let cam = self
            .cam
            .get_or_insert_with(|| crate::cloud3d::OrbitCam::framing(radius));
        if response.double_clicked() {
            *cam = crate::cloud3d::OrbitCam::framing(radius);
        } else if response.dragged() {
            let d = response.drag_delta();
            let slide = ui.input(|i| i.modifiers.shift)
                || response.dragged_by(egui::PointerButton::Secondary)
                || response.dragged_by(egui::PointerButton::Middle);
            if slide {
                cam.pan(d.x, d.y, rect.height());
            } else {
                cam.orbit(d.x, d.y);
            }
        }
        if response.hovered() {
            // Zoom here instead of scrolling the page.
            let (scroll, pinch) =
                ui.input_mut(|i| (std::mem::take(&mut i.smooth_scroll_delta).y, i.zoom_delta()));
            let steps = scroll * 0.004 + pinch.ln();
            if steps.abs() > 1e-6 {
                cam.zoom(steps, radius);
            }
        }
        let cam = *cam;
        let aspect = rect.width() / rect.height().max(1.0);
        // The far plane reaches a scan that lies away from the position.
        let mut reach = radius
            + scan
                .as_ref()
                .map_or(0.0, |s| (s.0[12].hypot(s.0[13]) / 6.0).min(radius * 40.0));
        // The elevation is drawn only around the position it was read for.
        let dem = scene.dem.filter(|_| position.is_some());
        if let Some((d, _)) = dem {
            // And the whole of it is within the far plane.
            reach = reach.max(d.points.spacing * d.patch.n as f32 / 6.0);
        }
        // Ground level of the position, and the ground's height above it.
        let dem_base = dem.and_then(|(d, _)| d.patch.height_at(origin));
        let ground_z = |p: LatLon| match (dem, dem_base) {
            (Some((d, _)), Some(base)) => d.patch.height_at(p).map_or(0.0, |h| h - base),
            _ => 0.0,
        };
        let at = |p: [f32; 3]| {
            cam.project(p, aspect, reach).map(|q| {
                rect.center() + Vec2::new(q.0 * rect.width() / 2.0, -q.1 * rect.height() / 2.0)
            })
        };
        // The map is flat; what is drawn on it follows the ground.
        let on_map = |p: LatLon| {
            let (x, y) = frame.grid_xy(p);
            at([x as f32, y as f32, 0.0])
        };
        let on_ground = |p: LatLon| {
            let (x, y) = frame.grid_xy(p);
            at([x as f32, y as f32, ground_z(p)])
        };
        let lift = |bearing: f64, d: f64, h: f64| {
            let (sin, cos) = bearing.to_radians().sin_cos();
            let z = ground_z(offset_point(origin, bearing, d));
            at([(d * sin) as f32, (d * cos) as f32, z + h as f32])
        };
        let mut credit = false;
        if let Some((map, tiles)) = scene.map {
            map.paint_tiles_on_ground(ui.ctx(), &painter, tiles, origin, radius as f64 * 1.6, &on_map);
            credit = true;
        }
        const IDENTITY: [f32; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        if let Some((d, dem_renderer)) = dem {
            crate::cloud3d::paint(&painter, rect, dem_renderer, &d.points, &cam, 1.0, &IDENTITY, 1.0, reach, true);
        }
        if let (Some(points), Some(scan)) = (&points, &scan) {
            let mut model = scan.0;
            if scene.flat {
                // Flat on the map: the heights only decide which point is
                // on top.
                model[10] *= 0.001;
                model[14] = 0.05;
            } else if let Some(base) = dem_base {
                // At its true height against the elevation.
                model[14] = points.base * scan.1 - base;
            }
            crate::cloud3d::paint(
                &painter,
                rect,
                renderer,
                points,
                &cam,
                self.point_scale,
                &model,
                scan.1,
                reach,
                dem.is_none(),
            );
            if let Some(problem) = renderer.lock().unwrap().problem() {
                note = Some(format!("The 3D view is not available on this display: {problem}"));
            }
        }
        if let Some(rays) = scene.rays {
            rays.local_3d(&painter, &response, frame, cam, reach, dem.map(|(d, _)| &d.patch));
        }
        draw_ground_layers(&painter, rect, &on_ground, &lift, false, &scene.ground);
        if let Some(p) = position {
            // The position: a pole standing on the ground level, labelled
            // with the latitude and longitude.
            let red = Color32::from_rgb(255, 80, 80);
            if let (Some(a), Some(b)) = (at([0.0, 0.0, 0.0]), at([0.0, 0.0, radius * 0.35])) {
                painter.line_segment([a, b], egui::Stroke::new(2.0, red));
                painter.circle_stroke(a, 6.0, egui::Stroke::new(2.0, red));
                painter.circle_filled(b, 3.0, red);
                let text = format!("{}°, {}°", fmt_deg(p.lat), fmt_deg(p.lon));
                let font = egui::FontId::proportional(crate::MIN_FONT_PT);
                let at_label = b + Vec2::new(8.0, -2.0);
                let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
                let back = egui::Align2::LEFT_CENTER
                    .anchor_size(at_label, galley.size())
                    .expand(3.0);
                painter.rect_filled(back, 3.0, Color32::from_black_alpha(170));
                painter.galley(back.min + Vec2::splat(3.0), galley, Color32::WHITE);
            }
        }
        // A scan that is out of sight: an arrow towards it and how far.
        if let (Some(scan), true) = (&scan, scene.lidar) {
            let seen = std::iter::once(scan.2)
                .chain(scan.3)
                .any(|p| on_ground(p).is_some_and(|q| rect.contains(q)));
            let (e0, n0) = (scan.0[12], scan.0[13]);
            let away = e0.hypot(n0);
            if !seen && away > 1.0 {
                let step = cam.dist * 0.05 / away;
                let tip = [cam.target[0] + e0 * step, cam.target[1] + n0 * step, cam.target[2]];
                if let (Some(a), Some(b)) = (at(cam.target), at(tip)) {
                    let dir = (b - a).normalized();
                    let gold = Color32::from_rgb(255, 200, 80);
                    let edge = rect.center() + dir * (rect.width().min(rect.height()) / 2.0 - 60.0);
                    painter.arrow(edge - dir * 36.0, dir * 36.0, egui::Stroke::new(3.0, gold));
                    let text = if away >= 1000.0 {
                        format!("LiDAR scan {:.1} km", away / 1000.0)
                    } else {
                        format!("LiDAR scan {away:.0} m")
                    };
                    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::MIN_FONT_PT), Color32::WHITE);
                    let back = egui::Align2::CENTER_CENTER
                        .anchor_size(edge - dir * 62.0, galley.size())
                        .expand(4.0);
                    painter.rect_filled(back, 3.0, Color32::from_black_alpha(190));
                    painter.galley(back.min + Vec2::splat(4.0), galley, Color32::WHITE);
                }
            }
        }
        if let Some(text) = note.filter(|t| !t.is_empty()) {
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::MIN_FONT_PT), Color32::from_gray(220));
            let back = egui::Align2::CENTER_TOP
                .anchor_size(rect.center_top() + Vec2::new(0.0, 10.0), galley.size())
                .expand(4.0);
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(170));
            painter.galley(back.min + Vec2::splat(4.0), galley, Color32::from_gray(220));
        }
        let footer = rect.bottom() - scene.bottom_inset;
        // Compass: which way true north lies on screen.
        let tip = [cam.target[0], cam.target[1] + cam.dist * 0.05, cam.target[2]];
        if let (Some(a), Some(b)) = (at(cam.target), at(tip)) {
            let dir = b - a;
            if dir.length() > 1e-6 {
                let dir = dir.normalized();
                let c = Pos2::new(rect.left() + 38., footer - 38.);
                let stroke = egui::Stroke::new(2.0, Color32::from_rgb(255, 200, 80));
                painter.circle_filled(c, 22.0, Color32::from_black_alpha(140));
                painter.circle_stroke(c, 22.0, egui::Stroke::new(1.0, Color32::from_gray(90)));
                painter.arrow(c - dir * 14.0, dir * 28.0, stroke);
                painter.text(
                    c + dir * 30.0,
                    egui::Align2::CENTER_CENTER,
                    "N",
                    egui::FontId::proportional(crate::MIN_FONT_PT),
                    Color32::from_rgb(255, 200, 80),
                );
            }
        }
        let mut corner = Vec::new();
        if let Some((d, _)) = dem {
            let (lo, hi) = d.patch.range();
            corner.push(format!("elevation {lo:.1} to {hi:.1} m, Mapzen terrain tiles"));
        }
        if let Some(points) = &points {
            corner.push(format!("{} of the scan's points shown", count_text(points.count as u64)));
        }
        if credit {
            corner.push("© OpenStreetMap contributors".to_owned());
        }
        if !corner.is_empty() {
            let galley = painter.layout(
                corner.join("  ·  "), egui::FontId::proportional(crate::MIN_FONT_PT),
                Color32::WHITE, (rect.width() - 90.).max(1.),
            );
            let back = egui::Align2::RIGHT_BOTTOM
                .anchor_size(Pos2::new(rect.right() - 6., footer - 6.), galley.size() + Vec2::splat(6.0));
            painter.rect_filled(back, 3.0, Color32::from_black_alpha(150));
            painter.galley(back.min + Vec2::splat(3.0), galley, Color32::WHITE);
        }
    }

    /// Draw the cloud over the map in `rect` and apply a drag to it.
    fn draw(&mut self, ui: &egui::Ui, map: &SlippyMap, rect: Rect) {
        let moving = self.move_mode;
        let Some(v) = &mut self.view else {
            return;
        };
        if moving && map.dragged != Vec2::ZERO {
            let d = map.dragged;
            let (shift, pos) = ui.input(|i| (i.modifiers.shift, i.pointer.interact_pos()));
            match pos {
                Some(pos) if shift => {
                    // Turn about the scan's centre by the angle the pointer swept.
                    let c = map.latlon_to_screen(v.meta.align.center, rect);
                    let swept = ((pos - c).angle() - (pos - d - c).angle()).to_degrees();
                    let swept = (swept + 180.0).rem_euclid(360.0) - 180.0;
                    v.meta.align.rotation_deg = (v.meta.align.rotation_deg + swept as f64 + 180.0)
                        .rem_euclid(360.0)
                        - 180.0;
                }
                _ => {
                    let m = map_m_per_px(map, v.meta.align.center.lat);
                    v.meta.align.shift_m(d.x as f64 * m, -d.y as f64 * m);
                }
            }
        }
        if v.texture.is_none() {
            if let Some(image) = v.image.take() {
                v.texture = Some(ui.ctx().load_texture(
                    "location_point_cloud",
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        let painter = ui.painter_at(rect);
        let corners = v.meta.corners().map(|p| map.latlon_to_screen(p, rect));
        if let Some(tex) = &v.texture {
            let mut mesh = egui::Mesh::with_texture(tex.id());
            let tint = Color32::from_white_alpha((self.opacity.clamp(0.0, 1.0) * 255.0) as u8);
            for (pos, uv) in corners
                .iter()
                .zip([(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)])
            {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: *pos,
                    uv: Pos2::new(uv.0, uv.1),
                    color: tint,
                });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(mesh));
        }
        painter.add(egui::Shape::closed_line(
            corners.to_vec(),
            egui::Stroke::new(1.5, Color32::from_rgb(255, 200, 80)),
        ));
        // The position stays visible through the scan.
        if let Some(m) = map.marker {
            let p = map.latlon_to_screen(m, rect);
            painter.circle_stroke(
                p,
                9.0,
                egui::Stroke::new(2.5, Color32::from_rgb(255, 80, 80)),
            );
            painter.circle_filled(p, 2.0, Color32::from_rgb(255, 80, 80));
        }
    }
}

impl LocForm {
    /// An empty form for a new location, its map showing the whole world
    /// centred on `center`.
    fn blank(center: LatLon) -> Self {
        Self {
            editing: None,
            name: String::new(),
            lat: String::new(),
            lon: String::new(),
            grid: String::new(),
            h3: String::new(),
            // Zoomed out as far as fills the map's height on a usual
            // window, centred between the inhabited latitudes.
            map: SlippyMap::new(LatLon::new(5.0, center.lon), 1.5),
            cloud: CloudForm::default(),
            height: 0.0,
            moved: None,
            renaming: false,
            focus_name: false,
            soil: crate::soil::Soil::default(),
            noise: crate::noise::Noise::default(),
            placements: Vec::new(),
        }
    }

    /// A form for a new location at `p`.
    fn at(p: LatLon) -> Self {
        let mut f = Self::blank(p);
        f.map.center = p;
        f.map.zoom = 10.0;
        f.set_position(p);
        f
    }

    /// A form for a saved location: the unsaved state of its page, or the
    /// editor of its position.
    fn edit(e: &locations::SavedLocation) -> Self {
        let mut f = Self::at(e.center);
        f.editing = Some(e.id.clone());
        f.name = e.name.clone();
        f.height = e.antenna_height_m;
        f.soil = e.soil.clone();
        f.noise = e.noise.clone();
        f.placements = e.placements.clone();
        f
    }

    /// The location as its page shows it: the saved entry with the unsaved
    /// position, height, settings and placements in place.
    fn effective(&self, e: &locations::SavedLocation) -> locations::SavedLocation {
        locations::SavedLocation {
            center: self.moved.unwrap_or(e.center),
            antenna_height_m: self.height,
            soil: self.soil.clone(),
            noise: self.noise.clone(),
            placements: self.placements.clone(),
            ..e.clone()
        }
    }

    /// Whether a location's page differs from what is saved.
    fn differs_from(&self, e: &locations::SavedLocation) -> bool {
        let cloud = match (&self.cloud.view, &e.point_cloud) {
            (None, None) => false,
            (Some(v), Some(saved)) => v.new.is_some() || &v.meta != saved,
            _ => true,
        };
        self.name.trim() != e.name
            || self.moved.is_some_and(|p| p != e.center)
            || self.height != e.antenna_height_m
            || self.soil != e.soil
            || self.noise != e.noise
            || self.placements != e.placements
            || cloud
    }

    /// Bring in the saved point cloud of the location this form is for,
    /// once. True when one was brought in.
    fn load_saved_cloud(&mut self, e: Option<&locations::SavedLocation>, store: &LocationStore) -> bool {
        if self.cloud.checked {
            return false;
        }
        self.cloud.checked = true;
        let saved = e.and_then(|e| e.point_cloud.clone());
        self.cloud.saved = saved.is_some();
        let (Some(meta), Some(e)) = (saved, e) else {
            return false;
        };
        let grid = store.find_id(&e.id).and_then(|i| store.load_point_cloud(i));
        if grid.is_none() {
            self.cloud.error =
                Some("The saved point cloud's file could not be read; only its outline is shown.".into());
        }
        self.cloud.view = Some(CloudView {
            meta,
            new: None,
            points: None,
            points_job: None,
            image: grid.map(|g| g.shade()),
            texture: None,
        });
        true
    }

    /// Write the form to the store: a new location, or the changes made on
    /// a saved one's page. Returns the location's id and a notice.
    fn persist(
        &self,
        editing: Option<&locations::SavedLocation>,
        store: &mut LocationStore,
    ) -> Result<(String, String), String> {
        let name = self.name.trim().to_owned();
        let (id, mut text) = match editing {
            None => {
                let p = self.position().ok_or("Enter a position.")?;
                let i = store.create(&name, p, 0.0).map_err(|e| e.to_string())?;
                let e = &store.items()[i];
                (e.id.clone(), format!("Added {}.", e.name))
            }
            Some(e) => {
                let id = e.id.clone();
                // A rename re-sorts the list: find the entry again each time.
                if name != e.name {
                    if let Some(i) = store.find_id(&id) {
                        store.rename(i, &name).map_err(|e| e.to_string())?;
                    }
                }
                if let (Some(p), Some(i)) = (self.moved.filter(|p| *p != e.center), store.find_id(&id)) {
                    store.set_center(i, p).map_err(|e| e.to_string())?;
                }
                if let (true, Some(i)) = (self.height != e.antenna_height_m, store.find_id(&id)) {
                    store.set_height(i, self.height).map_err(|e| e.to_string())?;
                }
                if let Some(i) = store.find_id(&id) {
                    if self.soil != e.soil {
                        store.set_soil(i, self.soil.clone()).map_err(|e| e.to_string())?;
                    }
                    if self.noise != e.noise {
                        store.set_noise(i, self.noise.clone()).map_err(|e| e.to_string())?;
                    }
                    store
                        .set_placements(i, self.placements.clone())
                        .map_err(|e| e.to_string())?;
                }
                (id, format!("Saved {name}."))
            }
        };
        if let Some(i) = store.find_id(&id) {
            let stored = store.items()[i].point_cloud.clone();
            let done = match &self.cloud.view {
                Some(v) if v.new.is_some() || stored.as_ref() != Some(&v.meta) => {
                    let new = v.new.as_ref().map(|(g, p)| (g, p.as_path()));
                    store.set_point_cloud(i, v.meta.clone(), new)
                }
                Some(_) => Ok(()),
                None => store.remove_point_cloud(i),
            };
            if let Err(e) = done {
                text = format!("{text} The point cloud could not be saved: {e}");
            }
        }
        Ok((id, text))
    }

    /// Latitude and longitude typed in the form, when both are valid.
    fn position(&self) -> Option<LatLon> {
        let lat: f64 = self.lat.trim().parse().ok()?;
        let lon: f64 = self.lon.trim().parse().ok()?;
        ((-90.0..=90.0).contains(&lat) && (-360.0..=360.0).contains(&lon))
            .then(|| LatLon::new(lat, geo::normalize_lon(lon)))
    }

    /// Fill every position box from `p` and mark it on the map.
    fn set_position(&mut self, p: LatLon) {
        self.lat = fmt_deg(p.lat);
        self.lon = fmt_deg(p.lon);
        self.grid = geo::maidenhead::encode(p, 6);
        self.h3 = geo::h3::encode(p, 9).unwrap_or_default();
        self.map.marker = Some(p);
    }

    /// The box `field` was edited: bring the other boxes and the map in line.
    fn sync_from(&mut self, field: PosField) {
        let p = match field {
            PosField::LatLon => self.position(),
            PosField::Grid => geo::maidenhead::decode(self.grid.trim()),
            PosField::H3 => geo::h3::decode(self.h3.trim()),
        };
        let Some(p) = p else {
            if field == PosField::LatLon {
                self.map.marker = None;
            }
            return;
        };
        if field != PosField::LatLon {
            self.lat = fmt_deg(p.lat);
            self.lon = fmt_deg(p.lon);
        }
        if field != PosField::Grid {
            self.grid = geo::maidenhead::encode(p, 6);
        }
        if field != PosField::H3 {
            self.h3 = geo::h3::encode(p, 9).unwrap_or_default();
        }
        self.map.marker = Some(p);
        self.map.center = p;
    }

    /// Why the form cannot be saved yet, if it cannot.
    fn problem(&self) -> Option<&'static str> {
        if self.name.trim().is_empty() {
            Some("Enter a name.")
        } else if self.lat.trim().is_empty() && self.lon.trim().is_empty() {
            Some("Enter a position or click the map.")
        } else if self.position().is_none() {
            Some("Latitude must be −90…90 and longitude −180…180.")
        } else {
            None
        }
    }
}

pub struct Library {
    pub open: bool,
    map_expanded: bool,
    pub tab: Tab,
    pub(crate) python: crate::raytraces::python::Manager,

    loc_query: String,
    pub loc_selected: Option<String>,
    pub loc_notice: Option<String>,
    /// The new-location form, or the editor of a saved location's
    /// position, with its map, when open.
    loc_form: Option<LocForm>,
    /// The selected location's page: its name, position, height and point
    /// cloud as shown, which Save writes.
    loc_draft: Option<LocForm>,
    /// A scan to import into the selected location's page when it is drawn.
    pending_cloud: Option<PathBuf>,
    /// Show the page's point cloud in 3-D when it is drawn.
    pending_3d: bool,
    /// The view on a location's page.
    loc_view: ViewState,
    /// The location view of the main window: what it shows (a location's
    /// id, or a point), its map and scan, and its layers.
    station_form: Option<(String, LocForm)>,
    station_view: ViewState,
    /// Location (by id) the "delete it?" dialog is open for.
    confirm_delete: Option<String>,
    new_placement_antenna: Option<String>,
    new_placement_height: f64,
    placement_open: Option<String>,
    rotate_last: Option<f32>,
    /// Street map drawn under the placement's compass plot, and its zoom.
    placement_map: Option<SlippyMap>,
    placement_map_zoom: f64,
    /// GPU side of the point-cloud 3-D view.
    cloud_renderer: std::sync::Arc<std::sync::Mutex<crate::cloud3d::Renderer>>,
    /// The noise-source map, when open.
    noise_map: Option<NoiseMap>,
    /// Camera of the placement's terrain-aware 3-D view.
    placement_view3d: View3d,
    /// Terrain of the open placement's location, kept between frames.
    placement_terrain: Option<PlacementTerrain>,

    ant_query: String,
    pub ant_selected: Option<String>,
    ant_rename: String,
    ant_import_path: String,
    ant_default_mhz: String,
    ant_accepted_w: String,
    pub ant_notice: Option<String>,
    /// Band chosen in the standard-antenna list (index into `catalog::BANDS`).
    std_band: usize,
    pub three_d: bool,
    pub view3d: View3d,
    /// Elevation of the azimuth cut and azimuth of the elevation cut, degrees.
    cut_el: f32,
    cut_az: f32,
    /// Antenna the cut angles were last initialised for.
    cut_for: Option<String>,

    iono_query: String,
    pub iono_selected: Option<String>,
    pub iono_notice: Option<String>,
    /// The new-config form, or the editor of the selected config.
    iono_form: Option<IonoForm>,
    /// Config (by id) the "delete it?" dialog is open for.
    iono_confirm_delete: Option<String>,
}

impl Default for Library {
    fn default() -> Self {
        Self {
            open: false,
            map_expanded: false,
            tab: Tab::Locations,
            python: Default::default(),
            loc_query: String::new(),
            loc_selected: None,
            loc_notice: None,
            loc_form: None,
            loc_draft: None,
            pending_cloud: None,
            pending_3d: false,
            loc_view: ViewState::default(),
            station_form: None,
            station_view: ViewState::default(),
            confirm_delete: None,
            new_placement_antenna: None,
            new_placement_height: 10.0,
            placement_open: None,
            rotate_last: None,
            placement_map: None,
            placement_map_zoom: 17.0,
            noise_map: None,
            cloud_renderer: Default::default(),
            placement_view3d: PLACEMENT_VIEW,
            placement_terrain: None,
            ant_query: String::new(),
            ant_selected: None,
            ant_rename: String::new(),
            ant_import_path: String::new(),
            ant_default_mhz:String::new(),
            ant_accepted_w:String::new(),
            ant_notice: None,
            std_band: 5,
            three_d: false,
            view3d: View3d::default(),
            cut_el: 0.0,
            cut_az: 0.0,
            cut_for: None,
            iono_query: String::new(),
            iono_selected: None,
            iono_notice: None,
            iono_form: None,
            iono_confirm_delete: None,
        }
    }
}

/// Write finished background solves into the antenna store. Returns one
/// notice per finished antenna.
pub fn drain_solves(antennas: &mut AntennaStore, solver: &SolveQueue) -> Vec<String> {
    let mut notices = Vec::new();
    for (id, result) in solver.take_finished() {
        let Some(idx) = antennas.find(&id) else {
            continue;
        };
        let name = antennas.items()[idx].name.clone();
        match result {
            Ok(sol) => {
                let (peak, el, _) = sol.pattern.peak();
                notices.push(match antennas.set_solution(idx, &sol) {
                    Ok(()) => format!("{name}: solved, peak {peak:+.1} dBi at {el}° elevation."),
                    Err(e) => format!("{name}: solved, but the pattern could not be saved: {e}"),
                });
            }
            Err(e) => {
                let _ = antennas.set_error(idx, e.clone());
                notices.push(format!("{name}: solve failed: {e}"));
            }
        }
    }
    notices
}

/// Search saved locations by name or detail and return the selected id.
pub fn location_picker(
    ui: &mut egui::Ui,
    id: egui::Id,
    query: &mut String,
    hint: &str,
    candidates: &[(String, String, String)],
    current: Option<&str>,
) -> Option<String> {
    picker(
        ui,
        id,
        query,
        hint,
        |query| {
            let tokens: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
            candidates
                .iter()
                .filter(|(_, label, detail)| {
                    tokens.is_empty() || {
                        let hay = format!("{label} {detail}").to_lowercase();
                        tokens.iter().all(|t| hay.contains(t.as_str()))
                    }
                })
                // The selected station can be past the first page when browsing.
                .take(if tokens.is_empty() { candidates.len() } else { 200 })
                .collect()
        },
        |(cid, label, detail)| (label, detail, current == Some(cid.as_str())),
    )
    .map(|(cid, _, _)| cid.clone())
}

/// Search the gazetteer and keep the full result for map highlighting.
pub fn place_picker(
    ui: &mut egui::Ui,
    id: egui::Id,
    query: &mut String,
    current: Option<&crate::places::Found>,
) -> Option<crate::places::Found> {
    picker(
        ui,
        id,
        query,
        crate::places::Mode::Place.hint(),
        crate::places::place_candidates,
        |hit| (&hit.label, "", current == Some(hit)),
    )
}

/// Search only while the popup is open. Each row supplies its label, tooltip
/// and selection state. Click a row or press Enter to pick the first match.
pub(crate) fn picker<T>(
    ui: &mut egui::Ui,
    id: egui::Id,
    query: &mut String,
    hint: &str,
    search: impl FnOnce(&str) -> Vec<T>,
    row_info: impl Fn(&T) -> (&str, &str, bool),
) -> Option<T> {
    let row = ui.horizontal(|ui| {
        // Leave room for the button and the spacing around it, or the panel
        // grows a little every frame to fit the field.
        let spacing = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - 32.0 - 3.0 * spacing).clamp(60.0, 320.0);
        let field = ui.add(
            egui::TextEdit::singleline(query)
                .id(id)
                .hint_text(tr(hint))
                .desired_width(width),
        );
        // A painted triangle: the bundled fonts have no arrow glyphs.
        let (rect, arrow) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
        if arrow.hovered() {
            ui.painter()
                .rect_filled(rect, 3.0, ui.visuals().widgets.hovered.bg_fill);
        }
        (field, arrow.on_hover_text(tr("Show the list")))
    });
    let (field, arrow) = row.inner;
    let popup_id = egui::Popup::default_response_id(&field);
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    egui::collapsing_header::paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow);
    if !ui.is_rect_visible(row.response.rect) {
        return None;
    }

    let command = if arrow.clicked() {
        if !open {
            field.request_focus();
        }
        Some(egui::SetOpenCommand::Toggle)
    } else if field.gained_focus() || field.clicked() || field.changed() {
        Some(true.into())
    } else if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Tab)) {
        Some(false.into())
    } else {
        None
    };
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    let mut picked = None;
    egui::Popup::from_response(&field)
        .anchor(&row.response)
        .width(row.response.rect.width())
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .open_memory(command)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .frame(egui::Frame::popup(ui.style()).inner_margin(4.0))
        .show(|ui| {
            ui.set_min_width(ui.available_width());
            let matches = search(query);
            if matches.is_empty() {
                ui.small(tr("No match."));
                if enter {
                    ui.close();
                }
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(id.with("list"))
                .max_height(170.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for item in matches {
                        let (label, detail, selected) = row_info(&item);
                        let resp = ui.add(egui::Button::selectable(selected, label).truncate());
                        crate::dropdown::reveal_selected(&resp, selected);
                        if enter || resp.clicked() {
                            label.clone_into(query);
                            picked = Some(item);
                            field.surrender_focus();
                            ui.close();
                            break;
                        }
                        crate::app::row_hint(resp, label, detail);
                    }
                });
        });
    picked
}

#[test]
fn station_picker_overlays_the_control_below_it() {
    let ctx = egui::Context::default();
    let id = egui::Id::unique("station_picker");
    let candidates = [("home".into(), "Home".into(), String::new())];
    let mut query = String::new();
    let mut frame = |events| {
        let mut below = Rect::NOTHING;
        let mut picked = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                ui.set_width(290.);
                picked = location_picker(ui, id, &mut query, "Search", &candidates, None);
                let button = ui.add_sized([240., 40.], egui::Button::new("Set"));
                assert!(!button.clicked());
                below = button.rect;
            },
        );
        output.textures_delta.clear();
        let result = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Home" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        });
        (below, result, picked)
    };
    let click = |pos, pressed| {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]
    };

    let (before, _, _) = frame(vec![]);
    let field = ctx.read_response(id).unwrap().rect.center();
    frame(click(field, true));
    frame(click(field, false));
    let (after, result, _) = frame(vec![]);
    assert_eq!(before, after);
    let result = result.expect("saved location in the popup");
    assert!(before.contains(result));
    frame(click(result, true));
    let (_, _, picked) = frame(click(result, false));
    assert_eq!(picked.as_deref(), Some("home"));
    assert_eq!(query, "Home");
}

fn notice(ui: &mut egui::Ui, text: &Option<String>) {
    if let Some(n) = text {
        ui.small(egui::RichText::new(n).color(Color32::from_gray(170)));
    }
}

impl Library {
    /// Import files (dropped on the window or given on the command line)
    /// into the antenna library and start solving them.
    pub fn import_files(&mut self, paths: &[PathBuf], shared: &mut Shared, ctx: &egui::Context) {
        let mut lines = Vec::new();
        for path in paths {
            let positive = |s: &str| {
                s.trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite() && *x > 0.)
            };
            let options = formats::field::Options {
                missing_mhz: positive(&self.ant_default_mhz),
                accepted_w: positive(&self.ant_accepted_w),
            };
            if (!self.ant_default_mhz.trim().is_empty() && options.missing_mhz.is_none())
                || (!self.ant_accepted_w.trim().is_empty() && options.accepted_w.is_none())
            {
                lines.push("Use positive numbers or clear the optional import fields.".into());
                break;
            }
            match formats::read(path, options) {
                Ok(formats::Import::Patterns(patterns)) => {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("antenna");
                    match shared.antennas.add_patterns(name, patterns) {
                        Ok(ids) => {
                            lines.push(match ids.len() {
                                1 => format!("Imported a fixed pattern from {name}."),
                                n => format!("Imported {n} fixed patterns from {name}."),
                            });
                            self.ant_selected = ids.first().cloned();
                            self.ant_rename.clear();
                            self.ant_query.clear();
                            self.tab = Tab::Antennas;
                            self.open = true;
                        }
                        Err(e) => lines.push(format!("Could not save {name} · {e}")),
                    }
                }
                Ok(formats::Import::Model(format, model)) => {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("antenna");
                    match shared.antennas.add(&model, format, name) {
                        Ok(idx) => {
                            let entry = &shared.antennas.items()[idx];
                            let id = entry.id.clone();
                            lines.push(format!(
                                "Imported {} as \"{}\" ({}); solving…",
                                name,
                                entry.name,
                                format.label()
                            ));
                            let ctx = ctx.clone();
                            shared
                                .solver
                                .start(&id, Arc::new(model), move || ctx.request_repaint());
                            self.ant_selected = Some(id);
                            self.ant_rename.clear();
                            self.ant_query.clear();
                            self.tab = Tab::Antennas;
                            self.open = true;
                        }
                        Err(e) => lines.push(format!("Could not save {name}: {e}")),
                    }
                }
                Err(e) => lines.push(e),
            }
        }
        if !lines.is_empty() {
            self.ant_notice = Some(lines.join("\n"));
            self.tab = Tab::Antennas;
            self.open = true;
        }
    }

    /// Open the Locations tab on an empty new-location form, its map centred on `center`.
    pub fn open_new(&mut self, center: LatLon) {
        self.tab = Tab::Locations;
        self.open = true;
        self.loc_form = Some(LocForm::blank(center));
    }

    /// Open the Locations tab on a new-location form already filled in with `p`.
    pub fn open_new_at(&mut self, p: LatLon) {
        self.tab = Tab::Locations;
        self.open = true;
        self.loc_form = Some(LocForm::at(p));
    }

    /// Open the page of location `id`, where it is renamed, moved and
    /// given a point cloud.
    pub fn open_edit(&mut self, id: &str, locations: &LocationStore) {
        if locations.find_id(id).is_some() {
            self.loc_form = None;
            self.loc_selected = Some(id.to_string());
            self.noise_map = None;
            self.tab = Tab::Locations;
            self.open = true;
        }
    }

    /// Import a LiDAR scan into the new-location form, or else into the
    /// selected location's page.
    pub fn import_point_cloud(&mut self, path: PathBuf, ctx: &egui::Context) {
        self.tab = Tab::Locations;
        self.open = true;
        match &mut self.loc_form {
            Some(form) if form.editing.is_none() => form.cloud.start(path, ctx),
            _ if self.loc_selected.is_some() => {
                self.loc_form = None;
                self.noise_map = None;
                self.pending_cloud = Some(path);
            }
            _ => {
                self.loc_notice =
                    Some("To import a point cloud, select a location (or Add new) first.".into());
            }
        }
    }

    /// A point-cloud import is running in the Locations tab.
    pub fn point_cloud_importing(&self) -> bool {
        self.pending_cloud.is_some()
            || [&self.loc_form, &self.loc_draft].into_iter().flatten().any(|f| {
                f.cloud.job.is_some()
                    || f.cloud.view.as_ref().is_some_and(|v| {
                        v.points_job.is_some() || (f.cloud.show_3d && v.points.is_none())
                    })
            })
    }

    /// Show the point cloud of the open form or page in 3-D.
    pub fn show_point_cloud_3d(&mut self) {
        match &mut self.loc_form {
            Some(f) if f.editing.is_none() => f.cloud.show_3d = true,
            _ => self.pending_3d = true,
        }
    }

    /// Open the noise-source map of location `id`.
    pub fn open_noise_map(&mut self, id: &str, locations: &LocationStore) {
        let Some(idx) = locations.find_id(id) else {
            return;
        };
        let mut map = SlippyMap::new(locations.items()[idx].center, 17.0);
        map.mark_clicks = false;
        self.noise_map = Some(NoiseMap {
            loc_id: id.to_string(),
            map,
            add_kind: crate::noise::Kind::House,
            tool: None,
            line: Vec::new(),
            selected: None,
            probe_mhz: 7.1,
            show_lidar: true,
            drag: None,
        });
        self.loc_selected = Some(id.to_string());
        self.loc_form = None;
        self.tab = Tab::Locations;
        self.open = true;
    }

    /// Show a location in the Locations tab, with one of its placements expanded.
    pub fn focus_location(&mut self, id: &str, placement: Option<String>) {
        self.loc_selected = Some(id.to_string());
        self.loc_form = None;
        self.placement_open = placement;
        self.tab = Tab::Locations;
    }

    pub(crate) fn expanded(&self) -> bool {
        self.open && self.map_expanded && self.tab == Tab::Locations
    }

    /// Draw the Library full screen. Returns the actions the app should apply.
    pub fn show(&mut self, ui: &mut egui::Ui, shared: &mut Shared) -> Vec<Action> {
        let mut actions = Vec::new();
        if self.expanded() {
            // Leave Escape to the drawing tool while placing a noise source.
            if !ui.ctx().egui_wants_keyboard_input() && !egui::Popup::is_any_open(ui.ctx())
                && !self.noise_map.as_ref().is_some_and(|m| m.tool.is_some())
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.map_expanded = false;
            } else if self.noise_map.is_some() {
                self.noise_map_view(ui, shared);
                self.map_expanded &= self.noise_map.is_some();
                return actions;
            } else if self.loc_form.is_some() {
                self.location_form(ui, shared, &mut actions);
                self.map_expanded &= self.loc_form.is_some();
                return actions;
            } else if self.loc_draft.as_ref().and_then(|d| d.editing.as_deref())
                .is_some_and(|id| shared.locations.find_id(id).is_some())
            {
                self.location_view(ui, shared, 0.);
                return actions;
            } else {
                self.map_expanded = false;
            }
        }
        if self.tab == Tab::Python && self.python.editing() {
            self.python.show(ui);
            return actions;
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr("Back"))
                .on_hover_text(tr("Return to the map"))
                .clicked()
            {
                self.open = false;
            }
            ui.separator();
            ui.heading(tr("Library"));
            ui.separator();
            ui.selectable_value(
                &mut self.tab,
                Tab::Locations,
                crate::i18n::msg("Locations ({0})", &[&shared.locations.len()]),
            );
            ui.selectable_value(
                &mut self.tab,
                Tab::Antennas,
                crate::i18n::msg("Antennas ({0})", &[&shared.antennas.len()]),
            );
            ui.selectable_value(
                &mut self.tab,
                Tab::IonoModels,
                crate::i18n::msg("Ionosphere models ({0})", &[&shared.iono.len()]),
            );
            use crate::app::Reveal;
            ui.selectable_value(&mut self.tab, Tab::Python, tr("Python Raytracers"))
                .reveal("Python Raytracers");
            if shared.solver.running_count() > 0 {
                ui.spinner();
                ui.small(crate::i18n::msg("solving {0}", &[&shared.solver.running_count()]));
            }
        });
        ui.separator();
        match self.tab {
            Tab::Locations => self.locations_tab(ui, shared, &mut actions),
            Tab::Antennas => self.antennas_tab(ui, shared, &mut actions),
            Tab::IonoModels => self.iono_tab(ui, shared),
            Tab::Python => self.python.show(ui),
        }
        actions
    }

    // ------------------------------------------------------------ locations

    fn locations_tab(&mut self, ui: &mut egui::Ui, shared: &mut Shared, actions: &mut Vec<Action>) {
        let avail = ui.available_size();
        let list_w = 260.0f32.min(avail.x * 0.42);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(list_w);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr("Locations")).strong());
                    let adding = self.loc_form.as_ref().is_some_and(|f| f.editing.is_none());
                    if ui
                        .add_enabled(!adding, egui::Button::new(tr("Add new")))
                        .on_hover_text(tr("Fill in a name and a position, or click the map, then save"))
                        .clicked()
                    {
                        self.loc_form = Some(LocForm::blank(shared.map_center));
                        self.loc_notice = None;
                    }
                });
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.loc_query)
                        .hint_text(tr("search locations"))
                        .desired_width(list_w - 8.0),
                );
                let matches = shared.locations.search(&self.loc_query);
                if shared.locations.is_empty() {
                    ui.small(tr("No saved locations yet."));
                } else if matches.is_empty() {
                    ui.small(tr("No match."));
                }
                egui::ScrollArea::vertical()
                    .id_salt("lib_locations")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for i in matches {
                            let e = &shared.locations.items()[i];
                            let selected = self.loc_selected.as_deref() == Some(e.id.as_str());
                            let resp = ui.add(egui::Button::selectable(selected, &e.name).truncate()).on_hover_text(&e.name);
                            let mut detail = format!(
                                "{}  {}°, {}°",
                                e.locator(),
                                fmt_deg(e.center.lat),
                                fmt_deg(e.center.lon)
                            );
                            if e.terrain_file.is_some() {
                                detail.push_str("  · terrain");
                            }
                            if !e.placements.is_empty() {
                                detail.push_str(&format!(
                                    "  · {} placement{}",
                                    e.placements.len(),
                                    if e.placements.len() == 1 { "" } else { "s" }
                                ));
                            }
                            ui.small(egui::RichText::new(detail).color(Color32::from_gray(150)));
                            if resp.clicked() {
                                self.loc_selected = Some(e.id.clone());
                                self.loc_form = None;
                                self.noise_map = None;
                                self.placement_open = None;
                            }
                        }
                    });
            });
            ui.separator();
            ui.vertical(|ui| {
                if self.noise_map.is_some() {
                    self.noise_map_view(ui, shared);
                } else if self.loc_form.is_some() {
                    self.location_form(ui, shared, actions);
                } else {
                    self.location_detail(ui, shared, actions);
                }
            });
        });
    }

    /// The new-location form (name, position boxes, point cloud, Save and
    /// Cancel) or, for a saved location, the editor of its position alone;
    /// and an OpenStreetMap view whose clicks fill in the position.
    fn location_form(&mut self, ui: &mut egui::Ui, shared: &mut Shared, actions: &mut Vec<Action>) {
        let Some(form) = &mut self.loc_form else {
            return;
        };
        let editing = form
            .editing
            .as_deref()
            .and_then(|id| shared.locations.find_id(id))
            .map(|i| shared.locations.items()[i].clone());
        if form.editing.is_some() && editing.is_none() {
            // The location was deleted elsewhere.
            self.loc_form = None;
            return;
        }
        let new = editing.is_none();
        if new {
            form.cloud.checked = true;
            let fallback = form.position().unwrap_or(form.map.center);
            form.cloud.poll(fallback, &mut form.map);
        }
        // The buttons sit at the top right, so they are judged on what the
        // boxes held before this frame's typing; a change repaints.
        let importing = form.cloud.job.is_some();
        let can_save = form.problem().is_none() && !importing;
        let mut save = false;
        let mut cancel = false;
        ui.horizontal(|ui| {
            if crate::app::expand_button(ui, self.map_expanded, None) {
                self.map_expanded = !self.map_expanded;
            }
            ui.label(
                egui::RichText::new(match &editing {
                    Some(e) => crate::i18n::msg("Location of {0}", &[&e.name]),
                    None => tr("New location").to_owned(),
                })
                .strong(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                cancel = ui.button(tr("Cancel")).clicked();
                let (label, hover) = if new {
                    ("Save", "Add this location")
                } else {
                    ("Use this position", "Go back to the location's page with this position; Save there keeps it")
                };
                save = ui
                    .add_enabled(can_save, egui::Button::new(tr(label)))
                    .on_hover_text(tr(hover))
                    .clicked();
            });
        });
        let mut changed = None;
        let field_label = |ui: &mut egui::Ui, text: &str| {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 20.0), Sense::hover());
            ui.painter().text(
                rect.left_center(),
                egui::Align2::LEFT_CENTER,
                text,
                egui::TextStyle::Body.resolve(ui.style()),
                ui.visuals().text_color(),
            );
        };
        let mut boxed = |ui: &mut egui::Ui,
                         label: &str,
                         text: &mut String,
                         hint: &str,
                         hover: &str,
                         field: Option<PosField>| {
            field_label(ui, tr(label));
            let mut resp = ui.add(
                egui::TextEdit::singleline(text)
                    .hint_text(tr(hint))
                    .desired_width(190.0)
                    .with_unit(if matches!(field, Some(PosField::LatLon)) { "°" } else { "" }),
            );
            if !hover.is_empty() {
                resp = resp.on_hover_text(tr(hover));
            }
            if resp.changed() && field.is_some() {
                changed = field;
            }
        };
        if new {
            ui.horizontal(|ui| {
                boxed(ui, "Name", &mut form.name, "", "", None);
            });
        }
        ui.horizontal(|ui| {
            boxed(
                ui,
                "Latitude",
                &mut form.lat,
                "39.3984",
                "Decimal degrees, north positive",
                Some(PosField::LatLon),
            );
            boxed(
                ui,
                "Longitude",
                &mut form.lon,
                "-76.6803",
                "Decimal degrees, east positive",
                Some(PosField::LatLon),
            );
        });
        ui.horizontal(|ui| {
            boxed(
                ui,
                "Grid square",
                &mut form.grid,
                "FM19pj",
                "Maidenhead locator, 2 to 8 characters; the position is the centre of the square",
                Some(PosField::Grid),
            );
            boxed(
                ui,
                "H3 index",
                &mut form.h3,
                "892a1072b5bffff",
                "H3 cell index; the position is the centre of the cell",
                Some(PosField::H3),
            );
        });
        if let Some(field) = changed {
            form.sync_from(field);
        }
        let position = form.position();
        if new {
            form.cloud.section(ui, position);
        }
        ui.add_space(4.0);
        ui.small(form.problem().unwrap_or(
            "Typing in any position box fills in the others. Click the map to set the position; drag to pan, scroll to zoom.",
        ));
        notice(ui, &self.loc_notice);
        let rect = ui.available_rect_before_wrap();
        let renderer = std::sync::Arc::clone(&self.cloud_renderer);
        let form = self.loc_form.as_mut().expect("form checked above");
        if form.cloud.show_3d && form.cloud.view.is_some() {
            let scene = Scene {
                bottom_inset: 0.,
                rays: None,
                lidar: true,
                flat: false,
                map: Some((&mut form.map, shared.tiles)),
                dem: None,
                ground: GroundLayers {
                    radius_m: 100.0,
                    ring: false,
                    marks: &[],
                    horizon: None,
                    noise: &[],
                },
            };
            form.cloud.view_3d(ui, rect, &renderer, None, position, scene);
        } else {
            let moving = form.cloud.move_mode && form.cloud.view.is_some();
            form.map.drag_pans = !moving;
            let picked = form.map.show(ui, shared.tiles, rect);
            form.cloud.draw(ui, &form.map, rect);
            if let (Some(p), false) = (picked, moving) {
                form.set_position(p);
            }
        }
        if cancel {
            self.loc_form = None;
            return;
        }
        if !save {
            return;
        }
        let Some(p) = form.position() else {
            return;
        };
        if let Some(e) = &editing {
            // Hand the position to the location's page; its Save writes it.
            let same = |a: f64, b: f64| fmt_deg(a) == fmt_deg(b);
            if let Some(d) = self
                .loc_draft
                .as_mut()
                .filter(|d| d.editing.as_deref() == Some(e.id.as_str()))
            {
                let shown = d.moved.unwrap_or(e.center);
                if !(same(p.lat, shown.lat) && same(p.lon, shown.lon)) {
                    d.map.center = p;
                    if same(p.lat, e.center.lat) && same(p.lon, e.center.lon) {
                        // Back where it is saved.
                        d.moved = None;
                    } else {
                        d.moved = Some(p);
                        // What depends on the position is fetched for the
                        // new one now and kept on the page until Save.
                        actions.push(Action::FetchTerrainAt {
                            id: e.id.clone(),
                            center: p,
                            height_m: d.height,
                        });
                        use crate::{noise, soil};
                        if d.soil.mode == soil::Mode::Dataset && d.soil.dataset == soil::Dataset::SoilGrids {
                            let ctx = ui.ctx().clone();
                            shared.soil_fetch.start(&e.id, p, move || ctx.request_repaint());
                        }
                        if d.noise.mode == noise::Mode::Dataset && d.noise.dataset == noise::Dataset::Census {
                            let ctx = ui.ctx().clone();
                            shared
                                .noise_fetch
                                .start_density(&e.id, noise::Dataset::Census, p, move || ctx.request_repaint());
                        }
                    }
                }
            }
            self.loc_form = None;
            return;
        }
        match form.persist(None, shared.locations) {
            Ok((id, text)) => {
                actions.push(Action::PlacementsChanged);
                // A new location's terrain is downloaded straight away, and
                // the elevation around it for the 3-D views.
                actions.push(Action::FetchTerrain(id.clone()));
                if let Some(i) = shared.locations.find_id(&id) {
                    fetch_dem(shared.locations, shared.dem, shared.locations.items()[i].center, ui.ctx());
                }
                self.loc_selected = Some(id);
                self.loc_notice = Some(text);
                self.loc_form = None;
                self.loc_draft = None;
                self.placement_open = None;
            }
            Err(e) => self.loc_notice = Some(format!("Could not save: {e}")),
        }
    }

    /// A location's page: its details and placements and, beneath them,
    /// the view of the location (map, point cloud, azimuth ring, noise
    /// sources) in 2-D or 3-D.
    fn location_detail(
        &mut self,
        ui: &mut egui::Ui,
        shared: &mut Shared,
        actions: &mut Vec<Action>,
    ) {
        let selected = self
            .loc_selected
            .as_deref()
            .and_then(|id| shared.locations.find_id(id));
        if selected.is_none() {
            self.loc_draft = None;
            ui.small(tr("Select a location, or create one."));
            notice(ui, &self.loc_notice);
            return;
        }
        let view_h = (ui.available_height() * 0.8).max(380.0);
        egui::ScrollArea::vertical()
            .id_salt("lib_location_page")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.location_detail_body(ui, shared, actions);
                ui.add_space(6.0);
                self.location_view(ui, shared, view_h);
                ui.add_space(8.0);
                let Some(idx) = self
                    .loc_selected
                    .as_deref()
                    .and_then(|id| shared.locations.find_id(id))
                else {
                    return;
                };
                if ui
                    .button(tr("Copy location"))
                    .on_hover_text(tr("Make a second location like this one as it is saved: the same position, settings, antenna placements, terrain profile and point cloud (the scan's files are shared, not copied)"))
                    .clicked()
                {
                    match shared.locations.duplicate(idx) {
                        Ok(new) => {
                            let e = &shared.locations.items()[new];
                            self.loc_notice = Some(format!("Copied to {}.", e.name));
                            self.loc_selected = Some(e.id.clone());
                            self.loc_draft = None;
                            self.placement_open = None;
                            actions.push(Action::PlacementsChanged);
                        }
                        Err(e) => self.loc_notice = Some(format!("Could not copy: {e}")),
                    }
                }
                ui.add_space(8.0);
            });
    }

    /// The view on the selected location's page.
    fn location_view(&mut self, ui: &mut egui::Ui, shared: &mut Shared, height: f32) {
        let Some(draft) = &mut self.loc_draft else {
            return;
        };
        let Some(idx) = draft
            .editing
            .as_deref()
            .and_then(|id| shared.locations.find_id(id))
        else {
            return;
        };
        // As the page shows it: unsaved placements and settings included.
        let entry = draft.effective(&shared.locations.items()[idx]);
        let moved = entry.center != shared.locations.items()[idx].center;
        ui.horizontal(|ui| {
            if crate::app::expand_button(ui, self.map_expanded, None) {
                self.map_expanded = !self.map_expanded;
            }
            ui.label(egui::RichText::new(tr("Location view")).strong());
        });
        let ctx = ViewCtx {
            locations: shared.locations,
            antennas: shared.antennas,
            tiles: shared.tiles,
            dem: shared.dem,
        };
        location_viewer(
            ui,
            &ctx,
            draft,
            &mut self.loc_view,
            &self.cloud_renderer,
            Viewed {
                entry: &entry,
                // A moved location's profile is for where it was.
                saved: (!moved).then_some(idx),
                scan: Some(idx),
                terrain: None,
                editable: true,
                height,
                rays: None,
            },
        );
    }

    /// The location view of the main window: station A or B (`slot`,
    /// chosen here when there is a B), in 2-D or 3-D. The options are at
    /// the top of `rect` and the map fills the rest of it.
    #[allow(clippy::too_many_arguments)]
    pub fn station_view(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        rays: &mut crate::app::MapRays,
        ctx: &ViewCtx,
        target: &StationTarget,
        slot: &mut usize,
        have_b: bool,
    ) {
        let (key, saved) = match target {
            StationTarget::Saved(id) => match ctx.locations.find_id(id) {
                Some(i) => (id.clone(), Some(i)),
                None => return,
            },
            StationTarget::Point(p, _) => (format!("point:{},{}", p.lat, p.lon), None),
        };
        let entry = match (saved, target) {
            (Some(i), _) => ctx.locations.items()[i].clone(),
            (None, StationTarget::Point(p, _)) => locations::SavedLocation::unsaved(*p),
            _ => return,
        };
        // A saved location that moved, or whose scan changed, starts again.
        let stamp = format!("{key}|{}|{}|{:?}", entry.center.lat, entry.center.lon, entry.point_cloud.as_ref().map(|c| &c.file));
        if self.station_form.as_ref().map(|f| f.0.as_str()) != Some(stamp.as_str()) {
            let (show_3d, cam) = self
                .station_form
                .as_ref()
                .map_or((false, None), |f| (f.1.cloud.show_3d, f.1.cloud.cam));
            let mut form = match saved {
                Some(_) => LocForm::edit(&entry),
                None => LocForm::at(entry.center),
            };
            form.map.zoom = 16.0;
            form.map.center = entry.center;
            form.cloud.show_3d = show_3d;
            if saved.is_some() && form.load_saved_cloud(Some(&entry), ctx.locations) {
                form.cloud.fit(&mut form.map);
                form.map.center = entry.center;
            }
            // The camera is kept between stations only when neither has a scan.
            form.cloud.cam = cam.filter(|_| form.cloud.view.is_none());
            if form.cloud.opacity <= 0.0 {
                form.cloud.opacity = 0.75;
            }
            if form.cloud.point_scale <= 0.0 {
                form.cloud.point_scale = 1.0;
            }
            self.station_form = Some((stamp, form));
        }
        let Some((_, form)) = self.station_form.as_mut() else {
            return;
        };
        let terrain = match target {
            StationTarget::Point(_, t) => t.as_deref(),
            _ => None,
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(6.0)), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(28.);
                ui.label(egui::RichText::new(tr("Location view")).strong());
                ui.selectable_value(slot, 0, tr("Station A"));
                if have_b {
                    ui.selectable_value(slot, 1, tr("Station B"));
                }
                ui.small(match saved {
                    Some(_) => entry.name.clone(),
                    None => format!("{}°, {}°", fmt_deg(entry.center.lat), fmt_deg(entry.center.lon)),
                });
            });
            location_viewer(
                ui,
                ctx,
                form,
                &mut self.station_view,
                &self.cloud_renderer,
                Viewed {
                    entry: &entry,
                    saved,
                    scan: saved,
                    terrain,
                    editable: false,
                    height: 0.0,
                    rays: Some(rays),
                },
            );
        });
    }

    /// Make the page's unsaved state that of the selected location. Returns
    /// the location's index and its saved entry.
    fn ensure_draft(&mut self, shared: &Shared) -> Option<(usize, locations::SavedLocation)> {
        let idx = self
            .loc_selected
            .as_deref()
            .and_then(|id| shared.locations.find_id(id))?;
        let entry = shared.locations.items()[idx].clone();
        if self.loc_draft.as_ref().and_then(|d| d.editing.as_deref()) != Some(entry.id.as_str()) {
            let mut d = LocForm::edit(&entry);
            d.map.zoom = 16.0;
            self.loc_draft = Some(d);
        }
        let draft = self.loc_draft.as_mut().expect("set above");
        if draft.load_saved_cloud(Some(&entry), shared.locations) && draft.moved.is_none() && draft.cloud.cam.is_none() {
            draft.cloud.fit(&mut draft.map);
            draft.map.center = entry.center;
        }
        Some((idx, entry))
    }

    fn location_detail_body(
        &mut self,
        ui: &mut egui::Ui,
        shared: &mut Shared,
        actions: &mut Vec<Action>,
    ) {
        let Some((idx, entry)) = self.ensure_draft(shared) else {
            return;
        };
        let draft = self.loc_draft.as_mut().expect("set above");
        if let Some(path) = self.pending_cloud.take() {
            draft.cloud.start(path, ui.ctx());
        }
        if std::mem::take(&mut self.pending_3d) {
            draft.cloud.show_3d = true;
        }
        let position = draft.moved.unwrap_or(entry.center);
        draft.cloud.poll(position, &mut draft.map);
        let dirty = draft.differs_from(&entry);
        let can_save = dirty && !draft.name.trim().is_empty() && draft.cloud.job.is_none();
        let (mut save, mut delete, mut edit_position) = (false, false, false);
        ui.horizontal(|ui| {
            if draft.renaming {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut draft.name)
                        .font(egui::FontId::proportional(16.0))
                        .desired_width(260.0),
                );
                if std::mem::take(&mut draft.focus_name) {
                    resp.request_focus();
                } else if resp.lost_focus() {
                    draft.renaming = false;
                    if draft.name.trim().is_empty() {
                        draft.name = entry.name.clone();
                    }
                }
            } else {
                let resp = ui
                    .add(
                        egui::Label::new(egui::RichText::new(&draft.name).strong().size(16.0))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::Text)
                    .on_hover_text(tr("Click to rename"));
                if resp.clicked() {
                    draft.renaming = true;
                    draft.focus_name = true;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                delete = ui
                    .button(tr("Delete"))
                    .on_hover_text(tr("Delete this location, its placements and its terrain profile"))
                    .clicked();
                save = ui
                    .add_enabled(can_save, egui::Button::new(tr("Save")))
                    .on_hover_text(tr("Keep the changes to the name, the position, the default height, the soil and noise settings, the antenna placements and the point cloud"))
                    .on_disabled_hover_text(tr("Nothing has changed"))
                    .clicked();
                if dirty {
                    ui.small(egui::RichText::new(tr("unsaved changes")).color(Color32::from_rgb(255, 200, 80)));
                }
            });
        });
        ui.horizontal(|ui| {
            ui.small(format!(
                "{}°, {}°   {}   H3 {}",
                fmt_deg(position.lat),
                fmt_deg(position.lon),
                geo::maidenhead::encode(position, 6),
                geo::h3::encode(position, 9).unwrap_or_default()
            ));
            edit_position = ui
                .small_button(tr("Edit location"))
                .on_hover_text(tr("Change the latitude and longitude"))
                .clicked();
        });
        ui.horizontal(|ui| {
            ui.label(tr("Default height"));
            ui.add(
                egui::DragValue::new(&mut draft.height)
                    .speed(0.5)
                    .range(0.0..=10_000.0)
                    .with_unit(" m"),
            )
            .on_hover_text(tr("Antenna height used when no placement is selected"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Point cloud"));
            if let Some(v) = &draft.cloud.view {
                ui.small(cloud_summary(&v.meta));
                if draft.cloud.job.is_none()
                    && ui
                        .small_button(tr("Delete"))
                        .on_hover_text(tr("Take the point cloud off this location; it is deleted when you save"))
                        .clicked()
                {
                    draft.cloud.delete();
                }
            } else if draft.cloud.job.is_none() && !draft.cloud.saved {
                ui.small(tr("none"));
            }
        });
        draft.cloud.import_rows(ui);
        draft.cloud.error_row(ui);
        if delete {
            self.confirm_delete = Some(entry.id.clone());
        }
        if self.confirm_delete.as_deref() == Some(entry.id.as_str()) {
            let mut answer = None;
            let modal = egui::Modal::new(egui::Id::unique("confirm_delete_location")).show(ui.ctx(), |ui| {
                ui.set_width(360.0);
                ui.heading(crate::i18n::msg("Delete {0}?", &[&entry.name]));
                ui.add_space(4.0);
                ui.label(tr("Are you sure? The location, its antenna placements, its noise and soil settings and its terrain profile are deleted. This cannot be undone."));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Delete")).clicked() {
                        answer = Some(true);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        answer = Some(false);
                    }
                });
            });
            if modal.should_close() {
                answer.get_or_insert(false);
            }
            match answer {
                Some(true) => {
                    self.confirm_delete = None;
                    match shared.locations.remove(idx) {
                        Ok(()) => {
                            self.loc_notice = Some(format!("Deleted {}.", entry.name));
                            self.loc_selected = None;
                            self.loc_draft = None;
                            actions.push(Action::PlacementsChanged);
                        }
                        Err(e) => self.loc_notice = Some(format!("Could not delete: {e}")),
                    }
                    notice(ui, &self.loc_notice);
                    return;
                }
                Some(false) => self.confirm_delete = None,
                None => {}
            }
        }
        if edit_position {
            let mut f = LocForm::edit(&entry);
            f.set_position(position);
            f.map.center = position;
            f.map.zoom = draft.map.zoom.max(14.0);
            self.loc_form = Some(f);
            self.loc_notice = None;
            return;
        }
        if save {
            match draft.persist(Some(&entry), shared.locations) {
                Ok((id, text)) => {
                    // Show what is now saved.
                    let stored = shared
                        .locations
                        .find_id(&id)
                        .map(|i| shared.locations.items()[i].clone());
                    if let Some(e) = stored {
                        draft.name = e.name.clone();
                        draft.moved = None;
                        draft.height = e.antenna_height_m;
                        draft.soil = e.soil.clone();
                        draft.noise = e.noise.clone();
                        draft.placements = e.placements.clone();
                        draft.cloud.saved = e.point_cloud.is_some();
                        match (&mut draft.cloud.view, e.point_cloud) {
                            (Some(v), Some(meta)) => {
                                v.meta = meta;
                                v.new = None;
                            }
                            (view, _) => *view = None,
                        }
                    }
                    self.loc_notice = Some(text);
                    actions.push(Action::PlacementsChanged);
                    // A moved location takes the terrain downloaded ahead
                    // for it, or is downloaded now.
                    actions.push(Action::FetchTerrain(id));
                }
                Err(e) => self.loc_notice = Some(format!("Could not save: {e}")),
            }
        }
        // Re-find: a rename re-sorts the list.
        let Some(idx) = shared.locations.find_id(&entry.id) else {
            return;
        };
        let saved = shared.locations.items()[idx].clone();
        let Some(draft) = self.loc_draft.as_ref() else {
            return;
        };
        let moved = draft.moved.is_some_and(|p| p != saved.center);
        // The sections below show and change the page's unsaved state.
        let entry = draft.effective(&saved);
        self.soil_section(ui, shared, &entry);
        let entry = match self.loc_draft.as_ref() {
            Some(d) => d.effective(&saved),
            None => return,
        };
        self.noise_section(ui, shared, &entry);
        let entry = match self.loc_draft.as_ref() {
            Some(d) => d.effective(&saved),
            None => return,
        };
        let terrain_key = if moved {
            format!("draft:{}", entry.id)
        } else {
            entry.id.clone()
        };
        let state = (shared.terrain_state)(&terrain_key);
        let fetch_terrain = |actions: &mut Vec<Action>| {
            actions.push(if moved {
                Action::FetchTerrainAt {
                    id: entry.id.clone(),
                    center: entry.center,
                    height_m: entry.antenna_height_m,
                }
            } else {
                Action::FetchTerrain(entry.id.clone())
            });
        };
        ui.horizontal(|ui| {
            ui.label(tr("Terrain"));
            match &state {
                TerrainState::Saved if moved => {
                    ui.small(
                        egui::RichText::new(tr("downloaded for the new position; kept when you save"))
                            .color(Color32::from_rgb(140, 200, 140)),
                    );
                }
                TerrainState::Saved => {
                    ui.small(egui::RichText::new(tr("profile saved")).color(Color32::from_rgb(140, 200, 140)));
                }
                TerrainState::Fetching(_) if crate::priority::active() => {
                    ui.small(tr("Downloads paused"));
                }
                TerrainState::Fetching(p) => {
                    ui.spinner();
                    ui.small(if moved {
                        crate::i18n::msg("downloading for the new position: {0}", &[&p])
                    } else {
                        p.clone()
                    });
                }
                TerrainState::Queued => {
                    ui.small(tr("queued for download"));
                }
                TerrainState::Missing => {
                    // Downloaded without being asked.
                    ui.small(tr("download starting…"));
                    fetch_terrain(actions);
                }
                TerrainState::Failed => {
                    ui.small(egui::RichText::new(tr("download failed")).color(Color32::from_rgb(255, 140, 120)));
                    if ui
                        .small_button(tr("Fetch"))
                        .on_hover_text(tr("Try the terrain download again (about 650 tiles the first time)"))
                        .clicked()
                    {
                        fetch_terrain(actions);
                    }
                }
            }
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new(tr("Antenna placements")).strong());
        if entry.placements.is_empty() {
            crate::i18n::small(ui, "None yet. Pick an antenna from the library and add it here.");
        }
        let mut remove: Option<usize> = None;
        let mut update: Option<(usize, Placement)> = None;
        egui::ScrollArea::vertical()
            .id_salt("lib_placements")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for (pi, p) in entry.placements.iter().enumerate() {
                    let ant_idx = shared.antennas.find(&p.antenna_id);
                    let ant_name = ant_idx
                        .map(|i| shared.antennas.items()[i].name.clone())
                        .unwrap_or_else(|| "(missing antenna)".to_string());
                    let is_open = self.placement_open.as_deref() == Some(p.id.as_str());
                    ui.horizontal(|ui| {
                        let head = format!(
                            "{ant_name}  ·  {} m AGL  ·  +x axis {:.1}°",
                            fmt_deg(p.height_agl_m),
                            p.azimuth_deg
                        );
                        if ui.selectable_label(is_open, head).clicked() {
                            self.placement_open = if is_open { None } else { Some(p.id.clone()) };
                            self.rotate_last = None;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("×").on_hover_text(tr("Remove this placement")).clicked() {
                                remove = Some(pi);
                            }
                            ui.small(match &state {
                                TerrainState::Saved => tr("terrain analysed"),
                                TerrainState::Fetching(_) if crate::priority::active() => tr("terrain queued"),
                                TerrainState::Fetching(_) => tr("terrain downloading…"),
                                TerrainState::Queued => tr("terrain queued"),
                                TerrainState::Missing => tr("no terrain"),
                                TerrainState::Failed => tr("terrain download failed"),
                            })
                            .on_hover_text(tr("The terrain around the location is downloaded and saved when a placement is saved, and analysed for the placement's height. It is downloaded again when the location moves."));
                        });
                    });
                    if is_open {
                        let mut edited = p.clone();
                        ui.indent(p.id.as_str(), |ui| {
                            ui.horizontal(|ui| {
                                ui.label(tr("Height"));
                                ui.add(
                                    egui::DragValue::new(&mut edited.height_agl_m)
                                        .speed(0.5)
                                        .range(0.0..=10_000.0)
                                        .with_unit(" m AGL"),
                                );
                                ui.label(tr("Model +x bearing"));
                                let mut az = edited.azimuth_deg;
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut az)
                                            .speed(0.5)
                                            .range(-360.0..=720.0)
                                            .max_decimals(1)
                                            .with_unit("°"),
                                    )
                                    .changed()
                                {
                                    edited.azimuth_deg = az.rem_euclid(360.0);
                                }
                                ui.small(tr("(drag the plot to rotate)"));
                                ui.label(tr("Map"));
                                if ui.small_button("−").on_hover_text(tr("Zoom the street map out")).clicked() {
                                    self.placement_map_zoom = (self.placement_map_zoom - 1.0).max(10.0);
                                }
                                if ui.small_button("+").on_hover_text(tr("Zoom the street map in")).clicked() {
                                    self.placement_map_zoom = (self.placement_map_zoom + 1.0).min(crate::slippy::MAX_ZOOM);
                                }
                            });
                            let pattern = ant_idx.and_then(|i| shared.antennas.pattern_over(i, entry.ground()));
                            let horizon = self.placement_horizon(shared.locations, idx, edited.height_agl_m);
                            let side = ui.available_width().min(340.0);
                            let ((rect, resp), (rect3, resp3)) = ui
                                .horizontal(|ui| {
                                    let left = ui.allocate_exact_size(Vec2::splat(side), Sense::drag());
                                    let w3 = ui.available_width().clamp(side.min(240.0), 520.0);
                                    let right = ui.allocate_exact_size(Vec2::new(w3, side), Sense::click_and_drag());
                                    (left, right)
                                })
                                .inner;
                            // The plot sits inside the box, leaving the rim
                            // for the terrain horizon.
                            let plot_rect = rect.shrink(24.0);
                            let painter = ui.painter_at(rect);
                            // Street map of the location underneath, north
                            // up like the plot, dimmed so the plot reads.
                            let map = self
                                .placement_map
                                .get_or_insert_with(|| SlippyMap::new(entry.center, 17.0));
                            map.center = entry.center;
                            map.zoom = self.placement_map_zoom;
                            map.paint_tiles(ui.ctx(), &painter, shared.tiles, rect);
                            painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 120));
                            painter.circle_filled(rect.center(), 3.0, Color32::from_rgb(255, 80, 80));
                            painter.text(
                                rect.right_bottom() + Vec2::new(-3.0, -2.0),
                                egui::Align2::RIGHT_BOTTOM,
                                tr("© OpenStreetMap contributors"),
                                egui::FontId::proportional(crate::MIN_FONT_PT),
                                Color32::from_gray(210),
                            );
                            match &pattern {
                                Some(pat) => {
                                    let (peak, peak_el, _) = pat.peak();
                                    let el = pat.el_min_deg.max(0).max(peak_el.min(30)) as f64;
                                    let cut = pat.azimuth_cut(el);
                                    view::draw_azimuth(
                                        &painter,
                                        plot_rect,
                                        &cut,
                                        view::scale_top(peak),
                                        Orientation::Compass { x_bearing_deg: edited.azimuth_deg },
                                        None,
                                        resp.hover_pos().filter(|_| !resp.dragged()),
                                    );
                                    if let Some(h) = &horizon {
                                        view::draw_terrain_rim(
                                            &painter,
                                            plot_rect,
                                            h,
                                            resp.hover_pos().filter(|_| !resp.dragged()),
                                        );
                                    }
                                    painter.text(
                                        rect.left_top() + Vec2::new(4.0, 2.0),
                                        egui::Align2::LEFT_TOP,
                                        crate::i18n::msg("az cut, {0}° el, north up", &[&format_args!("{:.0}", el)]),
                                        egui::FontId::proportional(crate::MIN_FONT_PT),
                                        Color32::from_gray(170),
                                    );
                                }
                                None => {
                                    painter.text(
                                        rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        if shared.solver.is_running(&p.antenna_id) { tr("solving…") } else { tr("no pattern yet") },
                                        egui::FontId::proportional(crate::MIN_FONT_PT),
                                        Color32::from_gray(150),
                                    );
                                }
                            }
                            if let (Some(pat), Some(pos)) = (&pattern, resp.hover_pos()) {
                                let v = pos - rect.center();
                                if v.length() > 4.0 {
                                    let orientation = Orientation::Compass { x_bearing_deg: edited.azimuth_deg };
                                    let phi = orientation.phi_of(v);
                                    let bearing = edited.bearing_of(phi);
                                    let el = pat.el_min_deg.max(0).max(pat.peak().1.min(30)) as f64;
                                    painter.text(
                                        rect.left_bottom() + Vec2::new(4.0, -2.0),
                                        egui::Align2::LEFT_BOTTOM,
                                        format!(
                                            "bearing {bearing:.0}°: {:+.1} dBi at {el:.0}° el, strongest lobe at {:.0}° el (model az {phi:.0}°)",
                                            pat.gain(el, phi),
                                            pat.takeoff_angle(phi)
                                        ),
                                        egui::FontId::proportional(crate::MIN_FONT_PT),
                                        Color32::from_gray(200),
                                    );
                                }
                            }
                            if resp.dragged() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    let v = pos - rect.center();
                                    let angle = v.x.atan2(-v.y).to_degrees();
                                    if let Some(prev) = self.rotate_last {
                                        let d = (angle - prev + 540.0).rem_euclid(360.0) - 180.0;
                                        edited.azimuth_deg = (edited.azimuth_deg + d as f64).rem_euclid(360.0);
                                    }
                                    self.rotate_last = Some(angle);
                                }
                            } else {
                                self.rotate_last = None;
                            }
                            // Terrain-aware 3-D view, turned with the plot.
                            if resp3.dragged() {
                                let d = resp3.drag_delta();
                                let v = &mut self.placement_view3d;
                                v.yaw_deg = (v.yaw_deg + d.x * 0.5).rem_euclid(360.0);
                                v.pitch_deg = (v.pitch_deg + d.y * 0.5).clamp(-89.0, 89.0);
                            }
                            if resp3.double_clicked() {
                                self.placement_view3d = PLACEMENT_VIEW;
                            }
                            if resp3.hovered() {
                                // Zoom here instead of scrolling the list.
                                let scroll = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
                                if scroll.abs() > 0.0 {
                                    let v = &mut self.placement_view3d;
                                    v.zoom = (v.zoom * (scroll * 0.002).exp()).clamp(0.3, 4.0);
                                }
                            }
                            let painter3 = ui.painter_at(rect3);
                            painter3.rect_filled(rect3, 4.0, Color32::from_gray(20));
                            match &pattern {
                                Some(pat) => {
                                    // Horizon per degree of model azimuth.
                                    let by_model: Option<Vec<f32>> = horizon.as_ref().map(|h| {
                                        (0..360)
                                            .map(|phi| h[(edited.bearing_of(phi as f64).round() as usize) % 360])
                                            .collect()
                                    });
                                    view::draw_3d(
                                        &painter3,
                                        rect3,
                                        pat,
                                        view::scale_top(pat.peak().0),
                                        &self.placement_view3d,
                                        Orientation::Compass { x_bearing_deg: edited.azimuth_deg },
                                        by_model.as_deref(),
                                        resp3.hover_pos().filter(|_| !resp3.dragged()),
                                    );
                                    painter3.text(
                                        rect3.left_top() + Vec2::new(4.0, 2.0),
                                        egui::Align2::LEFT_TOP,
                                        if horizon.is_some() {
                                            tr("3D over terrain: grey is below the terrain horizon, brown rim is the terrain  ·  drag to orbit, scroll to zoom")
                                        } else {
                                            tr("3D, no terrain profile for this location yet  ·  drag to orbit, scroll to zoom")
                                        },
                                        egui::FontId::proportional(crate::MIN_FONT_PT),
                                        Color32::from_gray(170),
                                    );
                                }
                                None => {
                                    painter3.text(
                                        rect3.center(),
                                        egui::Align2::CENTER_CENTER,
                                        tr("no pattern yet"),
                                        egui::FontId::proportional(crate::MIN_FONT_PT),
                                        Color32::from_gray(150),
                                    );
                                }
                            }
                            if let Some(i) = ant_idx {
                                let e = &shared.antennas.items()[i];
                                ui.small(format!("{} · {}", e.format, e.status()));
                                if let Some((eps_r, sigma)) = entry.ground() {
                                    ui.small(crate::i18n::msg("Plots above are over this location's ground ({0}); the line above is the antenna over its model's own ground.", &[&crate::soil::ground_label(eps_r, sigma)]));
                                }
                            }
                        });
                        if edited != *p {
                            update = Some((pi, edited));
                        }
                    }
                }
            });
        // Placements change on the page; Save writes them.
        if let Some(d) = self.loc_draft.as_mut() {
            if let Some((pi, p)) = update {
                if let Some(slot) = d.placements.get_mut(pi) {
                    *slot = p;
                }
            }
            if let Some(pi) = remove.filter(|pi| *pi < d.placements.len()) {
                d.placements.remove(pi);
            }
        }
        // Add a placement.
        ui.horizontal(|ui| {
            ui.label(tr("Add"));
            let ants = shared.antennas.items();
            if ants.is_empty() {
                ui.small(tr("import an antenna first"));
            } else {
                if self
                    .new_placement_antenna
                    .as_deref()
                    .and_then(|id| shared.antennas.find(id))
                    .is_none()
                {
                    self.new_placement_antenna = Some(ants[0].id.clone());
                }
                let current = self.new_placement_antenna.clone().unwrap_or_default();
                let current_name = shared
                    .antennas
                    .find(&current)
                    .map(|i| ants[i].name.clone())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("new_placement_antenna")
                    .selected_text(current_name)
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        for a in ants {
                            ui.dropdown_value(&mut self.new_placement_antenna, Some(a.id.clone()), &a.name);
                        }
                    });
                ui.add(
                    egui::DragValue::new(&mut self.new_placement_height)
                        .speed(0.5)
                        .range(0.0..=10_000.0)
                        .with_unit(" m AGL"),
                );
                if ui.button(tr("Add placement")).clicked() {
                    if let Some(aid) = self.new_placement_antenna.clone() {
                        if let Some(d) = self.loc_draft.as_mut() {
                            let pid = crate::antenna::store::new_id("placement");
                            d.placements.push(Placement {
                                id: pid.clone(),
                                antenna_id: aid,
                                azimuth_deg: 0.0,
                                height_agl_m: self.new_placement_height,
                            });
                            self.placement_open = Some(pid);
                            self.loc_notice = Some("Placement added. Drag the plot or type a bearing to orient it, then Save.".into());
                        }
                    }
                }
            }
        });
        notice(ui, &self.loc_notice);
    }

    // ------------------------------------------------------------- antennas

    fn antennas_tab(&mut self, ui: &mut egui::Ui, shared: &mut Shared, actions: &mut Vec<Action>) {
        let avail = ui.available_size();
        let list_w = 260.0f32.min(avail.x * 0.4);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(list_w);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr("Import")).strong());
                    if ui.button(tr("Choose files…")).clicked() {
                        let mut extensions = formats::EXTENSIONS.to_vec();
                        extensions.extend_from_slice(formats::field::EXTENSIONS);
                        if let Some(paths) = rfd::FileDialog::new()
                            .add_filter("Antenna projects and far fields", &extensions)
                            .add_filter("Wire models", formats::EXTENSIONS)
                            .add_filter("Radiation patterns", formats::field::EXTENSIONS)
                            .add_filter("All files", &["*"])
                            .pick_files()
                        {
                            self.import_files(&paths, shared, &ui.ctx().clone());
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.ant_import_path)
                            .hint_text(tr("Project or pattern path"))
                            .desired_width(list_w - 64.0),
                    );
                    let submit = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.button(tr("Import")).clicked() || submit) && !self.ant_import_path.trim().is_empty() {
                        let path = expand_home(self.ant_import_path.trim());
                        let ctx = ui.ctx().clone();
                        self.import_files(&[path], shared, &ctx);
                        self.ant_import_path.clear();
                    }
                });
                ui.small(tr("Drop wire models or 3D far-field files here."));
                ui.menu_button(tr("File formats and settings…"), |ui| {
                    ui.set_width(310.);
                    crate::i18n::small(ui, "EZNEC .ez · AutoEZ .weq · MMANA-GAL .maa · VE3KSM .json");
                    crate::i18n::small(ui, "4nec2, xnec2c, AN-SOF and NEC 1–5 wire decks · .nec, .inp, .nec1–5 · NEC patterns .out");
                    crate::i18n::small(ui, "FEKO .ffe · CST .ffs or ASCII · HFSS .ffd or CSV · openEMS NF2FF .h5");
                    crate::i18n::small(ui, "AN-SOF and COMSOL RF · export a table of theta, phi and total gain in dBi. Include all azimuths and the upper hemisphere.");
                    ui.horizontal(|ui| {
                        ui.label(tr("Missing frequency"));
                        ui.add(egui::TextEdit::singleline(&mut self.ant_default_mhz).hint_text(tr("optional")).desired_width(82.).with_unit("MHz"));
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("HFSS accepted power"));
                        ui.add(egui::TextEdit::singleline(&mut self.ant_accepted_w).hint_text(tr("optional")).desired_width(68.).with_unit("W"));
                    });
                    crate::i18n::small(ui, "Without accepted power, FFD imports use directivity from the full sphere. External patterns stay fixed across soil and frequency changes.");
                });
                ui.add_space(6.0);
                let mut add: Vec<catalog::Kind> = Vec::new();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr("Standard antennas")).strong());
                    egui::ComboBox::from_id_salt("std_band")
                        .selected_text(catalog::BANDS[self.std_band].name)
                        .width(70.0)
                        .show_ui(ui, |ui| {
                            for (i, b) in catalog::BANDS.iter().enumerate() {
                                ui.dropdown_value(
                                    &mut self.std_band,
                                    i,
                                    format!("{}  ({} MHz)", b.name, b.freq_mhz),
                                );
                            }
                        });
                    if ui
                        .small_button(tr("Add all"))
                        .on_hover_text(tr("Add every standard antenna for this band"))
                        .clicked()
                    {
                        add.extend(catalog::Kind::ALL);
                    }
                });
                for kind in catalog::Kind::ALL {
                    ui.horizontal(|ui| {
                        if ui.small_button(tr("Add")).clicked() {
                            add.push(kind);
                        }
                        ui.label(tr(kind.label())).on_hover_text(kind.describe());
                    });
                }
                crate::i18n::small(ui, "Common HF antennas over average ground, tuned to resonance for the chosen band when added.");
                if !add.is_empty() {
                    let band = catalog::BANDS[self.std_band];
                    let mut added = 0;
                    for kind in add {
                        // One copy of each standard antenna is enough: select it instead.
                        let title = format!("{} {}", band.name, kind.label());
                        if let Some(i) = shared.antennas.find_name(&title) {
                            let e = &shared.antennas.items()[i];
                            if e.format == formats::Format::Builtin.label() {
                                self.ant_selected = Some(e.id.clone());
                                self.ant_rename = e.name.clone();
                                self.ant_notice = Some(format!("{title} is already in the library."));
                                continue;
                            }
                        }
                        let model = catalog::tuned(kind, band);
                        match shared.antennas.add(&model, formats::Format::Builtin, "standard antenna") {
                            Ok(idx) => {
                                let id = shared.antennas.items()[idx].id.clone();
                                let ctx = ui.ctx().clone();
                                shared
                                    .solver
                                    .start(&id, Arc::new(model), move || ctx.request_repaint());
                                self.ant_selected = Some(id);
                                self.ant_rename = shared.antennas.items()[idx].name.clone();
                                added += 1;
                            }
                            Err(e) => self.ant_notice = Some(format!("Could not add: {e}")),
                        }
                    }
                    if added > 0 {
                        self.ant_notice = Some(format!(
                            "Added {added} {} antenna{}; solving…",
                            band.name,
                            if added == 1 { "" } else { "s" }
                        ));
                    }
                }
                ui.add_space(6.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.ant_query)
                        .hint_text(tr("search antennas"))
                        .desired_width(list_w - 8.0),
                );
                let matches = shared.antennas.search(&self.ant_query);
                if shared.antennas.is_empty() {
                    ui.small(tr("No antennas yet."));
                } else if matches.is_empty() {
                    ui.small(tr("No match."));
                }
                egui::ScrollArea::vertical()
                    .id_salt("lib_antennas")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for i in matches {
                            let e = &shared.antennas.items()[i];
                            let selected = self.ant_selected.as_deref() == Some(e.id.as_str());
                            let resp = ui.add(egui::Button::selectable(selected, &e.name).truncate()).on_hover_text(&e.name);
                            let status = if shared.solver.is_running(&e.id) {
                                "solving…".to_string()
                            } else {
                                e.status()
                            };
                            ui.small(
                                egui::RichText::new(format!("{} · {} MHz · {status}", e.format, e.freq_mhz))
                                    .color(Color32::from_gray(150)),
                            );
                            if resp.clicked() {
                                self.ant_selected = Some(e.id.clone());
                                self.ant_rename = e.name.clone();
                            }
                        }
                    });
            });
            ui.separator();
            ui.vertical(|ui| {
                self.antenna_detail(ui, shared, actions);
            });
        });
    }

    fn antenna_detail(
        &mut self,
        ui: &mut egui::Ui,
        shared: &mut Shared,
        actions: &mut Vec<Action>,
    ) {
        let Some(idx) = self
            .ant_selected
            .as_deref()
            .and_then(|id| shared.antennas.find(id))
        else {
            ui.small(tr("Select an antenna, or import one."));
            notice(ui, &self.ant_notice);
            return;
        };
        if self.ant_rename.is_empty() {
            self.ant_rename = shared.antennas.items()[idx].name.clone();
        }
        let entry = shared.antennas.items()[idx].clone();
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.ant_rename).desired_width(220.0));
            let changed = self.ant_rename.trim() != entry.name;
            if ui
                .add_enabled(changed, egui::Button::new(tr("Rename")))
                .clicked()
            {
                match shared.antennas.rename(idx, &self.ant_rename) {
                    Ok(()) => self.ant_notice = Some("Renamed.".into()),
                    Err(e) => self.ant_notice = Some(format!("Could not rename: {e}")),
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(tr("Delete"))
                    .on_hover_text(tr("Delete the antenna and every placement that uses it"))
                    .clicked()
                {
                    let removed = shared.locations.remove_antenna(&entry.id).unwrap_or(0);
                    match shared.antennas.remove(idx) {
                        Ok(()) => {
                            self.ant_notice = Some(format!(
                                "Deleted {}{}.",
                                entry.name,
                                if removed > 0 {
                                    format!(
                                        " and {removed} placement{}",
                                        if removed == 1 { "" } else { "s" }
                                    )
                                } else {
                                    String::new()
                                }
                            ));
                            self.ant_selected = None;
                            self.ant_rename.clear();
                            actions.push(Action::PlacementsChanged);
                        }
                        Err(e) => self.ant_notice = Some(format!("Could not delete: {e}")),
                    }
                }
                let running = shared.solver.is_running(&entry.id);
                if entry.fixed_components.is_none() && ui
                    .add_enabled(!running, egui::Button::new(tr("Re-solve")))
                    .on_hover_text(tr("Run the method-of-moments solver again"))
                    .clicked()
                {
                    if let Some(model) = shared.antennas.model(idx) {
                        let ctx = ui.ctx().clone();
                        shared
                            .solver
                            .start(&entry.id, model, move || ctx.request_repaint());
                    }
                }
            });
        });
        if self.ant_selected.is_none() {
            notice(ui, &self.ant_notice);
            return;
        }
        let Some(idx) = shared.antennas.find(&entry.id) else {
            return;
        };
        let entry = shared.antennas.items()[idx].clone();
        ui.small(crate::i18n::msg("{0} · from {1} · imported {2}", &[&entry.format, &entry.source_file, &entry.imported_at.replace('T', " ").trim_end_matches('Z')]));
        ui.small(&entry.summary);
        if let Some(model) = shared.antennas.model(idx) {
            let (r, h) = model.extent_m();
            let mut line = format!("Extent {r:.1} m from the axis, {h:.1} m high");
            if !model.loads.is_empty() {
                let loads: Vec<String> = model.loads.iter().map(|l| l.kind.label()).collect();
                line.push_str(&format!("  ·  loads: {}", loads.join("; ")));
            }
            ui.small(line);
        }
        let running = shared.solver.is_running(&entry.id);
        match (&entry.solved, &entry.error, running) {
            _ if entry.fixed_components.is_some() => {
                ui.small(crate::i18n::msg("Fixed at {0} MHz. Placements use this pattern for every frequency and soil.", &[&entry.freq_mhz]));
                if let Some(note)=entry.notes.iter().find(|s|s.contains("100% radiation")){
                    ui.colored_label(ui.visuals().warn_fg_color,note);
                }
                if shared.antennas.pattern(idx).is_none(){
                    ui.colored_label(ui.visuals().error_fg_color,tr("Pattern file unavailable. Import the original file again."));
                }
            }
            (_, _, true) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.small(tr("Solving the currents and far field…"));
                });
            }
            (Some(s), _, _) => {
                ui.small(format!(
                    "Peak {:+.2} dBi at {}° elevation, model azimuth {}°  ·  feed {}  ·  efficiency {:.0}%  ·  {} unknowns",
                    s.peak_dbi,
                    s.peak_el_deg,
                    s.peak_az_deg,
                    s.impedance_label(),
                    s.efficiency * 100.0,
                    s.unknowns
                ));
            }
            (None, Some(e), _) => {
                ui.small(
                    egui::RichText::new(crate::i18n::msg("Solve failed: {0}", &[&e])).color(Color32::LIGHT_RED),
                );
            }
            (None, None, false) => {
                ui.small(tr("Not solved yet."));
            }
        }
        let notes: Vec<&String> = entry
            .notes
            .iter()
            .chain(entry.solved.iter().flat_map(|s| s.notes.iter()))
            .collect();
        if !notes.is_empty() {
            egui::CollapsingHeader::new(crate::i18n::msg("Notes ({0})", &[&notes.len()]))
                .id_salt(("ant_notes", &entry.id))
                .default_open(false)
                .show(ui, |ui| {
                    for n in notes {
                        ui.small(format!("• {n}"));
                    }
                });
        }
        notice(ui, &self.ant_notice);
        let Some(pattern) = shared.antennas.pattern(idx) else {
            return;
        };
        if self.cut_for.as_deref() != Some(entry.id.as_str()) {
            let (_, _, az) = pattern.peak();
            self.cut_el = pattern.takeoff_angle(az as f64) as f32;
            self.cut_az = az as f32;
            self.cut_for = Some(entry.id.clone());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(tr("Far field")).strong());
            ui.selectable_value(&mut self.three_d, false, tr("2D cuts"));
            ui.selectable_value(&mut self.three_d, true, "3D");
            if self.three_d {
                if ui.small_button(tr("Reset view")).clicked() {
                    self.view3d = View3d::default();
                }
                ui.small(tr("drag to rotate, scroll to zoom"));
            } else {
                ui.label(tr("Azimuth cut at"));
                ui.add(
                    egui::DragValue::new(&mut self.cut_el)
                        .speed(0.5)
                        .range(pattern.el_min_deg as f32..=90.0)
                        .with_unit(tr("° el")),
                );
                ui.label(tr("Elevation cut at"));
                ui.add(
                    egui::DragValue::new(&mut self.cut_az)
                        .speed(1.0)
                        .range(0.0..=359.0)
                        .with_unit(tr("° az")),
                );
            }
        });
        let (peak, _, _) = pattern.peak();
        let top = view::scale_top(peak);
        let rect = ui.available_rect_before_wrap();
        if self.three_d {
            let resp = ui.allocate_rect(rect, Sense::click_and_drag());
            if resp.dragged() {
                let d = resp.drag_delta();
                self.view3d.yaw_deg = (self.view3d.yaw_deg + d.x * 0.5).rem_euclid(360.0);
                self.view3d.pitch_deg = (self.view3d.pitch_deg + d.y * 0.5).clamp(-89.0, 89.0);
            }
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.0 {
                    self.view3d.zoom = (self.view3d.zoom * (scroll * 0.002).exp()).clamp(0.3, 4.0);
                }
            }
            if resp.double_clicked() {
                self.view3d = View3d::default();
            }
            let painter = ui.painter_at(rect);
            view::draw_3d(
                &painter,
                rect,
                &pattern,
                top,
                &self.view3d,
                Orientation::Model,
                None,
                resp.hover_pos().filter(|_| !resp.dragged()),
            );
        } else {
            let half = Rect::from_min_size(rect.min, Vec2::new(rect.width() / 2.0, rect.height()));
            let other = half.translate(Vec2::new(rect.width() / 2.0, 0.0));
            let hover = ui.allocate_rect(rect, Sense::hover()).hover_pos();
            let painter = ui.painter_at(rect);
            let cut = pattern.azimuth_cut(self.cut_el as f64);
            view::draw_azimuth(
                &painter,
                half,
                &cut,
                top,
                Orientation::Model,
                Some(self.cut_az as f64),
                hover,
            );
            painter.text(
                half.left_top() + Vec2::new(4.0, 2.0),
                egui::Align2::LEFT_TOP,
                crate::i18n::msg("azimuth cut, {0}° elevation", &[&format_args!("{:.0}", self.cut_el)]),
                egui::FontId::proportional(crate::MIN_FONT_PT),
                Color32::from_gray(170),
            );
            let ecut = pattern.elevation_cut(self.cut_az as f64);
            view::draw_elevation(
                &painter,
                other,
                &ecut,
                top,
                pattern.el_min_deg >= 0,
                Some(self.cut_el as f64),
                hover,
            );
            painter.text(
                other.left_top() + Vec2::new(4.0, 2.0),
                egui::Align2::LEFT_TOP,
                crate::i18n::msg("elevation cut, model azimuth {0}° (left: {1}°)", &[&format_args!("{:.0}", self.cut_az), &format_args!("{:.0}", (self.cut_az + 180.0).rem_euclid(360.0))]),
                egui::FontId::proportional(crate::MIN_FONT_PT),
                Color32::from_gray(170),
            );
        }
    }
}

impl Library {
    /// The location's noise mode and that mode's choices.
    fn noise_section(&mut self, ui: &mut egui::Ui, shared: &mut Shared, entry: &crate::locations::SavedLocation) {
        use crate::noise::{self, Class, Dataset, Mode, VoacapArea, BANDS};
        let mut n = entry.noise.clone();
        let mut open_map = false;
        ui.horizontal(|ui| {
            ui.label(tr("Noise mode"));
            egui::ComboBox::from_id_salt("noise_mode")
                .selected_text(tr(n.mode.label()))
                .show_ui(ui, |ui| {
                    for m in Mode::ALL {
                        ui.dropdown_value(&mut n.mode, m, tr(m.label()));
                    }
                });
            match n.mode {
                Mode::Ignore => {}
                Mode::Defaults => {
                    egui::ComboBox::from_id_salt("noise_class")
                        .selected_text(tr(n.class.label()))
                        .show_ui(ui, |ui| {
                            for c in Class::ALL {
                                ui.dropdown_value(&mut n.class, c, tr(c.label()))
                                    .on_hover_text(c.describe());
                            }
                        });
                    ui.small(n.class.describe());
                }
                Mode::Specify => {
                    ui.label(tr("measured in"));
                    ui.add(
                        egui::DragValue::new(&mut n.floor_bw_hz)
                            .speed(10.0)
                            .range(50.0..=20_000.0)
                            .max_decimals(0)
                            .with_unit(" Hz"),
                    )
                    .on_hover_text(tr("Receiver bandwidth the noise floor was read in: about 2400 Hz for SSB, 500 Hz for CW"));
                }
                Mode::Dataset => {
                    egui::ComboBox::from_id_salt("noise_dataset")
                        .selected_text(tr(n.dataset.label()))
                        .show_ui(ui, |ui| {
                            for d in Dataset::ALL {
                                ui.dropdown_value(&mut n.dataset, d, tr(d.label()));
                            }
                        });
                    if n.dataset == Dataset::Voacap {
                        egui::ComboBox::from_id_salt("noise_voacap_area")
                            .selected_text(tr(n.voacap.label()))
                            .show_ui(ui, |ui| {
                                for a in VoacapArea::ALL {
                                    ui.dropdown_value(&mut n.voacap, a, tr(a.label()))
                                        .on_hover_text(crate::i18n::msg("{0} dBW in 1 Hz at 3 MHz", &[&format_args!("{:.1}", a.dbw_3mhz())]));
                                }
                            });
                    } else if shared.noise_fetch.is_running(&entry.id) {
                        download_progress(ui, "asking…");
                    } else {
                        let have = n.estimate_for(entry.center).is_some();
                        if ui
                            .button(if have { tr("Fetch again") } else { tr("Fetch") })
                            .on_hover_text(crate::i18n::msg("The location's coordinates, rounded to 0.001°, are sent to {0}.", &[&n.dataset.host().unwrap_or("the dataset's server")]))
                            .clicked()
                        {
                            let ctx = ui.ctx().clone();
                            // "Fetch again" asks the server, not the cache.
                            shared.noise_fetch.start_density_with(&entry.id, n.dataset, entry.center, !have, move || {
                                ctx.request_repaint()
                            });
                        }
                    }
                }
                Mode::Annotate => {
                    if ui.button(tr("Open noise map…")).clicked() {
                        open_map = true;
                    }
                    ui.small(crate::i18n::msg("{0} source{1} drawn", &[&n.sources.len(), &if n.sources.len() == 1 { "" } else { "s" }]));
                }
            }
        });
        if n.mode == Mode::Specify {
            ui.horizontal_wrapped(|ui| {
                for (i, (band, _)) in BANDS.iter().enumerate() {
                    ui.label(*band);
                    ui.add(
                        egui::DragValue::new(&mut n.floor_dbm[i])
                            .speed(0.5)
                            .range(-160.0..=-20.0)
                            .max_decimals(1)
                            .with_unit(" dBm"),
                    )
                    .on_hover_text(crate::i18n::msg("Noise floor on {0} with the antenna connected: {1}. S9 is −73 dBm and each S-unit is 6 dB.", &[&band, &noise::s_units(n.floor_dbm[i])]));
                }
            });
        }
        match n.mode {
            Mode::Ignore => {
                crate::i18n::small(ui, "No noise profile here: the propagation models assume rural man-made noise.");
            }
            Mode::Specify => {
                crate::i18n::small(ui, "Enter the floor your receiver shows on each band. It is taken as all the noise at the antenna, so the model adds no atmospheric or galactic noise on top.");
            }
            Mode::Dataset if n.dataset == Dataset::Voacap => {
                ui.small(crate::i18n::msg("VOACAP's own man-made noise for a {0} area: {1} dBW in 1 Hz at 3 MHz, carried to other frequencies along the CCIR Report 258 slope. A table of typical levels, not a measurement of this place; nothing is fetched.", &[&n.voacap.label().to_lowercase(), &format_args!("{:.1}", n.voacap.dbw_3mhz())]));
            }
            Mode::Dataset => match n.estimate_for(entry.center) {
                Some(e) => {
                    ui.small(crate::i18n::msg("{0}: {1} per hectare, between the ITU-R P.372 noise categories by that density. An estimate of how built-up the area is, not a noise measurement.", &[&e.detail, &format_args!("{:.2}", e.per_ha)]));
                }
                None => {
                    crate::i18n::small(ui, "Not fetched yet. Housing units per hectare of the census tract; United States only.");
                }
            },
            Mode::Annotate => {
                crate::i18n::small(ui, "Noise is modelled from the sources drawn on the map and how far each one is, on top of a quiet background.");
            }
            Mode::Defaults => {}
        }
        match n.profile(entry.center) {
            Some(p) => {
                let text = [0usize, 3, 5, 9, 10]
                    .iter()
                    .map(|&i| {
                        let dbm = noise::fa_to_dbm(p.fa[i], 2400.0);
                        format!("{} {dbm:.0} dBm ({})", BANDS[i].0, noise::s_units(dbm))
                    })
                    .collect::<Vec<_>>()
                    .join("  ·  ");
                ui.small(
                    egui::RichText::new(crate::i18n::msg("{0} noise here, in 2.4 kHz: {1}", &[&if p.total { "Total" } else { "Man-made" }, &text]))
                    .color(Color32::from_rgb(140, 200, 140)),
                )
                .on_hover_text(tr("Used by the propagation models when this location is the receiving station. Man-made noise has the atmospheric and galactic noise added to it by the model; a specified floor is used as it is."));
                // The whole spectrum, to hover over and click.
                let id = egui::Id::unique("lib_noise_probe_mhz");
                let mut probe = ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(7.1);
                let width = ui.available_width().min(620.0);
                noise_spectrum_plot(ui, &n, entry.center, &mut probe, Vec2::new(width, 170.0));
                ui.data_mut(|d| d.insert_temp(id, probe));
                if let Some(fa) = n.fa_at(entry.center, probe) {
                    let dbm = noise::fa_to_dbm(fa, 2400.0);
                    ui.small(crate::i18n::msg("At {0} MHz: {1} dBm ({2}) in 2.4 kHz. Hover the plot to read a frequency; click to hold one.", &[&format_args!("{:.2}", probe), &format_args!("{:.0}", dbm), &noise::s_units(dbm)]));
                }
            }
            None if n.mode != Mode::Ignore => {
                crate::i18n::small(ui, "No profile yet: the propagation models assume rural man-made noise.");
            }
            None => {}
        }
        if n != entry.noise {
            if let Some(d) = self.loc_draft.as_mut() {
                d.noise = n;
            }
        }
        if open_map {
            self.open_noise_map(&entry.id, shared.locations);
            if let Some(nm) = self.noise_map.as_mut() {
                nm.map.center = entry.center;
            }
        }
    }

    /// The annotate view: a street map centred on the location on which
    /// noise sources are placed, moved and removed, with the list of
    /// sources and the noise spectrum they add up to beside it. It changes
    /// the page's unsaved state; the page's Save writes it.
    fn noise_map_view(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        use crate::noise::{self, Class, Kind, Source};
        let Some(loc_id) = self.noise_map.as_ref().map(|n| n.loc_id.clone()) else {
            return;
        };
        self.loc_selected = Some(loc_id);
        let Some((_, saved)) = self.ensure_draft(shared) else {
            self.noise_map = None;
            return;
        };
        let (Some(nm), Some(draft)) = (self.noise_map.as_mut(), self.loc_draft.as_mut()) else {
            return;
        };
        let entry = draft.effective(&saved);
        let center = entry.center;
        let mut n = draft.noise.clone();
        let mut close = false;
        let metres = |a: LatLon, b: LatLon| {
            Source {
                kind: Kind::House,
                points: vec![a],
                from_osm: false,
            }
            .distance_m(b)
        };
        let level = |fa: f64| {
            let dbm = noise::fa_to_dbm(fa, 2400.0);
            format!("{dbm:.0} dBm ({})", noise::s_units(dbm))
        };
        let finish_line = |nm: &mut NoiseMap, n: &mut noise::Noise| {
            if let (Some(kind), true) = (nm.tool, nm.line.len() >= 2) {
                n.sources.push(Source {
                    kind,
                    points: std::mem::take(&mut nm.line),
                    from_osm: false,
                });
            }
            nm.line.clear();
        };
        ui.horizontal(|ui| {
            if crate::app::expand_button(ui, self.map_expanded, None) {
                self.map_expanded = !self.map_expanded;
            }
            ui.label(
                egui::RichText::new(crate::i18n::msg("Noise sources around {0}", &[&entry.name]))
                    .strong()
                    .size(16.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(tr("Done"))
                    .on_hover_text(tr("Back to the location's page. Its Save button keeps the changes made here."))
                    .clicked()
                {
                    close = true;
                }
                if n != saved.noise {
                    ui.small(
                        egui::RichText::new(tr("not saved yet: Save on the location's page"))
                            .color(Color32::from_rgb(255, 200, 80)),
                    );
                }
            });
        });
        let typing = ui.memory(|m| m.focused().is_some());
        let (enter, escape, backspace, delete_key) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Delete),
            )
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Add"));
            egui::ComboBox::from_id_salt("noise_add_kind")
                .selected_text(tr(nm.add_kind.label()))
                .height(420.0)
                .show_ui(ui, |ui| {
                    for k in Kind::ALL {
                        ui.dropdown_value(&mut nm.add_kind, k, tr(k.label()));
                    }
                });
            match nm.tool {
                None => {
                    if ui
                        .button(tr("Place on map"))
                        .on_hover_text(if nm.add_kind.is_line() {
                            tr("Click points along the line on the map")
                        } else {
                            tr("Click the map where it is")
                        })
                        .clicked()
                    {
                        nm.tool = Some(nm.add_kind);
                        nm.line.clear();
                        nm.selected = None;
                    }
                }
                Some(kind) => {
                    if kind != nm.add_kind {
                        // Another kind was picked while placing.
                        finish_line(nm, &mut n);
                        nm.tool = Some(nm.add_kind);
                    }
                    if kind.is_line() {
                        if ui
                            .add_enabled(nm.line.len() >= 2, egui::Button::new(tr("Finish line")))
                            .clicked()
                            || (enter && !typing && nm.line.len() >= 2)
                        {
                            finish_line(nm, &mut n);
                        }
                        if ui
                            .add_enabled(!nm.line.is_empty(), egui::Button::new(tr("Undo point")))
                            .on_hover_text(tr("Take back the last point (Backspace)"))
                            .clicked()
                            || (backspace && !typing)
                        {
                            nm.line.pop();
                        }
                    }
                    if ui
                        .button(tr("Stop placing"))
                        .on_hover_text(tr("Esc: drops the line being drawn, or stops placing"))
                        .clicked()
                    {
                        nm.tool = None;
                        nm.line.clear();
                    } else if escape && !typing {
                        if nm.line.is_empty() {
                            nm.tool = None;
                        } else {
                            nm.line.clear();
                        }
                    }
                }
            }
            ui.separator();
            if shared.noise_fetch.is_running(&entry.id) {
                download_progress(ui, "asking OpenStreetMap…");
            } else if ui
                .button(tr("Import from OpenStreetMap"))
                .on_hover_text(tr("Bring in the power lines, substations, transformers, solar arrays and electrified railways OpenStreetMap has within 1.5 km, and buildings within 150 m as houses. A new import replaces the last one; sources you placed stay. The location's coordinates, rounded to 0.001°, are sent to overpass-api.de."))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                shared
                    .noise_fetch
                    .start_sources(&entry.id, center, move || ctx.request_repaint());
            }
            ui.separator();
            ui.label(tr("Background"));
            egui::ComboBox::from_id_salt("noise_background")
                .selected_text(tr(n.background.label()))
                .show_ui(ui, |ui| {
                    for c in Class::ALL {
                        ui.dropdown_value(&mut n.background, c, tr(c.label()))
                            .on_hover_text(c.describe());
                    }
                })
                .response
                .on_hover_text(tr("Noise before any drawn source is added. Leave it on Wilderness when the sources around you are all drawn."));
            if draft.cloud.view.is_some() {
                ui.checkbox(&mut nm.show_lidar, "LiDAR")
                    .on_hover_text(tr("Lay the location's point cloud over the map, to place sources on the buildings and lines it shows"));
            }
            if ui.small_button("−").on_hover_text(tr("Zoom out")).clicked() {
                nm.map.zoom_by(-1.0);
            }
            if ui.small_button("+").on_hover_text(tr("Zoom in")).clicked() {
                nm.map.zoom_by(1.0);
            }
        });
        ui.small(match nm.tool {
            Some(kind) if kind.is_line() => {
                tr("Click along the line. Double-click, click the last point again or press Enter to finish it; Backspace takes back a point; Esc drops the line.")
            }
            Some(_) => tr("Click the map to place one; click again for another. Esc stops placing."),
            None => tr("Click a source to select it; drag one of its points to move it; Delete removes the selected one."),
        });
        notice(ui, &self.loc_notice);

        let full = ui.available_rect_before_wrap();
        let list_w = 400.0f32.min(full.width() * 0.45);
        let list_rect = Rect::from_min_size(full.min, Vec2::new(list_w, full.height()));
        let map_rect = if self.map_expanded {
            full
        } else {
            Rect::from_min_max(Pos2::new(full.left() + list_w + 8.0, full.top()), full.max)
        };
        let f_mhz = nm.probe_mhz;
        let mut remove = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
            if self.map_expanded {
                return;
            }
            // What the sources add up to, whatever mode the page is in.
            let model = noise::Noise {
                mode: noise::Mode::Annotate,
                ..n.clone()
            };
            let total = model.fa_at(center, f_mhz).unwrap_or(0.0);
            egui::ScrollArea::vertical()
                .id_salt("noise_sources")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new(tr("Man-made noise at the location")).strong());
                    crate::i18n::small(ui, "The noise the placed sources and the background add up to, in 2.4 kHz, from 0 to 60 MHz. The propagation models add atmospheric and galactic noise. Hover to read a frequency; click to list the sources at it.");
                    let width = ui.available_width();
                    noise_spectrum_plot(ui, &model, center, &mut nm.probe_mhz, Vec2::new(width, 230.0));
                    let bg = noise::man_made_fa(n.background.c(), f_mhz);
                    ui.small(
                        egui::RichText::new(crate::i18n::msg("At {0} MHz: {1}, {2} dB over the background.", &[&format_args!("{:.2}", f_mhz), &level(total), &format_args!("{:+.0}", total - bg)]))
                        .color(Color32::from_rgb(140, 200, 140)),
                    );
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(
                        egui::RichText::new(crate::i18n::msg("Sources, loudest first at {0} MHz", &[&format_args!("{:.2}", f_mhz)])).strong(),
                    );
                    if n.sources.is_empty() {
                        crate::i18n::small(ui, "No sources yet. Pick a kind above and place it on the map, or import what OpenStreetMap has.");
                    }
                    let mut order: Vec<usize> = (0..n.sources.len()).collect();
                    order.sort_by(|a, b| {
                        n.sources[*b]
                            .fa_db(center, f_mhz)
                            .total_cmp(&n.sources[*a].fa_db(center, f_mhz))
                    });
                    for i in order {
                        let s = &n.sources[i];
                        let fa = s.fa_db(center, f_mhz);
                        ui.horizontal(|ui| {
                            let [r, g, b] = s.kind.color();
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 5.0, Color32::from_rgb(r, g, b));
                            let label = format!(
                                "{}{}",
                                s.kind.label(),
                                if s.from_osm { "  (OSM)" } else { "" }
                            );
                            if ui.selectable_label(nm.selected == Some(i), label).clicked() {
                                nm.selected = if nm.selected == Some(i) { None } else { Some(i) };
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").on_hover_text(tr("Remove this source")).clicked() {
                                    remove = Some(i);
                                }
                            });
                        });
                        // Within 6 dB of the total: one of the sources that set the floor.
                        let loud = fa >= total - 6.0;
                        ui.small(
                            egui::RichText::new(crate::i18n::msg("      {0} m away  ·  {1}", &[&format_args!("{:.0}", s.distance_m(center)), &level(fa)]))
                            .color(if loud {
                                Color32::from_rgb(255, 150, 120)
                            } else {
                                Color32::from_gray(150)
                            }),
                        );
                    }
                    ui.add_space(4.0);
                    crate::i18n::small(ui, "Each kind of source is a typical broad-band spectrum that falls with frequency and distance, not a measurement: real ones differ by tens of dB.");
                });
        });

        // The map. Before it is drawn: what the pointer is over, so a point
        // can be dragged without the map panning under it.
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| map_rect.contains(*p));
        let (pressed, down, double) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.button_double_clicked(egui::PointerButton::Primary),
            )
        });
        let screen_pts = |map: &SlippyMap, s: &Source| -> Vec<Pos2> {
            s.points.iter().map(|q| map.latlon_to_screen(*q, map_rect)).collect()
        };
        // Distance on screen from a point to a source's dot or line.
        let reach = |map: &SlippyMap, s: &Source, at: Pos2| -> f32 {
            let pts = screen_pts(map, s);
            if pts.len() < 2 {
                return (pts[0] - at).length();
            }
            pts.windows(2)
                .map(|w| {
                    let (a, b) = (w[0], w[1]);
                    let ab = b - a;
                    let t = if ab.length_sq() > 0.0 {
                        ((at - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    (a + ab * t - at).length()
                })
                .fold(f32::INFINITY, f32::min)
        };
        let placing = nm.tool.is_some();
        let hovered: Option<usize> = match (pointer, placing) {
            (Some(at), false) => n
                .sources
                .iter()
                .enumerate()
                .map(|(i, s)| (i, reach(&nm.map, s, at)))
                .filter(|(_, d)| *d <= 12.0)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i),
            _ => None,
        };
        // A point of the selected (or else the hovered) source under the pointer.
        let handle: Option<(usize, usize)> = match (pointer, placing) {
            (Some(at), false) => nm.selected.or(hovered).and_then(|si| {
                let s = n.sources.get(si)?;
                screen_pts(&nm.map, s)
                    .iter()
                    .enumerate()
                    .map(|(vi, p)| (vi, (*p - at).length()))
                    .filter(|(_, d)| *d <= 10.0)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(vi, _)| (si, vi))
            }),
            _ => None,
        };
        if !down {
            nm.drag = None;
        } else if pressed && nm.drag.is_none() {
            if let Some(h) = handle {
                nm.drag = Some(h);
                nm.selected = Some(h.0);
            }
        }
        nm.map.drag_pans = nm.drag.is_none() && handle.is_none();
        nm.map.marker = Some(center);
        let picked = nm.map.show(ui, shared.tiles, map_rect);
        if let (Some((si, vi)), Some(at)) = (nm.drag, pointer) {
            if let Some(slot) = n.sources.get_mut(si).and_then(|s| s.points.get_mut(vi)) {
                *slot = nm.map.screen_to_latlon(at, map_rect);
            }
        }
        if nm.show_lidar && draft.cloud.view.is_some() {
            // Shown only: the scan is not moved from here.
            let moving = std::mem::replace(&mut draft.cloud.move_mode, false);
            if draft.cloud.opacity <= 0.0 {
                draft.cloud.opacity = 0.75;
            }
            draft.cloud.draw(ui, &nm.map, map_rect);
            draft.cloud.move_mode = moving;
        }
        let painter = ui.painter_at(map_rect);
        let to_screen = |p: LatLon| nm.map.latlon_to_screen(p, map_rect);
        let glyph_font = egui::FontId::proportional(crate::MIN_FONT_PT);
        let tip = |at: Pos2, text: String| {
            let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::MIN_FONT_PT), Color32::WHITE);
            let mut r = Rect::from_min_size(at + Vec2::new(16.0, 14.0), galley.size() + Vec2::splat(8.0));
            if r.right() > map_rect.right() {
                r = r.translate(Vec2::new(-(r.width() + 32.0), 0.0));
            }
            if r.bottom() > map_rect.bottom() {
                r = r.translate(Vec2::new(0.0, -(r.height() + 28.0)));
            }
            painter.rect_filled(r, 4.0, Color32::from_black_alpha(215));
            painter.galley(r.min + Vec2::splat(4.0), galley, Color32::WHITE);
        };
        for (i, s) in n.sources.iter().enumerate() {
            let [r, g, b] = s.kind.color();
            let color = Color32::from_rgb(r, g, b);
            let pts: Vec<Pos2> = s.points.iter().map(|p| to_screen(*p)).collect();
            let selected = nm.selected == Some(i);
            let lit = selected || hovered == Some(i);
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(
                    pts.clone(),
                    egui::Stroke::new(
                        if lit { 8.0 } else { 5.5 },
                        if lit {
                            Color32::WHITE
                        } else {
                            Color32::from_black_alpha(200)
                        },
                    ),
                ));
                painter.add(egui::Shape::line(
                    pts.clone(),
                    egui::Stroke::new(3.0, color),
                ));
                if lit {
                    // The points that can be dragged.
                    for (vi, p) in pts.iter().enumerate() {
                        let grabbed = handle == Some((i, vi)) || nm.drag == Some((i, vi));
                        painter.circle(
                            *p,
                            if grabbed { 6.5 } else { 4.5 },
                            if grabbed { Color32::from_rgb(90, 170, 255) } else { Color32::WHITE },
                            egui::Stroke::new(1.5, Color32::BLACK),
                        );
                    }
                }
            }
            // A marker on a point source, or at the middle of a line.
            let at = if pts.len() >= 2 {
                let (a, b) = (pts[(pts.len() - 1) / 2], pts[pts.len() / 2]);
                if pts.len().is_multiple_of(2) {
                    a + (b - a) * 0.5
                } else {
                    a
                }
            } else {
                pts[0]
            };
            if !map_rect.expand(12.0).contains(at) {
                continue;
            }
            painter.circle(
                at,
                if lit { 11.0 } else { 9.0 },
                color,
                egui::Stroke::new(
                    if lit { 2.5 } else { 1.0 },
                    if lit {
                        Color32::WHITE
                    } else {
                        Color32::BLACK
                    },
                ),
            );
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                s.kind.glyph(),
                glyph_font.clone(),
                Color32::BLACK,
            );
        }
        // What a click would do, shown at the pointer.
        let blue = Color32::from_rgb(70, 150, 255);
        match (nm.tool, pointer) {
            (Some(kind), at) if kind.is_line() => {
                let pts: Vec<Pos2> = nm.line.iter().map(|p| to_screen(*p)).collect();
                if pts.len() >= 2 {
                    painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(6.0, Color32::from_black_alpha(160))));
                    painter.add(egui::Shape::line(pts.clone(), egui::Stroke::new(3.5, blue)));
                }
                if let (Some(last), Some(at)) = (pts.last(), at) {
                    painter.add(egui::Shape::dashed_line(
                        &[*last, at],
                        egui::Stroke::new(2.5, blue),
                        8.0,
                        5.0,
                    ));
                }
                for (k, p) in pts.iter().enumerate() {
                    let last = k + 1 == pts.len();
                    painter.circle(
                        *p,
                        if last { 6.0 } else { 4.5 },
                        if last { Color32::WHITE } else { blue },
                        egui::Stroke::new(2.0, if last { blue } else { Color32::WHITE }),
                    );
                }
                if let Some(at) = at {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                    painter.circle_stroke(at, 5.0, egui::Stroke::new(2.0, blue));
                    let here = nm.map.screen_to_latlon(at, map_rect);
                    let near_last = pts.last().is_some_and(|l| (*l - at).length() <= 9.0);
                    let text = match nm.line.last() {
                        None => format!(
                            "{}: click to start the line\n{:.0} m from the antenna",
                            kind.label(),
                            metres(here, center)
                        ),
                        Some(_) if near_last && nm.line.len() >= 2 => "Click to finish the line".to_owned(),
                        Some(last) => {
                            let mut along: Vec<LatLon> = nm.line.clone();
                            along.push(here);
                            let length: f64 = along.windows(2).map(|w| metres(w[0], w[1])).sum();
                            let trial = Source {
                                kind,
                                points: along,
                                from_osm: false,
                            };
                            format!(
                                "{}: this stretch {:.0} m, line {:.0} m\nnearest point {:.0} m from the antenna  ·  {} at {:.2} MHz\nclick to add a point, double-click to finish",
                                kind.label(),
                                metres(*last, here),
                                length,
                                trial.distance_m(center),
                                level(trial.fa_db(center, f_mhz)),
                                f_mhz
                            )
                        }
                    };
                    tip(at, text);
                }
            }
            (Some(kind), Some(at)) => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                let [r, g, b] = kind.color();
                painter.circle(
                    at,
                    9.0,
                    Color32::from_rgba_unmultiplied(r, g, b, 170),
                    egui::Stroke::new(2.0, Color32::WHITE),
                );
                painter.text(at, egui::Align2::CENTER_CENTER, kind.glyph(), glyph_font.clone(), Color32::BLACK);
                let trial = Source {
                    kind,
                    points: vec![nm.map.screen_to_latlon(at, map_rect)],
                    from_osm: false,
                };
                tip(
                    at,
                    format!(
                        "{}: click to place\n{:.0} m from the antenna  ·  {} at {:.2} MHz",
                        kind.label(),
                        trial.distance_m(center),
                        level(trial.fa_db(center, f_mhz)),
                        f_mhz
                    ),
                );
            }
            (None, Some(at)) => {
                if let Some(s) = hovered.and_then(|i| n.sources.get(i)) {
                    ui.ctx().set_cursor_icon(if handle.is_some() || nm.drag.is_some() {
                        egui::CursorIcon::Grab
                    } else {
                        egui::CursorIcon::PointingHand
                    });
                    tip(
                        at,
                        format!(
                            "{}{}\n{:.0} m from the antenna  ·  {} at {:.2} MHz\n{}",
                            s.kind.label(),
                            if s.from_osm { " (from OpenStreetMap)" } else { "" },
                            s.distance_m(center),
                            level(s.fa_db(center, f_mhz)),
                            f_mhz,
                            if handle.is_some() || nm.drag.is_some() {
                                "drag to move this point"
                            } else {
                                "click to select"
                            }
                        ),
                    );
                }
            }
            _ => {}
        }
        if let Some(p) = picked {
            match nm.tool {
                Some(kind) if kind.is_line() => {
                    let click = to_screen(p);
                    let on_last = nm
                        .line
                        .last()
                        .is_some_and(|l| (to_screen(*l) - click).length() <= 9.0);
                    if !on_last {
                        nm.line.push(p);
                    }
                    if (on_last || double) && nm.line.len() >= 2 {
                        finish_line(nm, &mut n);
                    }
                }
                Some(kind) => n.sources.push(Source {
                    kind,
                    points: vec![p],
                    from_osm: false,
                }),
                None => nm.selected = hovered,
            }
        }
        if nm.tool.is_none() && !typing && (delete_key || backspace) && nm.drag.is_none() {
            if let Some(i) = nm.selected.filter(|i| *i < n.sources.len()) {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            n.sources.remove(i);
            nm.selected = None;
            nm.drag = None;
        }
        if close {
            // A line still being drawn is kept if it has two points.
            finish_line(nm, &mut n);
        }
        draft.noise = n;
        if close {
            self.noise_map = None;
        }
    }

    /// The location's soil conductivity mode and that mode's choices.
    fn soil_section(&mut self, ui: &mut egui::Ui, shared: &mut Shared, entry: &crate::locations::SavedLocation) {
        use crate::soil::{self, Dataset, Mode, SoilClass};
        let mut s = entry.soil.clone();
        ui.horizontal(|ui| {
            ui.label(tr("Soil conductivity mode"));
            egui::ComboBox::from_id_salt("soil_mode")
                .selected_text(tr(s.mode.label()))
                .show_ui(ui, |ui| {
                    for m in Mode::ALL {
                        ui.dropdown_value(&mut s.mode, m, tr(m.label()));
                    }
                });
            match s.mode {
                Mode::Ignore => {}
                Mode::Defaults => {
                    egui::ComboBox::from_id_salt("soil_class")
                        .selected_text(tr(s.class.label()))
                        .show_ui(ui, |ui| {
                            for c in SoilClass::ALL {
                                let (sigma, eps_r) = c.values();
                                ui.dropdown_value(&mut s.class, c, tr(c.label())).on_hover_text(format!(
                                    "{}: {}",
                                    c.describe(),
                                    soil::ground_label(eps_r, sigma)
                                ));
                            }
                        });
                    ui.small(s.class.describe());
                }
                Mode::Specified => {
                    ui.label("σ");
                    let mut ms = s.sigma * 1000.0;
                    if ui
                        .add(
                            egui::DragValue::new(&mut ms)
                                .speed(0.1)
                                .range(0.001..=10_000.0)
                                .max_decimals(3)
                                .with_unit(" mS/m"),
                        )
                        .on_hover_text(tr("Conductivity. 1 mS/m is 0.001 S/m; sea water is about 5000 mS/m."))
                        .changed()
                    {
                        s.sigma = ms / 1000.0;
                    }
                    ui.label("εr");
                    ui.add(
                        egui::DragValue::new(&mut s.eps_r)
                            .speed(0.1)
                            .range(1.0..=100.0)
                            .max_decimals(1),
                    )
                    .on_hover_text(tr("Relative permittivity (dielectric constant)"));
                }
                Mode::Dataset => {
                    egui::ComboBox::from_id_salt("soil_dataset")
                        .selected_text(tr(s.dataset.label()))
                        .show_ui(ui, |ui| {
                            for d in Dataset::ALL {
                                ui.dropdown_value(&mut s.dataset, d, tr(d.label()));
                            }
                        });
                    match s.dataset {
                        Dataset::ItuP832 => {
                            egui::ComboBox::from_id_salt("soil_p832")
                                .selected_text(soil::P832_VALUES[s.p832.min(soil::P832_VALUES.len() - 1)].0)
                                .show_ui(ui, |ui| {
                                    for (i, (label, _, eps_r)) in soil::P832_VALUES.iter().enumerate() {
                                        ui.dropdown_value(&mut s.p832, i, *label)
                                            .on_hover_text(crate::i18n::msg("paired with εr {0} (ITU-R P.368)", &[&eps_r]));
                                    }
                                });
                            ui.hyperlink_to(tr("open the atlas"), soil::P832_URL);
                        }
                        Dataset::SoilGrids => {
                            if shared.soil_fetch.is_running(&entry.id) {
                                download_progress(ui, "asking SoilGrids…");
                            } else {
                                let have = s.soilgrids_for(entry.center).is_some();
                                if ui
                                    .button(if have { tr("Fetch again") } else { tr("Fetch") })
                                    .on_hover_text(tr("Ask ISRIC SoilGrids for the soil at this location. The location's coordinates, rounded to 0.001°, are sent to rest.isric.org."))
                                    .clicked()
                                {
                                    let ctx = ui.ctx().clone();
                                    shared
                                        .soil_fetch
                                        .start_with(&entry.id, entry.center, !have, move || ctx.request_repaint());
                                }
                            }
                        }
                    }
                }
            }
        });
        // What the choice means, in small print under the row.
        match (s.mode, s.dataset) {
            (Mode::Ignore, _) => {
                crate::i18n::small(ui, "Antennas placed here keep the ground of their own models.");
            }
            (Mode::Dataset, Dataset::ItuP832) => {
                crate::i18n::small(ui, "The ITU-R P.832 atlas is published only as printed maps, so it cannot be looked up automatically: read the conductivity for this location off the atlas and pick it here. The permittivity is the one ITU-R P.368 uses with that conductivity.");
            }
            (Mode::Dataset, Dataset::SoilGrids) => match s.soilgrids_for(entry.center) {
                Some(e) => {
                    ui.small(crate::i18n::msg("SoilGrids, top metre: water content {0} %, clay {1} %, sand {2} %. Estimate, not a measurement: εr from the water content (Topp), σ as ITU-R P.368 pairs with that εr.", &[&format_args!("{:.0}", e.water * 100.0), &format_args!("{:.0}", e.clay_pct), &format_args!("{:.0}", e.sand_pct)]));
                }
                None if s.soilgrids.is_some() => {
                    crate::i18n::small(ui, "The location has moved since SoilGrids was asked: fetch again.");
                }
                None => {
                    crate::i18n::small(ui, "Not fetched yet. SoilGrids has no conductivity layer: the ground is estimated from its soil water content.");
                }
            },
            _ => {}
        }
        if let Some((eps_r, sigma)) = s.ground(entry.center) {
            ui.small(
                egui::RichText::new(crate::i18n::msg("Ground for antennas placed here: {0}", &[&soil::ground_label(eps_r, sigma)]))
                .color(Color32::from_rgb(140, 200, 140)),
            )
            .on_hover_text(tr("Each placement's pattern is re-solved over this ground. Antennas modelled in free space are left as they are."));
        } else if s.mode != Mode::Ignore {
            crate::i18n::small(ui, "No ground yet: antennas placed here keep the ground of their own models.");
        }
        if s != entry.soil {
            if let Some(d) = self.loc_draft.as_mut() {
                d.soil = s;
            }
        }
    }

    /// Terrain horizon per degree of true bearing around location `idx` for an
    /// antenna `height_agl_m` above ground, from its saved profile.
    fn placement_horizon(
        &mut self,
        locations: &LocationStore,
        idx: usize,
        height_agl_m: f64,
    ) -> Option<Vec<f32>> {
        horizon_cached(&mut self.placement_terrain, locations, idx, height_agl_m)
    }
}

/// The location a viewer shows.
struct Viewed<'a> {
    /// The location as it is to be shown.
    entry: &'a locations::SavedLocation,
    /// Its index in the store when its saved terrain profile is for the
    /// shown position.
    saved: Option<usize>,
    /// Index of the location whose kept scan file the 3-D points are read
    /// from.
    scan: Option<usize>,
    /// Terrain analysed for a position that is not saved.
    terrain: Option<&'a crate::terrain::TerrainResult>,
    /// The scan can be moved on the map here.
    editable: bool,
    /// Height of the picture; 0 takes what is left of the space.
    height: f32,
    /// Selected map raytraces, only in the main window.
    rays: Option<&'a mut crate::app::MapRays>,
}

/// A location's view: the map with the point cloud laid over it, or
/// everything in 3-D, with the layers that are ticked.
fn location_viewer(
    ui: &mut egui::Ui,
    ctx: &ViewCtx,
    form: &mut LocForm,
    vs: &mut ViewState,
    renderer: &std::sync::Arc<std::sync::Mutex<crate::cloud3d::Renderer>>,
    viewed: Viewed,
) {
    const COLORS: [(u8, u8, u8); 6] = [
        (90, 220, 255),
        (255, 120, 200),
        (160, 255, 120),
        (255, 170, 60),
        (190, 150, 255),
        (255, 240, 110),
    ];
    let entry = viewed.entry;
    let position = entry.center;
    let radius_m = match &form.cloud.view {
        Some(v) => {
            let (w, h) = v.meta.size_m();
            (w.min(h) * 0.22).clamp(20.0, 2000.0)
        }
        None => 120.0,
    };
    // The terrain horizon: from the saved profile at the default height,
    // or from the analysis made for a point.
    let horizon = match (viewed.saved, viewed.terrain) {
        (Some(idx), _) => horizon_cached(&mut vs.terrain, ctx.locations, idx, entry.antenna_height_m),
        (None, Some(t)) => Some(horizon_by_degree(t)),
        (None, None) => None,
    };
    let has_cloud = form.cloud.view.is_some();
    let dem_dir = dem_dir(ctx.locations);
    let dem_saved = dem_dir.as_ref().is_some_and(|d| crate::dem::saved(d, position));
    ui.horizontal_wrapped(|ui| {
        form.cloud.view_choice(ui, has_cloud && vs.layers.lidar);
    });
    let layers = &mut vs.layers;
    let hidden = &mut vs.hidden;
    let mut marks = Vec::new();
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Show"));
        if viewed.rays.as_ref().is_some_and(|r| r.selected()) {
            ui.checkbox(&mut layers.rays, tr("Rays"));
        }
        if form.cloud.show_3d {
            ui.checkbox(&mut layers.map, tr("Map"))
                .on_hover_text(tr("The street map as the ground of the 3-D view"));
            ui.checkbox(&mut layers.dem, "DEM")
                .on_hover_text(tr("The ground's elevation for a few kilometres around the position, from Mapzen terrain tiles at zoom 14 (10 m data in the United States, about 30 m elsewhere), drawn as a shaded surface. It is downloaded once and kept for every location near here."));
            if layers.dem && !dem_saved {
                if ctx.dem.is_running(position) {
                    download_progress(ui, "downloading the elevation…");
                } else if ctx.dem.failed(position) {
                    ui.small(egui::RichText::new(tr("elevation download failed")).color(Color32::from_rgb(255, 140, 120)));
                    if let (true, Some(dir)) = (ui.small_button(tr("Retry")).clicked(), &dem_dir) {
                        let c = ui.ctx().clone();
                        ctx.dem.start(dir, position, true, move || c.request_repaint());
                    }
                } else {
                    fetch_dem(ctx.locations, ctx.dem, position, ui.ctx());
                }
            }
        }
        ui.checkbox(&mut layers.ring, tr("Azimuth ring"))
            .on_hover_text(tr("A compass ring on the ground around the position"));
        if horizon.is_some() {
            ui.checkbox(&mut layers.terrain, tr("Terrain"))
                .on_hover_text(tr("The terrain horizon around the position from its terrain profile: in 3D a wall on the ring whose top is at the horizon's angle, in 2D a band outside the ring"));
        }
        if !entry.noise.sources.is_empty() {
            ui.checkbox(&mut layers.noise, tr("Noise sources"))
                .on_hover_text(tr("The noise sources drawn on this location's noise map"));
        }
        if has_cloud {
            ui.checkbox(&mut layers.lidar, "LiDAR")
                .on_hover_text(tr("The location's point cloud"));
            if form.cloud.show_3d && layers.lidar {
                ui.checkbox(&mut layers.flat, tr("LiDAR flat on the map"))
                    .on_hover_text(tr("Ignore the heights of the scan's points and lay them directly on the map, so the ring and the sources drawn on the map line up with what the scan shows"));
            }
        }
        // One box per antenna placed here.
        for (k, p) in entry.placements.iter().enumerate() {
            let (r, g, b) = COLORS[k % COLORS.len()];
            let color = Color32::from_rgb(r, g, b);
            let name = placement_label(p, ctx.antennas);
            let mut shown = !hidden.contains(&p.id);
            if ui
                .checkbox(&mut shown, egui::RichText::new(&name).color(color))
                .on_hover_text(tr("This antenna: a mast to its height (3D) and its azimuth pattern, drawn to the ring's scale"))
                .changed()
            {
                if shown {
                    hidden.remove(&p.id);
                } else {
                    hidden.insert(p.id.clone());
                }
            }
            if !shown {
                continue;
            }
            let cut = placement_pattern(p, ctx.antennas, entry.ground()).map(|pat| {
                let (peak, peak_el, _) = pat.peak();
                let el = pat.el_min_deg.max(0).max(peak_el.min(30)) as f64;
                (el, pat.azimuth_cut(el), view::scale_top(peak))
            });
            marks.push(PlacementMark {
                color,
                height_m: p.height_agl_m,
                label: match &cut {
                    Some((el, _, top)) => {
                        format!("{name}  ·  azimuth cut at {el:.0}° elevation, {top:+.0} dBi on the ring")
                    }
                    None => format!("{name}  ·  pattern not solved yet"),
                },
                cut: cut.map(|(_, cut, top)| (cut, top, p.azimuth_deg)),
            });
        }
    });
    let layers = vs.layers;
    let lidar = has_cloud && layers.lidar;
    if lidar && viewed.editable {
        form.cloud.align_rows(ui, Some(position), false);
    }
    let ground = GroundLayers {
        radius_m,
        ring: layers.ring,
        marks: &marks,
        horizon: horizon.as_deref().filter(|_| layers.terrain),
        noise: if layers.noise { &entry.noise.sources } else { &[] },
    };
    let rect = if viewed.height > 0.0 {
        Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), viewed.height))
    } else {
        ui.available_rect_before_wrap()
    };
    if !rect.is_positive() {
        return;
    }
    let bottom_inset = if viewed.rays.is_some() { 22. } else { 0. };
    let rays = viewed.rays.filter(|_| layers.rays);
    if form.cloud.show_3d {
        let saved_scan = viewed.scan.and_then(|i| ctx.locations.point_cloud_scan(i));
        let dem_renderer = std::sync::Arc::clone(&vs.dem_renderer);
        let dem = match (&dem_dir, layers.dem && dem_saved) {
            (Some(dir), true) => vs.dem_for(dir, position),
            _ => None,
        };
        let scene = Scene {
            bottom_inset,
            rays,
            lidar,
            flat: layers.flat,
            map: layers.map.then_some((&mut form.map, ctx.tiles)),
            dem: dem.map(|d| (d, &dem_renderer)),
            ground,
        };
        form.cloud
            .view_3d(ui, rect, renderer, saved_scan, Some(position), scene);
    } else {
        let moving = lidar && viewed.editable && form.cloud.move_mode;
        form.map.drag_pans = !moving;
        form.map.mark_clicks = false;
        form.map.marker = Some(position);
        let painter = ui.painter_at(rect);
        form.map.show_with_layers(ui, ctx.tiles, rect, bottom_inset, false, |ui, map, response| {
            if lidar {
                let was = std::mem::replace(&mut form.cloud.move_mode, moving);
                form.cloud.draw(ui, map, rect);
                form.cloud.move_mode = was;
            }
            if let Some(rays) = rays {
                rays.street(&painter, response, map);
            }
        });
        if ui.rect_contains_pointer(rect) {
            // The map zoomed; do not scroll the page as well.
            ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        }
        let to_screen = |p: LatLon| Some(form.map.latlon_to_screen(p, rect));
        let lift = |bearing: f64, d: f64, _h: f64| to_screen(offset_point(position, bearing, d));
        draw_ground_layers(&painter, rect, &to_screen, &lift, true, &ground);
    }
}

/// Terrain horizon per degree of true bearing around location `idx` for an
/// antenna `height_agl_m` above ground, from its saved profile, which is
/// kept in `cache` between frames.
fn horizon_cached(
    cache: &mut Option<PlacementTerrain>,
    locations: &LocationStore,
    idx: usize,
    height_agl_m: f64,
) -> Option<Vec<f32>> {
    let entry = &locations.items()[idx];
    let Some(file) = entry.terrain_file.clone() else {
        *cache = None;
        return None;
    };
    let key = (
        entry.id.clone(),
        file,
        entry.center.lat.to_bits(),
        entry.center.lon.to_bits(),
    );
    if cache.as_ref().map(|t| &t.key) != Some(&key) {
        *cache = locations.load_terrain(idx).map(|raw| PlacementTerrain {
            key,
            height_agl_m: raw.height_agl_m,
            horizon: horizon_by_degree(&raw),
            raw,
        });
    }
    let t = cache.as_mut()?;
    if (t.height_agl_m - height_agl_m).abs() > 1e-9 {
        t.horizon = horizon_by_degree(&t.raw.at_height(height_agl_m));
        t.height_agl_m = height_agl_m;
    }
    Some(t.horizon.clone())
}

/// The location's man-made noise spectrum from 0 to 60 MHz, in dBm in
/// 2.4 kHz: the total, the background and the loudest sources. Hovering
/// reads a frequency; a click or drag moves `probe` to it.
fn noise_spectrum_plot(
    ui: &mut egui::Ui,
    n: &crate::noise::Noise,
    center: LatLon,
    probe: &mut f64,
    size: Vec2,
) {
    use crate::noise::{self, BANDS, SPECTRUM_MAX_MHZ};
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::from_gray(18));
    let plot = Rect::from_min_max(
        rect.min + Vec2::new(40.0, 16.0),
        rect.max - Vec2::new(30.0, 18.0),
    );
    let dbm = |fa: f64| noise::fa_to_dbm(fa, 2400.0);
    // Sample points: denser at the low end, where the curves are steep.
    let freqs: Vec<f64> = (0..=300)
        .map(|k| {
            let t = k as f64 / 300.0;
            (0.1 + (SPECTRUM_MAX_MHZ - 0.1) * t * (0.35 + 0.65 * t)).min(SPECTRUM_MAX_MHZ)
        })
        .collect();
    let total: Vec<f64> = freqs
        .iter()
        .map(|f| dbm(n.fa_at(center, *f).unwrap_or(f64::NEG_INFINITY)))
        .collect();
    let background: Vec<f64> = freqs
        .iter()
        .map(|f| dbm(noise::man_made_fa(n.background.c(), *f)))
        .collect();
    // The scale leaves out the steep rise below 1 MHz.
    let seen = || freqs.iter().zip(&total).zip(&background).filter(|((f, _), _)| **f >= 1.0);
    let hi = seen().map(|((_, t), _)| *t).fold(f64::NEG_INFINITY, f64::max);
    let lo = seen().map(|((_, t), b)| t.min(*b)).fold(f64::INFINITY, f64::min);
    if !hi.is_finite() || !lo.is_finite() {
        return;
    }
    let (top, bottom) = ((hi / 10.0).ceil() * 10.0 + 10.0, (lo / 10.0).floor() * 10.0);
    let x = |f: f64| plot.left() + (f / SPECTRUM_MAX_MHZ) as f32 * plot.width();
    let y = |v: f64| {
        plot.bottom() - (((v - bottom) / (top - bottom)).clamp(0.0, 1.0)) as f32 * plot.height()
    };
    let small = egui::FontId::proportional(crate::MIN_FONT_PT);
    let grid = egui::Stroke::new(1.0, Color32::from_gray(45));
    let mut v = bottom;
    while v <= top + 0.5 {
        painter.line_segment([Pos2::new(plot.left(), y(v)), Pos2::new(plot.right(), y(v))], grid);
        painter.text(
            Pos2::new(plot.left() - 4.0, y(v)),
            egui::Align2::RIGHT_CENTER,
            format!("{v:.0}"),
            small.clone(),
            Color32::from_gray(150),
        );
        v += 10.0;
    }
    for f in (0..=6).map(|k| k as f64 * 10.0) {
        painter.line_segment([Pos2::new(x(f), plot.top()), Pos2::new(x(f), plot.bottom())], grid);
        painter.text(
            Pos2::new(x(f), plot.bottom() + 3.0),
            egui::Align2::CENTER_TOP,
            if f == 60.0 { "60 MHz".to_owned() } else { format!("{f:.0}") },
            small.clone(),
            Color32::from_gray(150),
        );
    }
    painter.text(
        rect.left_top() + Vec2::new(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        "dBm",
        small.clone(),
        Color32::from_gray(150),
    );
    // The amateur bands, as ticks along the top.
    let mut last_label = f32::NEG_INFINITY;
    for (name, f) in BANDS.iter() {
        painter.line_segment(
            [Pos2::new(x(*f), plot.top()), Pos2::new(x(*f), plot.top() + 5.0)],
            egui::Stroke::new(1.0, Color32::from_gray(120)),
        );
        // The low bands crowd together: a label only where there is room.
        if x(*f) - last_label >= 20.0 {
            last_label = x(*f);
            painter.text(
                Pos2::new(x(*f), plot.top() - 1.0),
                egui::Align2::CENTER_BOTTOM,
                name.trim_end_matches(" m").trim_end_matches('m'),
                egui::FontId::proportional(crate::MIN_FONT_PT),
                Color32::from_gray(130),
            );
        }
    }
    let curve = |values: &[f64], stroke: egui::Stroke| {
        let pts: Vec<Pos2> = freqs.iter().zip(values).map(|(f, v)| Pos2::new(x(*f), y(*v))).collect();
        painter.with_clip_rect(plot).add(egui::Shape::line(pts, stroke));
    };
    // The loudest sources at the probe, each in its kind's colour.
    let mut order: Vec<usize> = (0..n.sources.len()).collect();
    order.sort_by(|a, b| {
        n.sources[*b]
            .fa_db(center, *probe)
            .total_cmp(&n.sources[*a].fa_db(center, *probe))
    });
    if n.mode == noise::Mode::Annotate {
        for i in order.iter().take(8) {
            let s = &n.sources[*i];
            let d = s.distance_m(center).max(3.0);
            let spec = s.kind.spec();
            let values: Vec<f64> = freqs.iter().map(|f| dbm(spec.fa_db(d, *f))).collect();
            let [r, g, b] = s.kind.color();
            curve(&values, egui::Stroke::new(1.0, Color32::from_rgba_unmultiplied(r, g, b, 200)));
        }
        curve(&background, egui::Stroke::new(1.5, Color32::from_gray(140)));
    }
    curve(&total, egui::Stroke::new(2.5, Color32::from_rgb(120, 220, 120)));
    let value_at = |f: f64| dbm(n.fa_at(center, f).unwrap_or(f64::NEG_INFINITY));
    // The probe, and the pointer.
    let gold = Color32::from_rgb(255, 200, 80);
    painter.line_segment(
        [Pos2::new(x(*probe), plot.top()), Pos2::new(x(*probe), plot.bottom())],
        egui::Stroke::new(1.5, gold),
    );
    painter.circle_filled(Pos2::new(x(*probe), y(value_at(*probe))), 3.5, gold);
    let pointer_f = |pos: Pos2| {
        (((pos.x - plot.left()) / plot.width()) as f64 * SPECTRUM_MAX_MHZ).clamp(0.1, SPECTRUM_MAX_MHZ)
    };
    if let Some(pos) = response.interact_pointer_pos().filter(|_| response.clicked() || response.dragged()) {
        *probe = (pointer_f(pos) * 100.0).round() / 100.0;
    }
    if let Some(pos) = response.hover_pos() {
        let f = pointer_f(pos);
        let v = value_at(f);
        painter.line_segment(
            [Pos2::new(x(f), plot.top()), Pos2::new(x(f), plot.bottom())],
            egui::Stroke::new(1.0, Color32::WHITE),
        );
        painter.circle_filled(Pos2::new(x(f), y(v)), 3.5, Color32::WHITE);
        let mut text = format!(
            "{f:.2} MHz: {v:.0} dBm ({})\n{:+.0} dB over the background",
            noise::s_units(v),
            v - dbm(noise::man_made_fa(n.background.c(), f))
        );
        if n.mode == noise::Mode::Annotate {
            let loudest = n
                .sources
                .iter()
                .max_by(|a, b| a.fa_db(center, f).total_cmp(&b.fa_db(center, f)));
            if let Some(s) = loudest {
                text.push_str(&format!(
                    "\nloudest here: {} at {:.0} m",
                    s.kind.label(),
                    s.distance_m(center)
                ));
            }
        }
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(crate::MIN_FONT_PT), Color32::WHITE);
        let mut r = Rect::from_min_size(
            Pos2::new(x(f) + 8.0, plot.top() + 6.0),
            galley.size() + Vec2::splat(8.0),
        );
        if r.right() > rect.right() {
            r = r.translate(Vec2::new(-(r.width() + 16.0), 0.0));
        }
        painter.rect_filled(r, 4.0, Color32::from_black_alpha(220));
        painter.galley(r.min + Vec2::splat(4.0), galley, Color32::WHITE);
    }
}

/// Expand a leading `~` to the home directory.
pub fn expand_home(path: &str) -> PathBuf {
    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(path)
}

/// Candidate rows for the station pickers: (id, name, detail).
pub fn location_candidates(store: &LocationStore) -> Vec<(String, String, String)> {
    store
        .items()
        .iter()
        .map(|l| {
            (
                l.id.clone(),
                l.name.clone(),
                format!(
                    "{}  {}°, {}°  {}",
                    l.locator(),
                    fmt_deg(l.center.lat),
                    fmt_deg(l.center.lon),
                    l.h3_index()
                ),
            )
        })
        .collect()
}

/// Human label of a placement: antenna name, height and bearing.
pub fn placement_label(p: &Placement, antennas: &AntennaStore) -> String {
    let name = antennas
        .find(&p.antenna_id)
        .map(|i| antennas.items()[i].name.clone())
        .unwrap_or_else(|| "missing antenna".into());
    format!(
        "{name} @ {} m, +x axis {:.0}°",
        fmt_deg(p.height_agl_m),
        p.azimuth_deg
    )
}

/// Pattern of a placement's antenna, if solved, over the location's
/// `ground` (εr, σ S/m) when it has one.
pub fn placement_pattern(
    p: &Placement,
    antennas: &AntennaStore,
    ground: Option<(f64, f64)>,
) -> Option<Arc<Pattern>> {
    antennas.pattern_over(antennas.find(&p.antenna_id)?, ground)
}

impl Library {
    /// The open page's unsaved state, if it is location `id`'s.
    fn draft_of(&mut self, id: &str) -> Option<&mut LocForm> {
        self.loc_draft
            .as_mut()
            .filter(|d| d.editing.as_deref() == Some(id))
    }

    /// Take finished noise-dataset lookups: onto the open page when they
    /// are for its location (Save keeps them), else into the store.
    /// Returns one notice per lookup.
    pub fn drain_noise(&mut self, locations: &mut LocationStore, fetch: &crate::noise::NoiseFetch) -> Vec<String> {
        use crate::noise::Fetched;
        let mut notices = Vec::new();
        for (id, result) in fetch.take_finished() {
            let Some(idx) = locations.find_id(&id) else {
                continue;
            };
            let name = locations.items()[idx].name.clone();
            let mut noise = match self.draft_of(&id) {
                Some(d) => d.noise.clone(),
                None => locations.items()[idx].noise.clone(),
            };
            let done = match result {
                Ok(Fetched::Density(e)) => {
                    let text = format!(
                        "{name}: {:.2} dwellings per hectare ({}).",
                        e.per_ha,
                        e.dataset.label()
                    );
                    noise.estimate = Some(e);
                    text
                }
                Ok(Fetched::Sources(found)) => {
                    // A new import takes the place of the last one; sources
                    // drawn by hand stay.
                    noise.sources.retain(|s| !s.from_osm);
                    let text = format!(
                        "{name}: {} noise sources found in OpenStreetMap.",
                        found.len()
                    );
                    noise.sources.extend(found);
                    text
                }
                Err(e) => {
                    notices.push(format!("{name}: {e}"));
                    continue;
                }
            };
            notices.push(match self.draft_of(&id) {
                Some(d) => {
                    d.noise = noise;
                    format!("{done} Save to keep it.")
                }
                None => match locations.set_noise(idx, noise) {
                    Ok(()) => done,
                    Err(e) => format!("{name}: the noise setting could not be saved: {e}"),
                },
            });
        }
        notices
    }

    /// Take finished SoilGrids lookups, as [`Self::drain_noise`] does.
    pub fn drain_soil(&mut self, locations: &mut LocationStore, fetch: &crate::soil::SoilFetch) -> Vec<String> {
        let mut notices = Vec::new();
        for (id, result) in fetch.take_finished() {
            let Some(idx) = locations.find_id(&id) else {
                continue;
            };
            let name = locations.items()[idx].name.clone();
            match result {
                Ok(est) => {
                    let label = crate::soil::ground_label(est.eps_r, est.sigma);
                    notices.push(match self.draft_of(&id) {
                        Some(d) => {
                            d.soil.soilgrids = Some(est);
                            format!("{name}: SoilGrids estimate {label}. Save to keep it.")
                        }
                        None => {
                            let mut soil = locations.items()[idx].soil.clone();
                            soil.soilgrids = Some(est);
                            match locations.set_soil(idx, soil) {
                                Ok(()) => format!("{name}: SoilGrids estimate {label}."),
                                Err(e) => format!("{name}: SoilGrids estimate could not be saved: {e}"),
                            }
                        }
                    });
                }
                Err(e) => notices.push(format!("{name}: {e}")),
            }
        }
        notices
    }
}

// ------------------------------------------------------- ionosphere models

/// The new-config form, or the editor of a saved config.
struct IonoForm {
    /// The saved config being edited (its id); None for a new one.
    editing: Option<String>,
    name: String,
    /// Chosen in a new config; fixed in a saved one.
    model: Option<ModelType>,
    values: ionoconfig::Values,
    focus_name: bool,
    /// Words that narrow the option list.
    filter: String,
    archive: ionoconfig::archive::Picker,
}

impl IonoForm {
    fn blank(model: Option<ModelType>) -> Self {
        Self {
            editing: None,
            name: String::new(),
            model,
            values: model.map(ModelType::defaults).unwrap_or_default(),
            focus_name: true,
            filter: String::new(),
            archive: Default::default(),
        }
    }

    fn edit(c: &ionoconfig::IonoConfig) -> Self {
        Self {
            editing: Some(c.id.clone()),
            name: c.name.clone(),
            model: Some(c.model),
            values: c.values.clone(),
            focus_name: false,
            filter: String::new(),
            archive: Default::default(),
        }
    }
}

const HINT_GRAY: Color32 = Color32::from_gray(160);
const CHANGED: Color32 = Color32::from_rgb(255, 200, 80);

/// The same feed publication supplies both this preview and the Save action.
fn wam_capture_panel(
    ui: &mut egui::Ui,
    saved: Option<&ionoconfig::IonoConfig>,
    latest: Option<&crate::wamipe::WamIpe>,
    feed: &crate::realtime::Feed<crate::wamipe::WamIpe>,
) {
    let stamp = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%d %H:%M UTC").to_string();
    let times = |ui: &mut egui::Ui, init, valid, profile: Option<chrono::DateTime<chrono::Utc>>| {
        egui::Grid::new(ui.scope_id().with("wam_times")).num_columns(2).spacing([22., 5.]).show(ui, |ui| {
            ui.label(tr("Init time"));
            ui.monospace(stamp(init));
            ui.end_row();
            ui.label(tr("Valid time"));
            ui.monospace(stamp(valid));
            ui.end_row();
            if let Some(t) = profile.filter(|&t| t != valid) {
                ui.label(tr("Density valid time"));
                ui.monospace(stamp(t));
                ui.end_row();
            }
        });
    };
    ui.add_space(8.);
    if let Some(c) = saved {
        if let Some(w) = &c.capture {
            ui.strong(crate::i18n::msg("Saved capture · {0} · {1}", &[&w.source, &w.density.label]));
            ui.push_id("capture", |ui| times(ui, w.init, w.valid, Some(w.density.valid)));
            crate::i18n::small(ui, "Renaming or duplicating keeps this snapshot. Use Add new to capture a later nowcast.");
        } else {
            ui.colored_label(CHANGED, tr("The capture file is missing or unreadable. Restore it from backup or add a new capture."));
        }
        ui.add_space(6.);
        ui.separator();
    }
    ui.strong(tr("Latest downloaded nowcast"));
    if let Some(w) = latest {
        ui.small(format!("{} · {}", w.source, w.now_label));
        if let Some(valid) = w.now.valid {
            let density = w.profiles.as_ref().and_then(|p| p.density.as_ref());
            times(ui, w.now_cycle, valid, density.map(|d| d.valid));
        }
        if let Err(why) = Capture::check(w) {
            ui.colored_label(CHANGED, why);
            if let Some(note) = w.profiles.as_ref().and_then(|p| p.notes.first()) {
                ui.small(note);
            }
        } else if saved.is_none() {
            ui.colored_label(Color32::from_rgb(140, 200, 140), tr("Ready to save · 8 raster layers and the full 3D electron density grid"));
            crate::i18n::small(ui, "Use this capture in maps, slices, raytraces and benchmarks.");
        }
    } else {
        ui.label(tr("Waiting for the app to download a WAM-IPE nowcast…"));
    }
    let (_, error, fetching) = feed.status();
    if let Some(error) = error {
        ui.colored_label(CHANGED, error);
        if !fetching && ui.button(tr("Retry download")).clicked() {
            feed.retry();
        }
    }
}

/// Return true to save the current form (if necessary) and run its settings.
fn sami3_controls(
    ui: &mut egui::Ui,
    store: &IonoConfigStore,
    form: &IonoForm,
    saved: Option<&ionoconfig::IonoConfig>,
    dirty: bool,
) -> bool {
    let runs = &store.runs;
    let last = saved.and_then(|c| c.sami3.as_ref());
    let mut generate = false;
    ui.horizontal_wrapped(|ui| {
        if let Some(id) = runs.active_id() {
            if form.editing.as_deref() == Some(id) {
                let (pct, cancelling) = runs.progress().unwrap();
                let stage = match pct {
                    _ if cancelling => "Cancelling…".to_owned(),
                    0 => "Initializing SAMI3…".to_owned(),
                    95.. => "Sampling profiles…".to_owned(),
                    _ => format!("Simulating · {pct}%"),
                };
                ui.add(
                    egui::ProgressBar::new(pct as f32 / 100.)
                        .desired_width(180.)
                        .text(stage),
                );
                if ui
                    .add_enabled(!cancelling, egui::Button::new(tr("Cancel run")))
                    .clicked()
                {
                    runs.cancel();
                }
            } else if let Some(i) = store.find_id(id) {
                ui.small(crate::i18n::msg("SAMI3 is running for “{0}”.", &[&store.items()[i].name]));
            }
        } else {
            let label = if last.is_some() {
                "Regenerate model"
            } else {
                "Generate model"
            };
            generate = ui
                .add_enabled(!form.name.trim().is_empty(), egui::Button::new(tr(label)))
                .on_disabled_hover_text(tr("Give the config a name first."))
                .on_hover_text(
                    tr("Run locally in the background. You can leave the Library while it runs."),
                )
                .clicked();
            if dirty {
                ui.small(tr("Generating saves these settings."));
            }
        }
        match last {
            Some(s) => {
                ui.small(crate::i18n::msg("Last successful run · {0} UTC", &[&s.completed_at.format("%Y-%m-%d %H:%M:%S")]));
                ui.small(crate::i18n::msg("Model time · {0} UTC", &[&s.valid_at.format("%Y-%m-%d %H:%M:%S")]));
                if let Some(source) = &s.wam_initial {
                    ui.small(format!("{} · WAM-IPE {source}", tr("Initial density")));
                }
                ui.small(s.sampling_note());
            }
            None => {
                ui.small(tr("No successful run yet."));
            }
        }
    });
    if let Some(msg) = form.editing.as_ref().and_then(|id| runs.messages.get(id)) {
        ui.colored_label(CHANGED, msg);
    }
    if let Some(previous) = last.filter(|_| saved.is_some_and(|c| !c.ready())) {
        let message = if previous.values["initial"].as_key() == "reference"
            && form.values["initial"].as_key() == "iri"
        {
            "The last run started from a uniform profile. Regenerate to use IRI-2026 initial density."
        } else {
            "The saved settings have changed. Regenerate to show these layers."
        };
        ui.colored_label(CHANGED, message);
    }
    let ready = saved.is_some_and(|c| c.ready());
    let status = if ready {
        "Available"
    } else {
        "After generation"
    };
    let color = if ready {
        Color32::from_rgb(140, 200, 140)
    } else {
        HINT_GRAY
    };
    ui.small(egui::RichText::new(crate::i18n::msg("{0} in Raster layers and Slice layers · foF2, NmF2, hmF2, TEC, foE, hmE, foF1, hmF1, density at 300 km and E/F bands.", &[&status])).color(color));
    generate
}

/// One option of a model: its control, the documentation's name for it, a
/// way back to the default, and its hint underneath.
fn iono_option_row(ui: &mut egui::Ui, model: ModelType, opt: &ionoconfig::Opt,
    values: &mut ionoconfig::Values, indices: Option<&crate::realtime::Indices>, feeds: &ionoconfig::peaks::Feeds) {
    use ionoconfig::{Kind, Val};
    let used = ionoconfig::applies(model, opt, values);
    if opt.sub && !used {
        return;
    }
    let mut val = values.get(opt.key).cloned().unwrap_or_else(|| opt.default.clone());
    let before = val.clone();
    let indent = if opt.sub { 24.0 } else { 0.0 };
    // The same weight as a tick box's own label.
    let label_color = ui.visuals().widgets.inactive.text_color();
    ui.add_enabled_ui(used, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(indent);
            match (&opt.kind, &mut val) {
                (Kind::Driver(_), Val::Source(_)) | (Kind::Peak(_), Val::Grid(_)) => {
                    ui.label(egui::RichText::new(tr(opt.label)).color(label_color));
                }
                (Kind::Toggle, Val::Toggle(b)) => {
                    ui.checkbox(b, tr(opt.label));
                }
                (Kind::Choice(choices), Val::Choice(k)) => {
                    ui.label(egui::RichText::new(tr(opt.label)).color(label_color));
                    let shown = tr(opt.choice_label(k).unwrap_or("?"));
                    egui::ComboBox::from_id_salt(("iono_opt", model.key(), opt.key))
                        .selected_text(shown)
                        .width(250.0)
                        .show_ui(ui, |ui| {
                            for (ck, cl) in choices {
                                let cl = tr(cl);
                                let mark = if Val::Choice((*ck).to_owned()) == opt.default {
                                    format!("{cl}  ({})", tr("default"))
                                } else {
                                    cl.to_owned()
                                };
                                ui.dropdown_value(k, (*ck).to_owned(), mark);
                            }
                        });
                }
                (Kind::Number { min, max, step, decimals, unit }, Val::Number(x)) => {
                    ui.label(egui::RichText::new(tr(opt.label)).color(label_color));
                    let drag = egui::DragValue::new(x)
                        .speed(*step)
                        .range(*min..=*max)
                        .fixed_decimals(*decimals);
                    ui.add(drag.with_unit(unit));
                }
                (Kind::Text { empty }, Val::Text(t)) => {
                    ui.label(egui::RichText::new(tr(opt.label)).color(label_color));
                    ui.add(egui::TextEdit::singleline(t).hint_text(*empty).desired_width(330.0));
                }
                _ => {}
            }
            if val != opt.default {
                ui.small(egui::RichText::new(tr("changed")).color(CHANGED));
                if ui
                    .small_button(tr("default"))
                    .on_hover_text(crate::i18n::msg("Back to the default: {0}", &[&opt.show(&opt.default)]))
                    .clicked()
                {
                    val = opt.default.clone();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small(egui::RichText::new(opt.doc).monospace().color(Color32::from_gray(125)))
                    .on_hover_text(tr("What the model's own documentation calls this option"));
            });
        });
    });
    egui::Frame::new()
        .inner_margin(egui::Margin { left: (indent as i8) + 22, right: 0, top: 0, bottom: 5 })
        .show(ui, |ui| {
            if let (Kind::Driver(field), Val::Source(source)) = (&opt.kind, &mut val) {
                ui.add_enabled_ui(used, |ui| {
                    ionoconfig::live::control(ui, model, *field, source, indices);
                });
            } else if let (Kind::Peak(peak), Val::Grid(saved)) = (&opt.kind, &mut val) {
                if used {
                    if let Some(Val::Choice(dataset)) = values.get(opt.when[0].0) {
                        ionoconfig::peaks::control(ui, *peak, dataset, saved, feeds);
                    }
                }
                ui.small(tr(opt.hint));
            } else {
                ui.label(egui::RichText::new(tr(opt.hint)).small().color(HINT_GRAY));
            }
            if !used {
                if let Some(why) = ionoconfig::unmet(model, opt, values) {
                    ui.label(
                        egui::RichText::new(crate::i18n::msg("Not used now: it applies only while {0}.", &[&why]))
                            .small()
                            .italics()
                            .color(Color32::from_gray(130)),
                    );
                }
            }
        });
    if val != before {
        // A captured grid only applies to the selected publication.
        if matches!(&opt.kind, Kind::Choice(_)) {
            for child in model.options().iter().filter(|c| matches!(c.kind, Kind::Peak(_)) && c.when[0].0 == opt.key) {
                values.insert(child.key.into(), Val::Grid(None));
            }
        }
        values.insert(opt.key.to_owned(), val);
    }
}

/// Whether an option matches every word of the search box.
fn iono_option_matches(opt: &ionoconfig::Opt, tokens: &[String]) -> bool {
    if tokens.is_empty() {
        return true;
    }
    let mut hay = format!("{} {} {} {}", opt.group, opt.label, opt.doc, opt.hint).to_lowercase();
    for label in [opt.group, opt.label, opt.hint] {
        hay.push(' ');
        hay.push_str(&crate::i18n::logical(label).to_lowercase());
    }
    if let ionoconfig::Kind::Choice(c) = &opt.kind {
        for (_, l) in c {
            hay.push(' ');
            hay.push_str(&l.to_lowercase());
            hay.push(' ');
            hay.push_str(&crate::i18n::logical(l).to_lowercase());
        }
    }
    tokens.iter().all(|t| hay.contains(t.as_str()))
}

impl Library {
    /// Open the Library on a new ionosphere model config, with the type
    /// already picked when one is given.
    pub fn open_iono_new(&mut self, model: Option<ModelType>) {
        self.open = true;
        self.tab = Tab::IonoModels;
        self.iono_selected = None;
        self.iono_form = Some(IonoForm::blank(model));
        self.iono_notice = None;
    }

    /// Open the Library on a saved ionosphere model config.
    pub fn open_iono(&mut self, id: &str) {
        self.open = true;
        self.tab = Tab::IonoModels;
        self.iono_selected = Some(id.to_owned());
        self.iono_notice = None;
    }

    fn iono_tab(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        shared.iono.downloads.progress(ui);
        if let Some(result) = shared.iono.downloads.result.take() {
            match result {
                Ok(id) => {
                    if let Some(i) = shared.iono.find_id(&id) {
                        let c = &shared.iono.items()[i];
                        if self.iono_form.as_ref().is_some_and(|f| f.editing.is_none() && f.name.trim() == c.name && f.model == Some(c.model)) {
                            self.iono_selected = Some(id);
                            self.iono_form = Some(IonoForm::edit(c));
                        }
                        self.iono_notice = Some(format!("Saved {} for offline use.", c.name));
                    }
                }
                Err(e) => self.iono_notice = Some(e),
            }
        }
        let avail = ui.available_size();
        let list_w = 260.0f32.min(avail.x * 0.4);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(list_w);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(tr("Model configs")).strong());
                    let adding = self.iono_form.as_ref().is_some_and(|f| f.editing.is_none());
                    if ui
                        .add_enabled(!adding, egui::Button::new(tr("Add new")))
                        .on_hover_text(tr("Name it, pick the model type, set the options, then save"))
                        .clicked()
                    {
                        self.iono_selected = None;
                        self.iono_form = Some(IonoForm::blank(None));
                        self.iono_notice = None;
                    }
                });
                ui.add_space(4.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.iono_query)
                        .hint_text(tr("search configs"))
                        .desired_width(list_w - 8.0),
                );
                let matches = shared.iono.search(&self.iono_query);
                if shared.iono.is_empty() {
                    ui.small(tr("No ionosphere model configs yet."));
                } else if matches.is_empty() {
                    ui.small(tr("No match."));
                }
                egui::ScrollArea::vertical()
                    .id_salt("lib_iono")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for i in matches {
                            let c = &shared.iono.items()[i];
                            let selected = self.iono_selected.as_deref() == Some(c.id.as_str());
                            let resp = ui.add(egui::Button::selectable(selected, &c.name).truncate()).on_hover_text(&c.name);
                            let n = c.changed();
                            let detail = match n {
                                _ if matches!(c.model, ModelType::Archive(_) | ModelType::WamCapture) => c.model.label().to_owned(),
                                0 => format!("{}  · all defaults", c.model.label()),
                                1 => format!("{}  · 1 option changed", c.model.label()),
                                n => format!("{}  · {n} options changed", c.model.label()),
                            };
                            ui.small(egui::RichText::new(detail).color(Color32::from_gray(150)));
                            if matches!(c.model, ModelType::Archive(_)) {
                                if let Some(t) = c.snapshot_time() {
                                    ui.small(crate::i18n::msg("Valid {0} UTC", &[&t.format("%Y-%m-%d %H:%M")]));
                                } else { ui.colored_label(CHANGED, tr("Archive unavailable")); }
                            } else if c.model == ModelType::WamCapture {
                                if let Some(w) = &c.capture {
                                    ui.small(crate::i18n::msg("Valid {0} UTC", &[&w.valid.format("%Y-%m-%d %H:%M")]));
                                } else {
                                    ui.colored_label(CHANGED, tr("Capture unavailable"));
                                }
                            } else if c.model == ModelType::Sami3 {
                                let status = if shared.iono.runs.active_id() == Some(&c.id) {
                                    "Generating…".to_owned()
                                } else if let Some(s) = c.sami3.as_ref().filter(|_| c.ready()) {
                                    format!("Last run · {} UTC", s.completed_at.format("%d %b %H:%M"))
                                } else if c.sami3.is_some() {
                                    "Regenerate after changes".to_owned()
                                } else {
                                    "No run yet".to_owned()
                                };
                                ui.small(status);
                            }
                            if resp.clicked() {
                                self.iono_selected = Some(c.id.clone());
                                self.iono_notice = None;
                            }
                        }
                    });
            });
            ui.separator();
            ui.vertical(|ui| {
                self.iono_detail(ui, shared);
            });
        });
    }

    /// The new-config form or the selected config's editor: name, type,
    /// and the options of that type with their hints.
    fn iono_detail(&mut self, ui: &mut egui::Ui, shared: &mut Shared) {
        // The selected config's editor, opened when another was showing.
        if let Some(id) = self.iono_selected.clone() {
            let showing = self.iono_form.as_ref().and_then(|f| f.editing.as_deref()) == Some(id.as_str());
            if !showing {
                match shared.iono.find_id(&id) {
                    Some(i) => self.iono_form = Some(IonoForm::edit(&shared.iono.items()[i])),
                    None => {
                        self.iono_selected = None;
                        self.iono_form = None;
                    }
                }
            }
        }
        let Some(form) = &mut self.iono_form else {
            ui.small(tr("Select a config, or add a new one."));
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Add a model, capture a nowcast or download GIS, WAM-IPE or ICON SAMI3 data. \
                     Saved models appear under their config name in Raster layers and Slice layers. \
                     For SAMI3, use Generate model to run the simulation first.",
                )
                .small()
                .color(HINT_GRAY),
            );
            notice(ui, &self.iono_notice);
            return;
        };
        let saved = form
            .editing
            .as_deref()
            .and_then(|id| shared.iono.find_id(id))
            .map(|i| shared.iono.items()[i].clone());
        let dirty = match &saved {
            Some(c) => c.name != form.name.trim() || c.values != form.values,
            None => true,
        };
        let running = saved.as_ref().is_some_and(|c| shared.iono.runs.active_id() == Some(&c.id));
        // Opening directly into the Library bypasses the main map's feed setup.
        let latest = if form.model == Some(ModelType::WamCapture) {
            shared.wam.set_enabled(true);
            shared.wam.data()
        } else {
            None
        };
        let capturing = saved.is_none() && form.model == Some(ModelType::WamCapture);
        let waiting = capturing && !latest.as_deref().is_some_and(|w| Capture::check(w).is_ok());
        let downloading = saved.is_none() && matches!(form.model, Some(ModelType::Archive(_)));
        let can_save = !downloading && !waiting && !running && dirty && !form.name.trim().is_empty() && form.model.is_some();
        let mut generate = false;
        let (mut save, mut cancel, mut delete, mut duplicate, mut revert) =
            (false, false, false, false, false);
        ui.horizontal(|ui| {
            let title = match &saved {
                Some(c) => c.name.clone(),
                None => "New ionosphere model config".to_owned(),
            };
            ui.label(egui::RichText::new(title).strong().size(16.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if saved.is_some() {
                    delete = ui.add_enabled(!running, egui::Button::new(tr("Delete")))
                        .on_disabled_hover_text(tr("Cancel the running simulation first."))
                        .on_hover_text(tr("Delete this config")).clicked();
                    duplicate = ui
                        .add_enabled(!dirty, egui::Button::new(tr("Duplicate")))
                        .on_hover_text(tr("Make a copy to change: the way to get a variant of the same model type"))
                        .on_disabled_hover_text(tr("Save or revert the changes first"))
                        .clicked();
                    revert = ui
                        .add_enabled(dirty, egui::Button::new(tr("Revert")))
                        .on_hover_text(tr("Drop the unsaved changes"))
                        .clicked();
                } else {
                    cancel = ui.button(tr("Cancel")).clicked();
                }
                save = ui
                    .add_enabled(can_save, egui::Button::new(tr("Save")))
                    .on_hover_text(if capturing { tr("Save the displayed nowcast for offline reuse") } else { tr("Save this configuration") })
                    .on_disabled_hover_text(if downloading {
                        tr("Download a grid to save this config")
                    } else if running {
                        tr("Wait for generation or cancel it first")
                    } else if waiting {
                        tr("Wait for the matching nowcast maps and density profile")
                    } else if form.model.is_none() {
                        tr("Pick the model type first")
                    } else if form.name.trim().is_empty() {
                        tr("Give the config a name first")
                    } else {
                        tr("Nothing has changed")
                    })
                    .clicked();
                if dirty && saved.is_some() {
                    ui.small(egui::RichText::new(tr("unsaved changes")).color(CHANGED));
                }
            });
        });
        ui.add_space(2.0);
        egui::Grid::new("iono_head").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Name"));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut form.name)
                    .hint_text(tr("a name for this config"))
                    .desired_width(320.0),
            );
            if std::mem::take(&mut form.focus_name) {
                resp.request_focus();
            }
            ui.end_row();
            ui.label(tr("Type"));
            ui.horizontal(|ui| {
                if saved.is_some() {
                    let m = form.model.expect("a saved config has a type");
                    ui.label(egui::RichText::new(tr(m.label())).strong())
                        .on_hover_text(m.full_name());
                    ui.small(
                        egui::RichText::new(tr("fixed: a saved config keeps its type. Add a new config for another model."))
                            .color(HINT_GRAY),
                    );
                } else {
                    let before = form.model;
                    egui::ComboBox::from_id_salt("iono_type")
                        .selected_text(form.model.map_or("choose the model type", ModelType::label))
                        .width(242.0)
                        .show_ui(ui, |ui| {
                            for m in ModelType::ALL {
                                ui.dropdown_value(&mut form.model, Some(m), tr(m.label()))
                                    .on_hover_text(m.full_name());
                            }
                        });
                    if form.model != before {
                        // Another model, another set of options.
                        form.archive = Default::default();
                        form.values = form.model.map(ModelType::defaults).unwrap_or_default();
                        form.filter.clear();
                    }
                    ui.small(egui::RichText::new(tr("cannot be changed once the config is saved")).color(HINT_GRAY));
                }
            });
            ui.end_row();
        });
        notice(ui, &self.iono_notice);
        if let Some(ModelType::Archive(source)) = form.model {
            ui.add_space(6.);
            egui::ScrollArea::vertical().id_salt("archive_grid").show(ui, |ui| {
                ui.set_max_width(720.);
                form.archive.show(ui, shared.iono, source, &form.name, saved.as_ref());
            });
        } else if form.model == Some(ModelType::WamCapture) {
            let model = ModelType::WamCapture;
            ui.add_space(6.);
            egui::ScrollArea::vertical().id_salt("wam_capture").show(ui, |ui| {
                ui.set_max_width(720.);
                ui.label(tr(model.about()));
                ui.small(model.sources());
                wam_capture_panel(ui, saved.as_ref(), latest.as_deref(), shared.wam);
            });
        } else if let Some(model) = form.model {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(model.full_name()).strong());
            ui.label(egui::RichText::new(model.about()).small().color(HINT_GRAY));
            ui.label(egui::RichText::new(model.sources()).small().color(Color32::from_gray(130)));
            match crate::ionomodel::unavailable(model) {
                None if model == ModelType::Sami3 => {
                    generate = sami3_controls(ui, shared.iono, form, saved.as_ref(), dirty);
                }
                Some(why) => {
                    ui.label(egui::RichText::new(why).small().color(CHANGED));
                }
                None => {
                    let maps: Vec<String> = crate::ionomodel::outputs(model, &form.values)
                        .into_iter()
                        .map(|o| o.label)
                        .collect();
                    let shown = if form.name.trim().is_empty() { "the config's name" } else { form.name.trim() };
                    ui.label(
                        egui::RichText::new(format!(
                            "Once saved, gives {} maps in the raster layer picker and the slice, listed as \"{shown} ({})\": {}.",
                            maps.len(),
                            model.label(),
                            maps.join(", ")
                        ))
                        .small()
                        .color(Color32::from_rgb(140, 200, 140)),
                    );
                }
            }
            if model == ModelType::Iri2026 {
                let jf = ionoconfig::iri_switches(&form.values);
                let off: Vec<usize> = (1..=50).filter(|n| !jf[n - 1]).collect();
                let standard = ionoconfig::IRI_STANDARD_FALSE;
                let differs: Vec<String> = (1..=50)
                    .filter(|n| off.contains(n) != standard.contains(n))
                    .map(|n| format!("JF({n})"))
                    .collect();
                let list = off.iter().map(usize::to_string).collect::<Vec<_>>().join(", ");
                ui.label(
                    egui::RichText::new(if differs.is_empty() {
                        crate::i18n::msg("Switches set false: JF({0}), all others true. This is the IRI-2026 standard set.", &[&list])
                    } else {
                        crate::i18n::msg("Switches set false: JF({0}), all others true. Differs from the IRI-2026 standard in {1}.", &[&list, &differs.join(", ")])
                    })
                    .small()
                    .color(if differs.is_empty() { HINT_GRAY } else { CHANGED }),
                )
                .on_hover_text(tr("The IRI authors ask that results made with other than the standard switches say so."));
            }
            ui.add_space(4.0);
            // Keep legacy database preferences on disk, but the native solvers
            // read their indices from the app's feeds.
            let opts: Vec<_> = model.options().iter()
                .filter(|o| !matches!(o.key, "indices_files" | "db_update" | "data_dir"))
                .collect();
            let n_changed = opts.iter().filter(|o| form.values.get(o.key).is_some_and(|v| *v != o.default)).count();
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(tr("Options")).strong());
                // Value fields count too, as they do among the changed ones.
                ui.small(match n_changed {
                    0 => crate::i18n::msg("{0} in all, every one at its default", &[&opts.len()]),
                    n => crate::i18n::msg("{0} in all, {1} changed from the default", &[&opts.len(), &n]),
                });
                if ui
                    .add_enabled(n_changed > 0, egui::Button::new(tr("Reset all to defaults")).small())
                    .clicked()
                {
                    form.values = model.defaults();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut form.filter)
                        .hint_text(tr("search options"))
                        .desired_width(180.0),
                );
            });
            ui.separator();
            let tokens: Vec<String> = form.filter.split_whitespace().map(str::to_lowercase).collect();
            let mut groups: Vec<(&str, Vec<&ionoconfig::Opt>)> = Vec::new();
            for o in opts {
                // A value field shows with the option it belongs to.
                let hit = iono_option_matches(o, &tokens)
                    || (o.sub && o.when.last().and_then(|(k, _)| model.option(k)).is_some_and(|p| iono_option_matches(p, &tokens)));
                if !hit {
                    continue;
                }
                match groups.last_mut() {
                    Some((g, list)) if *g == o.group => list.push(o),
                    _ => groups.push((o.group, vec![o])),
                }
            }
            egui::ScrollArea::vertical()
                .id_salt("iono_options")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width().min(860.0));
                    if groups.is_empty() {
                        ui.small(tr("No option matches."));
                    }
                    for (name, list) in groups {
                        let mut header =
                            egui::CollapsingHeader::new(egui::RichText::new(tr(name)).strong())
                        .id_salt(("iono_group", model.key(), name))
                        .default_open(true);
                        if !tokens.is_empty() {
                            header = header.open(Some(true));
                        }
                        header.show(ui, |ui| {
                            for o in list {
                                iono_option_row(ui, model, o, &mut form.values, shared.indices.as_deref(), &shared.peaks);
                            }
                        });
                    }
                });
        } else {
            ui.add_space(6.0);
            ui.small(tr("Pick the model type to see its options."));
        }

        // Apply what was clicked, now that the form is no longer borrowed.
        if save || generate {
            let (name, values) = (form.name.clone(), form.values.clone());
            let result = match (&saved, form.model) {
                (Some(c), _) => {
                    let idx = shared.iono.find_id(&c.id).expect("found above");
                    if dirty { shared.iono.update(idx, &name, &values) } else { Ok(idx) }
                }
                (None, Some(ModelType::WamCapture)) => {
                    let Some(w) = latest.as_deref() else { return };
                    shared.iono.create_capture(&name, w)
                }
                (None, Some(model)) => shared.iono.create(&name, model, &values),
                (None, None) => return,
            };
            match result {
                Ok(i) => {
                    let c = shared.iono.items()[i].clone();
                    self.iono_notice = if generate {
                        shared.iono.runs.start(&c, shared.peaks.wam.as_deref()).err()
                    } else {
                        Some(format!("Saved {}.", c.name))
                    };
                    self.iono_selected = Some(c.id.clone());
                    self.iono_form = Some(IonoForm::edit(&c));
                }
                Err(e) => self.iono_notice = Some(format!("Could not save: {e}")),
            }
        } else if cancel {
            self.iono_form = None;
            self.iono_notice = None;
        } else if revert {
            if let Some(c) = &saved {
                self.iono_form = Some(IonoForm::edit(c));
                self.iono_notice = None;
            }
        } else if duplicate {
            if let Some(idx) = saved.as_ref().and_then(|c| shared.iono.find_id(&c.id)) {
                match shared.iono.duplicate(idx) {
                    Ok(i) => {
                        let c = &shared.iono.items()[i];
                        self.iono_notice = Some(format!("Made {}.", c.name));
                        self.iono_selected = Some(c.id.clone());
                        self.iono_form = Some(IonoForm::edit(c));
                    }
                    Err(e) => self.iono_notice = Some(format!("Could not duplicate: {e}")),
                }
            }
        } else if delete {
            self.iono_confirm_delete = saved.as_ref().map(|c| c.id.clone());
        }
        let Some(c) = saved.filter(|c| self.iono_confirm_delete.as_deref() == Some(c.id.as_str())) else {
            return;
        };
        let mut answer = None;
        let modal = egui::Modal::new(egui::Id::unique("confirm_delete_iono")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            ui.heading(crate::i18n::msg("Delete {0}?", &[&c.name]));
            ui.add_space(4.0);
            if c.sami3.is_some() {
                ui.label(tr("This also removes the saved SAMI3 run."));
            }
            if matches!(c.model, ModelType::Archive(_)) {
                ui.label(tr("This permanently deletes this config’s original files and saved density grid."));
            } else if c.model == ModelType::WamCapture {
                ui.label(tr("This permanently deletes the saved nowcast and its electron density grid."));
            } else {
                ui.label(crate::i18n::msg("Are you sure? This {0} config and its option settings are deleted. This cannot be undone.", &[&crate::i18n::logical(c.model.label())]));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(tr("Delete")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() {
            answer.get_or_insert(false);
        }
        match answer {
            Some(true) => {
                self.iono_confirm_delete = None;
                let Some(idx) = shared.iono.find_id(&c.id) else {
                    return;
                };
                match shared.iono.remove(idx) {
                    Ok(()) => {
                        self.iono_notice = Some(format!("Deleted {}.", c.name));
                        self.iono_selected = None;
                        self.iono_form = None;
                    }
                    Err(e) => self.iono_notice = Some(format!("Could not delete: {e}")),
                }
            }
            Some(false) => self.iono_confirm_delete = None,
            None => {}
        }
    }
}
