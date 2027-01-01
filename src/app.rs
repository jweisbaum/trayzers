//! The eframe application: side panel, zoomable azimuthal map, layer toggles.

use crate::dropdown::DropdownUi;
use crate::units::WithUnit;
use crate::i18n::tr;
mod density;
mod graphs;
mod range_slider;
mod layer_picker;
mod find;
pub(crate) use find::Reveal;
mod slice_picker;
mod validity;
mod time_panel;
mod menu_settings;
mod shortcuts;
mod view_windows;
mod raster_picker;
mod raster_algebra;
mod raster_density;
mod raster_histogram;
mod map_rasters;
mod map_rays;
pub(crate) use map_rays::Overlay as MapRays;

use raster_density::Source as DensitySource;

use crate::antenna::store::{AntennaStore, SolveQueue};
use crate::borders;
use crate::ccir::{Ccir, CoefSet, ModipGrid};
use crate::charts::{
    self, AxisSpec, ChartSpec, Mark, Scale, TimeAxis, Trace, Window as ChartWindow,
};
use crate::contour::ScalarGrid;
use crate::geo::{self, angular_distance, bearing, LatLon, EARTH_RADIUS_KM};
use crate::iono::NoiseEnv;
use crate::layers::{self, Labeler, MapView, Style};
use crate::library::{self, Action as LibAction, Library, TerrainState};
use crate::locations::LocationStore;
use crate::modelview::{
    self, CoverageGrid, LayerSource, MirrorHops, ModelData, ModelSettings, Overlay, SliceLayer,
};
use crate::ncload::IonoFile;
use crate::osm::{self, TileStore, MAX_TILES_PER_VIEW, MAX_TILE_ZOOM};
use crate::predict;
use crate::raster::{self, Basemap, ComposeOptions, LandMask, PixelGrid};
use crate::raytraces;
use crate::realtime::{self, Colormap, Feeds};
use crate::slice::{self, HeightRange, SliceData, SliceInputs};
use crate::sun;
use crate::terrain::{self, GainMode, RingColor, RingScale, TerrainJob, TerrainResult};
use crate::voacap::Voacap;
use crate::wmm::{DipoleFrame, Wmm};
use chrono::{Datelike, Local, Timelike, Utc};
use egui::{
    Align2, Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions,
    Vec2,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

const MIN_RADIUS_DEG: f64 = 0.5;
const MAX_RADIUS_DEG: f64 = 180.0;
const MAX_TEXTURE_PX: usize = 2400;
/// Space left around the disc for azimuth labels.
const DISC_MARGIN: f32 = 26.0;
/// Height used for the electron gyrofrequency field.
const GYRO_HEIGHT_KM: f64 = 100.0;
/// Smallest height of one space-weather chart before the panel scrolls.
const MIN_CHART_H: f32 = 96.0;
/// Left menu sections start collapsed.
const PANEL_GROUPS_OPEN: bool = false;
/// How far the WAM-IPE nowcast's valid time may be from now for the HF model to use it.
const WAMIPE_FRESH_MIN: i64 = 45;
/// Scroll travel (points) that must accumulate before it counts as a zoom.
/// Mice and trackpads emit sub-pixel scroll noise during ordinary pointer
/// movement; below this it is ignored instead of re-rendering the map.
const SCROLL_DEAD_ZONE: f32 = 3.0;
/// While the zoom changed more recently than this, the raster is rendered at
/// half resolution and refined once the zoom settles.
const ZOOM_SETTLE: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Layers {
    // Grids
    pub radials: bool,
    pub rings: bool,
    pub latitude: bool,
    pub longitude: bool,
    pub maidenhead: bool,
    // Map
    pub land_sea: bool,
    pub country_outlines: bool,
    pub osm: bool,
    /// Saved locations from the library, as named markers.
    pub locations: bool,
    /// Highlight of the place found by the location search.
    pub search: bool,
    // Sun
    pub day_night: bool,
    pub solar_zenith: bool,
    pub alt_terminators: bool,
    // Geomagnetic
    pub geomagnetic: bool,
    pub mlt: bool,
    pub dip: bool,
    pub gyro: bool,
    pub conjugate: bool,
    // Propagation
    pub hops: bool,
    /// Mask hop rings where the terrain horizon rules out the take-off angle.
    pub hops_terrain: bool,
    // Realtime space weather (network); each polls only while visible.
    pub indices: bool,
    pub aurora: bool,
    pub drap: bool,
    /// ECMWF top-layer soil moisture.
    pub soil_moisture: bool,
    pub tec: bool,
    pub fof2: bool,
    /// IONEX global ionosphere map TEC (UPC rapid GIM).
    pub gim: bool,
    /// WAM-IPE TEC and foF2 (NOMADS nowcast, or a loaded model output file).
    pub wamipe_tec: bool,
    pub wamipe_fof2: bool,
    pub ionosondes: bool,
    /// A further map made from the GloTEC file, when one is picked.
    pub glotec_extra: Option<realtime::GlotecLayer>,
    /// The same from WAM-IPE's files, and a map from its profiles.
    pub wamipe_extra: Option<realtime::GlotecLayer>,
    pub wamipe_profile: Option<realtime::ProfileLayer>,
    /// One of SWPC's geomagnetic maps.
    pub magnetic: Option<crate::geomag::MagLayer>,
    /// One map of a Library ionosphere model config.
    pub model: Option<crate::ionomodel::ModelLayer>,
    density: Option<DensitySource>,
    // Climatology: long-term median maps, computed here.
    /// foF2 from the CCIR (Oslo 1966) coefficients.
    pub clim_ccir: bool,
    /// foF2 from the URSI-88 coefficients.
    pub clim_ursi: bool,
    /// Median sporadic-E foEs from VOACAP's maps.
    pub clim_foes: bool,
    /// CCIR Report 322 atmospheric noise.
    pub clim_noise_atmos: bool,
    /// Atmospheric plus P.372 man-made and galactic noise.
    pub clim_noise_total: bool,
    // Anomaly: live foF2 as a percent difference from a climatology.
    pub anom_glotec_ccir: bool,
    pub anom_glotec_ursi: bool,
    pub anom_wamipe_ccir: bool,
    pub anom_wamipe_ursi: bool,
    /// SWPC's own WAM-IPE TEC and MUF anomaly maps.
    pub anom_swpc_tec: bool,
    pub anom_swpc_muf: bool,
    // Terrain analysis, drawn around the outside of the map.
    /// Grey angular-elevation rings.
    pub horizon: bool,
    /// Terrain silhouette.
    pub terrain: bool,
    /// Take-off angle ring on the map.
    pub takeoff: bool,
}

impl Layers {
    pub const fn all() -> Self {
        Self {
            glotec_extra: None,
            wamipe_extra: None,
            wamipe_profile: None,
            magnetic: None,
            model: None,
            density: None,
            radials: true,
            rings: true,
            latitude: true,
            longitude: true,
            maidenhead: true,
            land_sea: true,
            country_outlines: true,
            osm: true,
            locations: true,
            search: true,
            day_night: true,
            solar_zenith: true,
            alt_terminators: true,
            geomagnetic: true,
            mlt: true,
            dip: true,
            gyro: true,
            conjugate: true,
            hops: true,
            hops_terrain: true,
            indices: true,
            aurora: true,
            drap: true,
            soil_moisture: true,
            tec: true,
            fof2: true,
            gim: true,
            wamipe_tec: true,
            wamipe_fof2: true,
            ionosondes: true,
            clim_ccir: true,
            clim_ursi: true,
            clim_foes: true,
            clim_noise_atmos: true,
            clim_noise_total: true,
            anom_glotec_ccir: true,
            anom_glotec_ursi: true,
            anom_wamipe_ccir: true,
            anom_wamipe_ursi: true,
            anom_swpc_tec: true,
            anom_swpc_muf: true,
            horizon: true,
            terrain: true,
            takeoff: true,
        }
    }

    pub const fn none() -> Self {
        Self {
            radials: false,
            rings: false,
            latitude: false,
            longitude: false,
            maidenhead: false,
            land_sea: false,
            country_outlines: false,
            osm: false,
            locations: false,
            search: false,
            day_night: false,
            solar_zenith: false,
            alt_terminators: false,
            geomagnetic: false,
            mlt: false,
            dip: false,
            gyro: false,
            conjugate: false,
            hops: false,
            hops_terrain: false,
            indices: false,
            aurora: false,
            drap: false,
            soil_moisture: false,
            tec: false,
            fof2: false,
            gim: false,
            wamipe_tec: false,
            wamipe_fof2: false,
            ionosondes: false,
            glotec_extra: None,
            wamipe_extra: None,
            wamipe_profile: None,
            magnetic: None,
            model: None,
            density: None,
            clim_ccir: false,
            clim_ursi: false,
            clim_foes: false,
            clim_noise_atmos: false,
            clim_noise_total: false,
            anom_glotec_ccir: false,
            anom_glotec_ursi: false,
            anom_wamipe_ccir: false,
            anom_wamipe_ursi: false,
            anom_swpc_tec: false,
            anom_swpc_muf: false,
            horizon: false,
            terrain: false,
            takeoff: false,
        }
    }

    /// The GloTEC feed is wanted by a layer.
    pub fn wants_glotec(&self) -> bool {
        self.tec
            || self.fof2
            || self.glotec_extra.is_some()
            || self.anom_glotec_ccir
            || self.anom_glotec_ursi
    }

    /// The WAM-IPE feed is wanted by a layer.
    pub fn wants_wamipe(&self) -> bool {
        self.wamipe_tec
            || self.wamipe_fof2
            || self.wamipe_extra.is_some()
            || self.wamipe_profile.is_some()
            || self.density == Some(DensitySource::WamIpe)
            || self.anom_wamipe_ccir
            || self.anom_wamipe_ursi
    }

    /// SWPC's WAM-IPE anomaly picture is wanted by a layer.
    pub fn wants_wam_anomaly(&self) -> bool {
        self.anom_swpc_tec || self.anom_swpc_muf
    }

    /// A layer needs the smoothed sunspot number the climatology is
    /// evaluated for.
    pub fn wants_r12(&self) -> bool {
        self.clim_ccir
            || self.clim_ursi
            || self.clim_foes
            || self.anom_glotec_ccir
            || self.anom_glotec_ursi
            || self.anom_wamipe_ccir
            || self.anom_wamipe_ursi
    }

    /// Turn a layer on by its command-line name.
    pub fn set_by_name(&mut self, name: &str) -> bool {
        // "glotec-<name>" picks one of the further GloTEC maps.
        if let Some(k) = name.strip_prefix("wamipe-") {
            let extra = realtime::GlotecLayer::ALL
                .into_iter()
                .find(|g| g.key() == k && !g.needs_anomaly());
            let profile = realtime::ProfileLayer::ALL.into_iter().find(|g| g.key() == k);
            self.wamipe_extra = extra.or(self.wamipe_extra);
            self.wamipe_profile = profile.or(self.wamipe_profile);
            return extra.is_some() || profile.is_some();
        }
        if let Some(k) = crate::geomag::MagLayer::ALL.into_iter().find(|g| g.key() == name) {
            self.magnetic = Some(k);
            return true;
        }
        if let Some(k) = name.strip_prefix("glotec-") {
            let found = realtime::GlotecLayer::ALL.into_iter().find(|g| g.key() == k);
            self.glotec_extra = found.or(self.glotec_extra);
            return found.is_some();
        }
        let slot = match name {
            "radials" => &mut self.radials,
            "rings" => &mut self.rings,
            "latitude" => &mut self.latitude,
            "longitude" => &mut self.longitude,
            "maidenhead" => &mut self.maidenhead,
            "countries" => &mut self.country_outlines,
            "landsea" => &mut self.land_sea,
            "osm" => &mut self.osm,
            "locations" => &mut self.locations,
            "search" => &mut self.search,
            "daynight" => &mut self.day_night,
            "sza" => &mut self.solar_zenith,
            "altterm" => &mut self.alt_terminators,
            "geomag" => &mut self.geomagnetic,
            "mlt" => &mut self.mlt,
            "dip" => &mut self.dip,
            "gyro" => &mut self.gyro,
            "conjugate" => &mut self.conjugate,
            "hops" => &mut self.hops,
            "hopsterrain" => &mut self.hops_terrain,
            "indices" => &mut self.indices,
            "aurora" => &mut self.aurora,
            "drap" => &mut self.drap,
            "soilmoisture" => &mut self.soil_moisture,
            "tec" => &mut self.tec,
            "fof2" => &mut self.fof2,
            "gim" => &mut self.gim,
            "wamipetec" | "filetec" => &mut self.wamipe_tec,
            "wamipefof2" | "filefof2" => &mut self.wamipe_fof2,
            "ionosondes" => &mut self.ionosondes,
            "ccir" => &mut self.clim_ccir,
            "ursi" => &mut self.clim_ursi,
            "foes" => &mut self.clim_foes,
            "noise322" => &mut self.clim_noise_atmos,
            "noise" => &mut self.clim_noise_total,
            "anom-glotec-ccir" => &mut self.anom_glotec_ccir,
            "anom-glotec-ursi" => &mut self.anom_glotec_ursi,
            "anom-wamipe-ccir" => &mut self.anom_wamipe_ccir,
            "anom-wamipe-ursi" => &mut self.anom_wamipe_ursi,
            "anom-wamipe-tec" => &mut self.anom_swpc_tec,
            "anom-wamipe-muf" => &mut self.anom_swpc_muf,
            "horizon" => &mut self.horizon,
            "terrain" => &mut self.terrain,
            "takeoff" => &mut self.takeoff,
            _ => return false,
        };
        *slot = true;
        true
    }

    pub const NAMES: &'static str =
        "radials, rings, latitude, longitude, maidenhead, landsea, countries, osm, locations, search, daynight, sza, altterm, geomag, mlt, dip, gyro, conjugate, hops, hopsterrain, indices, aurora, drap, tec, fof2, gim, wamipetec, wamipefof2, ionosondes, ccir, ursi, foes, noise322, noise, anom-glotec-ccir, anom-glotec-ursi, anom-wamipe-ccir, anom-wamipe-ursi, anom-wamipe-tec, anom-wamipe-muf, horizon, terrain, takeoff";
}

impl Default for Layers {
    fn default() -> Self {
        Self {
            radials: true,
            rings: true,
            latitude: true,
            longitude: true,
            locations: true,
            search: true,
            day_night: true,
            horizon: true,
            terrain: true,
            takeoff: false,
            ..Self::none()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChartSet {
    pub xray: bool,
    pub protons: bool,
    pub kp: bool,
    pub dst: bool,
    pub sw_speed: bool,
    pub sw_imf: bool,
    pub f107: bool,
    pub ssn: bool,
    /// 12-month smoothed sunspot number, on the sunspot chart.
    pub r12: bool,
    /// R5, the 5-day mean sunspot number, on the sunspot chart.
    pub r5: bool,
}

impl Default for ChartSet {
    fn default() -> Self {
        Self {
            xray: true,
            protons: true,
            kp: true,
            dst: true,
            sw_speed: true,
            sw_imf: true,
            f107: true,
            ssn: true,
            r12: true,
            r5: true,
        }
    }
}

impl ChartSet {
    pub const NAMES: &'static str = "xray, protons, kp, dst, wind, imf, f107, ssn, r12, r5";

    pub fn none() -> Self {
        Self {
            xray: false,
            protons: false,
            kp: false,
            dst: false,
            sw_speed: false,
            sw_imf: false,
            f107: false,
            ssn: false,
            r12: false,
            r5: false,
        }
    }

    /// Set one chart by its command-line name; false if the name is unknown.
    pub fn set_by_name(&mut self, name: &str, on: bool) -> bool {
        let slot = match name {
            "xray" => &mut self.xray,
            "protons" => &mut self.protons,
            "kp" => &mut self.kp,
            "dst" => &mut self.dst,
            "wind" => &mut self.sw_speed,
            "imf" => &mut self.sw_imf,
            "f107" => &mut self.f107,
            "ssn" => &mut self.ssn,
            "r12" => &mut self.r12,
            "r5" => &mut self.r5,
            _ => return false,
        };
        *slot = on;
        true
    }

    pub fn count(&self) -> usize {
        [
            self.xray,
            self.protons,
            self.kp,
            self.dst,
            self.sw_speed,
            self.sw_imf,
            self.f107,
            // The sunspot chart holds the daily numbers, R12 and R5.
            self.ssn || self.r12 || self.r5,
        ]
        .iter()
        .filter(|b| **b)
        .count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockMode {
    Utc,
    Local,
    Both,
}

#[derive(Clone, PartialEq)]
struct GridKey {
    /// The second map's projection, when the grid is that map's.
    alt: Option<[u64; 4]>,
    lat_bits: u64,
    lon_bits: u64,
    max_c_bits: u64,
    top_bits: u64,
    size: [usize; 2],
}

/// What the anomaly maps were computed from.
#[derive(Clone, PartialEq)]
struct AnomKey {
    on: [bool; 4],
    glotec_gen: u64,
    wamipe_gen: u64,
    r12_bits: u64,
}

/// Live foF2 as a percent difference from a climatology, with the time
/// each live map is valid for.
#[derive(Default)]
struct Anomalies {
    glotec_ccir: Option<realtime::LatLonGrid>,
    glotec_ursi: Option<realtime::LatLonGrid>,
    wamipe_ccir: Option<realtime::LatLonGrid>,
    wamipe_ursi: Option<realtime::LatLonGrid>,
    glotec_valid: Option<chrono::DateTime<Utc>>,
    wamipe_valid: Option<chrono::DateTime<Utc>>,
}

impl Anomalies {
    /// Those of [`Self::present`] that are switched on in `l`.
    fn present_for(&self, l: &Layers) -> Vec<(&'static str, &realtime::LatLonGrid, bool)> {
        let on = [
            l.anom_glotec_ccir,
            l.anom_glotec_ursi,
            l.anom_wamipe_ccir,
            l.anom_wamipe_ursi,
        ];
        [
            ("foF2 anomaly, GloTEC − CCIR", &self.glotec_ccir, true),
            ("foF2 anomaly, GloTEC − URSI-88", &self.glotec_ursi, true),
            ("foF2 anomaly, WAM-IPE − CCIR", &self.wamipe_ccir, false),
            ("foF2 anomaly, WAM-IPE − URSI-88", &self.wamipe_ursi, false),
        ]
        .into_iter()
        .zip(on)
        .filter_map(|((n, g, glotec), on)| Some((n, g.as_ref().filter(|_| on)?, glotec)))
        .collect()
    }

    /// (name, map, live source is GloTEC) for each map present.
    fn present(&self) -> Vec<(&'static str, &realtime::LatLonGrid, bool)> {
        [
            ("foF2 anomaly, GloTEC − CCIR", &self.glotec_ccir, true),
            ("foF2 anomaly, GloTEC − URSI-88", &self.glotec_ursi, true),
            ("foF2 anomaly, WAM-IPE − CCIR", &self.wamipe_ccir, false),
            ("foF2 anomaly, WAM-IPE − URSI-88", &self.wamipe_ursi, false),
        ]
        .into_iter()
        .filter_map(|(n, g, glotec)| Some((n, g.as_ref()?, glotec)))
        .collect()
    }
}

/// What the climatology maps were computed for.
#[derive(Clone, PartialEq)]
struct ClimKey {
    which: crate::climatology::Which,
    /// Five-minute slot of the time.
    slot: i64,
    r12_bits: u64,
    f_bits: u64,
    env: NoiseEnv,
}

#[derive(Clone, PartialEq)]
struct SliceKey {
    lat_bits: u64,
    lon_bits: u64,
    az_bits: u64,
    max_km_bits: u64,
    target_bits: Option<u64>,
    midpoints: bool,
    layers: Layers,
    minute: i64,
    feeds: [u64; 7],
    /// The slice's own choices and what they are drawn from.
    extra: Vec<Raster>,
    flags: [bool; 5],
    soil_source: slice::SoilSource,
    soil_points: Vec<(LatLon, f64, f64)>,
    more: [u64; 3],
    /// Changes when the climatology maps do.
    clim_gen: u64,
    terrain_gen: u64,
    takeoff_bits: u32,
    height: HeightRange,
}

#[derive(Clone, PartialEq)]
struct ComposeKey {
    grid: GridKey,
    osm: Option<(u8, u64)>,
    night_bucket: Option<i64>,
    land_sea: bool,
    /// Shared by the main and secondary map, including algebra results.
    overlays: u64,
}

/// Iso-lines of WMM-derived fields for one epoch.
struct FieldCache {
    year: f64,
    inclination: Vec<(f64, Vec<Vec<LatLon>>)>,
    gyro: Vec<(f64, Vec<Vec<LatLon>>)>,
}

impl FieldCache {
    fn build(wmm: &Wmm, year: f64) -> Self {
        let epoch = wmm.at(year);
        let incl_grid = ScalarGrid::sample(1.0, |p| epoch.field(p, 0.0).inclination_deg());
        let inclination = (-8..=8)
            .map(|k| {
                let level = k as f64 * 10.0;
                (level, incl_grid.contour(level))
            })
            .collect();
        let gyro_grid =
            ScalarGrid::sample(1.0, |p| epoch.field(p, GYRO_HEIGHT_KM).gyrofrequency_mhz());
        let (lo, hi) = gyro_grid
            .values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &v| {
                (lo.min(v), hi.max(v))
            });
        let first = (lo * 10.0).ceil() as i64;
        let last = (hi * 10.0).floor() as i64;
        let gyro = (first..=last)
            .map(|k| {
                let level = k as f64 / 10.0;
                (level, gyro_grid.contour(level))
            })
            .collect();
        Self {
            year,
            inclination,
            gyro,
        }
    }
}

/// Round a coordinate to six decimals (about 0.1 m), for points taken from the screen.
fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Data downloaded for a station that is not a saved location.
#[derive(Clone, Default)]
struct AdHoc {
    /// The point it was downloaded for.
    at: Option<LatLon>,
    soil: crate::soil::Soil,
    noise: crate::noise::Noise,
    /// What went wrong, per dataset.
    errors: Vec<String>,
}

/// The views of the main window, which sit side by side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
enum ViewKind {
    Location,
    Azimuth,
    Interactive,
}

const VIEW_TAB_HEIGHT: f32 = 20.;
const VIEW_TAB_MARGIN: f32 = 4.;

fn map_readout_rect(mut area: Rect, view_count: usize) -> Rect {
    if view_count > 1 {
        area.max.y -= VIEW_TAB_HEIGHT + VIEW_TAB_MARGIN;
    }
    area
}

/// A queued download can remain in its worker's progress list while its
/// network request has been interrupted. Keep the cancel action available.
fn paused_downloads(ui: &mut egui::Ui, tasks: &[(String, Option<f32>)]) -> bool {
    let terrain = tasks.iter().any(|(label, _)| label.starts_with("Terrain,"));
    let width = if terrain { (ui.available_width() - 28.).max(0.) } else { ui.available_width() };
    let response = ui.allocate_ui(egui::vec2(width, ui.spacing().interact_size.y), |ui| {
        ui.add(
            egui::Label::new(egui::RichText::new(tr("Downloads paused")).small())
                .truncate()
                .show_tooltip_when_elided(tasks.is_empty()),
        )
    }).inner;
    if !tasks.is_empty() {
        response.on_hover_ui(|ui| {
            ui.strong(tr("Downloads paused"));
            for (label, _) in tasks {
                ui.label(tr(label));
            }
        });
    }
    terrain && ui.small_button("×").on_hover_text(tr("Cancel the terrain downloads")).clicked()
}

impl ViewKind {
    fn label(self) -> &'static str {
        match self {
            ViewKind::Location => "Location",
            ViewKind::Azimuth => "Azimuth",
            ViewKind::Interactive => "Interactive",
        }
    }
}

/// A saved location chosen as a station, with one of its placements.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct StationPick {
    location: String,
    placement: Option<String>,
}

// Match by position, never by callsign or proximity. An unsaved point
// cannot inherit a radiation pattern from the station it replaced.
fn spot_endpoints(
    spot: &crate::spots::Spot,
    tx_is_a: bool,
    selected: [Option<(LatLon, &StationPick)>; 2],
) -> [(LatLon, Option<StationPick>); 2] {
    let points = if tx_is_a {
        [spot.tx_pos, spot.rx_pos]
    } else {
        [spot.rx_pos, spot.tx_pos]
    };
    points.map(|point| {
        let pick = selected.iter().flatten().find_map(|(at, pick)| {
            (pick.placement.is_some() && slice::coincident(*at, point)).then(|| (*pick).clone())
        });
        (point, pick)
    })
}

/// Builds the circuit between the centre (station A) and another point with
/// the transmit/receive roles applied, so every model view answers the
/// question the roles ask: where A is heard, or what A can hear.
struct RoleCircuits {
    settings: ModelSettings,
    center: LatLon,
    centre_transmits: bool,
    /// Noise profile of station A's location, used when A receives.
    centre_noise: Option<crate::noise::Profile>,
    /// Station B's location and its noise profile, used when A transmits
    /// to that point.
    far_noise: Option<(LatLon, crate::noise::Profile)>,
    /// The stations' antenna patterns (Propagation models); None leaves the
    /// settings' EIRP and receive gain as they are.
    antennas: Option<StationAntennas>,
}

/// Antenna patterns of the two stations with their placements.
#[derive(Clone, Default)]
struct StationAntennas {
    centre: Option<(Arc<crate::antenna::Pattern>, crate::locations::Placement)>,
    /// Station B's, with its position: it only applies on the path to B.
    far: Option<(
        LatLon,
        Arc<crate::antenna::Pattern>,
        crate::locations::Placement,
    )>,
}

/// A pattern's gain against elevation towards compass bearing `toward`.
fn elevation_gain(
    pat: &crate::antenna::Pattern,
    pl: &crate::locations::Placement,
    toward: f64,
) -> predict::ElevGain {
    let az = pl.model_azimuth_of(toward);
    let mut g = [0.0f32; 91];
    for (el, v) in g.iter_mut().enumerate() {
        *v = pat.gain(el as f64, az);
    }
    predict::ElevGain(g)
}

/// Sample station A's oriented pattern along the terrain profile, in true bearing order.
fn terrain_gain_ring(
    mode: GainMode,
    pattern: &crate::antenna::Pattern,
    placement: &crate::locations::Placement,
    horizon: &[f32],
    angle_deg: f32,
) -> Vec<f32> {
    horizon
        .iter()
        .enumerate()
        .map(|(i, &elevation)| {
            let az = placement.model_azimuth_of(i as f64 * terrain::AZ_STEP_DEG);
            let el = if elevation.is_finite() {
                elevation as f64
            } else {
                0.0
            };
            match mode {
                // Preserve the fixed-angle cut's nearest-degree azimuth sampling.
                GainMode::AtAngle => pattern.gain(angle_deg as f64, az.round()),
                GainMode::AtHorizon => pattern.gain(el, az),
                GainMode::PeakAboveHorizon => pattern.peak_gain_above(el, az),
            }
        })
        .collect()
}

fn terrain_color_picker(ui: &mut egui::Ui, selected: &mut RingColor, has_antenna: bool) {
    if !selected.available(has_antenna) {
        *selected = RingColor::AngularElevation;
    }
    ui.horizontal(|ui| {
        control_label(ui, tr("Colour by")).reveal("Colour by");
        egui::ComboBox::from_id_salt("ring_color")
            .width(ui.available_width())
            .truncate()
            .selected_text(tr(selected.label()))
            .show_ui(ui, |ui| {
                for mode in RingColor::ALL {
                    if !mode.available(has_antenna) {
                        continue;
                    }
                    let response = ui.dropdown_value(selected, mode, tr(mode.label()));
                    let hint = match mode {
                        RingColor::Gain(GainMode::AtAngle) => {
                            "Station A’s antenna gain at the selected take-off/RX angle in each direction"
                        }
                        RingColor::Gain(GainMode::AtHorizon) => {
                            "Station A’s antenna gain at the terrain horizon in each direction"
                        }
                        RingColor::Gain(GainMode::PeakAboveHorizon) => {
                            "Station A’s highest antenna gain from the terrain horizon to the zenith in each direction"
                        }
                        RingColor::Accessible => {
                            "Green where the selected angle clears the terrain, red where the terrain reaches or exceeds it"
                        }
                        _ => continue,
                    };
                    response.on_hover_text(tr(hint));
                }
            });
    });
}

impl RoleCircuits {
    /// Circuit to the point `dist` km from the centre on bearing `az_path`.
    /// When the centre receives, that point transmits towards the centre, so
    /// the noise and the receive antenna are the centre's.
    fn circuit(&self, az_path: f64, dist: f64, long_path: bool) -> predict::Circuit {
        let mut c = self.circuit_plain(az_path, dist, long_path);
        if let Some(a) = &self.antennas {
            let far = geo::destination(self.center, az_path, dist / EARTH_RADIUS_KM);
            let centre = a
                .centre
                .as_ref()
                .map(|(pat, pl)| elevation_gain(pat, pl, az_path));
            // Station B's antenna only exists at B.
            let other = a.far.as_ref().and_then(|(at, pat, pl)| {
                (geo::angular_distance(far, *at) * EARTH_RADIUS_KM < 2.0).then(|| {
                    let mut back = bearing(*at, self.center);
                    if long_path {
                        back = (back + 180.0).rem_euclid(360.0);
                    }
                    elevation_gain(pat, pl, back)
                })
            });
            (c.tx_gain, c.rx_gain) = if self.centre_transmits {
                (centre, other)
            } else {
                (other, centre)
            };
        }
        c
    }

    /// Circuit to the point `dist` km from the centre on bearing `az_path`,
    /// going the long way round the Earth: out along the opposite bearing.
    fn circuit_long_way(&self, az_path: f64, dist: f64) -> predict::Circuit {
        let circumference = 2.0 * std::f64::consts::PI * EARTH_RADIUS_KM;
        let far = geo::destination(self.center, az_path, dist / EARTH_RADIUS_KM);
        let az_out = (az_path + 180.0).rem_euclid(360.0);
        let d_long = (circumference - dist).max(1.0);
        let at_b = |at: LatLon| geo::angular_distance(far, at) * EARTH_RADIUS_KM < 2.0;
        let mut c = if self.centre_transmits {
            let mut c = self.settings.circuit(self.center, az_out, d_long);
            if let Some((at, profile)) = self.far_noise {
                if at_b(at) {
                    c.noise_profile = Some(profile);
                }
            }
            c
        } else {
            let back = (bearing(far, self.center) + 180.0).rem_euclid(360.0);
            let mut c = self.settings.circuit(far, back, d_long);
            c.noise_profile = self.centre_noise;
            c
        };
        if let Some(a) = &self.antennas {
            let centre = a
                .centre
                .as_ref()
                .map(|(pat, pl)| elevation_gain(pat, pl, az_out));
            let other = a.far.as_ref().and_then(|(at, pat, pl)| {
                at_b(*at).then(|| {
                    elevation_gain(
                        pat,
                        pl,
                        (bearing(*at, self.center) + 180.0).rem_euclid(360.0),
                    )
                })
            });
            (c.tx_gain, c.rx_gain) = if self.centre_transmits {
                (centre, other)
            } else {
                (other, centre)
            };
        }
        c
    }

    fn circuit_plain(&self, az_path: f64, dist: f64, long_path: bool) -> predict::Circuit {
        if self.centre_transmits {
            let mut c = self.settings.circuit(self.center, az_path, dist);
            if let Some((at, profile)) = self.far_noise {
                // Only the path that ends at station B hears B's noise.
                let rx = geo::destination(self.center, az_path, dist / EARTH_RADIUS_KM);
                if geo::angular_distance(rx, at) * EARTH_RADIUS_KM < 2.0 {
                    c.noise_profile = Some(profile);
                }
            }
            return c;
        }
        let far = geo::destination(self.center, az_path, dist / EARTH_RADIUS_KM);
        let mut az_back = bearing(far, self.center);
        if long_path {
            az_back = (az_back + 180.0).rem_euclid(360.0);
        }
        let mut c = self.settings.circuit(far, az_back, dist);
        c.noise_profile = self.centre_noise;
        c
    }
}

/// What the map's right-click menu asked for.
enum MapMenuAction {
    AddToLibrary(String, LatLon),
    StationB(LatLon),
    /// Stations A and B at once, from a spot's two ends.
    Stations { spot: crate::spots::Spot, tx_is_a: bool },
    Centre(LatLon),
    EditInLibrary(LatLon),
}

/// What a propagation-model calculation was run for.
#[derive(Clone, PartialEq)]
struct Models2Key {
    rows: Vec<crate::models2::Row>,
    outputs: crate::models2::Outputs,
    place: [u64; 6],
    tx_is_a: bool,
    long_path: bool,
    stations: Vec<String>,
    terrain_gen: u64,
    feeds: [u64; 6],
    indices: [u64; 3],
    slot: i64,
}

type SpotCache = std::cell::RefCell<
    Option<((u64, crate::spots::Config, i64), Arc<Vec<crate::spots::Spot>>)>,
>;

/// What a model layer's texture was made from: the results' time and the
/// layer chosen.
type LayerTexKey = (i64, (u64, Overlay));

pub struct TrayzersApp {
    app_icon: TextureHandle,
    /// The model map layer on show as a texture, with what it was made from:
    /// the results' time and the layer chosen.
    models2_layer_tex: Option<(LayerTexKey, TextureHandle)>,
    /// Range, degrees, the propagation-model map layers are calculated for.
    /// It grows when the map is zoomed out past it and is otherwise left
    /// alone, so zooming in never starts a calculation. 0 until first set.
    models2_range_deg: f64,
    /// What the last propagation-model calculation was started for.
    models2_ran: Option<Models2Key>,
    /// The newest state not yet calculated, and when it was first seen.
    models2_seen: Option<(Models2Key, std::time::Instant)>,
    /// Set to tell the calculation in progress to give up: a change by the
    /// user has made its results useless.
    models2_stop: Option<Arc<std::sync::atomic::AtomicBool>>,
    center: LatLon,
    /// True azimuth drawn at the top of the map, degrees (0 is north up).
    top_az_deg: f64,
    /// Point under the pointer when the map's right-click menu opened.
    map_menu: Option<LatLon>,
    /// Name typed in the right-click menu for a new library location.
    map_menu_name: String,
    /// The spot path that was under the pointer when the menu opened.
    map_menu_spot: Option<crate::spots::Spot>,
    /// When the menu opened: its entries act only on a click made after.
    map_menu_at: Option<std::time::Instant>,
    /// Location search: how the text is read, the text, and the place found.
    search_mode: crate::places::Mode,
    search_text: String,
    search_found: Option<crate::places::Found>,
    /// Most map tiles waiting at once in the current burst of downloads, for
    /// the utility bar's progress.
    tile_peak: u64,
    /// Angular radius of the visible disc, degrees.
    radius_deg: f64,
    panel_open: bool,
    right_panel_open: bool,
    expanded: Option<Expanded>,
    view_windows: view_windows::ViewWindows,
    layers: Layers,
    raster_picker: raster_picker::Picker,
    algebra: raster_algebra::Algebra,
    map_rasters: map_rasters::Cache,
    raster_density: raster_density::State,
    clock: ClockMode,
    time_panel: time_panel::TimePanel,
    locator_input: String,
    style: Style,

    basemap: Arc<Basemap>,
    outlines: [crate::borders::Outlines; 2],
    land_mask: Arc<LandMask>,
    wmm: Wmm,
    tiles: Arc<TileStore>,
    fields: Option<FieldCache>,
    feeds: Feeds,
    /// WSPR and Reverse Beacon Network spots, and what to show of them.
    spots: crate::spots::Spots,
    spot_cfg: crate::spots::Config,
    /// The paths on show, with what they were put together from:
    /// (generation, settings, ten-second slot).
    spot_paths: SpotCache,

    slice_open: bool,
    slice_az_deg: f64,
    /// Slice follows the long path (bearing + 180°, through the antipode).
    slice_long_path: bool,
    /// Point clicked on the map; marks the far end of the path.
    slice_target: Option<LatLon>,
    /// Distance along the slice path under the pointer in the slice panel (this frame).
    slice_hover_km: Option<f64>,

    model: ModelSettings,
    /// Loaded WAM-IPE style model file and its UI state.
    ccir: Arc<Ccir>,
    voa: Arc<Voacap>,
    modip: std::sync::OnceLock<Arc<ModipGrid>>,
    /// Climatology maps for the layers that are on, with what they were
    /// computed for and a number that changes with it.
    clim: Option<(ClimKey, u64, Arc<crate::climatology::Grids>)>,
    /// The maps of the model configs in use, by slot.
    iono_maps: std::collections::HashMap<u32, (crate::ionoconfig::IonoConfig, crate::ionomodel::Drivers, u64, Arc<ModelMaps>)>,
    iono_maps_generation: u64,
    /// The slice's layer bands from model configs, by layer, with what
    /// they were computed for.
    slice_bands: HashMap<String, (SliceBandKey, SliceBands)>,
    /// foF2 anomaly maps for the layers that are on, likewise.
    anom: Option<(AnomKey, u64, Arc<Anomalies>)>,
    models2: crate::models2::State,
    ray_panel: raytraces::map::Panel,
    ray_maps: raytraces::map::State,
    map_rays: map_rays::Overlay,
    slice_curved: bool,
    slice_height: HeightRange,
    slice_cache: Option<(SliceKey, SliceData)>,
    /// Mark the midpoints of the short and long paths on the map and in the slice.
    slice_midpoints: bool,
    /// What the slice shows: its own switches, apart from the map's.
    slice_l: Layers,
    /// The further maps (GloTEC, WAM-IPE, SWPC) shown in the slice.
    slice_extra: Vec<Raster>,
    slice_heights: Vec<(SliceLayer, LayerSource)>,
    slice_soil: bool,
    slice_soil_source: slice::SoilSource,
    slice_mirror_hops: bool,
    raytraces: raytraces::State,
    slice_density: density::State,
    slice_terrain_a: bool,
    slice_terrain_b: bool,
    slice_borders: bool,
    slice_search: layer_picker::Search,
    /// Station B's terrain profile, by what it was loaded for.
    slice_b_terrain: Option<(String, Option<Arc<TerrainResult>>)>,
    /// User zoom, pan and rotation of the slice drawing.
    slice_view: slice::SliceTransform,
    slice_surface: Option<slice::Surface>,
    slice_rays: slice::RayCaches,
    slice_scroll_accum: f32,
    slice_scroll_at: Option<std::time::Instant>,

    terrain_job: Arc<TerrainJob>,
    /// Location id the running terrain job is downloading for (None: the bare centre).
    terrain_job_for: Option<String>,
    /// Locations waiting for a terrain download, by id.
    terrain_queue: VecDeque<String>,
    /// Locations whose last terrain download failed: not retried on their own.
    terrain_failed: HashSet<String>,
    /// Positions a location is being moved to in the Library, waiting for
    /// a terrain download: (location id, position, antenna height).
    terrain_points: VecDeque<(String, LatLon, f64)>,
    /// Profiles downloaded for such positions, kept until the move is saved.
    terrain_staged: HashMap<String, Arc<TerrainResult>>,
    /// The Settings page is open in place of the map.
    menu_save: menu_settings::Autosave,
    settings_open: bool,
    find: find::Bar,
    /// Saved location ID for future launches, independent of the current station.
    default_station_a: Option<String>,
    benchmark: raytraces::benchmark::Page,
    job_log: crate::job_log::View,
    graphs: graphs::Playground,
    transfers: raytraces::transfer::Transfers,
    live_verify: raytraces::verify::Page,
    /// Size limit of the download cache, MB.
    cache_limit_mb: f64,
    settings_error: Option<String>,
    shortcuts: shortcuts::Shortcuts,
    cache_checked: Option<std::time::Instant>,
    /// Station A was set (a saved location, typed coordinates, a right
    /// click or a search), not just left at the map's starting centre.
    center_set: bool,
    /// Antenna height used for the terrain of a station A that is not a
    /// saved location, m AGL.
    unsaved_height_m: f64,
    /// Latitude, longitude and locator typed for a station that is not set.
    station_entry: [[String; 3]; 2],
    /// Datasets ticked for download for a station that is not saved:
    /// terrain, SoilGrids, noise.
    adhoc_want: [[bool; 3]; 2],
    adhoc: [AdHoc; 2],
    /// Download keys follow the point across a swap, including jobs in flight.
    adhoc_keys: [&'static str; 2],
    adhoc_soil: crate::soil::SoilFetch,
    adhoc_noise: crate::noise::NoiseFetch,
    /// Elevation downloads for the 3-D views.
    dem_fetch: crate::dem::DemFetch,
    /// The location view is shown beside the maps, and the station it shows.
    location_view: bool,
    location_view_slot: usize,
    /// Left-to-right order of the views.
    view_order: [ViewKind; 3],
    /// Job generation last drained.
    terrain_job_gen: u64,
    /// Antenna height the horizon is computed for: the selected placement's,
    /// else the location's default.
    terrain_height_m: f64,
    ring_color: RingColor,
    /// Take-off angle lower bound for the clear/blocked ring, degrees.
    takeoff_min_deg: f32,
    /// Profile of the centre at its stored height; `terrain_result` is this
    /// profile re-traced at `terrain_height_m`.
    terrain_base: Option<Arc<TerrainResult>>,
    terrain_result: Option<Arc<TerrainResult>>,
    /// Bumped whenever `terrain_result` changes (cache key).
    terrain_gen: u64,

    locations: LocationStore,
    antennas: AntennaStore,
    /// The Library's ionosphere model configs.
    iono_configs: crate::ionoconfig::IonoConfigStore,
    solver: SolveQueue,
    /// Background noise-dataset lookups for locations.
    noise_fetch: crate::noise::NoiseFetch,
    /// Background SoilGrids lookups for locations.
    soil_fetch: crate::soil::SoilFetch,
    library: Library,
    /// Stations A (the centre) and B (the far end of the slice).
    stations: [Option<StationPick>; 2],
    /// Station A transmits; otherwise it receives and B transmits.
    tx_is_a: bool,
    /// Search text of the two station pickers.
    station_query: [String; 2],
    /// Name typed for "save centre as".
    ctx: egui::Context,
    /// Space-weather chart panel: time window and which charts are shown.
    chart_window: ChartWindow,
    charts_on: ChartSet,
    /// Name of the saved location the map is currently centred on.
    location_current: Option<String>,
    location_notice: Option<String>,

    /// Raster state of the azimuthal map and of the split view's second map.
    grid: [Option<PixelGrid>; 2],
    grid_key: [Option<GridKey>; 2],
    texture: [Option<TextureHandle>; 2],
    compose_key: [Option<ComposeKey>; 2],
    /// Split view: the azimuthal map on the left, a Mercator map or a globe
    /// with the same layers on the right.
    interactive: bool,
    /// The second map is the globe.
    alt_globe: bool,
    /// Mercator view: longitude (degrees) and Mercator ordinate (radians) at
    /// the middle, and the zoom (1 fits the longer edge).
    alt_merc: Option<(f64, f64, f64)>,
    /// Globe view: the point facing the viewer and the zoom (1 covers the viewport).
    alt_globe_view: Option<(LatLon, f64)>,
    alt_moved_at: Option<std::time::Instant>,
    last_compose_ms: f64,
    scroll_accum: f32,
    last_scroll_at: Option<std::time::Instant>,
    last_zoom_change: Option<std::time::Instant>,

    /// Development aid: write a PNG of the window after a few frames, then quit.
    screenshot: Option<std::path::PathBuf>,
    screenshot_done: Arc<std::sync::atomic::AtomicBool>,
    screenshot_burst: usize,
    screenshots_saved: Arc<std::sync::atomic::AtomicUsize>,
    frame_count: u64,
}

pub(crate) fn configure_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|st| {
        st.spacing.scroll = egui::style::ScrollStyle::solid();
        for font in st.text_styles.values_mut() {
            font.size = font.size.max(crate::MIN_FONT_PT);
        }
    });
}

// Suppress map readouts on the press itself, before egui opens the menu on release.
fn map_hover(response: &egui::Response) -> Option<Pos2> {
    if response.secondary_clicked()
        || response.context_menu_opened()
        || response.ctx.input(|i| i.pointer.secondary_down())
    {
        return None;
    }
    response.hover_pos()
}

impl TrayzersApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        startup: crate::StartupOptions,
        icon: &egui::IconData,
    ) -> Self {
        crate::i18n::init(&cc.egui_ctx);
        configure_style(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let tiles = TileStore::new(4, move || ctx.request_repaint());
        let terrain_job = Arc::new(TerrainJob::default());
        let feeds = {
            let ctx = cc.egui_ctx.clone();
            Feeds::start(move || ctx.request_repaint())
        };
        let locations = LocationStore::load();
        let (cache_limit_mb, default_station_a, menu) = load_map_settings(&locations);
        let launch_station = launch_station_a(&startup, &locations, default_station_a.as_deref());
        let center = startup
            .center
            .or_else(|| launch_station.map(|i| locations.items()[i].center))
            .map(|c| LatLon::new(c.lat.clamp(-90.0, 90.0), geo::normalize_lon(c.lon)))
            .unwrap_or(LatLon::new(0.0, 0.0));
        let terrain_height_m = startup.terrain_height_m.unwrap_or(0.0);
        if startup.terrain_height_m.is_some() {
            let ctx = cc.egui_ctx.clone();
            terrain_job.start(center, terrain_height_m, move || ctx.request_repaint());
        }
        let mut library = Library::default();
        library.open = startup.library.is_some();
        library.tab = startup.library.unwrap_or(library::Tab::Locations);
        library.three_d = startup.pattern_3d;
        let mut app = Self {
            outlines: Default::default(),
            app_icon: cc.egui_ctx.load_texture(
                crate::identity::NAME,
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                egui::TextureOptions::LINEAR,
            ),
            center,
            top_az_deg: startup.top_az.unwrap_or(0.0).rem_euclid(360.0),
            map_menu: None,
            map_menu_name: String::new(),
            map_menu_spot: None,
            map_menu_at: None,
            tile_peak: 0,
            search_mode: crate::places::Mode::Place,
            search_text: String::new(),
            search_found: None,
            radius_deg: startup
                .radius_deg
                .unwrap_or(MAX_RADIUS_DEG)
                .clamp(MIN_RADIUS_DEG, MAX_RADIUS_DEG),
            expanded: None,
            view_windows: Default::default(),
            panel_open: startup.panel_open.unwrap_or(true),
            right_panel_open: startup.panel_open.unwrap_or(true),
            layers: startup.layers.unwrap_or_default(),
            raster_picker: Default::default(),
            algebra: Default::default(),
            map_rasters: Default::default(),
            raster_density: Default::default(),
            clock: startup.clock.unwrap_or(ClockMode::Both),
            time_panel: time_panel::TimePanel::new(!matches!(startup.clock, Some(ClockMode::Local))),
            locator_input: geo::maidenhead::encode(center, 6),
            style: Style::default(),
            basemap: Arc::new(Basemap::embedded()),
            land_mask: Arc::new(LandMask::embedded()),
            wmm: Wmm::embedded(),
            tiles,
            fields: None,
            feeds,
            spots: {
                let ctx = cc.egui_ctx.clone();
                crate::spots::Spots::start(move || ctx.request_repaint())
            },
            spot_cfg: {
                let mut c = crate::spots::Config {
                    wspr: startup.spots.iter().any(|s| s == "wspr"),
                    rbn: startup.spots.iter().any(|s| s == "rbn"),
                    psk: startup.spots.iter().any(|s| s == "psk"),
                    ..Default::default()
                };
                if let Some(m) = startup.spots_window {
                    c.window_min = m;
                }
                if let Some(call) = &startup.spots_call {
                    c.call = crate::spots::clean_call(call);
                }
                c
            },
            spot_paths: Default::default(),
            slice_open: startup.slice_target.is_some(),
            slice_az_deg: startup.slice_az.unwrap_or(0.0).rem_euclid(360.0),
            slice_long_path: startup.slice_long,
            slice_target: startup.slice_target,
            slice_hover_km: None,
            model: ModelSettings::default(),
            models2_range_deg: startup.models2_range.unwrap_or(0.0).clamp(0.0, 180.0),
            models2_layer_tex: None,
            models2_ran: None,
            models2_seen: None,
            models2_stop: None,
            ccir: Arc::new(Ccir::embedded()),
            voa: Arc::new(Voacap::embedded()),
            modip: std::sync::OnceLock::new(),
            clim: None,
            iono_maps: std::collections::HashMap::new(),
            iono_maps_generation: 0,
            slice_bands: HashMap::new(),
            anom: None,
            models2: {
                let mut m = crate::models2::State::default();
                m.pending = !startup.models2.is_empty();
                m.scroll_frames = if startup.models2.is_empty() { 0 } else { 3 };
                for kind in &startup.models2 {
                    let row = m.add(*kind);
                    if let Some(g) = startup.models2_ground {
                        row.inputs.ground = g;
                    }
                    if let Some(h) = startup.models2_height {
                        row.inputs.f2_height = h;
                    }
                }
                // What to have on show from the start.
                if let Some(first) = m.rows.first().map(|r| r.id) {
                    use crate::models2::{Stat, HIST_ID};
                    let several = m.rows.len() >= 2;
                    let o = startup.models2_map.unwrap_or(Overlay::Muf);
                    m.show = Some(if startup.models2_hist {
                        (HIST_ID, o)
                    } else if startup.models2_all && several {
                        (Stat::Spread.id(), o)
                    } else {
                        (first, o)
                    });
                    if startup.models2_all {
                        m.panel = Some(if several {
                            (Stat::Mean.id(), Overlay::Snr)
                        } else {
                            (first, Overlay::Reliability)
                        });
                    }
                }
                m
            },
            ray_panel: Default::default(),
            ray_maps: raytraces::map::State::default(),
            map_rays: Default::default(),
            slice_curved: !startup.slice_flat,
            slice_height: HeightRange::Auto,
            slice_midpoints: startup.slice_midpoints,
            slice_l: Layers {
                rings: true,
                day_night: true,
                land_sea: true,
                ..Layers::none()
            },
            slice_extra: Vec::new(),
            slice_heights: Vec::new(),
            slice_soil: false,
            slice_soil_source: slice::SoilSource::Combined,
            slice_mirror_hops: true,
            raytraces: raytraces::State::default(),
            slice_density: density::State::default(),
            slice_terrain_a: true,
            slice_terrain_b: true,
            slice_borders: false,
            slice_search: Default::default(),
            slice_b_terrain: None,
            slice_view: slice::SliceTransform::default(),
            slice_surface: None,
            slice_rays: Default::default(),
            slice_scroll_accum: 0.0,
            slice_scroll_at: None,
            slice_cache: None,
            terrain_job,
            terrain_job_for: None,
            terrain_queue: VecDeque::new(),
            terrain_failed: HashSet::new(),
            terrain_points: VecDeque::new(),
            terrain_staged: HashMap::new(),
            menu_save: Default::default(),
            settings_open: startup.settings,
            find: Default::default(),
            benchmark: raytraces::benchmark::Page::new(startup.benchmark),
            job_log: Default::default(),
            graphs: graphs::Playground::new(startup.graphs),
            transfers: Default::default(),
            live_verify: raytraces::verify::Page::new(startup.live_verify),
            cache_limit_mb,
            default_station_a,
            settings_error: None,
            shortcuts: Default::default(),
            cache_checked: None,
            center_set: startup.center.is_some(),
            unsaved_height_m: startup.terrain_height_m.unwrap_or(10.0),
            station_entry: Default::default(),
            adhoc_want: [[true; 3]; 2],
            adhoc: Default::default(),
            adhoc_keys: ["point:a", "point:b"],
            adhoc_soil: crate::soil::SoilFetch::default(),
            adhoc_noise: crate::noise::NoiseFetch::default(),
            dem_fetch: crate::dem::DemFetch::default(),
            location_view: startup.location_view,
            location_view_slot: 0,
            view_order: [ViewKind::Location, ViewKind::Azimuth, ViewKind::Interactive],
            terrain_job_gen: 0,
            terrain_height_m,
            ring_color: RingColor::AbsoluteElevation,
            takeoff_min_deg: 3.0,
            terrain_base: None,
            terrain_result: None,
            terrain_gen: 0,
            locations,
            iono_configs: crate::ionoconfig::IonoConfigStore::load(),
            antennas: {
                let mut a = AntennaStore::load();
                let ctx = cc.egui_ctx.clone();
                a.set_repaint(move || ctx.request_repaint());
                a
            },
            solver: SolveQueue::default(),
            soil_fetch: crate::soil::SoilFetch::default(),
            noise_fetch: crate::noise::NoiseFetch::default(),
            library,
            stations: [None, None],
            tx_is_a: !startup.rx,
            station_query: [String::new(), String::new()],
            ctx: cc.egui_ctx.clone(),
            chart_window: startup.chart_window.unwrap_or(ChartWindow::H24),
            charts_on: startup.charts.unwrap_or_default(),
            location_current: None,
            location_notice: None,
            grid: [None, None],
            grid_key: [None, None],
            texture: [None, None],
            compose_key: [None, None],
            interactive: startup.interactive.is_some(),
            alt_globe: startup.interactive == Some(true),
            alt_merc: None,
            alt_globe_view: None,
            alt_moved_at: None,
            last_compose_ms: 0.0,
            scroll_accum: 0.0,
            last_scroll_at: None,
            last_zoom_change: None,
            screenshot: startup.screenshot.clone(),
            screenshot_done: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            screenshot_burst: startup.burst.unwrap_or(1).max(1),
            screenshots_saved: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            frame_count: 0,
        };
        if let Some(i) = launch_station {
            let id = app.locations.items()[i].id.clone();
            app.use_station(0, id, None);
        } else {
            app.location_current = app
                .locations
                .find_at(app.center)
                .map(|i| app.locations.items()[i].name.clone());
        }
        crate::ionomodel::sync(app.iono_configs.items());
        app.restore_menu(&startup, menu);
        // The slice's own layers: a name at a time, so that several of
        // the further maps can be on together.
        for name in &startup.slice_layers {
            if name == "soil" {
                app.slice_soil = true;
            } else if name == "borders" {
                app.slice_borders = true;
            } else if !app.slice_l.set_by_name(name) {
                log::warn!("--slice-layers: unknown layer {name}");
            }
            let l = &mut app.slice_l;
            let picked = [
                l.glotec_extra.take().map(Raster::Glotec),
                l.wamipe_extra.take().map(Raster::Wamipe),
                l.wamipe_profile.take().map(Raster::WamProfile),
                l.magnetic.take().map(Raster::Magnetic),
                l.model.take().map(Raster::Model),
            ];
            app.slice_extra.extend(picked.into_iter().flatten());
            for (flag, r) in [
                (&mut l.anom_swpc_tec, Raster::AnomSwpcTec),
                (&mut l.anom_swpc_muf, Raster::AnomSwpcMuf),
            ] {
                if std::mem::take(flag) {
                    app.slice_extra.push(r);
                }
            }
        }
        if let Some(t) = startup.slice_target {
            if app.stations[1].is_none() {
                app.station_query[1] = point_text(t);
            }
            if startup.slice_az.is_none() {
                app.slice_az_deg = bearing(app.center, t);
            }
        }
        if !startup.import_antennas.is_empty() {
            app.import_antennas(&startup.import_antennas);
        }
        for (slot, arg) in [(0, &startup.location), (1, &startup.second)] {
            let Some(arg) = arg else { continue };
            let (name, placement) = match arg.split_once('/') {
                Some((n, p)) => (n.trim(), Some(p.trim())),
                None => (arg.trim(), None),
            };
            match app.locations.find(name) {
                Some(i) => {
                    let entry = &app.locations.items()[i];
                    let pid = placement.and_then(|p| {
                        entry
                            .placements
                            .iter()
                            .find(|pl| {
                                library::placement_label(pl, &app.antennas)
                                    .to_lowercase()
                                    .starts_with(&p.to_lowercase())
                                    || pl.id == p
                            })
                            .map(|pl| pl.id.clone())
                    });
                    if placement.is_some() && pid.is_none() {
                        log::warn!(
                            "no placement '{}' at {}",
                            placement.unwrap_or(""),
                            entry.name
                        );
                    }
                    let id = entry.id.clone();
                    app.use_station(slot, id, pid);
                }
                None => log::warn!("no saved location named '{name}'"),
            }
        }
        // `--library locations` opens on station A's location when there is one.
        if startup.library == Some(library::Tab::Locations) {
            if let Some(pick) = app.stations[0].clone() {
                app.library.focus_location(&pick.location, pick.placement);
            }
        }
        if startup.noise_map {
            if let Some(pick) = app.stations[0].clone() {
                app.library.open_noise_map(&pick.location, &app.locations);
            }
        }
        if startup.pick_map {
            let c = app.center;
            app.library.open_new(c);
        }
        if startup.edit_location {
            if let Some(pick) = app.stations[0].clone() {
                app.library.open_edit(&pick.location, &app.locations);
            }
        }
        if let Some(path) = &startup.point_cloud {
            let ctx = app.ctx.clone();
            app.library.import_point_cloud(path.clone(), &ctx);
        }
        if startup.point_cloud_3d {
            app.library.show_point_cloud_3d();
        }
        if let Some(name) = &startup.antenna {
            match app.antennas.find_name(name) {
                Some(i) => {
                    app.library.ant_selected = Some(app.antennas.items()[i].id.clone());
                    app.library.tab = library::Tab::Antennas;
                    app.library.open = true;
                }
                None => log::warn!("--antenna: no antenna named '{name}'"),
            }
        }
        let model_layer = |spec: &str, flag: &str| {
            let found = spec
                .rsplit_once('/')
                .and_then(|(name, key)| crate::ionomodel::ModelLayer::find(name, key));
            if found.is_none() {
                log::warn!("{flag}: no map '{spec}' (expects CONFIG NAME/output, e.g. \"My model/fof2\")");
            }
            found
        };
        if let Some(spec) = &startup.model_layer {
            if let Some(k) = model_layer(spec, "--model-layer") {
                for r in Raster::all() {
                    r.set(&mut app.layers, false);
                }
                app.layers.model = Some(k);
            }
        }
        for spec in &startup.slice_layer_srcs {
            if let Some((_, name)) = spec.split_once('=')
                .filter(|(key, _)| key.trim().eq_ignore_ascii_case("density"))
            {
                if !app.slice_density.select(name.trim(), app.iono_configs.items()) {
                    log::warn!("--slice-layer: no electron density source '{name}'");
                }
                continue;
            }
            let parsed = spec.split_once('=').and_then(|(l, src)| {
                let row = crate::modelview::SliceLayer::from_label(l)?;
                let (i, layer) = (row.index(), row.band());
                let fixed = match src.trim().to_ascii_lowercase().as_str() {
                    "glotec" => Some(crate::modelview::LayerSource::Glotec { thickness: true }),
                    "glotec-height" => Some(crate::modelview::LayerSource::Glotec { thickness: false }),
                    "wamipe" => Some(crate::modelview::LayerSource::Wamipe { thickness: true }),
                    "wamipe-height" => Some(crate::modelview::LayerSource::Wamipe { thickness: false }),
                    _ => None,
                };
                let source = if let Some(f) = fixed {
                    crate::modelview::LayerSource::fixed_for(layer).into_iter().any(|(s, _, _)| s == f).then_some(f)?
                } else {
                    // CONFIG, or CONFIG@height for its height only.
                    let (name, thickness) = match src.trim().strip_suffix("@height") {
                        Some(n) => (n.trim(), false),
                        None => (src.trim(), true),
                    };
                    let e = crate::ionomodel::entries().into_iter().find(|e| e.config.name == name)?;
                    crate::ionomodel::layer_support(e.config.model, &e.config.values)[layer.index()]
                        .then(|| crate::modelview::LayerSource::Config { id: e.config.id.clone(), thickness })?
                };
                Some((i, source))
            });
            match parsed {
                Some((i, source)) if !source.thickness() => {
                    let line = (SliceLayer::ALL[i], source);
                    if !app.slice_heights.contains(&line) {
                        app.slice_heights.push(line);
                    }
                }
                Some((i, source)) => {
                    app.model.slice_layer_on[i] = true;
                    app.model.slice_layer_src[i] = Some(source);
                }
                None => log::warn!("--slice-layer: cannot use '{spec}' (expects LAYER=glotec|glotec-height|wamipe|wamipe-height, LAYER=CONFIG NAME or LAYER=CONFIG NAME@height, LAYER D, E or F, for a model that gives that layer)"),
            }
        }
        for spec in &startup.slice_models {
            if let Some(k) = model_layer(spec, "--slice-model") {
                app.slice_extra.push(Raster::Model(k));
            }
        }
        if let Some(name) = &startup.iono_config {
            match app.iono_configs.find(name) {
                Some(i) => {
                    let id = app.iono_configs.items()[i].id.clone();
                    app.library.open_iono(&id);
                }
                None => log::warn!("--iono-config: no ionosphere model config named '{name}'"),
            }
        }
        if let Some(kind) = &startup.iono_new {
            let model = crate::ionoconfig::ModelType::from_key(kind);
            if model.is_none() && !kind.is_empty() {
                log::warn!("--iono-new: unknown model type '{kind}'");
            }
            app.library.open_iono_new(model);
        }
        if let Some(text) = &startup.search {
            use crate::places::{self, Mode};
            let found = [Mode::LatLon, Mode::H3, Mode::Grid]
                .into_iter()
                .find_map(|m| places::parse(m, text).map(|f| (m, f)))
                .or_else(|| {
                    places::search_places(text, 1)
                        .into_iter()
                        .next()
                        .map(|f| (Mode::Place, f))
                });
            match found {
                Some((mode, f)) => {
                    app.search_mode = mode;
                    app.search_text = text.clone();
                    app.search_found = Some(f);
                    app.layers.search = true;
                }
                None => log::warn!("--search: nothing found for '{text}'"),
            }
        }
        app.ensure_placement_terrain();
        app
    }

    /// Import antenna project files into the library and start solving them.
    fn import_antennas(&mut self, paths: &[std::path::PathBuf]) {
        let ctx = self.ctx.clone();
        let saved = self.saved_terrain_ids();
        let mut shared = library::Shared {
            locations: &mut self.locations,
            antennas: &mut self.antennas,
            solver: &self.solver,
            iono: &mut self.iono_configs,
            wam: &self.feeds.wamipe,
            indices: self.feeds.indices.data(),
            peaks: crate::ionoconfig::peaks::Feeds { glotec: self.feeds.glotec.data(), wam: self.feeds.wamipe.data() },
            tiles: &self.tiles,
            map_center: self.center,
            soil_fetch: &self.soil_fetch,
            noise_fetch: &self.noise_fetch,
            dem: &self.dem_fetch,
            terrain_state: &move |id: &str| {
                if saved.contains(id) {
                    TerrainState::Saved
                } else {
                    TerrainState::Missing
                }
            },
        };
        self.library.import_files(paths, &mut shared, &ctx);
    }

    fn saved_terrain_ids(&self) -> HashSet<String> {
        self.locations
            .items()
            .iter()
            .filter(|l| l.terrain_file.is_some())
            .map(|l| l.id.clone())
            .collect()
    }

    /// Make location `location` (and one of its placements) station `slot`:
    /// A recentres the map and loads the terrain profile, B becomes the far
    /// end of the slice. Terrain is downloaded in the background when missing.
    fn use_station(&mut self, slot: usize, location: String, placement: Option<String>) {
        let Some(i) = self.locations.find_id(&location) else {
            return;
        };
        let entry = self.locations.items()[i].clone();
        let current = if slot == 0 {
            Some(self.center)
        } else {
            self.slice_target
        };
        if !current.is_some_and(|p| slice::coincident(p, entry.center)) {
            self.raytraces.set_link(None);
        }
        let placement = placement
            .filter(|p| entry.placement(p).is_some())
            .or_else(|| entry.placements.first().map(|p| p.id.clone()));
        let height = placement
            .as_deref()
            .and_then(|p| entry.placement(p))
            .map(|pi| entry.placements[pi].height_agl_m)
            .unwrap_or(entry.antenna_height_m);
        self.stations[slot] = Some(StationPick {
            location: location.clone(),
            placement,
        });
        self.station_query[slot] = entry.name.clone();
        if slot == 0 {
            self.center_set = true;
            self.center = LatLon::new(
                entry.center.lat.clamp(-90.0, 90.0),
                geo::normalize_lon(entry.center.lon),
            );
            self.locator_input = geo::maidenhead::encode(self.center, 6);
            self.location_current = Some(entry.name.clone());
            self.terrain_height_m = height;
            self.terrain_base = self.locations.load_terrain(i).map(Arc::new);
            self.terrain_result = None;
            self.terrain_gen += 1;
            if let Some(b) = self.station_center(1).or(self.slice_target) {
                self.slice_target = Some(b);
                self.slice_az_deg = bearing(self.center, b);
            }
            self.location_notice = Some(match &self.terrain_base {
                Some(_) => format!("Station A: {} with its terrain profile.", entry.name),
                None => format!("Station A: {}; downloading its terrain.", entry.name),
            });
        } else {
            self.slice_target = Some(entry.center);
            self.slice_az_deg = bearing(self.center, entry.center);
            self.slice_open = true;
            self.location_notice = Some(format!("Station B: {}.", entry.name));
        }
        // Refresh old whole-metre profiles in the background on selection.
        self.request_terrain(&entry.id);
    }

    /// Centre of the location picked for station `slot`.
    fn station_center(&self, slot: usize) -> Option<LatLon> {
        let pick = self.stations[slot].as_ref()?;
        let i = self.locations.find_id(&pick.location)?;
        Some(self.locations.items()[i].center)
    }

    /// The placement chosen for station `slot`, if any.
    fn station_placement(&self, slot: usize) -> Option<crate::locations::Placement> {
        let pick = self.stations[slot].as_ref()?;
        let i = self.locations.find_id(&pick.location)?;
        let entry = &self.locations.items()[i];
        let pi = entry.placement(pick.placement.as_deref()?)?;
        Some(entry.placements[pi].clone())
    }

    /// Ground of the location at station `slot`, when its soil mode gives one.
    fn station_ground(&self, slot: usize) -> Option<(f64, f64)> {
        let Some(pick) = self.stations[slot].as_ref() else {
            // A point that is not saved: the soil downloaded for it.
            let p = self.station_point(slot)?;
            return self.adhoc[slot].soil.ground(p);
        };
        let i = self.locations.find_id(&pick.location)?;
        self.locations.items()[i].ground()
    }

    /// Station `slot` when it is set but is not a saved location.
    fn station_point(&self, slot: usize) -> Option<LatLon> {
        if self.stations[slot].is_some() {
            return None;
        }
        if slot == 0 {
            self.center_set.then_some(self.center)
        } else {
            self.slice_target
        }
    }

    /// Antenna height of station A for its terrain: the selected
    /// placement's, else the location's default, else 10 m for a point
    /// that is not saved.
    fn station_a_height(&self) -> f64 {
        if let Some(p) = self.station_placement(0) {
            return p.height_agl_m;
        }
        self.stations[0]
            .as_ref()
            .and_then(|pick| self.locations.find_id(&pick.location))
            .map(|i| self.locations.items()[i].antenna_height_m)
            .unwrap_or(self.unsaved_height_m)
    }

    fn station_a_ring_antenna(
        &self,
    ) -> Option<(Arc<crate::antenna::Pattern>, crate::locations::Placement)> {
        let placement = self.station_placement(0)?;
        // Checking menu availability alone should not start a ground solve.
        let ground = match self.ring_color {
            RingColor::Gain(_) => self.station_ground(0),
            _ => None,
        };
        let pattern = library::placement_pattern(&placement, &self.antennas, ground)?;
        (!pattern.is_isotropic()).then_some((pattern, placement))
    }

    /// The scale the terrain ring is coloured by.
    fn ring_scale(&self, t: &TerrainResult) -> RingScale {
        let gain = match self.ring_color {
            RingColor::Gain(mode) => self.station_a_ring_antenna().map(|(pattern, placement)| {
                terrain_gain_ring(
                    mode,
                    &pattern,
                    &placement,
                    &t.horizon_angle_deg,
                    self.takeoff_min_deg,
                )
            }),
            _ => None,
        };
        RingScale::with(t, self.ring_color, self.takeoff_min_deg, gain)
    }

    /// Keep what was downloaded for the stations that are not saved in
    /// step with where they are, and take finished lookups.
    fn sync_adhoc(&mut self) {
        for slot in 0..2 {
            let p = self.station_point(slot);
            if self.adhoc[slot].at != p {
                self.adhoc[slot] = AdHoc {
                    at: p,
                    ..AdHoc::default()
                };
                let key = self.adhoc_keys[slot];
                self.terrain_staged.remove(key);
                self.terrain_points.retain(|(q, _, _)| q != key);
                self.terrain_failed.remove(&format!("draft:{key}"));
            }
        }
        let slot_of = |id: &str| self.adhoc_keys.iter().position(|&key| key == id);
        for (id, result) in self.adhoc_soil.take_finished() {
            let Some(slot) = slot_of(&id) else { continue };
            match result {
                Ok(est) => {
                    let soil = &mut self.adhoc[slot].soil;
                    soil.mode = crate::soil::Mode::Dataset;
                    soil.dataset = crate::soil::Dataset::SoilGrids;
                    soil.soilgrids = Some(est);
                }
                Err(e) => self.adhoc[slot].errors.push(format!("Soil: {e}")),
            }
        }
        for (id, result) in self.adhoc_noise.take_finished() {
            let Some(slot) = slot_of(&id) else { continue };
            match result {
                Ok(crate::noise::Fetched::Density(e)) => {
                    let noise = &mut self.adhoc[slot].noise;
                    noise.mode = crate::noise::Mode::Dataset;
                    noise.dataset = crate::noise::Dataset::Census;
                    noise.estimate = Some(e);
                }
                Ok(_) => {}
                Err(e) => self.adhoc[slot].errors.push(format!("Noise: {e}")),
            }
        }
        self.terrain_height_m = self.station_a_height();
    }

    /// Make a point station A without saving it as a location.
    fn set_station_a_point(&mut self, p: LatLon) {
        self.stations[0] = None;
        self.set_center(p);
        self.station_query[0] = point_text(self.center);
    }

    /// Station A is no longer set; the map stays where it is.
    fn clear_station_a(&mut self) {
        self.raytraces.set_link(None);
        self.stations[0] = None;
        self.station_query[0].clear();
        self.center_set = false;
        self.terrain_base = None;
    }

    /// The location at station `slot` and its noise profile, when its noise
    /// mode gives one.
    fn station_noise(&self, slot: usize) -> Option<(LatLon, crate::noise::Profile)> {
        let Some(pick) = self.stations[slot].as_ref() else {
            let p = self.station_point(slot)?;
            return Some((p, self.adhoc[slot].noise.profile(p)?));
        };
        let i = self.locations.find_id(&pick.location)?;
        let entry = &self.locations.items()[i];
        Some((entry.center, entry.noise_profile()?))
    }

    /// Name of the location at station `slot`.
    fn station_name(&self, slot: usize) -> Option<String> {
        let pick = self.stations[slot].as_ref()?;
        let i = self.locations.find_id(&pick.location)?;
        Some(self.locations.items()[i].name.clone())
    }

    fn draw_station_b(&self, painter: &egui::Painter, view: &MapView, labels: &mut Labeler, color: Color32) {
        let Some(target) = self.slice_target else { return };
        let Some(pos) = view.to_screen(target) else { return };
        painter.circle_stroke(pos, 6.0, Stroke::new(2.0, color));
        painter.circle_stroke(pos, 6.0, Stroke::new(0.8, Color32::BLACK));
        let role = if self.tx_is_a { "RX" } else { "TX" };
        let name = self.station_name(1).unwrap_or_else(|| {
            format!(
                "{}°, {}° {}",
                layers::fmt_deg(round6(target.lat)),
                layers::fmt_deg(round6(target.lon)),
                geo::maidenhead::encode(target, 6)
            )
        });
        labels.near(painter, pos, &format!("B · {role} · {name}"), &self.style.small_font, color);
    }

    fn station_pair(&self) -> Option<[LatLon; 2]> {
        Some([self.center_set.then_some(self.center)?, self.slice_target?])
    }

    /// Swap the actual endpoints. A saved location and its exact antenna
    /// selection, or the downloads for an unsaved point, follow the site.
    fn swap_stations(&mut self) {
        let Some([a, b]) = self.station_pair() else { return };
        self.refresh_b_terrain();
        self.terrain_base = self.station_b_terrain();
        self.terrain_result = None;
        self.slice_b_terrain = None;
        self.terrain_gen += 1;

        self.stations.swap(0, 1);
        self.station_query.swap(0, 1);
        self.adhoc.swap(0, 1);
        self.adhoc_keys.swap(0, 1);
        self.adhoc_want.swap(0, 1);
        self.tx_is_a = !self.tx_is_a;
        self.center = b;
        self.slice_target = Some(a);
        self.slice_az_deg = bearing(b, a);
        self.locator_input = geo::maidenhead::encode(b, 6);
        self.location_current = self.station_name(0);
        self.location_notice = None;
        self.terrain_height_m = self.station_a_height();
        self.raytraces.set_link(None);
        self.refresh_b_terrain();
    }

    /// Make an arbitrary point station B without saving it as a location.
    fn set_station_b_point(&mut self, p: LatLon) {
        self.raytraces.set_link(None);
        self.slice_az_deg = bearing(self.center, p);
        self.slice_target = Some(p);
        self.slice_open = true;
        self.stations[1] = None;
        self.station_query[1] = point_text(p);
    }

    /// A selected placement belongs to its location. Carry it across an
    /// A/B reversal only when that location is actually a reported endpoint.
    fn load_spot(&mut self, spot: crate::spots::Spot, tx_is_a: bool) {
        let selected = [0, 1].map(|slot| self.station_center(slot).zip(self.stations[slot].as_ref()));
        let endpoints = spot_endpoints(&spot, tx_is_a, selected);
        for (slot, (point, pick)) in endpoints.into_iter().enumerate() {
            match pick {
                Some(p) if self.stations[slot].as_ref() == Some(&p) => (),
                Some(p) => self.use_station(slot, p.location, p.placement),
                None if slot == 0 => self.set_station_a_point(point),
                None => self.set_station_b_point(point),
            }
        }
        self.slice_open = true;
        self.tx_is_a = tx_is_a;
        self.raytraces.set_link(Some(spot));
    }

    fn clear_station_b(&mut self) {
        self.raytraces.set_link(None);
        self.stations[1] = None;
        self.station_query[1].clear();
        self.slice_target = None;
        self.slice_open = false;
        self.slice_hover_km = None;
        self.slice_b_terrain = None;
        self.terrain_gen += 1;
        self.slice_cache = None;
        self.slice_view = Default::default();
        self.slice_surface = None;
    }

    /// Re-read the selected placements after the library changed them.
    fn refresh_station_placements(&mut self) {
        for slot in 0..2 {
            let Some(pick) = self.stations[slot].clone() else {
                continue;
            };
            let Some(i) = self.locations.find_id(&pick.location) else {
                self.stations[slot] = None;
                self.station_query[slot].clear();
                if slot == 1 {
                    self.clear_station_b();
                }
                continue;
            };
            let entry = self.locations.items()[i].clone();
            let placement = pick
                .placement
                .filter(|p| entry.placement(p).is_some())
                .or_else(|| entry.placements.first().map(|p| p.id.clone()));
            if slot == 0 {
                let height = placement
                    .as_deref()
                    .and_then(|p| entry.placement(p))
                    .map(|pi| entry.placements[pi].height_agl_m)
                    .unwrap_or(entry.antenna_height_m);
                self.terrain_height_m = height;
                if entry.center != self.center {
                    // The location was moved in the library: follow it.
                    self.use_station(0, pick.location.clone(), placement.clone());
                }
            } else if Some(entry.center) != self.slice_target {
                self.raytraces.set_link(None);
                self.slice_target = Some(entry.center);
                self.slice_az_deg = bearing(self.center, entry.center);
            }
            self.station_query[slot] = entry.name.clone();
            self.stations[slot] = Some(StationPick {
                location: pick.location,
                placement,
            });
        }
    }

    /// Every location that holds an antenna placement gets its terrain
    /// downloaded and saved; placements are analysed from it at their height.
    /// A moved location has lost its profile, so it is downloaded again.
    fn ensure_placement_terrain(&mut self) {
        let wanted: Vec<String> = self
            .locations
            .items()
            .iter()
            .filter(|l| {
                !l.placements.is_empty()
                    && l.terrain_file.is_none()
                    && !self.terrain_failed.contains(&l.id)
            })
            .map(|l| l.id.clone())
            .collect();
        for id in wanted {
            self.request_terrain(&id);
        }
    }

    /// Queue a terrain download for a saved location.
    fn request_terrain(&mut self, location_id: &str) {
        let Some(i) = self.locations.find_id(location_id) else {
            return;
        };
        if self.locations.has_current_terrain(i)
            || self.terrain_job_for.as_deref() == Some(location_id)
            || self.terrain_queue.iter().any(|q| q == location_id)
        {
            return;
        }
        self.terrain_queue.push_back(location_id.to_string());
        self.start_next_terrain();
    }

    fn start_next_terrain(&mut self) {
        if self.terrain_job.is_running() {
            return;
        }
        while let Some(id) = self.terrain_queue.pop_front() {
            let Some(i) = self.locations.find_id(&id) else {
                continue;
            };
            let entry = &self.locations.items()[i];
            if self.locations.has_current_terrain(i) {
                continue;
            }
            // A profile kept for this place is used instead of a download.
            if let Some(t) = crate::cache::terrain(entry.center) {
                let t = Arc::new(t.at_height(entry.antenna_height_m));
                self.accept_terrain(t, Some(&id));
                continue;
            }
            let ctx = self.ctx.clone();
            self.terrain_job
                .start(entry.center, entry.antenna_height_m, move || {
                    ctx.request_repaint()
                });
            self.terrain_job_for = Some(id);
            return;
        }
        while let Some((id, center, height)) = self.terrain_points.pop_front() {
            if let Some(t) = crate::cache::terrain(center) {
                let t = Arc::new(t.at_height(height));
                self.accept_terrain(t, Some(&format!("draft:{id}")));
                continue;
            }
            let ctx = self.ctx.clone();
            self.terrain_job.start(center, height, move || ctx.request_repaint());
            self.terrain_job_for = Some(format!("draft:{id}"));
            return;
        }
    }

    /// Save a finished profile with its requested station, or stage it for
    /// a draft position. The map uses the profile at its centre.
    fn accept_terrain(&mut self, t: Arc<TerrainResult>, job_for: Option<&str>) {
        if self
            .slice_target
            .is_some_and(|p| angular_distance(t.center, p) * EARTH_RADIUS_KM < 0.001)
        {
            self.slice_b_terrain = None;
        }
        if let Some(id) = job_for.and_then(|key| key.strip_prefix("draft:")) {
            self.terrain_staged.insert(id.to_string(), Arc::clone(&t));
        }
        let saved = job_for
            .and_then(|id| self.locations.find_id(id))
            .filter(|&i| self.locations.items()[i].center == t.center)
            .or_else(|| self.locations.find_at(t.center));
        if let Some(i) = saved {
            let name = self.locations.items()[i].name.clone();
            // An interrupted upgrade must not replace a more complete profile.
            if t.tiles_missing > 0
                && self.locations.load_terrain(i).is_some_and(|old| old.tiles_missing < t.tiles_missing)
            {
                self.location_notice = Some(format!(
                    "Kept the saved terrain for {name} because the update was missing tiles."
                ));
                return;
            }
            self.location_notice = Some(match self.locations.attach_terrain(i, &t) {
                Ok(()) => format!("Terrain profile saved with {name}."),
                Err(e) => format!("Could not save terrain profile for {name}: {e}"),
            });
        }
        if t.center == self.center {
            self.terrain_base = Some(t);
            self.terrain_result = None;
        }
    }

    /// Download the terrain for a position a location is being moved to.
    /// The profile is kept aside until the location is saved there.
    fn request_terrain_at(&mut self, id: &str, center: LatLon, height_m: f64) {
        let key = format!("draft:{id}");
        self.terrain_failed.remove(&key);
        self.terrain_staged.remove(id);
        self.terrain_points.retain(|(q, _, _)| q != id);
        self.terrain_points.push_back((id.to_string(), center, height_m));
        self.start_next_terrain();
    }

    /// Give saved locations the profiles downloaded ahead for their new
    /// positions.
    fn apply_staged_terrain(&mut self) {
        let ids: Vec<String> = self.terrain_staged.keys().cloned().collect();
        for id in ids {
            // Terrain of a station that is not saved stays as it is.
            if id.starts_with("point:") {
                continue;
            }
            let Some(i) = self.locations.find_id(&id) else {
                self.terrain_staged.remove(&id);
                continue;
            };
            let at = self.terrain_staged[&id].center;
            if self.locations.find_at(at) == Some(i) {
                if let Some(t) = self.terrain_staged.remove(&id) {
                    if let Err(e) = self.locations.attach_terrain(i, &t) {
                        self.location_notice = Some(format!("Could not save the terrain profile: {e}"));
                    }
                }
            }
        }
    }

    /// Terrain state of a location for the library window.
    fn terrain_state_fn(&self) -> impl Fn(&str) -> TerrainState + 'static {
        let saved = self.saved_terrain_ids();
        let job_for = self.terrain_job_for.clone();
        let progress = match self.terrain_job.phase() {
            terrain::Phase::Fetching { done, total } => format!("tiles {done}/{total}"),
            terrain::Phase::Tracing { done, total } => format!("rays {done}/{total}"),
            _ => "starting".to_string(),
        };
        let mut queued: Vec<String> = self.terrain_queue.iter().cloned().collect();
        queued.extend(self.terrain_points.iter().map(|(id, _, _)| format!("draft:{id}")));
        let failed = self.terrain_failed.clone();
        // "draft:<id>" asks about the position a location is being moved to.
        let staged: HashSet<String> = self.terrain_staged.keys().map(|id| format!("draft:{id}")).collect();
        move |id: &str| {
            if staged.contains(id) || (!id.starts_with("draft:") && saved.contains(id)) {
                TerrainState::Saved
            } else if job_for.as_deref() == Some(id) {
                TerrainState::Fetching(progress.clone())
            } else if queued.iter().any(|q| q == id) {
                TerrainState::Queued
            } else if failed.contains(id) {
                TerrainState::Failed
            } else {
                TerrainState::Missing
            }
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        use std::sync::atomic::Ordering;
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        ctx.request_repaint();
        if self.terrain_job.is_running()
            || !self.terrain_queue.is_empty()
            || self.solver.running_count() > 0
            || self.antennas.ground_solves_running() > 0
            || self.soil_fetch.running_count() > 0
            || self.noise_fetch.running_count() > 0
            || self.dem_fetch.running_count() > 0
            || self.library.point_cloud_importing()
            || !self.feeds_settled()
            || self.slice_density.sampling()
            || self.graphs.sampling()
            || self.raster_density.sampling()
            || self.models2.pending
            || self.models2.running.is_some()
            || [
                (self.spot_cfg.wspr, crate::spots::Source::Wspr),
                (self.spot_cfg.rbn, crate::spots::Source::Rbn),
                (self.spot_cfg.psk, crate::spots::Source::Psk),
            ]
            .iter()
            .any(|(on, src)| *on && self.spots.status(*src).2.is_none())
        {
            return;
        }
        self.frame_count += 1;
        if self.screenshot_done.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        // Give tiles a moment to arrive when OSM is on; otherwise a few frames suffice.
        let burst = self.screenshot_burst;
        // A burst is for steady-state frame comparison, so let start-up animations finish first.
        let wait = if self.layers.osm { 240 } else { 10 } + if burst > 1 { 120 } else { 0 };
        if self.frame_count >= wait && self.frame_count < wait + burst as u64 {
            let index = (self.frame_count - wait) as usize;
            let done = Arc::clone(&self.screenshot_done);
            let saved = Arc::clone(&self.screenshots_saved);
            let path = if burst > 1 {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("frame")
                    .to_owned();
                path.with_file_name(format!("{stem}_{index:03}.png"))
            } else {
                path
            };
            ctx.request_screenshot(move |img| {
                let [w, h] = img.resolution();
                match image::RgbaImage::from_raw(w as u32, h as u32, img.as_raw().to_vec()) {
                    Some(buf) => {
                        if let Err(e) = buf.save(&path) {
                            eprintln!("screenshot save failed: {e}");
                        } else {
                            println!("screenshot written to {}", path.display());
                        }
                    }
                    None => eprintln!("screenshot buffer size mismatch"),
                }
                if saved.fetch_add(1, Ordering::SeqCst) + 1 >= burst {
                    done.store(true, Ordering::SeqCst);
                }
            });
        }
    }

    fn set_center(&mut self, c: LatLon) {
        self.raytraces.set_link(None);
        self.center = LatLon::new(c.lat.clamp(-90.0, 90.0), geo::normalize_lon(c.lon));
        self.center_set = true;
        self.locator_input = geo::maidenhead::encode(self.center, 6);
        self.location_current = self
            .locations
            .find_at(self.center)
            .map(|i| self.locations.items()[i].name.clone());
        if self.station_center(0).is_some_and(|p| p != self.center) {
            self.stations[0] = None;
            self.station_query[0].clear();
        }
        // The path follows station B from the new centre, saved or not.
        if let Some(b) = self.station_center(1).or(self.slice_target) {
            self.slice_az_deg = bearing(self.center, b);
        }
    }

    /// The Settings page, full screen like the Library.
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button(tr("Back")).on_hover_text(tr("Return to the map")).clicked() {
                self.settings_open = false;
            }
            ui.separator();
            ui.heading(tr("Settings")).reveal("Settings");
            ui.weak(concat!(env!("CARGO_PKG_NAME"), " v", env!("CARGO_PKG_VERSION")));
        });
        ui.separator();
        ui.scope(|ui| crate::i18n::controls(ui, &mut self.settings_error)).response.reveal("Language");
        ui.separator();
        let current = self.default_station_a.as_deref().and_then(|id| self.locations.find_id(id));
        let selected = startup_station_picker(ui, &self.locations, current);
        if selected != current {
            let id = selected.map(|i| self.locations.items()[i].id.clone());
            match crate::compute::save_setting("default_station_a", serde_json::json!(id)) {
                Ok(()) => {
                    self.default_station_a = id;
                    self.settings_error = None;
                }
                Err(e) => self.settings_error = Some(e),
            }
        }
        ui.separator();
        ui.scope(|ui| crate::compute::controls(ui, &mut self.settings_error)).response.reveal("Compute Backend");
        ui.separator();
        if ui.scope(|ui| self.shortcuts.ui(ui)).inner {
            self.save_menu(true);
        }
        if let Some(error) = &self.settings_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.add_space(8.);
        ui.separator();
        ui.label(egui::RichText::new(tr("Download cache")).strong()).reveal("Download cache");
        crate::i18n::small(ui, "The cache holds map and elevation tiles, terrain profiles for individual stations, and soil and noise estimates shared within each H3 cell. When the cache exceeds its limit, the oldest files are deleted first.");
        if let Some(root) = crate::cache::root() {
            ui.small(crate::i18n::msg("In {0}", &[&root.display()]));
        }
        ui.add_space(6.0);
        let limit = crate::cache::limit();
        let mb = |b: u64| b as f64 / 1048576.0;
        match crate::cache::used() {
            Some(used) => {
                ui.add(
                    egui::ProgressBar::new((used as f32 / limit.max(1) as f32).clamp(0.0, 1.0))
                        .desired_width(360.0)
                        .text(crate::i18n::msg("{0} MB of {1} MB used", &[&format_args!("{:.0}", mb(used)), &format_args!("{:.0}", mb(limit))])),
                );
            }
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.small(tr("counting…"));
                });
            }
        }
        ui.add_space(6.0);
        let mut recount = false;
        ui.horizontal(|ui| {
            ui.label(tr("Cache size limit")).reveal("Cache size limit");
            let r = ui.add(
                egui::DragValue::new(&mut self.cache_limit_mb)
                    .speed(5.0)
                    .range(mb(crate::cache::MIN_BYTES)..=mb(crate::cache::MAX_BYTES))
                    .max_decimals(0)
                    .with_unit(" MB"),
            );
            r.clone().on_hover_text(tr("At most 1024 MB (1 GB)"));
            // Applied when the number is settled, not at every step of a drag.
            if r.drag_stopped() || r.lost_focus() {
                crate::cache::set_limit((self.cache_limit_mb * 1048576.0) as u64);
                self.settings_error = crate::compute::save_setting(
                    "cache_limit_mb",
                    serde_json::json!(self.cache_limit_mb),
                ).err();
                recount = true;
            }
        });
        ui.add_space(6.0);
        if ui
            .button(tr("Delete cache")).reveal("Delete cache")
            .on_hover_text(tr("Delete everything in the cache now. Saved locations, their terrain profiles and point clouds, and antennas are not in the cache and stay."))
            .clicked()
        {
            crate::cache::clear();
        }
        if recount {
            let c = self.ctx.clone();
            crate::cache::check(move || c.request_repaint());
        }
    }

    /// Location search: find a city, country, coordinate, grid square or H3
    /// cell and highlight it on the map.
    fn search_section(&mut self, ui: &mut egui::Ui) {
        use crate::places::{self, Mode};
        let mut search_station: Option<(usize, LatLon)> = None;
        find::group(ui, "Location search", false, PANEL_GROUPS_OPEN, |ui| {
            ui.horizontal(|ui| {
                find::check(ui, &mut self.layers.search, "Highlight on the map");
                if ui
                    .add_enabled(
                        !self.search_text.is_empty() || self.search_found.is_some(),
                        egui::Button::new(tr("Clear")).small(),
                    )
                    .clicked()
                {
                    self.search_text.clear();
                    self.search_found = None;
                }
            });
            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label(tr("Search by")).reveal("Search by");
                egui::ComboBox::from_id_salt("search_mode")
                    .selected_text(tr(self.search_mode.label()))
                    .show_ui(ui, |ui| {
                        for m in Mode::ALL {
                            changed |= ui
                                .dropdown_value(&mut self.search_mode, m, tr(m.label()))
                                .changed();
                        }
                    });
            });
            if changed {
                self.search_text.clear();
                self.search_found = None;
            }
            if self.search_mode == Mode::Place {
                if let Some(hit) = library::place_picker(
                    ui,
                    ui.scope_id().with("place_picker"),
                    &mut self.search_text,
                    self.search_found.as_ref(),
                ) {
                    self.search_found = Some(hit);
                    self.layers.search = true;
                }
            } else if ui
                .add(
                    egui::TextEdit::singleline(&mut self.search_text)
                        .hint_text(tr(self.search_mode.hint()))
                        .desired_width(190.0),
                )
                .changed()
            {
                self.search_found = places::parse(self.search_mode, &self.search_text);
                if self.search_found.is_some() {
                    self.layers.search = true;
                }
            }
            match &self.search_found {
                Some(f) => {
                    let d_km = angular_distance(self.center, f.center) * EARTH_RADIUS_KM;
                    ui.small(format!(
                        "{}  ·  {}°, {}°  {}",
                        f.label,
                        layers::fmt_deg(round6(f.center.lat)),
                        layers::fmt_deg(round6(f.center.lon)),
                        geo::maidenhead::encode(f.center, 6)
                    ));
                    ui.horizontal(|ui| {
                        if ui.small_button(tr("Set as station A")).clicked() {
                            search_station = Some((0, f.center));
                        }
                        if ui.small_button(tr("Set as station B")).clicked() {
                            search_station = Some((1, f.center));
                        }
                    });
                    ui.small(format!(
                        "az {:.1}°, {d_km:.0} km from the centre{}",
                        bearing(self.center, f.center),
                        if d_km > self.radius_deg.to_radians() * EARTH_RADIUS_KM {
                            " (outside the map: zoom out to see it)"
                        } else {
                            ""
                        }
                    ));
                }
                None if self.search_mode != Mode::Place
                    && !self.search_text.trim().is_empty() =>
                {
                    ui.small(
                        egui::RichText::new(match self.search_mode {
                            Mode::LatLon => {
                                tr("Type a latitude and a longitude, e.g. 39.4, -76.7.")
                            }
                            Mode::Grid => tr("Type a locator of 2, 4, 6 or 8 characters."),
                            _ => tr("Type a 15-digit H3 cell index."),
                        })
                        .color(Color32::LIGHT_RED),
                    );
                }
                None => {}
            }
        });
        match search_station {
            Some((0, p)) => self.set_station_a_point(p),
            Some((_, p)) => self.set_station_b_point(p),
            None => {}
        }
    }

    /// Thin bar along the bottom of the window: one progress bar per
    /// background download or solve, and the utility buttons at the right.
    fn utility_bar(&mut self, ui: &mut egui::Ui) {
        // (label, fraction done; None is a task with no known length)
        let mut tasks: Vec<(String, Option<f32>)> = Vec::new();

        if self.live_verify.running() {
            tasks.push((tr("Live Verify").to_owned(), self.live_verify.progress()));
        }
        // Live Verify needs its own reports while ordinary polling is paused.
        let foreground = if crate::priority::tracing() { 0 } else { tasks.len() };
        if let Some((pct, cancelling)) = self.iono_configs.runs.progress() {
            let label = match pct {
                _ if cancelling => "Cancelling SAMI3".to_owned(),
                0 => "Initializing SAMI3".to_owned(),
                95.. => "Sampling SAMI3 profiles".to_owned(),
                _ => format!("SAMI3 {pct}%"),
            };
            tasks.push((label, (pct > 0).then_some(pct as f32 / 100.)));
        }

        let pending = self.tiles.pending_count();
        if pending == 0 {
            self.tile_peak = 0;
        } else {
            self.tile_peak = self.tile_peak.max(pending);
            let done = self.tile_peak - pending;
            tasks.push((
                format!("Map tiles {done}/{}", self.tile_peak),
                Some(done as f32 / self.tile_peak as f32),
            ));
        }

        let terrain_for = self
            .terrain_job_for
            .as_deref()
            .and_then(|id| self.locations.find_id(id))
            .map(|i| self.locations.items()[i].name.clone())
            .unwrap_or_else(|| "centre".to_owned());
        let queued = match self.terrain_queue.len() {
            0 => String::new(),
            n => format!(" (+{n} queued)"),
        };
        match self.terrain_job.phase() {
            terrain::Phase::Fetching { done, total } => tasks.push((
                format!("Terrain, {terrain_for}: tiles {done}/{total}{queued}"),
                Some(done as f32 / total.max(1) as f32),
            )),
            terrain::Phase::Tracing { done, total } => tasks.push((
                format!("Terrain, {terrain_for}: rays {done}/{total}{queued}"),
                Some(done as f32 / total.max(1) as f32),
            )),
            _ if self.terrain_job.is_running() => {
                tasks.push((format!("Terrain, {terrain_for}: starting{queued}"), None))
            }
            _ => {}
        }

        let f = &self.feeds;
        for (name, fetching) in [
            ("Aurora", f.ovation.status().2),
            ("D-RAP", f.drap.status().2),
            ("ECMWF soil moisture", f.soil_moisture.status().2),
            ("GloTEC", f.glotec.status().2),
            ("Ionosondes", f.stations.status().2),
            ("Space-weather indices", f.indices.status().2),
            ("GIM TEC", f.gim.status().2),
            ("WAM-IPE", f.wamipe.status().2),
            ("WAM-IPE anomaly", f.wam_anomaly.status().2),
            ("Geospace ΔB", f.geospace.status().2),
            ("SECS geoelectric 1-D", f.efield_1d.status().2),
            ("SECS geoelectric 3-D", f.efield_3d.status().2),
        ] {
            if fetching {
                tasks.push((name.to_owned(), None));
            }
        }

        match self.solver.running_count() + self.antennas.ground_solves_running() {
            0 => {}
            n => tasks.push((
                format!("Solving {n} antenna{}", if n == 1 { "" } else { "s" }),
                None,
            )),
        }
        if self.soil_fetch.running_count() + self.adhoc_soil.running_count() > 0 {
            tasks.push(("SoilGrids soil lookup".to_owned(), None));
        }
        if self.noise_fetch.running_count() + self.adhoc_noise.running_count() > 0 {
            tasks.push(("Noise dataset lookup".to_owned(), None));
        }
        if self.dem_fetch.running_count() > 0 {
            tasks.push(("Elevation download".to_owned(), None));
        }

        let paused = crate::priority::active().then(|| tasks.split_off(foreground));
        let mut cancel_terrain = false;
        ui.horizontal(|ui| {
            ui.set_height(22.0);
            // The utility buttons keep the right-hand end; tasks fill from the left.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(tr("Benchmark")).selected(self.benchmark.open)).clicked() {
                    self.benchmark.toggle();
                    self.graphs.open = false;
                    self.live_verify.open = false;
                    self.job_log.open = false;
                    self.library.open = false;
                    self.settings_open = false;
                }
                if ui.add(egui::Button::new(tr("Graph Playground")).selected(self.graphs.open)).clicked() {
                    self.graphs.toggle();
                    self.live_verify.open = false;
                    self.job_log.open = false;
                    self.benchmark.open = false;
                    self.library.open = false;
                    self.settings_open = false;
                }
                if ui
                    .add(egui::Button::new(tr("Log")).selected(self.job_log.open))
                    .on_hover_text(tr("Job log"))
                    .clicked()
                {
                    self.job_log.open = !self.job_log.open;
                    self.live_verify.open = false;
                    self.benchmark.open = false;
                    self.library.open = false;
                    self.graphs.open = false;
                    self.settings_open = false;
                }
                if ui
                    .add(egui::Button::new(tr("Library")).selected(self.library.open))
                    .on_hover_text(
                        tr("Manage locations, antennas, ionosphere models and Python raytracers"),
                    )
                    .clicked()
                {
                    self.benchmark.open = false;
                    self.library.open = !self.library.open;
                    self.live_verify.open = false;
                    self.job_log.open = false;
                    self.graphs.open = false;
                    self.settings_open = false;
                }
                if ui
                    .add(egui::Button::new(tr("Settings")).selected(self.settings_open))
                    .on_hover_text(tr("Language, compute backend and download cache"))
                    .clicked()
                {
                    self.graphs.open = false;
                    self.settings_open = !self.settings_open;
                    self.live_verify.open = false;
                    self.job_log.open = false;
                    self.benchmark.open = false;
                    self.library.open = false;
                }
                if ui.add(egui::Button::new(tr("Live Verify")).selected(self.live_verify.open)).clicked() {
                    self.live_verify.toggle();
                    self.graphs.open = false;
                    self.settings_open = false;
                    self.job_log.open = false;
                    self.benchmark.open = false;
                    self.library.open = false;
                }
                ui.separator();
                self.layer_time_warning(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let transferring = self.transfers.status(ui);
                    if let Some(waiting) = &paused {
                        cancel_terrain = paused_downloads(ui, waiting);
                    } else if !transferring && tasks.is_empty() && ui.available_width() >= 145. {
                        ui.small(
                            egui::RichText::new(tr("No background downloads"))
                                .color(Color32::from_gray(120)),
                        );
                    }
                    for (label, fraction) in &tasks {
                        let width = ui.painter().layout_no_wrap(
                            tr(label).to_owned(),
                            egui::TextStyle::Small.resolve(ui.style()),
                            ui.visuals().text_color(),
                        ).size().x;
                        let extra = if label.starts_with("Terrain") { 40. } else { 16. };
                        if ui.available_width() < width + 90. + extra {
                            ui.small("…");
                            break;
                        }
                        ui.small(tr(label));
                        let bar = match fraction {
                            Some(v) => egui::ProgressBar::new(v.clamp(0.0, 1.0)),
                            // Unknown length: a full bar that pulses.
                            None => egui::ProgressBar::new(1.0).animate(true),
                        };
                        ui.add(bar.desired_width(90.0).desired_height(8.0));
                        if label.starts_with("Terrain")
                            && ui
                                .small_button("×")
                                .on_hover_text(tr("Cancel the terrain downloads"))
                                .clicked()
                        {
                            cancel_terrain = true;
                        }
                        ui.add_space(8.0);
                    }
                });
            });
        });
        if cancel_terrain {
            self.terrain_failed.extend(self.terrain_queue.drain(..));
            self.terrain_job.cancel();
        }
        if !tasks.is_empty() || paused.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(150));
        }
    }

    /// Station pickers: A is the centre, B the far end of the slice.
    fn stations_section(&mut self, ui: &mut egui::Ui) {
        let candidates = library::location_candidates(&self.locations);
        if candidates.is_empty() {
            crate::i18n::small(ui, "No saved locations yet: open the Library (bottom right) to create one, or set a station below.");
        }
        let mut picks: Vec<(usize, String)> = Vec::new();
        let mut placement_picks: Vec<(usize, Option<String>)> = Vec::new();
        let mut clear_b = false;
        let mut clear_a = false;
        let mut swap = false;
        // A point typed in for a station that is not set.
        let mut entered: Option<(usize, LatLon)> = None;
        let mut downloads: Vec<usize> = Vec::new();
        let mut create: Option<LatLon> = None;
        let terrain_state = self.terrain_state_fn();
        for slot in 0..2 {
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                ui.label(if slot == 0 {
                    tr("A · centre")
                } else {
                    tr("B · far end")
                }).reveal(if slot == 0 { "Station A" } else { "Station B" });
                let is_tx = (slot == 0) == self.tx_is_a;
                if slot == 0 {
                    ui.radio_value(&mut self.tx_is_a, true, "TX");
                    ui.radio_value(&mut self.tx_is_a, false, "RX");
                } else {
                    ui.small(if is_tx { tr("transmits") } else { tr("receives") });
                }
                let set = if slot == 0 {
                    self.stations[0].is_some() || self.center_set
                } else {
                    self.stations[1].is_some() || self.slice_target.is_some()
                };
                if set {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button("×")
                            .on_hover_text(if slot == 0 {
                                tr("Unset station A (the map stays where it is)")
                            } else {
                                tr("Remove station B")
                            })
                            .clicked()
                        {
                            if slot == 0 {
                                clear_a = true;
                            } else {
                                clear_b = true;
                            }
                        }
                    });
                }
            });
            let current = self.stations[slot].as_ref().map(|p| p.location.clone());
            if let Some(id) = library::location_picker(
                ui,
                ui.scope_id().with(("station_picker", slot)),
                &mut self.station_query[slot],
                if slot == 0 {
                    tr("search locations for the centre")
                } else {
                    tr("search locations for the far end")
                },
                &candidates,
                current.as_deref(),
            ) {
                picks.push((slot, id));
            }
            if let Some(pick) = self.stations[slot].clone() {
                if let Some(i) = self.locations.find_id(&pick.location) {
                    let entry = &self.locations.items()[i];
                    ui.horizontal(|ui| {
                        control_label(ui, tr("Placement"));
                        let label = pick
                            .placement
                            .as_deref()
                            .and_then(|p| entry.placement(p))
                            .map(|pi| {
                                library::placement_label(&entry.placements[pi], &self.antennas)
                            })
                            .unwrap_or_else(|| {
                                crate::i18n::msg("none ({0} m AGL)", &[&layers::fmt_deg(entry.antenna_height_m)])
                            });
                        let mut chosen: Option<Option<String>> = None;
                        egui::ComboBox::from_id_salt(("station_placement", slot))
                            .selected_text(&label)
                            .truncate()
                            .width(ui.available_width().min(220.0))
                            .show_ui(ui, |ui| {
                                if ui
                                    .dropdown_label(
                                        pick.placement.is_none(),
                                        crate::i18n::msg("none ({0} m AGL)", &[&layers::fmt_deg(entry.antenna_height_m)]),
                                    )
                                    .clicked()
                                {
                                    chosen = Some(None);
                                }
                                for p in &entry.placements {
                                    let sel = pick.placement.as_deref() == Some(p.id.as_str());
                                    if ui
                                        .dropdown_label(
                                            sel,
                                            library::placement_label(p, &self.antennas),
                                        )
                                        .clicked()
                                    {
                                        chosen = Some(Some(p.id.clone()));
                                    }
                                }
                            }).response.on_hover_text(&label);
                        if let Some(c) = chosen {
                            placement_picks.push((slot, c));
                        }
                    });
                    let terrain = if entry.terrain_file.is_some() {
                        tr("terrain saved")
                    } else if self.terrain_job_for.as_deref() == Some(entry.id.as_str()) {
                        if crate::priority::active() { tr("terrain queued") } else { tr("terrain downloading…") }
                    } else if self.terrain_queue.iter().any(|q| q == &entry.id) {
                        tr("terrain queued")
                    } else {
                        tr("no terrain")
                    };
                    ui.small(format!(
                        "{}  {}°, {}°  ·  {terrain}",
                        entry.locator(),
                        layers::fmt_deg(entry.center.lat),
                        layers::fmt_deg(entry.center.lon)
                    ));
                }
            } else if let Some(p) = self.station_point(slot) {
                // Set, but not a saved location.
                ui.small(crate::i18n::msg("{0}  {1}°, {2}°  ·  not saved", &[&geo::maidenhead::encode(p, 6), &layers::fmt_deg(round6(p.lat)), &layers::fmt_deg(round6(p.lon))]));
                let key = self.adhoc_keys[slot];
                let want = &mut self.adhoc_want[slot];
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut want[0], tr("Terrain"))
                        .on_hover_text(tr("The terrain horizon around the point, for an antenna 10 m above ground (about 650 terrain tiles the first time)"));
                    ui.checkbox(&mut want[1], tr("Soil"))
                        .on_hover_text(tr("SoilGrids 250 m soil types, for the ground's conductivity. The coordinates, rounded to 0.001°, are sent to rest.isric.org."));
                    ui.checkbox(&mut want[2], tr("Noise"))
                        .on_hover_text(tr("US Census 2020 housing density, for the man-made noise level (United States only). The coordinates, rounded to 0.001°, are sent to the Census geocoder."));
                });
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(want.iter().any(|w| *w), egui::Button::new(tr("Download data")))
                        .on_hover_text(tr("Download the ticked datasets for this point. They are used while it is the station and are not saved."))
                        .clicked()
                    {
                        downloads.push(slot);
                    }
                    if ui
                        .button(tr("Create new location…"))
                        .on_hover_text(tr("Open the Library's new-location page at this point"))
                        .clicked()
                    {
                        create = Some(p);
                    }
                });
                let a = &self.adhoc[slot];
                let mut have = Vec::new();
                let paused = crate::priority::active();
                match terrain_state(&format!("draft:{key}")) {
                    TerrainState::Saved => have.push(tr("terrain downloaded").to_owned()),
                    TerrainState::Fetching(_) if paused => have.push(tr("terrain queued").to_owned()),
                    TerrainState::Fetching(p) => have.push(format!("terrain {p}")),
                    TerrainState::Queued => have.push(tr("terrain queued").to_owned()),
                    TerrainState::Failed => have.push(tr("terrain failed").to_owned()),
                    TerrainState::Missing => {}
                }
                let soil = self.adhoc_soil.is_running(key);
                let noise = self.adhoc_noise.is_running(key);
                if paused && (soil || noise) {
                    have.push(tr("Downloads paused").to_owned());
                }
                if soil {
                    if !paused { have.push(tr("soil lookup…").to_owned()); }
                } else if let Some((eps, sigma)) = a.soil.ground(p) {
                    have.push(format!("soil {}", crate::soil::ground_label(eps, sigma)));
                }
                if noise {
                    if !paused { have.push(tr("noise lookup…").to_owned()); }
                } else if let Some(e) = a.noise.estimate_for(p) {
                    have.push(format!("{:.2} dwellings/ha", e.per_ha));
                }
                if !have.is_empty() {
                    ui.small(have.join("  ·  "));
                }
                for e in &a.errors {
                    ui.small(egui::RichText::new(e).color(Color32::LIGHT_RED));
                }
            } else {
                // Not set: type where it is.
                let [lat, lon, grid] = &mut self.station_entry[slot];
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Lat"));
                    let a = ui.add(egui::TextEdit::singleline(lat).hint_text("39.4").desired_width(58.0).with_unit("°"));
                    ui.label(tr("Lon"));
                    let b = ui.add(egui::TextEdit::singleline(lon).hint_text("-76.7").desired_width(58.0).with_unit("°"));
                    let parsed = match (lat.trim().parse::<f64>(), lon.trim().parse::<f64>()) {
                        (Ok(la), Ok(lo)) if (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) => {
                            Some(LatLon::new(la, lo))
                        }
                        _ => None,
                    };
                    let enter = (a.lost_focus() || b.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add_enabled(parsed.is_some(), egui::Button::new(tr("Set"))).clicked() || enter) && parsed.is_some() {
                        entered = parsed.map(|p| (slot, p));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("or locator"));
                    let g = ui.add(egui::TextEdit::singleline(grid).hint_text("FM19pj").desired_width(70.0));
                    let parsed = geo::maidenhead::decode(grid.trim());
                    let enter = g.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add_enabled(parsed.is_some(), egui::Button::new(tr("Set"))).clicked() || enter) && parsed.is_some() {
                        entered = parsed.map(|p| (slot, p));
                    }
                });
            }
        }
        ui.horizontal_wrapped(|ui| {
            let both = self.station_pair().is_some();
            if ui
                .add_enabled(both, egui::Button::new(tr("Swap stations"))).reveal("Swap stations")
                .on_disabled_hover_text(tr("Set both station A and station B to swap them."))
                .on_hover_text(
                    tr("Exchange A and B: the map recentres on B. Each location keeps its TX/RX role."),
                )
                .clicked()
            {
                swap = true;
            }
            if ui
                .button(tr("Swap TX/RX")).reveal("Swap TX/RX")
                .on_hover_text(tr("Exchange the transmit and receive roles"))
                .clicked()
            {
                self.tx_is_a = !self.tx_is_a;
            }
        });
        if let Some(n) = &self.location_notice {
            ui.small(egui::RichText::new(n).color(Color32::from_gray(170)));
        }
        for (slot, id) in picks {
            self.use_station(slot, id, None);
        }
        for (slot, placement) in placement_picks {
            if let Some(pick) = self.stations[slot].clone() {
                match placement {
                    Some(p) => self.use_station(slot, pick.location, Some(p)),
                    None => {
                        self.stations[slot] = Some(StationPick {
                            location: pick.location.clone(),
                            placement: None,
                        });
                        if slot == 0 {
                            if let Some(i) = self.locations.find_id(&pick.location) {
                                self.terrain_height_m = self.locations.items()[i].antenna_height_m;
                            }
                        }
                    }
                }
            }
        }
        if clear_b {
            self.clear_station_b();
        }
        if clear_a {
            self.clear_station_a();
        }
        if swap {
            self.swap_stations();
        }
        if let Some((slot, p)) = entered {
            self.station_entry[slot] = Default::default();
            if slot == 0 {
                self.set_station_a_point(p);
            } else {
                self.set_station_b_point(p);
            }
        }
        for slot in downloads {
            self.download_point_data(slot);
        }
        if let Some(p) = create {
            self.library.open_new_at(LatLon::new(round6(p.lat), round6(p.lon)));
        }
    }

    /// Download the ticked datasets for station `slot`, a point that is
    /// not saved. Terrain is analysed for an antenna 10 m above ground.
    fn download_point_data(&mut self, slot: usize) {
        let Some(p) = self.station_point(slot) else {
            return;
        };
        let key = self.adhoc_keys[slot];
        let want = self.adhoc_want[slot];
        self.adhoc[slot].errors.clear();
        if want[0] {
            self.request_terrain_at(key, p, 10.0);
        }
        if want[1] {
            let ctx = self.ctx.clone();
            self.adhoc_soil.start(key, p, move || ctx.request_repaint());
        }
        if want[2] {
            let ctx = self.ctx.clone();
            self.adhoc_noise
                .start_density(key, crate::noise::Dataset::Census, p, move || ctx.request_repaint());
        }
    }

    /// One line per enabled live layer whose feed has no data yet (fetching,
    /// failed or not started), for the map's corner.
    fn feed_notices(&self) -> Vec<String> {
        let l = self.raster_dependencies();
        let mut v = Vec::new();
        let mut add =
            |on: bool, name: &str, st: (Option<Duration>, Option<String>, bool), has_data: bool| {
                if !on || has_data {
                    return;
                }
                let what = match st {
                    (_, _, true) if crate::priority::active() => tr("Paused").to_owned(),
                    (_, _, true) => "fetching…".to_owned(),
                    (_, Some(e), _) => {
                        let short: String = e.chars().take(96).collect();
                        format!(
                            "failed: {short}{}",
                            if short.len() < e.len() { "…" } else { "" }
                        )
                    }
                    _ => "waiting".to_owned(),
                };
                v.push(format!("{name}: {what}"));
            };
        add(
            l.aurora,
            "Aurora",
            self.feeds.ovation.status(),
            self.feeds.ovation.data().is_some(),
        );
        add(
            l.drap,
            "D-RAP",
            self.feeds.drap.status(),
            self.feeds.drap.data().is_some(),
        );
        add(
            l.soil_moisture,
            "ECMWF soil moisture",
            self.feeds.soil_moisture.status(),
            self.feeds.soil_moisture.data().is_some(),
        );
        add(
            l.wants_glotec(),
            "GloTEC",
            self.feeds.glotec.status(),
            self.feeds.glotec.data().is_some(),
        );
        add(
            l.gim,
            "GIM TEC",
            self.feeds.gim.status(),
            self.feeds.gim.data().is_some(),
        );
        add(
            l.wants_wamipe(),
            "WAM-IPE",
            self.feeds.wamipe.status(),
            self.wamipe_now().is_some(),
        );
        add(
            l.wants_wam_anomaly(),
            "WAM-IPE anomaly",
            self.feeds.wam_anomaly.status(),
            self.feeds.wam_anomaly.data().is_some(),
        );
        add(
            l.ionosondes,
            "Ionosondes",
            self.feeds.stations.status(),
            self.feeds.stations.data().is_some(),
        );
        v
    }

    /// The WAM-IPE nowcast grids.
    fn wamipe_now(&self) -> Option<Arc<IonoFile>> {
        self.feeds.wamipe.data().map(|w| Arc::clone(&w.now))
    }

    fn wamipe_profiles(&self) -> Option<Arc<crate::wamipe::WamProfiles>> {
        self.feeds.wamipe.data()?.profiles.clone()
    }

    /// The WAM-IPE nowcast when the HF model may treat it as valid now: not
    /// more than 45 minutes from the current time.
    fn wamipe_model_source(&self, now: chrono::DateTime<Utc>) -> Option<Arc<IonoFile>> {
        self.wamipe_now().filter(|f| {
            f.valid
                .is_none_or(|v| (now - v).num_minutes().abs() <= WAMIPE_FRESH_MIN)
        })
    }

    /// Live smoothed sunspot number (R12, with its source) and Kp for the model.
    fn live_r12_kp(&self) -> (Option<(f64, String)>, Option<f64>) {
        let idx = self.feeds.indices.data();
        let r12 = idx.as_ref().and_then(|i| {
            i.r12.clone().map(|(v, src)| (v as f64, src)).or_else(|| {
                // No smoothed value yet: fall back to the daily count.
                i.ssn_swpc.last().or(i.ssn_silso.last()).map(|(_, v)| {
                    (
                        v as f64,
                        "daily sunspot number (smoothed value pending)".to_owned(),
                    )
                })
            })
        });
        let kp = idx
            .as_ref()
            .and_then(|i| i.planetary_kp(Utc::now().timestamp()))
            .map(|(_, v)| v);
        (r12, kp)
    }

    /// Mean of the last five daily sunspot numbers (SWPC, else SILSO).
    fn live_r5(&self) -> Option<f64> {
        let idx = self.feeds.indices.data()?;
        let s = if idx.ssn_swpc.is_empty() {
            &idx.ssn_silso
        } else {
            &idx.ssn_swpc
        };
        let last: Vec<f64> = s.v.iter().rev().take(5).map(|v| *v as f64).collect();
        (!last.is_empty()).then(|| last.iter().sum::<f64>() / last.len() as f64)
    }

    /// Bearing and length of the slice path: short path along the azimuth to the
    /// map edge, or long path along the reciprocal bearing through the antipode
    /// to the target (or to the map edge when no target is set).
    fn slice_path(&self) -> (f64, f64) {
        let circumference = 2.0 * std::f64::consts::PI * EARTH_RADIUS_KM;
        let edge_km = self.radius_deg.to_radians() * EARTH_RADIUS_KM;
        let target_km = self
            .slice_target
            .map(|t| angular_distance(self.center, t) * EARTH_RADIUS_KM);
        if self.slice_long_path {
            (
                (self.slice_az_deg + 180.0).rem_euclid(360.0),
                circumference - target_km.unwrap_or(edge_km),
            )
        } else {
            (self.slice_az_deg, target_km.unwrap_or(edge_km))
        }
    }

    fn coincident_stations(&self) -> bool {
        self.slice_target
            .is_some_and(|b| slice::coincident(self.center, b))
    }

    /// Distance of the target along the current slice path.
    fn slice_target_km(&self) -> Option<f64> {
        let t = self.slice_target?;
        let d = angular_distance(self.center, t) * EARTH_RADIUS_KM;
        Some(if self.slice_long_path {
            2.0 * std::f64::consts::PI * EARTH_RADIUS_KM - d
        } else {
            d
        })
    }

    /// Midpoints of the short and long paths to the target (or the map edge):
    /// the path length and the midpoint, short path first.
    fn path_midpoints(&self) -> [(f64, LatLon); 2] {
        let circumference = 2.0 * std::f64::consts::PI * EARTH_RADIUS_KM;
        let edge_km = self.radius_deg.to_radians() * EARTH_RADIUS_KM;
        let short_km = self
            .slice_target
            .map(|t| angular_distance(self.center, t) * EARTH_RADIUS_KM)
            .unwrap_or(edge_km);
        let long_km = circumference - short_km;
        let short_mid = geo::destination(
            self.center,
            self.slice_az_deg,
            short_km / 2.0 / EARTH_RADIUS_KM,
        );
        let long_mid = geo::destination(
            self.center,
            (self.slice_az_deg + 180.0).rem_euclid(360.0),
            long_km / 2.0 / EARTH_RADIUS_KM,
        );
        [(short_km, short_mid), (long_km, long_mid)]
    }

    fn zoom_by(&mut self, factor: f64) {
        let new = (self.radius_deg * factor).clamp(MIN_RADIUS_DEG, MAX_RADIUS_DEG);
        if new != self.radius_deg {
            self.radius_deg = new;
            self.last_zoom_change = Some(std::time::Instant::now());
        }
    }

    /// True while a zoom is in progress (raster rendered at reduced resolution).
    fn zooming(&self) -> bool {
        self.last_zoom_change
            .is_some_and(|t| t.elapsed() < ZOOM_SETTLE)
    }

    fn dipole_frame(&self, year: f64) -> DipoleFrame {
        DipoleFrame::new(self.wmm.dipole_north_pole(year))
    }

    fn conjugate_point(&self, frame: &DipoleFrame) -> LatLon {
        let (mlat, mlon) = frame.to_magnetic(self.center);
        frame.to_geographic(-mlat, mlon)
    }

    /// Make sure the WMM iso-line cache is fresh (recomputed roughly weekly).
    fn ensure_fields(&mut self, year: f64) {
        let stale = self
            .fields
            .as_ref()
            .is_none_or(|f| (f.year - year).abs() > 0.02);
        if stale {
            self.fields = Some(FieldCache::build(&self.wmm, year));
        }
    }

    fn panel_header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.image((self.app_icon.id(), egui::vec2(28., 28.)));
            ui.heading(crate::identity::NAME);
        });
        self.search_bar(ui);
        ui.separator();
    }

    fn side_panel(&mut self, ui: &mut egui::Ui) {
        let open = PANEL_GROUPS_OPEN;
        find::group(ui, "Stations", true, open, |ui| self.stations_section(ui));

        find::group(ui, "Map Panel", true, open, |ui| {
            self.map_layers_section(ui, open)
        });

        find::slice_group(ui, self.slice_target.is_some(), open, |ui| self.slice_section(ui));

        find::group(ui, "Timeseries Panel", true, open, |ui| {
            self.space_weather_section(ui)
        });

        find::group(ui, "Time Panel", true, open, |ui| {
            self.time_panel.switches(ui, self.slice_target.is_some())
        });
    }

    /// Map views and layers: search, grids, base layers, terrain, sun,
    /// geomagnetic, propagation, realtime spots and the raster layers.
    fn map_layers_section(&mut self, ui: &mut egui::Ui, open: bool) {
        find::group(ui, "Views", false, open, |ui| {
            find::check(ui, &mut self.interactive, "Interactive view").on_hover_text(
                    tr("Beside the azimuthal map, the same layers on a Web-Mercator map or a globe that you can drag and zoom"),
                );
            find::check(ui, &mut self.location_view, "Location view").on_hover_text(
                    tr("Beside the azimuthal map, station A's or B's surroundings in 2D or 3D: the street map, the elevation, the LiDAR scan, the terrain horizon, the noise sources, the azimuth ring and the antenna patterns"),
                );
            if self.interactive || self.location_view {
                crate::i18n::small(
                    ui,
                    "Drag the tab under a view to put the views in another order.",
                );
            }
        });

        find::group(ui, "Raster layers", false, open, |ui| {
            self.raster_section(ui);
        });
        self.map_rays.ui(ui, open);

        self.search_section(ui);
        let l = &mut self.layers;
        find::group(ui, "Grids", false, open, |ui| {
            find::check(ui, &mut l.radials, "Radial direction lines");
            find::check(ui, &mut l.rings, "Distance rings");
            find::check(ui, &mut l.latitude, "Latitude lines");
            find::check(ui, &mut l.longitude, "Longitude lines");
            find::check(ui, &mut l.maidenhead, "Maidenhead grid");
        });

        let tiles = &self.tiles;
        find::group(ui, "Map", false, open, |ui| {
            find::check(ui, &mut l.land_sea, "Land / sea mask").on_hover_text(tr(
                "Salt water gives much lower reflection loss at intermediate hop points",
            ));
            find::check(ui, &mut l.country_outlines, "Country outlines");
            find::check(ui, &mut l.locations, "Saved locations").on_hover_text(tr(
                "Markers for the locations in the library; click one to make it station B",
            ));
            find::check(ui, &mut l.osm, "OpenStreetMap tiles");
            if l.osm {
                ui.indent("osm_status", |ui| {
                    ui.small(crate::i18n::msg(
                        "{0} tiles loaded, {1} pending",
                        &[&tiles.loaded_count(), &tiles.pending_count()],
                    ));
                    if tiles.consecutive_failures() >= 3 {
                        ui.small(
                            egui::RichText::new(tr("Tile downloads failing (offline?)"))
                                .color(Color32::LIGHT_RED),
                        );
                        if ui.small_button(tr("Retry")).clicked() {
                            tiles.retry_failed();
                        }
                    }
                    ui.small(tr("© OpenStreetMap contributors"));
                });
            }
        });

        find::group(ui, "Terrain analysis", false, open, |ui| {
            self.terrain_section(ui);
        });
        let l = &mut self.layers;

        find::group(ui, "Sun", false, open, |ui| {
            find::check(ui, &mut l.day_night, "Day / night terminator");
            find::check(ui, &mut l.solar_zenith, "Solar zenith angle contours").on_hover_text(tr(
                "D-layer absorption scales roughly with cos χ to a power",
            ));
            find::check(
                ui,
                &mut l.alt_terminators,
                "Terminators at D / E / F height",
            )
            .on_hover_text(tr(
                "Sunset at 70, 110 and 300 km; the band out to the F line is the grey line",
            ));
        });

        find::group(ui, "Geomagnetic (WMM2025)", false, open, |ui| {
            find::check(ui, &mut l.geomagnetic, "Geomagnetic lat / lon (dipole)");
            find::check(ui, &mut l.mlt, "Magnetic local time grid");
            find::check(ui, &mut l.dip, "Dip equator and inclination")
            .on_hover_text(tr("Full WMM2025 field; the equatorial anomaly crests sit about 15–20° either side of the dip equator"));
            ui.checkbox(&mut l.gyro, crate::i18n::msg("Electron gyrofrequency @ {0} km", &[&(GYRO_HEIGHT_KM as i64)])).reveal("Electron gyrofrequency")
            .on_hover_text("f_H = 28 Hz per nT of WMM2025 field strength; matters for 160 m absorption and O/X splitting");
            find::check(ui, &mut l.conjugate, "Magnetic conjugate point");
        });

        find::group(ui, "Propagation", false, open, |ui| {
            find::check(ui, &mut l.hops, "Hop rings, antipode, long path").on_hover_text(tr(
                "E hops ≈ 2000 km, F2 hops ≈ 3000–4000 km; long-path bearings inside the rim",
            ));
            let has_terrain = self.terrain_result.is_some();
            ui.add_enabled(has_terrain, egui::Checkbox::new(&mut l.hops_terrain, tr("Account for take-off / arrival angles (terrain)"))).reveal("Account for take-off / arrival angles (terrain)")
            .on_hover_text(if has_terrain {
                tr("Hop rings go transparent where the take-off angle needed for that distance and hop count is below the terrain horizon at that azimuth (E 110 km, F2 350 km reflection heights).")
            } else {
                tr("Run a terrain analysis first.")
            });
        });

        self.spot_cfg.station_a = Some(self.center);
        self.spot_cfg.station_b = self.slice_target;
        find::group(ui, "Realtime propagation", false, open, |ui| {
            Self::spots_ui(ui, &mut self.spot_cfg);
            ui.separator();
            self.ionosonde_ui(ui);
        });
    }

    /// The slice view's settings and layers.
    fn slice_section(&mut self, ui: &mut egui::Ui) {
        find::check(ui, &mut self.slice_open, "Show slice panel");
        ui.horizontal(|ui| {
            ui.label(tr("Path")).reveal("Path");
            ui.radio_value(&mut self.slice_long_path, false, tr("Short"));
            ui.radio_value(&mut self.slice_long_path, true, tr("Long"));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Earth")).reveal("Earth");
            ui.radio_value(&mut self.slice_curved, true, tr("Curved"));
            ui.radio_value(&mut self.slice_curved, false, tr("Flat"));
        });
        ui.horizontal(|ui| {
            control_label(ui, tr("Height range")).reveal("Height range");
            egui::ComboBox::from_id_salt("slice_height")
                .width(ui.available_width()).truncate()
                .selected_text(tr(self.slice_height.label()))
                .show_ui(ui, |ui| {
                    for h in HeightRange::ALL {
                        ui.dropdown_value(&mut self.slice_height, h, tr(h.label()));
                    }
                });
        });
        let (az_deg, max_km) = self.slice_path();
        let section = raytraces::Section { center: self.center, az_deg, max_km };
        ui.add_space(4.0);
        ui.strong(tr("Slice layers")).reveal("Slice layers");
        self.slice_layers_ui(ui, section);
    }

    /// True once every enabled feed has completed at least one fetch attempt.
    fn feeds_settled(&self) -> bool {
        self.sync_feeds();
        let l = self.raster_dependencies();
        let model_on = self.model.active() || !self.slice_heights.is_empty();
        let done = |age: Option<Duration>, fetching: bool| age.is_some() && !fetching;
        let ok = |on: bool, st: (Option<Duration>, Option<String>, bool)| !on || done(st.0, st.2);
        let m2 = &self.models2;
        ok(
            l.aurora || model_on || m2.wants(|i| i.ovation()),
            self.feeds.ovation.status(),
        ) && ok(
            l.drap || model_on || m2.wants(|i| i.drap()),
            self.feeds.drap.status(),
        ) && ok(
            l.soil_moisture
                || self.slice_l.soil_moisture
                || (self.slice_soil && self.slice_soil_source == slice::SoilSource::Combined)
                || m2.wants(|i| i.soil_moisture()),
            self.feeds.soil_moisture.status(),
        ) && ok(
            l.wants_glotec() || model_on || m2.wants(|i| i.glotec()),
            self.feeds.glotec.status(),
        ) && ok(l.gim, self.feeds.gim.status())
            && ok(
                l.wants_wamipe() || self.slice_density.uses_wam() || model_on
                    || m2.wants(|i| i.wamipe() || i.profiles()),
                self.feeds.wamipe.status(),
            )
            && ok(l.wants_wam_anomaly(), self.feeds.wam_anomaly.status())
            && l.magnetic.is_none_or(|k| ok(true, self.feeds.magnetic(k).status()))
            && self.slice_extra.iter().all(|r| match r {
                Raster::Magnetic(k) => ok(true, self.feeds.magnetic(*k).status()),
                _ => true,
            })
            && ok(
                l.ionosondes || model_on || m2.wants(|i| i.ionosondes()),
                self.feeds.stations.status(),
            )
            && ok(
                l.indices || l.wants_r12() || model_on || !m2.rows.is_empty(),
                self.feeds.indices.status(),
            )
    }

    /// Every feed is kept up to date in the background, each at its own
    /// pace, whether or not a layer that shows it is on: turning a layer on
    /// never waits for a download.
    fn sync_feeds(&self) {
        let f = &self.feeds;
        f.ovation.set_enabled(true);
        f.drap.set_enabled(true);
        f.glotec.set_enabled(true);
        f.gim.set_enabled(true);
        f.wamipe.set_enabled(true);
        f.soil_moisture.set_enabled(true);
        f.wam_anomaly.set_enabled(true);
        f.geospace.set_enabled(true);
        f.efield_1d.set_enabled(true);
        f.efield_3d.set_enabled(true);
        f.stations.set_enabled(true);
        f.indices.set_enabled(true);
    }

    fn start_directed_trace(&mut self, request: raytraces::Request, both: bool) {
        let drivers = self.ray_drivers(&request.input);
        let env = self.model_env(&drivers);
        let a = self
            .terrain_result
            .as_deref()
            .filter(|t| t.center == self.center);
        let b = self.station_b_terrain();
        let ground = self.ray_ground();
        let antennas = [0, 1].map(|slot| {
            self.station_placement(slot).map_or_else(
                raytraces::Endpoint::default,
                |p| raytraces::Endpoint::capture(&p, &self.antennas, self.station_ground(slot)),
            )
        });
        let sites = request.sites([a, b.as_deref()], antennas, |slot| self.ray_noise(slot));
        self.raytraces.start_paths(request, drivers, env, ground, sites, both);
        self.slice_open = true;
    }

    fn retry_raster(&self, r: Raster) {
        match r {
            Raster::Aurora => self.feeds.ovation.retry(),
            Raster::Drap => self.feeds.drap.retry(),
            Raster::SoilMoisture => self.feeds.soil_moisture.retry(),
            Raster::Gim => self.feeds.gim.retry(),
            Raster::Magnetic(k) => self.feeds.magnetic(k).retry(),
            Raster::AnomSwpcTec | Raster::AnomSwpcMuf => self.feeds.wam_anomaly.retry(),
            r if r.uses_glotec() => self.feeds.glotec.retry(),
            r if r.uses_wamipe() => self.feeds.wamipe.retry(),
            _ => {}
        }
    }

    /// Only the explicit Show action moves stations or changes the active raster.
    fn show_raytrace(&mut self, view: raytraces::transfer::View) {
        use raytraces::transfer::View;
        let center = match &view {
            View::Slice(section, _) => section.center,
            View::Map(center, ..) | View::Rays(center, ..) => *center,
        };
        if self.center != center || !self.center_set {
            self.set_station_a_point(center);
        }
        match view {
            View::Rays(_, radius, paths) => {
                self.tx_is_a = true;
                self.zoom_by(radius / self.radius_deg);
                self.map_rays.show_imported(paths);
                self.ctx.request_repaint();
            }
            View::Map(_, radius, output) => {
                self.tx_is_a = true;
                self.zoom_by(radius / self.radius_deg);
                self.select_raster(raster_picker::Choice::Layer(Some(Raster::Raytrace(output))));
            }
            View::Slice(section, from_b) => {
                let distance = section.max_km / EARTH_RADIUS_KM;
                let b = geo::destination(center, section.az_deg, distance);
                if !self.slice_target.is_some_and(|p| slice::coincident(p, b)) {
                    self.set_station_b_point(b);
                }
                self.tx_is_a = !from_b;
                self.slice_long_path = distance > std::f64::consts::PI;
                self.slice_az_deg = if self.slice_long_path {
                    (section.az_deg + 180.).rem_euclid(360.)
                } else {
                    section.az_deg
                };
                self.slice_open = true;
            }
        }
    }

    fn select_raster(&mut self, choice: raster_picker::Choice) {
        use raster_picker::Choice;
        for r in Raster::all() {
            r.set(&mut self.layers, false);
        }
        self.algebra.operation = None;
        self.ray_maps.select(match choice {
            Choice::Layer(Some(Raster::Raytrace(output))) => Some(output),
            _ => None,
        });
        match choice {
            Choice::Algebra(op) => self.algebra.operation = Some(op),
            Choice::Layer(Some(r)) => {
                r.set(&mut self.layers, true);
                self.retry_raster(r);
            }
            Choice::Layer(None) => {}
        }
    }

    fn current_raster(&self, all: &[Raster]) -> raster_picker::Choice {
        use raster_picker::Choice;
        let active = self.ray_maps.current_output(self.center, self.tx_is_a).map(Raster::Raytrace);
        self.algebra.operation.map_or_else(
            || Choice::Layer(active.or_else(|| all.iter().copied().find(|r| r.is_on(&self.layers)))),
            Choice::Algebra,
        )
    }

    /// Pick a single layer or an operation on several layers.
    fn raster_section(&mut self, ui: &mut egui::Ui) {
        use raster_picker::{Choice, Mode};
        let mut all = Raster::all();
        let current = self.current_raster(&all);
        all.extend(self.ray_maps.outputs(self.center, self.tx_is_a).map(Raster::Raytrace));
        let picker = ui.scope(|ui| self.raster_picker.show(ui, &all, current, Mode::Main));
        let pick = picker.inner;
        if pick != current {
            self.select_raster(pick);
        }
        let r = match pick {
            Choice::Algebra(op) => return self.algebra_controls(ui, op, &all),
            Choice::Layer(None) => {
                find::missing(ui, "Raster layers", "Choose a raster to see its options.");
                return;
            }
            Choice::Layer(Some(r)) => r,
        };
        if let Some(valid) = self.raster_valid_time(r) {
            ui.small(crate::i18n::msg("Valid time  {0}", &[&valid]));
        }
        picker.response.on_hover_ui(|ui| self.raster_details(ui, r));
        ui.add_space(4.0);
        ui.strong(tr("Layer options")).reveal("Layer options");
        let categories = match r {
            Raster::Raytrace(output) => self.ray_maps.categories(output),
            _ => &[],
        };
        let mode = self.map_rasters.display_ui(ui, pick, categories);
        let categorical = !categories.is_empty();
        let unit = match r {
            Raster::Density(source) => {
                let slider = ui.scope(|ui| self.density_options(ui, source, false));
                slider.response.reveal("Height (km)");
                slider.inner
            }
            Raster::ClimNoiseAtmos | Raster::ClimNoiseTotal => {
                ui.horizontal(|ui| {
                    ui.label(tr("Noise frequency")).reveal("Noise frequency");
                    ui.add(
                        egui::DragValue::new(&mut self.model.f_mhz)
                            .speed(0.05)
                            .range(0.1..=60.0)
                            .max_decimals(3)
                            .with_unit(" MHz"),
                    );
                });
                if r == Raster::ClimNoiseTotal {
                    ui.horizontal(|ui| {
                        ui.label(tr("Man-made noise")).reveal("Man-made noise");
                        egui::ComboBox::from_id_salt("clim_noise_env")
                            .selected_text(tr(self.model.noise.label()))
                            .show_ui(ui, |ui| {
                                for n in NoiseEnv::ALL {
                                    ui.dropdown_value(&mut self.model.noise, n, tr(n.label()));
                                }
                            });
                    });
                }
                "dB"
            }
            _ => raster_picker::units(r).unwrap_or(""),
        };
        if let Raster::Raytrace(output) = r {
            if self.map_rasters.default_scale(pick) {
                self.map_rasters.ray_options(ui, output, unit, &mut self.ray_maps);
                return;
            }
        }
        let unit = mode.unit(if categorical { "%" } else { unit });
        let unit = unit.as_str();
        self.map_rasters.options(ui, pick, unit);
        if matches!(r, Raster::Raytrace(_)) && mode == raster::FieldMode::Value {
            self.map_rasters.sync_ray_appearance(pick, &mut self.ray_maps);
        }
        self.map_rasters.single_legend(ui, r, unit);
    }

    /// The epoch of the plotted grid, independent of the last fetch or model run time.
    fn raster_epoch(&self, r: Raster) -> Option<chrono::DateTime<Utc>> {
        use chrono::DateTime;
        use Raster::*;
        let time = match r {
            Aurora => DateTime::from_timestamp(self.feeds.ovation.data()?.valid?, 0)?,
            Drap => {
                let d = self.feeds.drap.data()?;
                DateTime::from_timestamp(realtime::parse_time_tag(d.valid.trim().trim_end_matches("UTC"))?, 0)?
            }
            SoilMoisture => self.feeds.soil_moisture.data()?.valid(),
            Tec | Fof2 | Glotec(_) | AnomGlotecCcir | AnomGlotecUrsi => {
                let g = self.feeds.glotec.data()?;
                let epoch = g.valid.or_else(|| realtime::parse_time_tag(&g.time))?;
                DateTime::from_timestamp(epoch, 0)?
            }
            Gim => {
                let maps = self.feeds.gim.data()?;
                let i = maps.index_for_time_of_day(Utc::now().timestamp())?;
                DateTime::from_timestamp(maps.epochs[i], 0)?
            }
            WamipeTec | WamipeFof2 | Wamipe(_) | AnomWamipeCcir | AnomWamipeUrsi => {
                self.wamipe_now()?.valid?
            }
            WamProfile(_) => self.wamipe_profiles()?.now.as_ref()?.valid,
            Density(source) => self.density_time(source)?,
            Raytrace(output) => self.ray_maps.valid(output)?,
            Magnetic(k) => self.feeds.magnetic(k).data()?.valid,
            AnomSwpcTec | AnomSwpcMuf => self.feeds.wam_anomaly.data()?.valid,
            Model(k) => k.entry()?.config.snapshot_time().unwrap_or_else(Self::model_time),
            ClimCcir | ClimUrsi | ClimFoes | ClimNoiseAtmos | ClimNoiseTotal => return None,
        };
        Some(time)
    }

    fn raster_valid_time(&self, r: Raster) -> Option<String> {
        if r == Raster::Drap {
            let data = self.feeds.drap.data()?;
            let stamp = data.valid.trim();
            return (!stamp.is_empty()).then(|| stamp.to_owned());
        }
        Some(self.raster_epoch(r)?.format("%Y-%m-%d %H:%M UTC").to_string())
    }

    /// Only show feed details and scale descriptions on hover over the picker.
    fn raster_details(&self, ui: &mut egui::Ui, r: Raster) {
        ui.strong(egui::RichText::new(tr(r.category().label())).color(r.category().color()));
        ui.label(r.label());
        ui.small(tr(&r.hint()));
        fn feed_line(ui: &mut egui::Ui, st: (Option<Duration>, Option<String>, bool), stamp: &str, every: Duration) {
            let pace = if every.as_secs() >= 3600 {
                format!("refreshed every {} h", every.as_secs() / 3600)
            } else {
                format!("refreshed every {} min", every.as_secs() / 60)
            };
            let text = match st {
                (_, _, true) | (None, None, _) if crate::priority::active() => tr("Downloads paused").to_owned(),
                (_, Some(e), _) => format!("error: {e}"),
                (Some(a), None, f) => format!(
                    "{stamp}{}fetched {} min ago{} · {pace}",
                    if stamp.is_empty() { "" } else { " · " },
                    a.as_secs() / 60,
                    if f { ", refreshing" } else { "" }
                ),
                (None, None, _) => "first download under way…".to_owned(),
            };
            ui.small(text);
        }
        let glotec_line = |ui: &mut egui::Ui, s: &Self| {
            feed_line(ui, s.feeds.glotec.status(), "", s.feeds.glotec.interval);
        };
        let wamipe_line = |ui: &mut egui::Ui, s: &Self| {
            let too_old = |f: &IonoFile| {
                f.valid
                    .is_some_and(|v| (Utc::now() - v).num_minutes().abs() > WAMIPE_FRESH_MIN)
            };
            let stamp = match s.feeds.wamipe.data() {
                Some(w) => format!(
                    "{} · {} · {} of 24 hours today{}{}",
                    w.now_label,
                    w.source,
                    w.hours.len(),
                    if too_old(&w.now) {
                        " · nowcast too old to correct the propagation models"
                    } else {
                        ""
                    },
                    if w.notes.is_empty() {
                        String::new()
                    } else {
                        format!(" · {}", w.notes.join("; "))
                    }
                ),
                None => String::new(),
            };
            feed_line(ui, s.feeds.wamipe.status(), &stamp, s.feeds.wamipe.interval);
        };
        // These descriptions refer to specific colours in the original scale.
        let pick = raster_picker::Choice::Layer(Some(r));
        let gradient = self.map_rasters.gradient(pick);
        let legend = |ui: &mut egui::Ui, text: &str| {
            if gradient == raster::Gradient::Native && self.map_rasters.default_scale(pick) {
                ui.small(text);
            }
        };
        match r {
            Raster::Density(_) => {}
            Raster::Raytrace(output) => {
                if let Some(details) = self.ray_maps.details(output) {
                    ui.small(details);
                }
            }
            Raster::Aurora => {
                let stamp = self
                    .feeds
                    .ovation
                    .data()
                    .map(|d| format!("observed {}", d.observed))
                    .unwrap_or_default();
                feed_line(ui, self.feeds.ovation.status(), &stamp, self.feeds.ovation.interval);
                legend(ui, Colormap::Aurora.legend());
            }
            Raster::Drap => {
                let stamp = self
                    .feeds
                    .drap
                    .data()
                    .map(|d| d.xray_message.clone())
                    .unwrap_or_default();
                feed_line(ui, self.feeds.drap.status(), &stamp, self.feeds.drap.interval);
                legend(ui, Colormap::Absorption.legend());
            }
            Raster::SoilMoisture => {
                let stamp = self
                    .feeds
                    .soil_moisture
                    .data()
                    .map(|d| format!("run {} UTC +{} h", d.init.format("%-d %b %H"), d.step_h))
                    .unwrap_or_default();
                feed_line(
                    ui,
                    self.feeds.soil_moisture.status(),
                    &stamp,
                    self.feeds.soil_moisture.interval,
                );
                legend(ui, Colormap::SoilMoisture.legend());
            }
            Raster::Tec => {
                glotec_line(ui, self);
                legend(ui, Colormap::Tec.legend());
            }
            Raster::Fof2 => {
                glotec_line(ui, self);
                legend(ui, Colormap::Fof2.legend());
            }
            Raster::Glotec(k) => {
                glotec_line(ui, self);
                if k.is_rate() {
                    let g = self.feeds.glotec.data();
                    let span = g.as_deref().and_then(|g| {
                        let p = g.prev.as_deref()?;
                        Some((p.time.clone(), (g.valid? - p.valid?) as f64 / 60.0))
                    });
                    ui.small(match span {
                        Some((from, min)) => crate::i18n::msg("change since the map of {0} ({1} min before), per hour", &[&from, &format_args!("{:.0}", min)]),
                        None if g.is_some() => {
                            "the map of an hour earlier could not be fetched: no rate".to_owned()
                        }
                        None => String::new(),
                    });
                }
                legend(ui, &k.legend());
                crate::i18n::small(ui, "Where GloTEC has few measurements (its quality flag is low, mostly over the oceans) the map is its background model.");
            }
            Raster::Gim => {
                let stamp = self.feeds.gim.data().map(|m| {
                    format!(
                        "{} · shell {:.0} km · {}",
                        m.description,
                        m.height_km,
                        m.source.rsplit('/').next().unwrap_or("")
                    )
                }).unwrap_or_default();
                feed_line(ui, self.feeds.gim.status(), &stamp, self.feeds.gim.interval);
                legend(ui, Colormap::Tec.legend());
            }
            Raster::Wamipe(k) => {
                wamipe_line(ui, self);
                if k.is_rate() {
                    let span = self.feeds.wamipe.data().and_then(|w| {
                        let g = wamipe_maps(&w)?;
                        Some((g.valid? - g.prev.as_deref()?.valid?) as f64 / 60.0)
                    });
                    ui.small(match span {
                        Some(min) => crate::i18n::msg("change since the hourly grid {0} min before the nowcast, per hour", &[&format_args!("{:.0}", min)]),
                        None => "no hourly grid from before the nowcast yet: no rate".to_owned(),
                    });
                }
                legend(ui, &k.legend());
            }
            Raster::WamProfile(k) => {
                let stamp = self
                    .wamipe_profiles()
                    .and_then(|p| {
                        p.now
                            .as_ref()
                            .map(|n| n.label.clone())
                            .or_else(|| p.notes.first().cloned())
                    })
                    .unwrap_or_else(|| "no profile yet".into());
                feed_line(
                    ui,
                    self.feeds.wamipe.status(),
                    &stamp,
                    self.feeds.wamipe.interval,
                );
                legend(ui, &k.legend());
            }
            Raster::Model(k) => {
                match (k.entry(), self.iono_maps.get(&k.slot)) {
                    (Some(e), Some((_, _, _, m))) if (k.out as usize) < m.scales.len() => {
                        if e.config.snapshot_time().is_some() {
                            ui.small(&m.note);
                        } else {
                            ui.small(crate::i18n::msg("Computed here by the Rust rewrite of {0} with the options of the Library config \"{1}\". {2} Nothing is downloaded for it.", &[&crate::i18n::logical(e.config.model.label()), &e.config.name, &m.note]));
                        }
                        legend(ui, &m.scales[k.out as usize].1);
                    }
                    _ => {
                        ui.small(tr("This model config no longer gives this map."));
                    }
                }
            }
            Raster::Magnetic(k) => {
                let feed = self.feeds.magnetic(k);
                let stamp = feed
                    .data()
                    .map(|m| {
                        format!(
                            "{} · largest {:.0} {}",
                            m.source,
                            m.max,
                            k.unit()
                        )
                    })
                    .unwrap_or_else(|| "no map yet".into());
                feed_line(ui, feed.status(), &stamp, feed.interval);
                legend(ui, &k.legend());
            }
            Raster::WamipeTec | Raster::WamipeFof2 => {
                wamipe_line(ui, self);
                if let Some(p) = self.wamipe_profiles() {
                    ui.small(format!(
                        "E/F1 profiles (ipe10 byte ranges): nowcast {} · {} hourly{}",
                        p.now
                            .as_ref()
                            .map(|n| format!(
                                "valid {} UT ({})",
                                n.valid.format("%d %b %H:%M"),
                                n.label
                            ))
                            .unwrap_or_else(|| "none".into()),
                        p.hours.len(),
                        if p.notes.is_empty() {
                            String::new()
                        } else {
                            format!(" · {}", p.notes.join("; "))
                        }
                    ));
                }
                legend(ui, if r == Raster::WamipeTec {
                    Colormap::Tec.legend()
                } else {
                    Colormap::Fof2.legend()
                });
            }
            Raster::ClimCcir | Raster::ClimUrsi | Raster::ClimFoes => {
                let (r12, r12_source) = self.climatology_r12();
                ui.small(crate::i18n::msg("Monthly median for this month at the current UT, for R12 = {0} ({1}). Nothing is downloaded for it.", &[&format_args!("{:.0}", r12), &r12_source]));
                legend(ui, if r == Raster::ClimFoes {
                    Colormap::FoEs.legend()
                } else {
                    Colormap::Fof2.legend()
                });
            }
            Raster::ClimNoiseAtmos | Raster::ClimNoiseTotal => {
                let f = self.model.f_mhz;
                if r == Raster::ClimNoiseTotal {
                    let env = self.model.noise;
                    ui.small(format!(
                        "ITU-R P.372 at {f:.1} MHz: man-made ({}) {:.0} dB, galactic {:.0} dB above kT₀. These two are formulas, the same at every point, added to the atmospheric noise as power.",
                        env.label(),
                        crate::noise::man_made_fa(env.c(), f),
                        crate::climatology::galactic_fa(f),
                    ));
                }
                let (lo, hi) = crate::climatology::noise_range(f);
                legend(ui, &crate::i18n::msg("noise figure: {0} dB blue to {1} dB red, above kT₀", &[&lo, &hi]));
                ui.small(tr("Nothing is downloaded for it."));
            }
            Raster::AnomGlotecCcir
            | Raster::AnomGlotecUrsi
            | Raster::AnomWamipeCcir
            | Raster::AnomWamipeUrsi => {
                let (r12, r12_source) = self.climatology_r12();
                ui.small(crate::i18n::msg("100 × (live − median) ÷ median, with the median worked out at each live grid point for the time the live map is valid and R12 = {0} ({1}).", &[&format_args!("{:.0}", r12), &r12_source]));
                if r.uses_glotec() {
                    glotec_line(ui, self);
                } else {
                    wamipe_line(ui, self);
                }
                if let Some(a) = self.anom.as_ref().map(|a| Arc::clone(&a.2)) {
                    for (name, g, _) in a.present() {
                        let mut v: Vec<f32> =
                            g.values.iter().copied().filter(|x| x.is_finite()).collect();
                        if v.is_empty() {
                            continue;
                        }
                        v.sort_by(|a, b| a.total_cmp(b));
                        let q = |f: f32| v[((v.len() - 1) as f32 * f) as usize];
                        ui.small(format!(
                            "{}: median {:+.0} %, most of the globe {:+.0} to {:+.0} %",
                            name.trim_start_matches("foF2 anomaly, "),
                            q(0.5),
                            q(0.1),
                            q(0.9)
                        ));
                    }
                }
                legend(ui, Colormap::Anomaly.legend());
                crate::i18n::small(ui, "A difference is not all weather: the median maps are themselves off by 10–20 % in places, more over oceans and at night, and a wrong R12 shifts the whole map.");
            }
            Raster::AnomSwpcTec | Raster::AnomSwpcMuf => {
                use crate::swpcanom::{MUF_FULL, TEC_FULL};
                let data = self.feeds.wam_anomaly.data();
                let stamp = match &data {
                    Some(a) => format!(
                        "{}, started {} UT",
                        a.run,
                        a.init.format("%d %b %H:%M")
                    ),
                    None => String::new(),
                };
                feed_line(
                    ui,
                    self.feeds.wam_anomaly.status(),
                    &stamp,
                    self.feeds.wam_anomaly.interval,
                );
                let (name, unit, full, g) = if r == Raster::AnomSwpcTec {
                    ("TEC", "TECU", TEC_FULL, data.as_ref().map(|a| &a.tec))
                } else {
                    ("MUF", "MHz", MUF_FULL, data.as_ref().map(|a| &a.muf))
                };
                if let Some(g) = g {
                    let mut v: Vec<f32> =
                        g.values.iter().copied().filter(|x| x.is_finite()).collect();
                    if !v.is_empty() {
                        v.sort_by(|a, b| a.total_cmp(b));
                        let q = |f: f32| v[((v.len() - 1) as f32 * f) as usize];
                        ui.small(format!(
                            "{name}: most of the globe {:+.0} to {:+.0} {unit}, extremes {:+.0} and {:+.0}",
                            q(0.1),
                            q(0.9),
                            q(0.0),
                            q(1.0)
                        ));
                    }
                }
                legend(ui, &format!(
                    "{name} anomaly: −{full:.0} {unit} blue, 0 clear, +{full:.0} {unit} red"
                ));
            }
        }
    }

    /// The ionosonde markers: a layer of points, with the paths heard.
    fn ionosonde_ui(&mut self, ui: &mut egui::Ui) {
        find::check(ui, &mut self.layers.ionosondes, "Ionosonde MUF(3000) / foF2 (KC2G)")
            .on_hover_text(tr("Latest autoscaled soundings from GIRO, NOAA/NCEI, BoM and INGV via prop.kc2g.com, refreshed in the background every 15 minutes. Stations older than 3 hours are hidden."));
        if !self.layers.ionosondes {
            return;
        }
        let (age, err, _) = self.feeds.stations.status();
        let text = match (err, age, self.feeds.stations.data()) {
            (Some(e), _, _) => format!("error: {e}"),
            (None, Some(a), Some(d)) => format!(
                "{} stations, {} within 3 h · fetched {} min ago",
                d.len(),
                d.iter().filter(|s| s.age_min <= 180.0).count(),
                a.as_secs() / 60
            ),
            _ if crate::priority::active() => tr("Downloads paused").to_owned(),
            _ => "first download under way…".to_owned(),
        };
        ui.indent("ls", |ui| {
            ui.small(text);
            crate::i18n::small(ui, "marker colour: MUF(3000) 5 MHz blue to 40 MHz red; hollow = low confidence");
        });
    }

    /// The space-weather time-series panel: whether it is shown, and which
    /// of its charts.
    fn space_weather_section(&mut self, ui: &mut egui::Ui) {
        if find::check(ui, &mut self.layers.indices, "Show timeseries panel")
            .on_hover_text(tr("A panel below the map with charts of GOES X-ray and proton flux, Kp with the GFZ Hp30 nowcast and SWPC 1-minute estimate, Kyoto Dst, L1 solar wind, F10.7 and sunspot number, refreshed every 5 minutes."))
            .changed()
            && self.layers.indices
        {
            self.feeds.indices.retry();
        }
        if self.layers.indices {
            let (age, err, f) = self.feeds.indices.status();
            let stamp = self
                .feeds
                .indices
                .data()
                .map(|d| {
                    if d.errors.is_empty() {
                        "all sources".to_owned()
                    } else {
                        format!("{} source(s) failed", d.errors.len())
                    }
                })
                .unwrap_or_default();
            let text = match (f, err, age) {
                (true, _, _) if crate::priority::active() => tr("Downloads paused").to_owned(),
                (true, _, _) => "fetching…".to_owned(),
                (_, Some(e), _) => format!("error: {e}"),
                (_, None, Some(a)) => format!("{stamp} · fetched {} min ago", a.as_secs() / 60),
                _ => "waiting".to_owned(),
            };
            ui.indent("sw_status", |ui| ui.small(text));
        }
        ui.add_enabled_ui(self.layers.indices, |ui| {
            let c = &mut self.charts_on;
            find::check(ui, &mut c.xray, "GOES X-ray flux");
            find::check(ui, &mut c.protons, "GOES proton flux");
            find::check(ui, &mut c.kp, "Kp: 3-hour bars, Hp30 nowcast, estimated 1-min Kp");
            find::check(ui, &mut c.dst, "Dst");
            find::check(ui, &mut c.sw_speed, "Solar wind speed and density");
            find::check(ui, &mut c.sw_imf, "IMF Bt and Bz");
            find::check(ui, &mut c.f107, "Ottawa 10.7 cm flux (F10.7)")
                .on_hover_text(tr("The 10.7 cm (2800 MHz) solar radio flux measured at local noon, the series begun at Ottawa in 1947 and observed at Penticton since 1991."));
            find::check(ui, &mut c.ssn, "Sunspot number (SWPC daily, SILSO EISN)");
            find::check(ui, &mut c.r12, "R12: 12-month smoothed sunspot number")
                .on_hover_text(tr("The index HF predictions are built on. A smoothed value needs six months either side, so the recent months are SWPC's predicted smoothed values; drawn on the sunspot chart."));
            find::check(ui, &mut c.r5, "R5: 5-day mean sunspot number")
                .on_hover_text(tr("Mean of the SWPC daily sunspot number over the last 5 days, a day-to-day guide to conditions; drawn on the sunspot chart."));
        });
    }

    fn station_b_terrain(&self) -> Option<Arc<TerrainResult>> {
        let target = self.slice_target?;
        let profile = self.slice_b_terrain.as_ref()?.1.as_ref()?;
        (angular_distance(profile.center, target) * EARTH_RADIUS_KM < 0.001)
            .then(|| Arc::clone(profile))
    }

    // B's analysis is a propagation input even when the slice is closed or
    // its terrain drawing is hidden. Recompute only when the site or height changes.
    fn refresh_b_terrain(&mut self) {
        let Some(p) = self.slice_target else {
            if self.slice_b_terrain.take().is_some() {
                self.terrain_gen += 1;
            }
            return;
        };
        let saved = self.stations[1]
            .as_ref()
            .and_then(|s| self.locations.find_id(&s.location))
            .or_else(|| self.locations.find_at(p));
        let height = self
            .station_placement(1)
            .map(|pl| pl.height_agl_m)
            .or_else(|| saved.map(|i| self.locations.items()[i].antenna_height_m));
        let id = saved.map_or("point", |i| self.locations.items()[i].id.as_str());
        let key = format!("{id}:{}:{}:{height:?}", p.lat, p.lon);
        if self
            .slice_b_terrain
            .as_ref()
            .is_some_and(|(k, _)| k == &key)
        {
            return;
        }
        let matches =
            |t: &Arc<TerrainResult>| angular_distance(t.center, p) * EARTH_RADIUS_KM < 0.001;
        let profile = self
            .terrain_staged
            .get(self.adhoc_keys[1])
            .filter(|t| matches(t))
            .cloned()
            .or_else(|| {
                saved
                    .and_then(|i| self.locations.load_terrain(i))
                    .map(Arc::new)
                    .filter(matches)
            })
            .map(|t| match height {
                Some(h) if (t.height_agl_m - h).abs() > 1e-6 => Arc::new(t.at_height(h)),
                _ => t,
            });
        self.slice_b_terrain = Some((key, profile));
        self.terrain_gen += 1;
    }

    /// Drain the terrain job, save finished profiles with their locations and
    /// keep `terrain_result` as the centre's profile at the current antenna height.
    fn refresh_terrain_result(&mut self) {
        let g = self.terrain_job.generation();
        if g != self.terrain_job_gen {
            self.terrain_job_gen = g;
            if let Some(t) = self.terrain_job.result() {
                // Cache the profile for this position, then enforce the size limit.
                {
                    let t = Arc::clone(&t);
                    let ctx = self.ctx.clone();
                    std::thread::spawn(move || {
                        crate::priority::background(|| crate::cache::put_terrain(&t));
                        crate::cache::check(move || ctx.request_repaint());
                    });
                }
                let job_for = self.terrain_job_for.clone();
                self.accept_terrain(t, job_for.as_deref());
            }
        }
        // A failed or cancelled download bumps no generation: move on anyway.
        if !self.terrain_job.is_running() && self.terrain_job_for.is_some() {
            if let terrain::Phase::Failed(e) = self.terrain_job.phase() {
                let name = self
                    .terrain_job_for
                    .as_deref()
                    .and_then(|id| self.locations.find_id(id))
                    .map(|i| self.locations.items()[i].name.clone())
                    .unwrap_or_default();
                self.location_notice = Some(format!("Terrain download for {name} failed: {e}"));
            }
            if matches!(
                self.terrain_job.phase(),
                terrain::Phase::Failed(_) | terrain::Phase::Cancelled
            ) {
                if let Some(id) = self.terrain_job_for.clone() {
                    self.terrain_failed.insert(id);
                }
            }
            self.terrain_job_for = None;
            // A location moved while its terrain was downloading needs another run.
            self.ensure_placement_terrain();
            self.start_next_terrain();
        }
        self.refresh_b_terrain();
        match &self.terrain_base {
            Some(base) if base.center != self.center => {
                self.terrain_base = None;
                self.terrain_result = None;
                self.terrain_gen += 1;
            }
            Some(base) => {
                let stale = self
                    .terrain_result
                    .as_ref()
                    .is_none_or(|r| (r.height_agl_m - self.terrain_height_m).abs() > 1e-6);
                if stale {
                    let t0 = std::time::Instant::now();
                    self.terrain_result = Some(Arc::new(base.at_height(self.terrain_height_m)));
                    self.terrain_gen += 1;
                    log::debug!(
                        "terrain horizon at {} m took {:.1} ms",
                        self.terrain_height_m,
                        t0.elapsed().as_secs_f64() * 1000.0
                    );
                }
            }
            None => {
                if self.terrain_result.is_some() {
                    self.terrain_result = None;
                    self.terrain_gen += 1;
                }
            }
        }
    }

    fn terrain_section(&mut self, ui: &mut egui::Ui) {
        self.refresh_terrain_result();
        if let terrain::Phase::Failed(e) = self.terrain_job.phase() {
            ui.small(egui::RichText::new(e).color(Color32::LIGHT_RED));
        }
        if self.terrain_result.is_none() {
            find::missing(ui, "Terrain analysis", "");
            ui.small(if self.terrain_job.is_running() || !self.terrain_queue.is_empty() {
                if crate::priority::active() { tr("Downloads paused") }
                else { tr("Terrain is downloading; progress is in the bar at the bottom.") }
            } else if self.stations[0].is_some() {
                tr("No terrain saved for station A's location yet.")
            } else if self.center_set {
                tr("No terrain for station A yet: tick Terrain under station A and press Download data.")
            } else {
                tr("The terrain around station A: set station A first.")
            });
        }
        let Some(t) = self.terrain_result.clone() else {
            return;
        };
        find::check(ui, &mut self.layers.terrain, "Show terrain")
            .on_hover_text(tr("Terrain silhouette around the outside of the map: the 0° horizon is a circle and the obstruction angle rises outward."));
        find::check(ui, &mut self.layers.horizon, "Show horizon lines")
            .on_hover_text(tr("Grey rings marking angular-elevation steps in the horizon band."));
        find::check(ui, &mut self.layers.takeoff, "Show blocked azimuths for angle threshold")
            .on_hover_text(tr("Ring around the station: green where no terrain reaches the threshold angle at that azimuth, red where it does."));
        ui.label(tr("Take-off/RX angle threshold")).reveal("Take-off/RX angle threshold");
        ui.add(
            egui::Slider::new(&mut self.takeoff_min_deg, 0.0..=90.0)
                .fixed_decimals(1)
                .with_unit("°"),
        )
        .on_hover_text(tr("The lowest elevation angle station A needs to send or receive at."));
        let has_antenna = self.station_a_ring_antenna().is_some();
        terrain_color_picker(ui, &mut self.ring_color, has_antenna);
        // Colour legend for the selected mode.
        let scale = self.ring_scale(&t);
        let (bar, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().min(280.0), 10.0),
            Sense::hover(),
        );
        let painter = ui.painter_at(bar);
        let n = 48;
        for k in 0..n {
            let c = scale.color_at_fraction((k as f32 + 0.5) / n as f32);
            let x0 = bar.left() + bar.width() * k as f32 / n as f32;
            let x1 = bar.left() + bar.width() * (k + 1) as f32 / n as f32;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x0, bar.top()), Pos2::new(x1, bar.bottom())),
                0.0,
                Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8),
            );
        }
        if scale.mode == RingColor::Accessible {
            ui.small(crate::i18n::msg("green: horizon below {0}°   ·   red: at or above it", &[&format_args!("{:.1}", self.takeoff_min_deg)]));
        } else {
            ui.small(format!(
                "{}   …   {}",
                scale.format(scale.lo),
                scale.format(scale.hi)
            ));
        }
    }

    /// Ensure the pixel grid and composite texture match the current view.
    /// R12 the climatology is evaluated for, and where it comes from.
    fn climatology_r12(&self) -> (f64, String) {
        match (self.model.ssn_override, self.live_r12_kp().0) {
            (Some(v), _) => (v, "set by hand".into()),
            (None, Some((v, src))) => (v, src),
            (None, None) => (70.0, "default; no live value yet".into()),
        }
    }

    /// The foF2 anomaly maps for the layers that are on: each live map
    /// against the climatology for the time the live map is valid, at the
    /// climatology's R12. Recomputed when a live map or R12 changes.
    fn anomaly_grids(&mut self, extra: &[Raster]) -> Option<(u64, Arc<Anomalies>)> {
        // The maps of the map view and of the slice together.
        let (mut m, sl) = (self.raster_dependencies(), self.slice_l);
        for r in extra { r.set(&mut m, true); }
        let l = &Layers {
            anom_glotec_ccir: m.anom_glotec_ccir || sl.anom_glotec_ccir,
            anom_glotec_ursi: m.anom_glotec_ursi || sl.anom_glotec_ursi,
            anom_wamipe_ccir: m.anom_wamipe_ccir || sl.anom_wamipe_ccir,
            anom_wamipe_ursi: m.anom_wamipe_ursi || sl.anom_wamipe_ursi,
            ..m
        };
        let on = [
            l.anom_glotec_ccir,
            l.anom_glotec_ursi,
            l.anom_wamipe_ccir,
            l.anom_wamipe_ursi,
        ];
        if !on.iter().any(|x| *x) {
            self.anom = None;
            return None;
        }
        let r12 = self.climatology_r12().0;
        let key = AnomKey {
            on,
            glotec_gen: self.feeds.glotec.generation(),
            wamipe_gen: self.feeds.wamipe.generation(),
            r12_bits: r12.to_bits(),
        };
        if let Some((k, generation, a)) = &self.anom {
            if *k == key {
                return Some((*generation, Arc::clone(a)));
            }
        }
        let now = Utc::now();
        let modip =
            Arc::clone(self.modip.get_or_init(|| {
                Arc::new(ModipGrid::compute(&self.wmm.at(Wmm::decimal_year(now))))
            }));
        let mut out = Anomalies::default();
        let against = |live: &realtime::LatLonGrid, set, valid| {
            crate::climatology::fof2_anomaly(live, set, valid, r12, &self.ccir, &modip)
        };
        if on[0] || on[1] {
            if let Some(g) = self.feeds.glotec.data() {
                // GloTEC's stamp; a map without one is taken as current.
                let valid = realtime::parse_time_tag(&g.time)
                    .and_then(|t| chrono::DateTime::<Utc>::from_timestamp(t, 0))
                    .unwrap_or(now);
                out.glotec_valid = Some(valid);
                out.glotec_ccir = on[0].then(|| against(&g.fof2, CoefSet::Ccir, valid));
                out.glotec_ursi = on[1].then(|| against(&g.fof2, CoefSet::Ursi, valid));
            }
        }
        if on[2] || on[3] {
            if let Some(f) = self.wamipe_now() {
                if let Some(fo) = f.fof2.as_ref() {
                    let valid = f.valid.unwrap_or(now);
                    out.wamipe_valid = Some(valid);
                    out.wamipe_ccir = on[2].then(|| against(fo, CoefSet::Ccir, valid));
                    out.wamipe_ursi = on[3].then(|| against(fo, CoefSet::Ursi, valid));
                }
            }
        }
        let generation = self.anom.as_ref().map_or(1, |a| a.1 + 1);
        let out = Arc::new(out);
        self.anom = Some((key, generation, Arc::clone(&out)));
        Some((generation, out))
    }

    // Cache ordinary maps and slices on the same five-minute UT boundary.
    fn model_time() -> chrono::DateTime<Utc> {
        let now = Utc::now();
        chrono::DateTime::from_timestamp(now.timestamp().div_euclid(300) * 300, 0).unwrap_or(now)
    }

    fn model_inputs(&self, c: &crate::ionoconfig::IonoConfig, time: chrono::DateTime<Utc>) -> crate::ionomodel::Drivers {
        use crate::ionoconfig::{live, peaks};
        let mut d = live::drivers(c.model, &c.values, self.feeds.indices.data().as_deref(), time);
        let feeds = peaks::Feeds { glotec: self.feeds.glotec.data(), wam: self.feeds.wamipe.data() };
        d.peaks = peaks::Peaks::resolve(c.model, &c.values, &feeds, time);
        d
    }

    fn config_drivers(&self, c: &crate::ionoconfig::IonoConfig) -> crate::ionomodel::Drivers {
        if let Some(t) = c.snapshot_time() {
            return crate::ionomodel::Drivers::quiet(t);
        }
        self.model_inputs(c, Self::model_time())
    }

    /// The coefficient maps and magnetic field the models share.
    fn model_env(&self, drivers: &crate::ionomodel::Drivers) -> crate::ionomodel::Env {
        let modip = Arc::clone(self.modip.get_or_init(|| {
            Arc::new(ModipGrid::compute(&self.wmm.at(Wmm::decimal_year(drivers.time))))
        }));
        crate::ionomodel::Env {
            ccir: Arc::clone(&self.ccir),
            modip,
            wmm: Arc::new(self.wmm.at(Wmm::decimal_year(drivers.time))),
        }
    }

    /// What the slice draws for each row: GloTEC or WAM-IPE data, a
    /// config's bands along the path, or nothing (off, or on with no source
    /// chosen: there is no fallback). The F row carries F1 bands too where
    /// its source gives an F1 and the sun is up there.
    fn slice_layer_views(&mut self, az: f64, max_km: f64) -> Vec<modelview::LayerView> {
        use crate::ionomodel::{Band, Layer};
        let mut views = Vec::new();
        let mut requested = Vec::new();
        for row in SliceLayer::ALL {
            let i = row.index();
            if self.model.slice_layer_on[i] {
                if let Some(src) = self.model.slice_layer_src[i].clone() {
                    requested.push((row, src));
                }
            }
        }
        // Draw comparison lines last so bands never obscure them.
        requested.extend(self.slice_heights.iter().cloned());
        for (row, src) in requested {
            let mut track = |layer: Layer| -> Option<(String, Vec<Option<Band>>, bool)> {
                match &src {
                    LayerSource::Config { id, thickness } => self
                        .slice_layer_bands(layer, id, az, max_km)
                        .map(|(name, b)| {
                            let bands = b
                                .iter()
                                .map(|all| {
                                    let x = all[layer.index()]?;
                                    if *thickness {
                                        Some(x)
                                    } else {
                                        Band::line(x.hm, x.fo)
                                    }
                                })
                                .collect();
                            let name = if *thickness {
                                name
                            } else {
                                format!("{name} (height only)")
                            };
                            (name, bands, !*thickness)
                        }),
                    other => self.feed_layer_bands(layer, other, az, max_km),
                }
            };
            let Some((name, bands, line)) = track(row.band()) else { continue };
            let f1 = if row == SliceLayer::F {
                track(Layer::F1).map(|(_, mut f1, _)| {
                    // Split only in daylight.
                    let when = match &src {
                        LayerSource::Wamipe { .. } => self
                            .wamipe_profiles()
                            .and_then(|p| p.now.as_ref().map(|f| f.valid))
                            .unwrap_or_else(Utc::now),
                        LayerSource::Config { id, .. } => self.iono_configs.items().iter()
                            .find(|c| &c.id == id)
                            .and_then(|c| c.snapshot_time())
                            .unwrap_or_else(|| Self::model_time()),
                        _ => Self::model_time(),
                    };
                    let subsolar = sun::subsolar_point(when);
                    let probe = self.model.circuit(self.center, az, max_km);
                    for (b, d) in f1.iter_mut().zip(crate::modelview::slice_distances(max_km)) {
                        if crate::iono::solar_zenith_deg(probe.point_at(d), subsolar) >= 90.0 {
                            *b = None;
                        }
                    }
                    f1
                })
            } else {
                None
            };
            let comparison = if line {
                self.slice_heights
                    .iter()
                    .position(|(r, source)| *r == row && source == &src)
            } else {
                None
            };
            views.push(modelview::LayerView {
                row,
                name,
                bands,
                comparison,
                f1,
            });
        }
        views
    }

    /// A layer from the GloTEC or WAM-IPE grids along the slice path, with
    /// its thickness or as heights only (`line`). None until the data are in.
    fn feed_layer_bands(
        &self,
        layer: crate::ionomodel::Layer,
        src: &crate::modelview::LayerSource,
        az: f64,
        max_km: f64,
    ) -> Option<(String, Vec<Option<crate::ionomodel::Band>>, bool)> {
        use crate::ionomodel::{Band, Layer};
        use crate::modelview::LayerSource;
        let probe = self.model.circuit(self.center, az, max_km);
        let points: Vec<LatLon> = crate::modelview::slice_distances(max_km).into_iter().map(|d| probe.point_at(d)).collect();
        let at = |g: &crate::realtime::LatLonGrid, p: &LatLon| g.sample(p.lat as f32, p.lon as f32) as f64;
        let (name, thickness, bands): (&str, bool, Vec<Option<Band>>) = match (src, layer) {
            (LayerSource::Glotec { thickness }, Layer::F2) => {
                let g = self.feeds.glotec.data()?;
                let bands = points
                    .iter()
                    .map(|p| {
                        let (hm, fo) = (at(&g.hmf2, p), at(&g.fof2, p));
                        if *thickness {
                            let slab_km = at(&g.tec, p) * 1e16 / at(&g.nmf2, p) / 1000.0;
                            Band::new(hm, hm - slab_km / 2.0, hm + slab_km / 2.0, fo)
                        } else {
                            Band::line(hm, fo)
                        }
                    })
                    .collect();
                ("GloTEC", *thickness, bands)
            }
            (LayerSource::Wamipe { thickness }, Layer::F2) => {
                let f = self.wamipe_now()?;
                let (hmf2, fof2) = (f.hmf2.as_ref()?, f.fof2.as_ref());
                let prof = if *thickness {
                    Some(self.wamipe_profiles()?.now.clone()?)
                } else {
                    None
                };
                let bands = points
                    .iter()
                    .map(|p| {
                        let hm = at(hmf2, p);
                        let fo = fof2.map_or(f64::NAN, |g| at(g, p));
                        match &prof {
                            Some(pr) => {
                                let ym = pr.ym_f2.sample_profile(p.lat as f32, p.lon as f32) as f64;
                                Band::new(hm, hm - ym, hm + ym, fo)
                            }
                            None => Band::line(hm, fo),
                        }
                    })
                    .collect();
                ("WAM-IPE", *thickness, bands)
            }
            (LayerSource::Wamipe { thickness }, Layer::E | Layer::F1) => {
                let at = |g: &crate::realtime::LatLonGrid, p: &LatLon| {
                    g.sample_profile(p.lat as f32, p.lon as f32) as f64
                };
                let pr = self.wamipe_profiles()?.now.clone()?;
                let (hm, fo, lo, hi) = if layer == Layer::E {
                    (&pr.hm_e, &pr.fo_e, &pr.e_lo, &pr.e_hi)
                } else {
                    (&pr.hm_f1, &pr.fo_f1, &pr.f1_lo, &pr.f1_hi)
                };
                let bands = points
                    .iter()
                    .map(|p| {
                        if *thickness {
                            Band::new(at(hm, p), at(lo, p), at(hi, p), at(fo, p))
                        } else {
                            Band::line(at(hm, p), at(fo, p))
                        }
                    })
                    .collect();
                ("WAM-IPE", *thickness, bands)
            }
            _ => return None,
        };
        let name = if thickness { name.to_owned() } else { format!("{name} (height only)") };
        Some((name, bands, !thickness))
    }

    /// All bands for a config along this slice path, cached until
    /// the config, the drivers or the path change.
    fn slice_layer_bands(
        &mut self,
        layer: crate::ionomodel::Layer,
        id: &str,
        az: f64,
        max_km: f64,
    ) -> Option<(String, SliceBands)> {
        let entry = crate::ionomodel::entries()
            .into_iter()
            .find(|e| e.config.id == id)?;
        if !crate::ionomodel::layer_support(entry.config.model, &entry.config.values)[layer.index()]
        {
            return None;
        }
        let name = crate::ionomodel::config_label(&entry.config);
        let drivers = self.config_drivers(&entry.config);
        let key = SliceBandKey {
            config: entry.config.clone(),
            drivers: drivers.clone(),
            center: (self.center.lat, self.center.lon),
            az,
            max_km,
        };
        if let Some((k, bands)) = self.slice_bands.get(id) {
            if *k == key {
                return Some((name, Arc::clone(bands)));
            }
        }
        let env = self.model_env(&drivers);
        let model = crate::ionomodel::build(&entry.config, &drivers, &env)?;
        let probe = self.model.circuit(self.center, az, max_km);
        let points: Vec<LatLon> = crate::modelview::slice_distances(max_km)
            .into_iter()
            .map(|d| probe.point_at(d))
            .collect();
        // One parallel pass supplies every band and comparison line for this config.
        let bands: Vec<_> = {
            use rayon::prelude::*;
            points.par_iter().map(|p| model.bands(*p)).collect()
        };
        let bands = Arc::new(bands);
        self.slice_bands
            .insert(id.to_owned(), (key, Arc::clone(&bands)));
        Some((name, bands))
    }

    fn model_maps(&mut self, slot: u32) -> Option<(u64, Arc<ModelMaps>)> {
        let entry = crate::ionomodel::entries().into_iter().find(|e| e.slot == slot)?;
        let drivers = self.config_drivers(&entry.config);
        if let Some((config, d, generation, maps)) = self.iono_maps.get(&slot) {
            if *config == entry.config && *d == drivers {
                return Some((*generation, Arc::clone(maps)));
            }
        }
        let env = self.model_env(&drivers);
        let (grids, note) = crate::ionomodel::grids(&entry.config, &drivers, &env)?;
        let scales = entry.outputs.iter().zip(&grids).map(|(o, grid)| {
            if entry.config.sami3.is_some() {
                crate::ionomodel::sami3::scale(o, grid)
            } else {
                (o.colormap(), o.legend())
            }
        }).collect();
        let maps = Arc::new(ModelMaps { grids, scales, note });
        self.iono_maps_generation += 1;
        let generation = self.iono_maps_generation;
        self.iono_maps.insert(slot, (entry.config, drivers, generation, Arc::clone(&maps)));
        Some((generation, maps))
    }

    /// The climatology maps for the layers that are on, recomputed when
    /// the time slot, R12 or the noise frequency changes, with a number
    /// that changes when they do.
    fn climatology_grids(&mut self, extra: &[Raster]) -> Option<(u64, Arc<crate::climatology::Grids>)> {
        // The maps of the map view and of the slice together.
        let (mut m, sl) = (self.raster_dependencies(), self.slice_l);
        for r in extra { r.set(&mut m, true); }
        let l = &Layers {
            clim_ccir: m.clim_ccir || sl.clim_ccir,
            clim_ursi: m.clim_ursi || sl.clim_ursi,
            clim_foes: m.clim_foes || sl.clim_foes,
            clim_noise_atmos: m.clim_noise_atmos || sl.clim_noise_atmos,
            clim_noise_total: m.clim_noise_total || sl.clim_noise_total,
            ..m
        };
        let which = crate::climatology::Which {
            fof2_ccir: l.clim_ccir,
            fof2_ursi: l.clim_ursi,
            foes: l.clim_foes,
            noise_atmos: l.clim_noise_atmos,
            noise_total: l.clim_noise_total,
        };
        if !which.any() {
            self.clim = None;
            return None;
        }
        let now = Utc::now();
        let r12 = self.climatology_r12().0;
        let key = ClimKey {
            which,
            slot: now.timestamp() / 300,
            r12_bits: r12.to_bits(),
            f_bits: self.model.f_mhz.to_bits(),
            env: self.model.noise,
        };
        if let Some((k, generation, g)) = &self.clim {
            if *k == key {
                return Some((*generation, Arc::clone(g)));
            }
        }
        let modip =
            Arc::clone(self.modip.get_or_init(|| {
                Arc::new(ModipGrid::compute(&self.wmm.at(Wmm::decimal_year(now))))
            }));
        let conditions = crate::climatology::Conditions {
            month: now.month(),
            day: now.day(),
            ut_hours: now.hour() as f64 + now.minute() as f64 / 60.0,
            r12,
            f_mhz: self.model.f_mhz,
            env: self.model.noise,
            subsolar: sun::subsolar_point(now),
        };
        let grids = Arc::new(crate::climatology::compute(
            which,
            &conditions,
            &self.ccir,
            &self.voa,
            &modip,
        ));
        let generation = self.clim.as_ref().map_or(1, |c| c.1 + 1);
        self.clim = Some((key, generation, Arc::clone(&grids)));
        Some((generation, grids))
    }

    /// Compose the picture under the vector layers: of the azimuthal map, or
    /// with `alt` (laid out for `size_px` pixels) of the split view's second map.
    fn update_raster(&mut self, ctx: &egui::Context, size_px: [usize; 2], alt: Option<layers::Alt>) {
        let slot = usize::from(alt.is_some());
        let max_c = self.radius_deg.to_radians();
        let grid_key = match alt {
            Some(a) => GridKey {
                alt: Some(match a {
                    layers::Alt::Mercator { lon0, y0, world_px } => {
                        [0, lon0.to_bits(), y0.to_bits(), world_px.to_bits()]
                    }
                    layers::Alt::Globe { center, radius_px } => [
                        1,
                        center.lat.to_bits(),
                        center.lon.to_bits(),
                        radius_px.to_bits(),
                    ],
                }),
                lat_bits: 0,
                lon_bits: 0,
                max_c_bits: 0,
                top_bits: 0,
                size: size_px,
            },
            None => GridKey {
                alt: None,
                lat_bits: self.center.lat.to_bits(),
                lon_bits: self.center.lon.to_bits(),
                max_c_bits: max_c.to_bits(),
                top_bits: self.top_az_deg.to_bits(),
                size: size_px,
            },
        };
        if self.grid_key[slot].as_ref() != Some(&grid_key) {
            let t0 = std::time::Instant::now();
            self.grid[slot] = Some(match alt {
                Some(a) => PixelGrid::compute_alt(a, size_px),
                None => PixelGrid::compute(self.center, max_c, size_px[0], self.top_az_deg),
            });
            log::debug!(
                "grid recompute size={size_px:?} radius={:.4} took {:.1} ms",
                self.radius_deg,
                t0.elapsed().as_secs_f64() * 1000.0
            );
            self.grid_key[slot] = Some(grid_key.clone());
        }
        self.refresh_terrain_result();
        let now = Utc::now();
        self.sync_feeds();
        self.prepare_map_rasters(now);
        self.map_rasters.update_histogram(ctx, self.algebra.h3_level);
        let grid = self.grid[slot].as_ref().expect("grid computed above");

        // OSM: decide a zoom and request what is missing.
        let osm = if self.layers.osm {
            let mut z = raster::osm_zoom_for(grid, MAX_TILE_ZOOM);
            let mut needed = osm::tiles_needed(grid, z);
            while needed.len() > MAX_TILES_PER_VIEW && z > 0 {
                z -= 1;
                needed = osm::tiles_needed(grid, z);
            }
            self.tiles.request(needed);
            Some((z, self.tiles.generation()))
        } else {
            None
        };

        let night_bucket = self.layers.day_night.then(|| now.timestamp() / 30);
        let key = ComposeKey {
            grid: grid_key,
            osm,
            night_bucket,
            land_sea: self.layers.land_sea,
            overlays: self.map_rasters.revision,
        };
        if self.compose_key[slot].as_ref() == Some(&key) {
            return;
        }
        let t0 = std::time::Instant::now();
        let subsolar = self.layers.day_night.then(|| sun::subsolar_point(now));
        self.map_rasters.prepare_view(grid, slot);
        let opts = ComposeOptions {
            basemap: &self.basemap,
            tiles: osm.map(|(z, _)| (self.tiles.as_ref(), z)),
            subsolar,
            land_mask: self.layers.land_sea.then_some(self.land_mask.as_ref()),
            overlays: self.map_rasters.overlays_at(slot),
        };
        let rgba = raster::compose(grid, &opts);
        let image = ColorImage::from_rgba_premultiplied(size_px, &rgba);
        match &mut self.texture[slot] {
            Some(t) => t.set(image, TextureOptions::LINEAR),
            None => {
                let name = ["azimuth_map", "second_map"][slot];
                self.texture[slot] = Some(ctx.load_texture(name, image, TextureOptions::LINEAR))
            }
        }
        self.last_compose_ms = t0.elapsed().as_secs_f64() * 1000.0;
        log::debug!(
            "compose size={size_px:?} osm={:?} night={:?} landsea={} took {:.1} ms",
            key.osm,
            key.night_bucket,
            key.land_sea,
            self.last_compose_ms
        );
        self.compose_key[slot] = Some(key);
    }

    /// The second map of the split view: the layers of the azimuthal map on a
    /// Mercator map or a globe that can be dragged and zoomed. It is for
    /// looking only: no click here changes a station or opens a menu.
    fn alt_map_area(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        rect: Rect,
        mut readout: Rect,
        indicator: &mut slice::MapIndicator,
    ) {
        use layers::Alt;
        use std::f64::consts::{PI, TAU};
        if rect.size().min_elem() < 40. {
            return;
        }
        let response = ui.allocate_rect(rect, Sense::drag());
        let a = self.center;
        // At 1x, fit the Mercator world to the longer axis and the globe
        // to the diagonal so even the corners contain map data. Allow the
        // same zoom-out as before, down to half a globe across the short edge.
        let extent = rect.size().max_elem() as f64;
        let globe_radius = rect.size().length() as f64 / 2.;
        let min_globe_zoom = rect.size().min_elem() as f64 / (4. * globe_radius);
        let height_fraction = rect.height() as f64 / extent;

        // Drag pans the Mercator map and turns the globe; scroll or pinch zooms.
        let mut merc = self.alt_merc.unwrap_or((a.lon, 0.0, 1.0));
        let mut globe = self.alt_globe_view.unwrap_or((a, 1.0));
        let drag = response.drag_delta();
        let mut zoom = 1.0f64;
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll.abs() > 0.5 {
                zoom *= (scroll as f64 * 0.0025).exp();
            }
            if (pinch - 1.0).abs() > 1e-3 {
                zoom *= pinch as f64;
            }
        }
        if drag != Vec2::ZERO || zoom != 1.0 {
            self.alt_moved_at = Some(std::time::Instant::now());
        }
        if self.alt_globe {
            let r = globe_radius * globe.1;
            globe.0.lon = geo::normalize_lon(globe.0.lon - (drag.x as f64 / r).to_degrees());
            globe.0.lat = (globe.0.lat + (drag.y as f64 / r).to_degrees()).clamp(-90.0, 90.0);
            globe.1 = (globe.1 * zoom).clamp(min_globe_zoom, 2000.0);
        } else {
            let s = extent * merc.2 / TAU;
            merc.0 -= (drag.x as f64 / s).to_degrees();
            merc.1 += drag.y as f64 / s;
            let z1 = (merc.2 * zoom).clamp(1.0, 4096.0);
            if z1 != merc.2 {
                // The place under the pointer stays where it is.
                let p = response
                    .hover_pos()
                    .map_or(Vec2::ZERO, |p| p - rect.center());
                let s1 = extent * z1 / TAU;
                merc.0 += (p.x as f64 / s - p.x as f64 / s1).to_degrees();
                merc.1 -= p.y as f64 / s - p.y as f64 / s1;
                merc.2 = z1;
            }
            merc.0 = geo::normalize_lon(merc.0);
            // Never past the top or bottom of the world.
            let lim = PI * (1.0 - height_fraction / merc.2);
            merc.1 = merc.1.clamp(-lim, lim);
        }
        self.alt_merc = Some(merc);
        if self.alt_globe {
            self.alt_globe_view = Some(globe);
        }

        let alt = if self.alt_globe {
            Alt::Globe {
                center: globe.0,
                radius_px: globe_radius * globe.1,
            }
        } else {
            Alt::Mercator {
                lon0: merc.0,
                y0: merc.1,
                world_px: extent * merc.2,
            }
        };
        let view = MapView {
            proj: geo::AzEq::new(a),
            center_px: rect.center(),
            radius_px: extent as f32 / 2.,
            max_c: if self.alt_globe {
                std::f64::consts::FRAC_PI_2
            } else {
                f64::INFINITY
            },
            viewport: Some(rect),
            rim_label_offset: 0.0,
            top_az_deg: 0.0,
            alt: Some(alt),
        };

        let mut dpi = ctx.pixels_per_point();
        let mut limit = MAX_TEXTURE_PX;
        if self.alt_moved_at.is_some_and(|t| t.elapsed() < ZOOM_SETTLE) {
            ctx.request_repaint_after(ZOOM_SETTLE);
            dpi *= 0.5;
            limit /= 2;
        }
        let size_px = view.texture_size(dpi, limit);
        let scale = size_px[0].max(size_px[1]) as f64 / extent;
        self.update_raster(ctx, size_px, Some(alt.scaled(scale)));

        ui.painter_at(rect)
            .rect_filled(rect, 0.0, Color32::from_rgb(18, 20, 26));
        let painter = ui.painter_at(rect);
        if let Some(tex) = &self.texture[1] {
            painter.image(
                tex.id(),
                rect,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        if let Some(tex) = self.models2_layer_texture(ctx) {
            if let Some(g) = self.models2_map_layer() {
                g.draw_alt(&painter, &view, a, self.models2_layer_range(), tex);
            }
        }
        if !self.map_rasters.ray_field() {
            self.ray_maps.draw(ctx, &painter, &view, a, self.tx_is_a, true);
        }
        self.map_rasters.draw_fields(&painter, &view);
        self.map_rays.shade_globe(&painter, &view);
        if self.layers.country_outlines { self.outlines[1].paint(&painter, view); }

        let now = Utc::now();
        let year = Wmm::decimal_year(now);
        let style = &self.style;
        let subsolar = sun::subsolar_point(now);
        let frame = self.dipole_frame(year);
        let mut labels = Labeler::default();
        labels.reserve_stations(&view, self.center, self.slice_target);
        let range_deg = self.radius_deg;

        if self.layers.rings {
            layers::draw_distance_rings_alt(&painter, &view, style, &mut labels, range_deg);
        }
        // The edge of the azimuthal map.
        if range_deg < 179.9 {
            layers::draw_path(
                &painter,
                &view,
                &layers::small_circle(a, range_deg, 360),
                Stroke::new(1.5, Color32::from_gray(200)),
                1.0,
            );
        }
        if self.layers.hops {
            layers::draw_hop_rings_alt(&painter, &view, style, &mut labels, range_deg);
        }
        if let Some(paths) = self.spot_paths() {
            let bold = self.spot_bold(&painter, &view, &paths);
            crate::spots::draw(&painter, &view, &paths, bold);
        }
        if self.layers.latitude {
            layers::draw_latitude_lines(&painter, &view, style, &mut labels);
        }
        if self.layers.longitude {
            layers::draw_longitude_lines(&painter, &view, style, &mut labels);
        }
        if self.layers.maidenhead {
            layers::draw_maidenhead(&painter, &view, style, &mut labels);
        }
        if self.layers.geomagnetic {
            layers::draw_geomagnetic(&painter, &view, style, &frame, &mut labels);
        }
        if self.layers.mlt {
            layers::draw_mlt_grid(&painter, &view, style, &frame, subsolar, &mut labels);
        }
        if let Some(fields) = &self.fields {
            if self.layers.dip {
                layers::draw_contours(
                    &painter,
                    &view,
                    &fields.inclination,
                    |lvl| {
                        if lvl.abs() < 1e-9 {
                            style.dip_equator
                        } else {
                            style.dip
                        }
                    },
                    |lvl| {
                        if lvl.abs() < 1e-9 {
                            "dip equator".to_owned()
                        } else {
                            format!("I {lvl:+.0}°")
                        }
                    },
                    &style.small_font,
                    &mut labels,
                );
            }
            if self.layers.gyro {
                layers::draw_contours(
                    &painter,
                    &view,
                    &fields.gyro,
                    |_| style.gyro,
                    |lvl| format!("fH {lvl:.1} MHz"),
                    &style.small_font,
                    &mut labels,
                );
            }
        }
        if self.layers.ionosondes {
            if let Some(stations) = self.feeds.stations.data() {
                layers::draw_stations(&painter, &view, style, &stations, &mut labels);
            }
        }
        if self.layers.solar_zenith {
            layers::draw_solar_zenith(&painter, &view, style, subsolar, &mut labels);
        }
        if self.layers.alt_terminators {
            layers::draw_altitude_terminators(&painter, &view, style, subsolar, &mut labels);
        }
        if self.layers.day_night {
            layers::draw_terminator(&painter, &view, style, subsolar);
        }
        if self.layers.conjugate {
            let conj = self.conjugate_point(&frame);
            layers::draw_conjugate(&painter, &view, style, conj, &mut labels);
        }
        if self.layers.radials {
            layers::draw_radials_alt(&painter, &view, style, &mut labels, range_deg);
        }
        // Keep the great-circle guide below the rays and the station markers above them.
        let guide = (self.slice_target.is_some() && !self.coincident_stations())
            .then(|| self.slice_path());
        if let Some((az_path, max_km)) = guide {
            // The whole path of the slice, as the great circle it is.
            let n = ((max_km / 100.0).ceil() as usize).clamp(2, 400);
            let path: Vec<LatLon> = (0..=n)
                .map(|k| {
                    geo::destination(a, az_path, max_km * k as f64 / n as f64 / EARTH_RADIUS_KM)
                })
                .collect();
            let stroke = Stroke::new(2.5, Color32::from_rgba_unmultiplied(80, 220, 255, 230));
            indicator.guide(
                &painter,
                &view,
                response.hover_pos(),
                layers::path_shapes(&view, &path, stroke, 1.0),
            );
        }
        let ray_hovered = self.map_rays.draw(&painter, &view, &response);
        if self.layers.locations {
            let b_id = self.stations[1].as_ref().map(|p| p.location.as_str());
            let marks: Vec<(LatLon, &str)> = self
                .locations
                .items()
                .iter()
                .filter(|l| l.center != a && Some(l.id.as_str()) != b_id)
                .map(|l| (l.center, l.name.as_str()))
                .collect();
            layers::draw_saved_locations(&painter, &view, style, &marks, &mut labels);
        }
        if self.layers.search {
            if let Some(f) = &self.search_found {
                layers::draw_search_highlight(&painter, &view, style, f);
            }
        }
        // Station A.
        if let Some(c) = view.to_screen(a) {
            painter.circle_stroke(c, 4.0, Stroke::new(1.5, Color32::WHITE));
            painter.line_segment(
                [c - Vec2::new(8.0, 0.0), c + Vec2::new(8.0, 0.0)],
                Stroke::new(1.0, Color32::WHITE),
            );
            painter.line_segment(
                [c - Vec2::new(0.0, 8.0), c + Vec2::new(0.0, 8.0)],
                Stroke::new(1.0, Color32::WHITE),
            );
            let role = if self.tx_is_a { "TX" } else { "RX" };
            let text = match self.station_name(0) {
                Some(name) => format!("A · {role} · {name}"),
                None => format!("A · {role}"),
            };
            labels.near(
                &painter,
                c,
                &text,
                &style.small_font,
                Color32::from_rgb(255, 230, 150),
            );
        }
        if let Some((az_path, max_km)) = guide {
            let cyan = Color32::from_rgb(80, 220, 255);
            self.draw_station_b(&painter, &view, &mut labels, cyan);
            if self.slice_midpoints {
                let gold = Color32::from_rgb(255, 215, 120);
                let (len, p) = self.path_midpoints()[usize::from(self.slice_long_path)];
                if let Some(pp) = view.to_screen(p) {
                    let r = 7.0;
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            pp + Vec2::new(0.0, -r),
                            pp + Vec2::new(r, 0.0),
                            pp + Vec2::new(0.0, r),
                            pp + Vec2::new(-r, 0.0),
                        ],
                        Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                        Stroke::new(2.0, gold),
                    ));
                    layers::label(
                        &painter,
                        pp + Vec2::new(11.0, 0.0),
                        Align2::LEFT_CENTER,
                        &format!(
                            "{} path midpoint, {:.0} km",
                            if self.slice_long_path {
                                "long"
                            } else {
                                "short"
                            },
                            len / 2.0
                        ),
                        &style.small_font,
                        gold,
                    );
                }
            }
            // Where the pointer in the slice panel sits along the path.
            if let Some(s) = self.slice_hover_km.filter(|s| (0.0..=max_km).contains(s)) {
                let p = geo::destination(a, az_path, s / EARTH_RADIUS_KM);
                if let Some(pp) = view.to_screen(p) {
                    painter.circle_filled(pp, 5.0, cyan);
                    painter.circle_stroke(pp, 5.0, Stroke::new(1.0, Color32::BLACK));
                }
            }
        }

        if let Some(h) = self.models2_hist_layer() {
            h.draw(&painter, &view, style);
        }
        // The edge of the picture.
        let edge = Stroke::new(1.5, Color32::from_gray(200));
        match alt {
            Alt::Globe { radius_px, .. } => {
                painter.circle_stroke(rect.center(), radius_px as f32, edge);
            }
            Alt::Mercator { .. } => {
                painter.rect_stroke(rect.shrink(0.75), 0.0, edge, egui::StrokeKind::Inside);
            }
        }

        self.map_rays.globe_toggle(ui, alt, &mut readout);
        let painter = ui.painter_at(rect);
        if !self.map_rasters.ray_field() {
            self.ray_maps.legend(&painter, readout, style, a, self.tx_is_a);
        }
        if let Some(p) = response
            .hover_pos()
            .and_then(|p| view.unproject(p))
        {
            if !ray_hovered {
                self.map_rasters.hover(&response, 1, p);
                if !self.map_rasters.ray_field() || self.map_rasters.ray_value() {
                    self.ray_maps.hover(&response, p, a, self.tx_is_a);
                }
                self.hist_tooltip(&response, p);
                if let Some(pos) = response.hover_pos() {
                    self.spot_tooltip(&response, &view, pos);
                }
            }
            let d_km = angular_distance(a, p) * EARTH_RADIUS_KM;
            let az = bearing(a, p);
            layers::label(
                &painter,
                Pos2::new(rect.left() + 10.0, readout.bottom() - 8.0),
                Align2::LEFT_BOTTOM,
                &format!(
                    "{}°, {}°   {}   az {:.1}° (LP {:.1}°)   {:.0} km (LP {:.0} km)",
                    layers::fmt_deg(p.lat),
                    layers::fmt_deg(p.lon),
                    geo::maidenhead::encode(p, 6),
                    az,
                    (az + 180.0).rem_euclid(360.0),
                    d_km,
                    TAU * EARTH_RADIUS_KM - d_km
                ),
                &self.style.label_font,
                Color32::WHITE,
            );
        }
        if self.layers.osm {
            layers::label(
                &painter,
                Pos2::new(rect.right() - 8.0, readout.bottom() - 8.0),
                Align2::RIGHT_BOTTOM,
                "© OpenStreetMap contributors",
                &self.style.small_font,
                Color32::from_gray(220),
            );
        }

        // Mercator or globe: two buttons centred above the map.
        let gap = 4.;
        let font = egui::TextStyle::Button.resolve(ui.style());
        let button_width = |label: &str| {
            painter.layout_no_wrap(tr(label).to_owned(), font.clone(), Color32::WHITE).size().x.ceil() + 22.
        };
        let limit = ((rect.width() - 72.) / 2.).max(30.);
        let w0 = button_width("Mercator").min(limit);
        let w1 = button_width("Globe").min(limit);
        let x = rect.center().x - (w0 + gap + w1) / 2.0;
        let at = |x: f32, w: f32| {
            Rect::from_min_size(Pos2::new(x, rect.top() + 8.0), Vec2::new(w, 24.0))
        };
        if ui
            .put(at(x, w0), egui::Button::new(tr("Mercator")).truncate().selected(!self.alt_globe))
            .clicked()
            && self.alt_globe
        {
            // The same place at the same scale on the other projection.
            let (c, z) = globe;
            let scale = z * TAU * globe_radius * c.lat.to_radians().cos() / extent;
            self.alt_merc = Some(Self::merc_view(c, scale, height_fraction));
            self.alt_globe = false;
            self.alt_moved_at = Some(std::time::Instant::now());
        }
        if ui
            .put(
                at(x + w0 + gap, w1),
                egui::Button::new(tr("Globe")).truncate().selected(self.alt_globe),
            )
            .clicked()
            && !self.alt_globe
        {
            let lat = merc.1.sinh().atan();
            let scale = if self.alt_globe_view.is_none() && merc.2 == 1. {
                1.
            } else {
                merc.2 * extent / (TAU * globe_radius * lat.cos().max(1e-3))
            };
            self.alt_globe_view = Some((
                LatLon::new(lat.to_degrees(), merc.0),
                scale.clamp(min_globe_zoom, 2000.),
            ));
            self.alt_globe = true;
            self.alt_moved_at = Some(std::time::Instant::now());
        }
        // Go to station A, station B or the middle of the path between them.
        let b = self.slice_target;
        let mut places: Vec<(&str, LatLon, &str)> = vec![("Go to A", a, "Centre this map on station A")];
        if let Some(b) = b {
            places.push(("Go to B", b, "Centre this map on station B"));
            let mid = geo::destination(a, bearing(a, b), angular_distance(a, b) / 2.0);
            places.push(("Midpoint", mid, "Centre this map on the middle of the short path from A to B"));
        }
        let count = places.len() as f32;
        let bw = places.iter().map(|(label, _, _)| button_width(label)).fold(78., f32::max)
            .min((rect.width() / count - 8.).max(30.));
        let total = count * (bw + gap) - gap;
        let mut x = rect.center().x - total / 2.0;
        for (label, p, tip) in places {
            let r = Rect::from_min_size(Pos2::new(x, rect.top() + 36.0), Vec2::new(bw, 22.0));
            if ui.put(r, egui::Button::new(tr(label)).small().truncate()).on_hover_text(tr(tip)).clicked() {
                let zoom = self.alt_merc.map_or(1.0, |m| m.2).max(4.0);
                self.alt_merc = Some(Self::merc_view(p, zoom, height_fraction));
                let gz = self.alt_globe_view.map_or(1.0, |g| g.1);
                self.alt_globe_view = Some((p, gz));
                self.alt_moved_at = Some(std::time::Instant::now());
            }
            x += bw + 4.0;
        }
    }

    /// The Mercator view centred on `p` at `zoom` (1 fits the longer edge):
    /// longitude and Mercator ordinate of the middle, and the zoom, kept
    /// within the world.
    fn merc_view(p: LatLon, zoom: f64, height_fraction: f64) -> (f64, f64, f64) {
        let zoom = zoom.clamp(1.0, 4096.0);
        let lim = std::f64::consts::PI * (1.0 - height_fraction / zoom);
        let y = p.lat.clamp(-85.0511, 85.0511).to_radians().tan().asinh();
        (geo::normalize_lon(p.lon), y.clamp(-lim, lim), zoom)
    }

    /// A tab at the foot of each view, to drag it to another view's place.
    fn view_tabs(&mut self, ctx: &egui::Context, full: Rect, shown: &[ViewKind]) {
        if shown.len() < 2 {
            return;
        }
        let w = full.width() / shown.len() as f32;
        let column_at = |x: f32| (((x - full.left()) / w).floor().max(0.0) as usize).min(shown.len() - 1);
        let mut drop = None;
        for (k, kind) in shown.iter().enumerate() {
            let title = tr(match kind {
                ViewKind::Location => "Location view",
                ViewKind::Azimuth => "Azimuth view",
                ViewKind::Interactive => "Interactive view",
            });
            let caption = format!(":: {title}");
            let font = egui::FontId::proportional(crate::MIN_FONT_PT);
            let width = ctx.fonts_mut(|f| f.layout_no_wrap(caption.clone(), font.clone(), Color32::WHITE).size().x);
            let size = Vec2::new((width + 18.).max(132.).min(w), VIEW_TAB_HEIGHT);
            let home = Pos2::new(full.left() + w * (k as f32 + 0.5) - size.x / 2.0, full.bottom() - size.y - VIEW_TAB_MARGIN);
            let id = egui::Id::unique(("view_tab", kind.label()));
            let area = egui::Area::new(id)
                .order(egui::Order::Foreground)
                .fixed_pos(home)
                .show(ctx, |ui| {
                    let (rect, r) = ui.allocate_exact_size(size, Sense::drag());
                    let r = r
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(tr("Drag onto another view to change the order"));
                    // While dragged the tab follows the pointer.
                    let at = match (r.dragged(), ui.ctx().pointer_interact_pos()) {
                        (true, Some(p)) => Rect::from_center_size(Pos2::new(p.x, rect.center().y), size),
                        _ => rect,
                    };
                    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, id));
                    let fill = if r.dragged() {
                        Color32::from_rgb(0, 92, 128)
                    } else if r.hovered() {
                        Color32::from_gray(70)
                    } else {
                        Color32::from_black_alpha(170)
                    };
                    painter.rect_filled(at, 4.0, fill);
                    painter.text(
                        at.center(),
                        Align2::CENTER_CENTER,
                        caption,
                        font,
                        Color32::from_gray(225),
                    );
                    if r.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                            // The column it would land in.
                            let c = column_at(p.x);
                            let target = Rect::from_min_size(
                                Pos2::new(full.left() + w * c as f32, full.top()),
                                Vec2::new(w, full.height()),
                            );
                            painter.rect_stroke(
                                target.shrink(2.0),
                                4.0,
                                egui::Stroke::new(2.0, Color32::from_rgb(0, 160, 220)),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                    if r.drag_stopped() {
                        if let Some(p) = ui.ctx().pointer_interact_pos() {
                            drop = Some((*kind, shown[column_at(p.x)]));
                        }
                    }
                });
            let _ = area;
        }
        // The dragged view takes the place of the one it was dropped on;
        // those between move along.
        if let Some((moved, onto)) = drop.filter(|(a, b)| a != b) {
            let to = self.view_order.iter().position(|v| *v == onto);
            let from = self.view_order.iter().position(|v| *v == moved);
            if let (Some(from), Some(to)) = (from, to) {
                let mut order = self.view_order.to_vec();
                let v = order.remove(from);
                order.insert(to, v);
                self.view_order.copy_from_slice(&order);
            }
        }
    }

    fn map_area(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        indicator: &mut slice::MapIndicator,
    ) {
        // The views that are on share the width equally, in their order.
        let full = ui.available_rect_before_wrap();
        let shown: Vec<ViewKind> = self
            .view_order
            .into_iter()
            .filter(|&kind| self.expanded.is_none_or(|pane| pane == Expanded::Map(kind)))
            .filter(|&kind| self.docked(Expanded::Map(kind)))
            .collect();
        if shown.is_empty() {
            ui.centered_and_justified(|ui| {
                if ui.button(tr("Return all views to this window")).clicked() {
                    self.view_windows.restore_all();
                    ui.ctx().request_repaint();
                }
            });
            return;
        }
        let column = |kind: ViewKind| {
            let k = shown.iter().position(|v| *v == kind)?;
            let w = full.width() / shown.len() as f32;
            Some(Rect::from_min_size(
                Pos2::new(full.left() + w * k as f32, full.top()),
                Vec2::new(w, full.height()),
            ))
        };
        self.view_tabs(ctx, full, &shown);
        for &kind in &shown {
            let col = column(kind).unwrap();
            let readout = map_readout_rect(col, shown.len());
            self.map_view(ui, kind, col, readout, indicator);
        }
    }

    fn map_view(
        &mut self,
        ui: &mut egui::Ui,
        kind: ViewKind,
        col: Rect,
        readout: Rect,
        indicator: &mut slice::MapIndicator,
    ) {
        let ctx = &ui.ctx().clone();
        ui.scope_builder(egui::UiBuilder::new().id_salt(kind.label()).max_rect(col), |ui| {
            ui.shrink_clip_rect(col);
            match kind {
                ViewKind::Azimuth => self.azimuth_area(ctx, ui, indicator, col, readout),
                ViewKind::Interactive => self.alt_map_area(ctx, ui, col, readout, indicator),
                ViewKind::Location => self.location_view_area(ui, col),
            }
            self.view_windows.expand_pane(ui, &mut self.expanded, Expanded::Map(kind), Some(col.left_top() + Vec2::splat(7.)));
        });
    }

    fn azimuth_area(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        indicator: &mut slice::MapIndicator,
        avail: Rect,
        readout: Rect,
    ) {
        let side = avail.width().min(avail.height());
        if side < 80.0 {
            return;
        }
        log::trace!("frame: avail={:?} side={side}", avail.size());
        let map_rect = Rect::from_center_size(avail.center(), Vec2::splat(side));
        let response = ui.allocate_rect(avail, Sense::click());
        self.refresh_terrain_result();
        let ring_on = (self.layers.horizon || self.layers.terrain) && self.terrain_result.is_some();
        let ring_band = if ring_on {
            layers::HORIZON_RING_GAP + layers::HORIZON_RING_HEIGHT + 4.0
        } else {
            0.0
        };
        let radius_px = side / 2.0 - DISC_MARGIN - ring_band;
        if radius_px < 40.0 {
            return;
        }
        let center_px = map_rect.center();

        let make_view = move |center: LatLon, radius_deg: f64, top_az_deg: f64| MapView {
            proj: geo::AzEq::new(center),
            center_px,
            radius_px,
            max_c: radius_deg.to_radians(),
            viewport: None,
            rim_label_offset: 11.0 + ring_band,
            top_az_deg,
            alt: None,
        };
        let view = make_view(self.center, self.radius_deg, self.top_az_deg);

        // The azimuth numbers around the rim: a click turns that bearing to the top.
        let rim_labels = if self.layers.radials {
            layers::radial_labels(&view)
        } else {
            Vec::new()
        };
        let rim_hit = |pos: Pos2| {
            rim_labels
                .iter()
                .find(|(_, lp)| (*lp - pos).length() <= 12.0)
                .map(|(az, _)| *az)
        };
        if let Some(az) = map_hover(&response).and_then(rim_hit) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            response.clone().on_hover_text(if az == 0.0 {
                "Click for north up".to_owned()
            } else {
                crate::i18n::msg("Click to turn {0}° to the top", &[&format_args!("{:.0}", az)])
            });
        }
        // A saved-location marker under a screen position.
        let marker_hit = |pos: Pos2, app: &Self| -> Option<String> {
            if !app.layers.locations {
                return None;
            }
            app.locations
                .items()
                .iter()
                .filter(|l| l.center != app.center)
                .filter_map(|l| {
                    let d = (view.to_screen(l.center)? - pos).length();
                    (d <= 8.0).then_some((d, l.id.clone()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|x| x.1)
        };

        // Click: an azimuth number rotates the map and a saved location
        // becomes station B. Anywhere else a click changes nothing: the
        // right-click menu sets a station at a point.
        // A click that only dismisses the right-click menu does none of these.
        if response.clicked() && !response.context_menu_opened() {
            if let Some(pos) = response.interact_pointer_pos() {
                if let Some(az) = rim_hit(pos) {
                    self.top_az_deg = az;
                } else if let Some(id) = marker_hit(pos, self) {
                    self.use_station(1, id, None);
                }
            }
        }
        // Right click: a menu for the point under the pointer.
        if response.secondary_clicked() {
            self.map_menu = response
                .interact_pointer_pos()
                .and_then(|p| view.unproject(p));
            self.map_menu_name.clear();
            self.map_menu_at = Some(std::time::Instant::now());
            self.map_menu_spot = response.interact_pointer_pos().and_then(|pos| {
                let paths = self.spot_paths()?;
                crate::spots::pick_path(&view, &paths, pos).map(|k| paths[k].clone())
            });
        }
        let mut menu_action = None;
        if let Some(p) = self.map_menu {
            let name = &mut self.map_menu_name;
            let spot = self.map_menu_spot.clone();
            // The click that opened the menu chooses nothing in it.
            let armed = self
                .map_menu_at
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(350));
            // Stay open while the name is typed: only a click outside closes it.
            egui::Popup::context_menu(&response)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(230.0);
                    ui.small(format!(
                        "{}°, {}°   {}",
                        layers::fmt_deg(round6(p.lat)),
                        layers::fmt_deg(round6(p.lon)),
                        geo::maidenhead::encode(p, 6)
                    ));
                    if let Some(s) = &spot {
                        ui.separator();
                        ui.label(crate::spots::path_line(s, Utc::now().timestamp()));
                        if ui
                            .button(crate::i18n::msg("Load {0} as station A, {1} as B", &[&s.tx, &s.rx]))
                            .on_hover_text(tr("A transmits to B. Use the report’s frequency and any reported transmit power for homing."))
                            .clicked()
                            && armed
                        {
                            menu_action = Some(MapMenuAction::Stations { spot: s.clone(), tx_is_a: true });
                            ui.close();
                        }
                        if ui
                            .button(crate::i18n::msg("Load {0} as station A, {1} as B", &[&s.rx, &s.tx]))
                            .on_hover_text(tr("B transmits to A. Use the report’s frequency and any reported transmit power for homing."))
                            .clicked()
                            && armed
                        {
                            menu_action = Some(MapMenuAction::Stations { spot: s.clone(), tx_is_a: false });
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label(tr("Add this point to the library"));
                    let resp = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text(tr("location name"))
                            .desired_width(210.0),
                    );
                    let ok = !name.trim().is_empty();
                    let submit =
                        ok && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(ok, egui::Button::new(tr("Add location")))
                            .clicked()
                            || submit
                        {
                            menu_action =
                                Some(MapMenuAction::AddToLibrary(name.trim().to_owned(), p));
                            ui.close();
                        }
                        if ui
                            .button(tr("Open in Library…"))
                            .on_hover_text(
                                tr("Fill in the Library's new-location form with this point"),
                            )
                            .clicked()
                        {
                            menu_action = Some(MapMenuAction::EditInLibrary(p));
                            ui.close();
                        }
                    });
                    ui.separator();
                    if ui
                        .button(tr("Set as station A"))
                        .on_hover_text(tr("Centre the map on this point"))
                        .clicked()
                    {
                        menu_action = Some(MapMenuAction::Centre(p));
                        ui.close();
                    }
                    if ui.button(tr("Set as station B")).clicked() {
                        menu_action = Some(MapMenuAction::StationB(p));
                        ui.close();
                    }
                });
            // Dismissed without choosing anything: the point and its pin go.
            if !response.context_menu_opened() {
                self.map_menu = None;
                self.map_menu_spot = None;
            }
        }
        match menu_action {
            Some(MapMenuAction::AddToLibrary(name, p)) => {
                let p = LatLon::new(round6(p.lat), round6(p.lon));
                self.location_notice = Some(match self.locations.create(&name, p, 0.0) {
                    Ok(i) => {
                        // Its terrain and the elevation around it are
                        // downloaded straight away.
                        let id = self.locations.items()[i].id.clone();
                        self.request_terrain(&id);
                        library::fetch_dem(&self.locations, &self.dem_fetch, p, &self.ctx);
                        format!("Added {} to the library.", self.locations.items()[i].name)
                    }
                    Err(e) => format!("Could not add {name}: {e}"),
                });
                self.map_menu = None;
            }
            Some(MapMenuAction::EditInLibrary(p)) => {
                self.library
                    .open_new_at(LatLon::new(round6(p.lat), round6(p.lon)));
                self.map_menu = None;
            }
            Some(MapMenuAction::StationB(p)) => {
                self.set_station_b_point(p);
                self.map_menu = None;
            }
            Some(MapMenuAction::Stations { spot, tx_is_a }) => {
                self.load_spot(spot, tx_is_a);
                self.map_menu = None;
            }
            Some(MapMenuAction::Centre(p)) => {
                self.set_station_a_point(p);
                self.map_menu = None;
            }
            None => {}
        }
        let view = make_view(self.center, self.radius_deg, self.top_az_deg);

        // Zoom input (no panning by design). Scroll is accumulated through a
        // dead zone so pointer-motion scroll noise does not re-render the map.
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let now = std::time::Instant::now();
            if scroll != 0.0 {
                if self
                    .last_scroll_at
                    .is_some_and(|t| now.duration_since(t) > Duration::from_millis(250))
                {
                    self.scroll_accum = 0.0;
                }
                self.scroll_accum += scroll;
                self.last_scroll_at = Some(now);
                if self.scroll_accum.abs() >= SCROLL_DEAD_ZONE {
                    self.zoom_by((-self.scroll_accum as f64 * 0.0025).exp());
                    self.scroll_accum = 0.0;
                }
            }
            if (pinch - 1.0).abs() > 1e-3 {
                self.zoom_by(1.0 / pinch as f64);
            }
        }

        let ppp = ctx.pixels_per_point();
        let full_px = ((radius_px * 2.0 * ppp).round() as usize).clamp(64, MAX_TEXTURE_PX);
        let size_px = if self.zooming() {
            ctx.request_repaint_after(ZOOM_SETTLE);
            (full_px / 2).max(64)
        } else {
            full_px
        };
        self.update_raster(ctx, [size_px; 2], None);

        let now = Utc::now();
        let year = Wmm::decimal_year(now);
        if self.layers.dip || self.layers.gyro {
            self.ensure_fields(year);
        }

        let painter = ui.painter_at(avail);
        painter.rect_filled(avail, 0.0, Color32::from_rgb(18, 20, 26));
        let disc = Rect::from_center_size(center_px, Vec2::splat(radius_px * 2.0));
        if let Some(tex) = &self.texture[0] {
            painter.image(
                tex.id(),
                disc,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        if let Some(tex) = self.models2_layer_texture(ctx) {
            if let Some(g) = self.models2_map_layer() {
                g.draw(&painter, &view, self.models2_layer_range(), tex);
            }
        }
        if !self.map_rasters.ray_field() {
            self.ray_maps.draw(ctx, &painter, &view, self.center, self.tx_is_a, false);
        }
        self.map_rasters.draw_fields(&ui.painter_at(disc), &view);
        if self.layers.country_outlines { self.outlines[0].paint(&painter, view); }
        let style = &self.style;
        let subsolar = sun::subsolar_point(now);
        let frame = self.dipole_frame(year);
        let mut labels = Labeler::default();
        labels.reserve_stations(&view, self.center, self.slice_target);

        if self.layers.rings {
            layers::draw_distance_rings(&painter, &view, style, &mut labels);
        } else {
            painter.circle_stroke(
                center_px,
                radius_px,
                Stroke::new(1.5, Color32::from_gray(200)),
            );
        }
        if self.layers.hops {
            let gate = if self.layers.hops_terrain {
                self.terrain_result.as_deref()
            } else {
                None
            };
            layers::draw_hop_rings(&painter, &view, style, &mut labels, gate);
        }
        if let Some(paths) = self.spot_paths() {
            let bold = self.spot_bold(&painter, &view, &paths);
            crate::spots::draw(&painter, &view, &paths, bold);
        }
        if self.layers.latitude {
            layers::draw_latitude_lines(&painter, &view, style, &mut labels);
        }
        if self.layers.longitude {
            layers::draw_longitude_lines(&painter, &view, style, &mut labels);
        }
        if self.layers.maidenhead {
            layers::draw_maidenhead(&painter, &view, style, &mut labels);
        }
        if self.layers.geomagnetic {
            layers::draw_geomagnetic(&painter, &view, style, &frame, &mut labels);
        }
        if self.layers.mlt {
            layers::draw_mlt_grid(&painter, &view, style, &frame, subsolar, &mut labels);
        }
        if let Some(fields) = &self.fields {
            if self.layers.dip {
                layers::draw_contours(
                    &painter,
                    &view,
                    &fields.inclination,
                    |lvl| {
                        if lvl.abs() < 1e-9 {
                            style.dip_equator
                        } else {
                            style.dip
                        }
                    },
                    |lvl| {
                        if lvl.abs() < 1e-9 {
                            "dip equator".to_owned()
                        } else {
                            format!("I {lvl:+.0}°")
                        }
                    },
                    &style.small_font,
                    &mut labels,
                );
            }
            if self.layers.gyro {
                layers::draw_contours(
                    &painter,
                    &view,
                    &fields.gyro,
                    |_| style.gyro,
                    |lvl| format!("fH {lvl:.1} MHz"),
                    &style.small_font,
                    &mut labels,
                );
            }
        }
        if self.layers.ionosondes {
            if let Some(stations) = self.feeds.stations.data() {
                layers::draw_stations(&painter, &view, style, &stations, &mut labels);
            }
        }
        if self.layers.solar_zenith {
            layers::draw_solar_zenith(&painter, &view, style, subsolar, &mut labels);
        }
        if self.layers.alt_terminators {
            layers::draw_altitude_terminators(&painter, &view, style, subsolar, &mut labels);
        }
        if self.layers.day_night {
            layers::draw_terminator(&painter, &view, style, subsolar);
        }
        if self.layers.conjugate {
            let conj = self.conjugate_point(&frame);
            layers::draw_conjugate(&painter, &view, style, conj, &mut labels);
        }
        if let Some(t) = &self.terrain_result {
            if self.layers.takeoff {
                layers::draw_takeoff_ring(
                    &painter,
                    center_px,
                    radius_px,
                    t,
                    self.takeoff_min_deg,
                    self.top_az_deg,
                );
            }
            if ring_on {
                let scale = self.ring_scale(t);
                layers::draw_horizon_ring(
                    &painter,
                    center_px,
                    radius_px,
                    t,
                    &scale,
                    style,
                    self.layers.terrain,
                    self.layers.horizon,
                    self.top_az_deg,
                );
            }
        }
        if self.layers.radials {
            layers::draw_radials(&painter, &view, style, &mut labels, self.layers.hops);
        }
        // Keep the great-circle guide below the rays and the station markers above them.
        let guide = (self.slice_target.is_some() && !self.coincident_stations())
            .then(|| self.slice_path());
        if let Some((az_path, _)) = guide {
            let cyan = Color32::from_rgb(80, 220, 255);
            let rim = center_px + view.dir(az_path) * radius_px;
            let target_px = self.slice_target.and_then(|t| view.to_screen(t));
            // Short path with a target ends at the target; the long path's first leg always reaches the rim.
            let end = if self.slice_long_path {
                rim
            } else {
                target_px.unwrap_or(rim)
            };
            let stroke = Stroke::new(2.5, Color32::from_rgba_unmultiplied(80, 220, 255, 230));
            indicator.guide(
                &painter,
                &view,
                map_hover(&response),
                [egui::Shape::line_segment([center_px, end], stroke)],
            );
            let kind = if self.slice_long_path {
                "long path"
            } else {
                "slice"
            };
            labels.near(
                &painter,
                center_px + (end - center_px) * 0.5,
                &format!("{kind} {az_path:.2}°"),
                &style.small_font,
                cyan,
            );
            if self.slice_long_path {
                // Past the antipode the path comes back in along the short-path radial.
                let far_rim = center_px + view.dir(self.slice_az_deg) * radius_px;
                let end = target_px.unwrap_or(far_rim);
                let dashes = egui::Shape::dashed_line(
                    &[far_rim, end],
                    Stroke::new(2.0, Color32::from_rgba_unmultiplied(80, 220, 255, 200)),
                    6.0,
                    4.0,
                );
                indicator.guide(&painter, &view, map_hover(&response), dashes);
            }
        }
        let ray_hovered = self.map_rays.draw(&ui.painter_at(disc), &view, &response);
        if self.layers.locations {
            let b_id = self.stations[1].as_ref().map(|p| p.location.as_str());
            let marks: Vec<(LatLon, &str)> = self
                .locations
                .items()
                .iter()
                .filter(|l| l.center != self.center && Some(l.id.as_str()) != b_id)
                .map(|l| (l.center, l.name.as_str()))
                .collect();
            layers::draw_saved_locations(&painter, &view, style, &marks, &mut labels);
        }
        if self.layers.search {
            if let Some(f) = &self.search_found {
                layers::draw_search_highlight(&painter, &view, style, f);
            }
        }
        // Pin at the point the right-click menu is open for.
        if let Some(p) = self.map_menu.filter(|_| self.map_menu_spot.is_none()) {
            layers::draw_pin(&painter, &view, p);
        }
        // Station A sits at the centre; name it (and its placement) there.
        if let Some(name) = self.station_name(0) {
            let role = if self.tx_is_a { "TX" } else { "RX" };
            let mut text = format!("A · {role} · {name}");
            if let Some(p) = self.station_placement(0) {
                text.push_str(&format!(
                    " · {}",
                    library::placement_label(&p, &self.antennas)
                ));
            }
            labels.near(
                &painter,
                center_px,
                &text,
                &style.small_font,
                Color32::from_rgb(255, 230, 150),
            );
        }
        if let Some((az_path, max_km)) = guide {
            let cyan = Color32::from_rgb(80, 220, 255);
            self.draw_station_b(&painter, &view, &mut labels, cyan);
            if self.slice_midpoints {
                // The midpoint of the selected path only.
                let gold = Color32::from_rgb(255, 215, 120);
                let (len, p) = self.path_midpoints()[usize::from(self.slice_long_path)];
                if let Some(pp) = view.to_screen(p) {
                    let r = 7.0;
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            pp + Vec2::new(0.0, -r),
                            pp + Vec2::new(r, 0.0),
                            pp + Vec2::new(0.0, r),
                            pp + Vec2::new(-r, 0.0),
                        ],
                        Color32::from_rgba_unmultiplied(0, 0, 0, 120),
                        Stroke::new(2.0, gold),
                    ));
                    layers::label(
                        &painter,
                        pp + Vec2::new(11.0, 0.0),
                        Align2::LEFT_CENTER,
                        &format!(
                            "{} path midpoint, {:.0} km",
                            if self.slice_long_path {
                                "long"
                            } else {
                                "short"
                            },
                            len / 2.0
                        ),
                        &style.small_font,
                        gold,
                    );
                }
            }
            // Where the pointer in the slice panel sits along the path.
            if let Some(s) = self.slice_hover_km.filter(|s| (0.0..=max_km).contains(s)) {
                let p = geo::destination(self.center, az_path, s / EARTH_RADIUS_KM);
                if let Some(pp) = view.to_screen(p) {
                    painter.circle_filled(pp, 5.0, cyan);
                    painter.circle_stroke(pp, 5.0, Stroke::new(1.0, Color32::BLACK));
                    painter.circle_stroke(
                        pp,
                        9.0,
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 220, 255, 160)),
                    );
                    layers::label(
                        &painter,
                        pp + Vec2::new(12.0, 0.0),
                        Align2::LEFT_CENTER,
                        &format!("{s:.0} km"),
                        &style.small_font,
                        cyan,
                    );
                }
            }
        }

        // Live layers that are on but still without data.
        let mut y = avail.top() + 8.0;
        for line in self.feed_notices() {
            layers::label(
                &painter,
                Pos2::new(avail.right() - 10.0, y),
                Align2::RIGHT_TOP,
                &line,
                &style.small_font,
                Color32::from_rgb(255, 200, 120),
            );
            y += 16.0;
        }

        // Hovering the horizon ring: angular elevation at that azimuth.
        if ring_on && !ray_hovered {
            if let (Some(pos), Some(t)) = (map_hover(&response), &self.terrain_result) {
                let g = layers::RingGeometry::new(radius_px, t);
                let v = pos - center_px;
                let r = v.length();
                if r >= radius_px && r <= g.outer_radius() {
                    let az = view.az_of(v);
                    let i = TerrainResult::az_index(az);
                    let angle = t.horizon_angle_deg[i];
                    let dir = layers::RingGeometry::dir_of_deg(
                        i as f64 * terrain::AZ_STEP_DEG,
                        self.top_az_deg,
                    );
                    let on_profile = center_px + dir * g.radius_of(angle);
                    painter.circle_stroke(on_profile, 5.0, Stroke::new(1.5, Color32::WHITE));
                    painter.line_segment(
                        [center_px + dir * g.r0, center_px + dir * g.outer_radius()],
                        Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                    );
                    let text = format!(
                        "az {:.2}°   horizon {:+.2}°   {:.0} m ASL at {:.1} km",
                        i as f64 * terrain::AZ_STEP_DEG,
                        angle,
                        t.horizon_elev_m[i],
                        t.horizon_dist_km[i]
                    );
                    let galley = painter.layout_no_wrap(
                        text.clone(),
                        style.label_font.clone(),
                        Color32::WHITE,
                    );
                    let size = galley.size() + Vec2::new(12.0, 8.0);
                    let mut anchor = pos + Vec2::new(14.0, -size.y - 6.0);
                    anchor.x = anchor
                        .x
                        .min(avail.right() - size.x - 4.0)
                        .max(avail.left() + 4.0);
                    anchor.y = anchor.y.max(avail.top() + 4.0);
                    let rect = Rect::from_min_size(anchor, size);
                    painter.rect_filled(
                        rect,
                        4.0,
                        Color32::from_rgba_unmultiplied(20, 22, 30, 230),
                    );
                    painter.rect_stroke(
                        rect,
                        4.0,
                        Stroke::new(1.0, Color32::from_gray(120)),
                        egui::StrokeKind::Outside,
                    );
                    painter.galley(rect.min + Vec2::new(6.0, 4.0), galley, Color32::WHITE);
                }
            }
        }

        if !self.map_rasters.ray_field() {
            self.ray_maps.legend(&painter, readout, style, self.center, self.tx_is_a);
        }
        if let Some(g) = self.models2_map_layer() {
            g.draw_legend(&painter, readout, style);
        }
        if let Some(h) = self.models2_hist_layer() {
            h.draw(&ui.painter_at(disc), &view, style);
            h.draw_legend(&painter, readout, style);
        }

        // Cursor readout.
        if let Some(pos) = map_hover(&response) {
            if let Some(p) = view.unproject(pos) {
                if !ray_hovered {
                    self.map_rasters.hover(&response, 0, p);
                    if !self.map_rasters.ray_field() || self.map_rasters.ray_value() {
                        self.ray_maps.hover(&response, p, self.center, self.tx_is_a);
                    }
                    self.hist_tooltip(&response, p);
                    self.spot_tooltip(&response, &view, pos);
                }
                let d_km = angular_distance(self.center, p) * EARTH_RADIUS_KM;
                let az = bearing(self.center, p);
                let lp = (az + 180.0).rem_euclid(360.0);
                let text = format!(
                    "{}°, {}°   {}   az {:.1}° (LP {:.1}°)   {:.0} km (LP {:.0} km)",
                    layers::fmt_deg(p.lat),
                    layers::fmt_deg(p.lon),
                    geo::maidenhead::encode(p, 6),
                    az,
                    lp,
                    d_km,
                    2.0 * std::f64::consts::PI * EARTH_RADIUS_KM - d_km
                );
                layers::label(
                    &painter,
                    Pos2::new(readout.left() + 10.0, readout.bottom() - 8.0),
                    Align2::LEFT_BOTTOM,
                    &text,
                    &style.label_font,
                    Color32::WHITE,
                );
            }
        }

        if self.layers.osm {
            layers::label(
                &painter,
                Pos2::new(readout.right() - 8.0, readout.bottom() - 8.0),
                Align2::RIGHT_BOTTOM,
                "© OpenStreetMap contributors",
                &style.small_font,
                Color32::from_gray(220),
            );
        }
    }

    /// The location view: station A's or B's surroundings in 2-D or 3-D.
    fn location_view_area(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let have_b = self.stations[1].is_some() || self.slice_target.is_some();
        if !have_b {
            self.location_view_slot = 0;
        }
        let slot = self.location_view_slot.min(1);
        let target = match &self.stations[slot] {
            Some(pick) => library::StationTarget::Saved(pick.location.clone()),
            None => {
                let p = if slot == 0 {
                    self.center
                } else {
                    match self.slice_target {
                        Some(t) => t,
                        None => return,
                    }
                };
                // The terrain downloaded for the point, if any.
                let terrain = if slot == 0 {
                    self.terrain_result.clone()
                } else {
                    self.terrain_staged
                        .get(self.adhoc_keys[1])
                        .filter(|t| t.center == p)
                        .cloned()
                };
                library::StationTarget::Point(p, terrain)
            }
        };
        ui.painter().rect_filled(rect, 0.0, Color32::from_gray(24));
        let ctx = library::ViewCtx {
            locations: &self.locations,
            antennas: &self.antennas,
            tiles: &self.tiles,
            dem: &self.dem_fetch,
        };
        self.library
            .station_view(ui, rect, &mut self.map_rays, &ctx, &target, &mut self.location_view_slot, have_b);
    }
}

impl TrayzersApp {
    fn charts_panel(&mut self, ui: &mut egui::Ui) {
        self.sync_feeds();
        let now = Utc::now().timestamp();
        // Header: title, window, status, close.
        ui.horizontal(|ui| {
            self.view_windows.expand_pane(ui, &mut self.expanded, Expanded::Charts, None);
            ui.label(egui::RichText::new(tr("Space weather")).strong());
            ui.separator();
            for w in ChartWindow::ALL {
                ui.selectable_value(&mut self.chart_window, w, tr(w.label()));
            }
            ui.separator();
            let (age, err, fetching) = self.feeds.indices.status();
            let st = match (fetching, err, age) {
                (true, _, _) if crate::priority::active() => tr("Downloads paused").to_owned(),
                (true, _, _) => "fetching…".to_owned(),
                (_, Some(e), _) => format!("error: {e}"),
                (_, None, Some(a)) => format!(
                    "NOAA SWPC, GFZ, SILSO · updated {} min ago",
                    a.as_secs() / 60
                ),
                _ => "waiting for data".to_owned(),
            };
            ui.small(st);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.view_windows.contains(Expanded::Charts) && close_button(ui, "Close space weather panel") {
                    self.layers.indices = false;
                    self.expanded = None;
                }
            });
        });
        let Some(idx) = self.feeds.indices.data() else {
            ui.centered_and_justified(|ui| ui.small(tr("No index data yet.")));
            return;
        };
        let n = self.charts_on.count();
        if n == 0 {
            ui.centered_and_justified(|ui| {
                ui.small(tr("All charts hidden; tick them under Space weather time series in the side panel."))
            });
            return;
        }
        let utc_offset_s = if matches!(self.clock, ClockMode::Local) {
            Local::now().offset().local_minus_utc() as i64
        } else {
            0
        };
        let axis = TimeAxis {
            t0: now - self.chart_window.seconds(),
            t1: now,
            window: self.chart_window,
            utc_offset_s,
        };
        let c = self.charts_on;
        let lin = |min: f32, max: f32, fmt: fn(f32) -> String| AxisSpec {
            scale: Scale::Linear { min, max },
            fmt,
        };
        let auto = |min_span: f32, include_zero: bool, fmt: fn(f32) -> String| AxisSpec {
            scale: Scale::Auto {
                min_span,
                include_zero,
            },
            fmt,
        };
        let log = |min: f32, max: f32, fmt: fn(f32) -> String| AxisSpec {
            scale: Scale::Log { min, max },
            fmt,
        };
        let red = Color32::from_rgb(220, 80, 80);
        let specs: Vec<ChartSpec> = [
            c.xray.then(|| ChartSpec {
                title: "GOES X-ray",
                unit: "W/m²",
                traces: vec![
                    Trace::line(
                        &idx.xray_long,
                        Color32::from_rgb(255, 150, 60),
                        "0.1–0.8 nm",
                    ),
                    Trace::line(
                        &idx.xray_short,
                        Color32::from_rgb(110, 160, 255),
                        "0.05–0.4 nm",
                    ),
                ],
                left: log(1e-9, 1e-2, charts::fmt_pow10),
                right: None,
                bands: charts::xray_bands(),
                lines: vec![],
                fmt: charts::fmt_xray,
                bar_color: None,
                stale_after_s: 3600,
            }),
            c.protons.then(|| ChartSpec {
                title: "GOES protons",
                unit: "pfu",
                traces: vec![
                    Trace::line(&idx.protons_10, Color32::from_rgb(230, 120, 200), "≥10 MeV"),
                    Trace::line(
                        &idx.protons_100,
                        Color32::from_rgb(150, 110, 220),
                        "≥100 MeV",
                    ),
                ],
                left: log(1e-2, 1e4, charts::fmt_pow10),
                right: None,
                bands: vec![],
                lines: vec![(10.0, red, "S1"), (100.0, red, "S2"), (1000.0, red, "S3")],
                fmt: charts::fmt_log,
                bar_color: None,
                stale_after_s: 3600,
            }),
            c.kp.then(|| ChartSpec {
                title: "Kp",
                unit: "3-h bars; Hp30 and 1-min estimate as lines",
                traces: vec![
                    Trace::line(&idx.kp, Color32::from_rgb(90, 180, 90), "Kp")
                        .with_mark(Mark::Bars { width_s: 3 * 3600 }),
                    Trace::line(&idx.hp30, Color32::from_rgb(250, 200, 90), "Hp30"),
                    Trace::line(&idx.kp_est, Color32::from_rgb(240, 240, 240), "est. Kp"),
                ],
                left: lin(0.0, 9.0, charts::fmt_int),
                right: None,
                bands: vec![],
                lines: vec![
                    (5.0, Color32::from_rgb(240, 150, 40), "G1"),
                    (7.0, Color32::from_rgb(230, 90, 40), "G3"),
                ],
                fmt: charts::fmt_kp,
                bar_color: Some(charts::kp_color),
                stale_after_s: 5 * 3600,
            }),
            c.dst.then(|| ChartSpec {
                title: "Dst (Kyoto)",
                unit: "nT",
                traces: vec![
                    Trace::line(&idx.dst, Color32::from_rgb(120, 200, 230), "Dst").with_mark(
                        Mark::SignedArea {
                            pos: Color32::from_rgba_unmultiplied(120, 200, 230, 50),
                            neg: Color32::from_rgba_unmultiplied(230, 110, 90, 45),
                        },
                    ),
                ],
                left: auto(60.0, true, charts::fmt_int),
                right: None,
                bands: vec![],
                lines: vec![(-50.0, Color32::from_rgb(230, 110, 90), "storm")],
                fmt: charts::fmt_int,
                bar_color: None,
                stale_after_s: 3 * 3600,
            }),
            c.sw_speed.then(|| ChartSpec {
                title: "Solar wind",
                unit: "km/s; density per cm³ on right",
                traces: vec![
                    Trace::line(&idx.sw_speed, Color32::from_rgb(250, 220, 90), "speed"),
                    Trace::line(&idx.sw_density, Color32::from_rgb(140, 220, 140), "density")
                        .on_right(),
                ],
                left: auto(100.0, false, charts::fmt_int),
                right: Some(auto(5.0, true, charts::fmt_1)),
                bands: vec![],
                lines: vec![],
                fmt: charts::fmt_plain,
                bar_color: None,
                stale_after_s: 3600,
            }),
            c.sw_imf.then(|| ChartSpec {
                title: "IMF",
                unit: "nT",
                traces: vec![
                    Trace::line(&idx.sw_bz, Color32::from_rgb(240, 120, 120), "Bz").with_mark(
                        Mark::SignedArea {
                            pos: Color32::from_rgba_unmultiplied(120, 200, 120, 40),
                            neg: Color32::from_rgba_unmultiplied(240, 90, 90, 80),
                        },
                    ),
                    Trace::line(&idx.sw_bt, Color32::from_gray(200), "Bt"),
                ],
                left: auto(10.0, true, charts::fmt_signed),
                right: None,
                bands: vec![],
                lines: vec![(0.0, Color32::from_gray(140), "")],
                fmt: charts::fmt_signed,
                bar_color: None,
                stale_after_s: 3600,
            }),
            c.f107.then(|| ChartSpec {
                title: "Ottawa 10.7 cm flux",
                unit: "sfu",
                traces: vec![
                    Trace::line(&idx.f107, Color32::from_rgb(255, 190, 90), "noon").held(),
                ],
                left: auto(40.0, false, charts::fmt_int),
                right: None,
                bands: vec![],
                lines: vec![],
                fmt: charts::fmt_int,
                bar_color: None,
                stale_after_s: 2 * 86_400,
            }),
            (c.ssn || c.r12 || c.r5).then(|| ChartSpec {
                title: "Sunspot number",
                unit: if c.ssn { "daily" } else { "smoothed" },
                traces: [
                    c.ssn.then(|| {
                        Trace::line(&idx.ssn_swpc, Color32::from_rgb(255, 170, 70), "SWPC").held()
                    }),
                    c.ssn.then(|| {
                        Trace::line(
                            &idx.ssn_silso,
                            Color32::from_rgb(170, 190, 255),
                            "SILSO EISN",
                        )
                        .held()
                    }),
                    c.r5.then(|| {
                        Trace::line(&idx.r5, Color32::from_rgb(120, 220, 150), "R5").held()
                    }),
                    c.r12.then(|| {
                        Trace::line(&idx.r12_series, Color32::from_rgb(240, 110, 200), "R12").held()
                    }),
                ]
                .into_iter()
                .flatten()
                .collect(),
                left: auto(40.0, true, charts::fmt_int),
                right: None,
                bands: vec![],
                lines: vec![],
                fmt: charts::fmt_int,
                bar_color: None,
                stale_after_s: 2 * 86_400,
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        // Charts share the height; below a minimum each the panel scrolls.
        let avail = ui.available_size();
        let h = (avail.y / n as f32).max(MIN_CHART_H);
        egui::ScrollArea::vertical()
            .id_salt("charts_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total = Vec2::new(avail.x, h * n as f32);
                let (rect, response) = ui.allocate_exact_size(total, Sense::hover());
                let painter = ui.painter_at(rect);
                let hover = response.hover_pos();
                let mut y = rect.top();
                for (i, spec) in specs.iter().enumerate() {
                    let r =
                        Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), h));
                    charts::draw(&painter, r, spec, &axis, hover, i + 1 == specs.len());
                    y += h;
                }
            });
        ui.ctx().request_repaint_after(Duration::from_secs(30));
    }

    /// Slice and map traces share solar indices, ground and receiver data.
    fn ray_drivers(&self, input: &raytraces::Input) -> crate::ionomodel::Drivers {
        self.ray_drivers_at(input, Utc::now())
    }

    fn ray_drivers_at(&self, input: &raytraces::Input, now: chrono::DateTime<Utc>) -> crate::ionomodel::Drivers {
        use crate::ionoconfig::{live, ModelType, Values};
        let idx = self.feeds.indices.data();
        match input {
            raytraces::Input::Config(c) => c.ray_drivers(
                self.model_inputs(c, c.snapshot_time().unwrap_or(now)),
            ),
            raytraces::Input::WamIpe(d) => live::drivers(
                ModelType::WamCapture, &Values::new(), idx.as_deref(), d.valid,
            ),
        }
    }

    fn ray_ground(&self) -> raytraces::Ground {
        raytraces::Ground {
            land: Arc::clone(&self.land_mask),
            points: predict::GroundPoints(self.slice_soil_points()),
            moisture: self.feeds.soil_moisture.data(),
        }
    }

    fn ray_noise(&self, slot: usize) -> raytraces::ReceiverNoise {
        raytraces::ReceiverNoise {
            profile: self.station_noise(slot).map(|(_, profile)| profile),
            voa: Some(Arc::clone(&self.voa)),
        }
    }

    fn raytracing_section(&mut self, ui: &mut egui::Ui) {
        use raytraces::map::{SetupContext, Submission};
        let profiles = self.wamipe_profiles();
        let terrain = self.terrain_result.as_ref().filter(|t| t.center == self.center);
        let revision = self.ray_maps.revision();
        let (az_deg, max_km) = self.slice_path();
        let ctx = SetupContext {
            section: raytraces::Section { center: self.center, az_deg, max_km },
            target: self.slice_target.is_some() && !self.coincident_stations(),
            tx_is_a: self.tx_is_a,
            configs: self.iono_configs.items(),
            wam: profiles.as_ref().and_then(|p| p.density.as_ref()),
            terrain: terrain.is_some(),
        };
        let request = self.ray_panel.ui(ui, &mut self.raytraces, &mut self.ray_maps, ctx);
        if revision != self.ray_maps.revision() {
            self.algebra.retain_ray_outputs(&self.ray_maps, self.center, self.tx_is_a);
            ui.ctx().request_repaint();
        }
        let (request, both) = match request {
            Some(Submission::Directed(request, both)) => {
                self.slice_long_path = request.long_path();
                self.start_directed_trace(request, both);
                ui.ctx().request_repaint();
                return;
            }
            Some(Submission::Map(request, both)) => (request, both),
            None => return,
        };
        let drivers = self.ray_drivers(&request.input);

        // Use the active placement for the primary map and the other saved
        // placements at A for the best-antenna comparison.
        let selected = self.station_placement(0);
        let antennas = raytraces::map::station_antennas(
            self.center, selected.as_ref(), self.station_a_height(), self.station_ground(0),
            &self.antennas, &self.locations,
        );
        let resources = raytraces::map::Resources {
            env: self.model_env(&drivers),
            drivers,
            ground: self.ray_ground(),
            terrain: terrain.cloned(),
            antennas,
            noise: self.ray_noise(0),
        };
        self.ray_maps.start_paths(request, resources, both);
        ui.ctx().request_repaint();
    }

    /// The hour × frequency table on show: one configuration's, or a
    /// statistic across all of them.
    fn models2_panel(&mut self, ui: &mut egui::Ui) {
        use crate::models2::Stat;
        let now = Utc::now();
        let Some((id, was)) = self.models2.panel else {
            return;
        };
        // The table (or, for a statistic, every table) is still to come.
        let waiting = self.models2.results.is_none()
            || self.models2.rows.iter().any(|r| {
                self.models2_needs(r.id).1 && !self.models2_have(r.id).1
            });
        if waiting {
            let mut close = false;
            ui.horizontal(|ui| {
                self.view_windows.expand_pane(ui, &mut self.expanded, Expanded::Prediction, None);
                ui.label(egui::RichText::new(tr("Prediction panel: calculating…")).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = !self.view_windows.contains(Expanded::Prediction) && close_button(ui, "Close prediction panel");
                });
            });
            if close {
                self.models2.panel = None;
            }
            return;
        }
        let Some(res) = self.models2.results.as_ref() else {
            return;
        };
        let stat = Stat::ALL.into_iter().find(|s| s.id() == id);
        let tables = res.tables();
        // The table that gives the layout, its settings, and what to call it.
        let (t, settings, title, f_mhz) = match stat {
            Some(s) => {
                let Some(first) = tables.first().filter(|_| tables.len() >= 2) else {
                    return;
                };
                (
                    first.1,
                    first.2,
                    format!("{} of {} configurations", s.name(), tables.len()),
                    first.0.f_mhz,
                )
            }
            None => {
                let Some((r, (t, settings))) = res
                    .runs
                    .iter()
                    .find(|r| r.id == id)
                    .and_then(|r| Some((r, r.table.as_ref()?)))
                else {
                    return;
                };
                (t, settings, r.name.clone(), r.f_mhz)
            }
        };
        let stat_table = stat.and_then(|s| res.table_stat(s, was));
        let mut close = false;
        ui.horizontal(|ui| {
            self.view_windows.expand_pane(ui, &mut self.expanded, Expanded::Prediction, None);
            ui.label(
                egui::RichText::new(crate::i18n::msg("Prediction panel: {0}, {1}", &[&title, &was.label().split(' ').next().unwrap_or("")]))
                .strong(),
            );
            ui.small(format!(
                "{} path, az {:.1}°, {:.0} km  ·  {}calculated {} UTC",
                if res.long_path { "long" } else { "short" },
                res.az_deg,
                res.target_km.unwrap_or(res.max_km),
                if stat.is_some() {
                    String::new()
                } else {
                    format!("{:.0} dBW, {}  ·  ", settings.eirp_dbw, settings.preset.label())
                },
                res.when.format("%H:%M"),
            ));
            if let Some(unit) = stat_table.as_ref().and_then(|s| s.difference) {
                let (lo, hi) = modelview::overlay_range(was, settings);
                ui.small(crate::i18n::msg("·  colours from 0 to {0} {1}", &[&format_args!("{:.0}", (hi - lo) / 2.0), &unit]));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = !self.view_windows.contains(Expanded::Prediction) && close_button(ui, "Close prediction panel");
            });
        });
        let avail = ui.available_size();
        let (rect, response) = ui.allocate_exact_size(avail, Sense::hover());
        let painter = ui.painter_at(rect);
        let hour_frac = now.hour() as f64 + now.minute() as f64 / 60.0;
        let hovered = modelview::draw_day_table(
            &painter,
            rect,
            t,
            was,
            settings,
            hour_frac,
            (now.hour(), f_mhz),
            response.hover_pos(),
            &self.style,
            stat_table.as_ref(),
        );
        if let Some((h, k)) = hovered {
            response.on_hover_ui_at_pointer(|ui| match (&stat_table, stat) {
                (Some(st), Some(s)) => {
                    ui.strong(format!("{h:02}Z  {:.1} MHz", t.freqs[k]));
                    ui.label(format!(
                        "{} of {} configurations: {}",
                        s.name(),
                        tables.len(),
                        match st.difference {
                            Some(_) if !st.values[h][k].is_finite() => "no value".to_owned(),
                            Some(unit) => format!("{:.1} {unit}", st.values[h][k]),
                            None => modelview::format_value(was, st.values[h][k]),
                        }
                    ));
                    for (r, tt, _) in &tables {
                        ui.small(format!(
                            "{}: {}",
                            r.name,
                            modelview::format_value(
                                was,
                                modelview::overlay_value(was, &tt.grid[h][k])
                            )
                        ));
                    }
                    ui.small(if st.difference.is_some() {
                        tr("How far the configurations differ; no MUF, FOT or LUF curves on this table.")
                    } else {
                        tr("The MUF, FOT and LUF curves are the same statistic of each hour's values.")
                    });
                }
                _ => {
                    cell_readout(ui, t, h, k);
                    crate::i18n::small(ui, "From the latest calculation, for the slice path it was run for.");
                }
            });
        }
        if close {
            self.models2.panel = None;
        }
    }

    /// The model settings with the stations' transmit/receive roles applied.
    /// Live inputs for one Propagation models row: only the sources the row asks for.
    /// Returns the data and a note for each source used or missing.
    fn models2_data(
        &self,
        row: &crate::models2::Row,
        now: chrono::DateTime<Utc>,
    ) -> (ModelData, Vec<String>) {
        let (live_r12, live_kp) = self.live_r12_kp();
        let modip =
            Arc::clone(self.modip.get_or_init(|| {
                Arc::new(ModipGrid::compute(&self.wmm.at(Wmm::decimal_year(now))))
            }));
        let i = &row.inputs;
        let mut notes = Vec::new();
        let r12 = match (i.index, &live_r12, self.live_r5()) {
            (crate::models2::IndexSource::R5, _, Some(v)) => {
                notes.push(format!("R5 {v:.0} (mean of the last 5 daily numbers)"));
                v
            }
            (which, Some((v, _)), _) => {
                notes.push(if which == crate::models2::IndexSource::R5 {
                    format!("R12 {v:.0} (no daily numbers yet for R5)")
                } else {
                    format!("R12 {v:.0} (live)")
                });
                *v
            }
            (_, None, _) => {
                notes.push("Sunspot number 70 assumed (no live value yet)".to_owned());
                70.0
            }
        };
        let kp = if i.ovation() {
            let kp = i.kp_manual.or(live_kp).unwrap_or(2.0);
            notes.push(format!("Kp {kp:.1}"));
            kp
        } else {
            2.0
        };
        notes.push(format!("{} foF2 maps", i.f2_maps.label()));
        fn pick<T>(on: bool, v: Option<T>, name: &str, notes: &mut Vec<String>) -> Option<T> {
            if !on {
                return None;
            }
            notes.push(match v {
                Some(_) => name.to_owned(),
                None => format!("{name} not loaded yet, left out"),
            });
            v
        }
        let profiles = pick(
            i.profiles(),
            self.wamipe_profiles(),
            "WAM-IPE E and F1 layers",
            &mut notes,
        );
        let drap = pick(i.drap(), self.feeds.drap.data(), "D-RAP", &mut notes);
        let soil_moisture = self.feeds.soil_moisture.data();
        let moisture_name = soil_moisture.as_ref().map_or_else(
            || "ECMWF moisture for permittivity at SoilGrids samples".to_owned(),
            |m| format!("ECMWF moisture for permittivity at SoilGrids samples, {}", m.stamp()),
        );
        let soil_moisture = pick(i.soil_moisture(), soil_moisture, &moisture_name, &mut notes);
        let ovation = pick(
            i.ovation(),
            self.feeds.ovation.data(),
            "OVATION",
            &mut notes,
        );
        // foF2 and the F2 height may come from different live sources: a
        // correction field is built for each and the two are joined.
        let live = (
            self.feeds.glotec.data(),
            self.wamipe_model_source(now),
            self.feeds.stations.data(),
        );
        let (fo_src, hm_src) = (i.fo_sources(), i.hm_sources());
        for (on, what) in [(fo_src, "foF2"), (hm_src, "F2 height")] {
            let have = [live.0.is_some(), live.1.is_some(), live.2.is_some()];
            for (k, name) in ["GloTEC", "WAM-IPE", "ionosondes"].iter().enumerate() {
                if on[k] {
                    notes.push(if have[k] {
                        format!("{what} from {name}")
                    } else {
                        format!("{what}: {name} not loaded yet, median used")
                    });
                }
            }
        }
        let terrain = if i.terrain {
            self.terrain_result
                .clone()
                .filter(|t| t.center == self.center)
        } else {
            None
        };
        let terrain_b = self.station_b_terrain().filter(|_| i.terrain);
        if terrain.is_some() {
            notes.push("terrain at A".to_owned());
        }
        if terrain_b.is_some() {
            notes.push("terrain at B".to_owned());
        }
        let mut data = ModelData {
            r12,
            kp,
            frame: self.dipole_frame(Wmm::decimal_year(now)),
            now,
            subsolar_now: sun::subsolar_point(now),
            ccir: Arc::clone(&self.ccir),
            modip,
            voa: Arc::clone(&self.voa),
            coef_set: i.f2_maps,
            glotec: None,
            model_file: None,
            model_hours: Vec::new(),
            stations: Vec::new(),
            correction: None,
            hour_corrections: Vec::new(),
            profiles,
            drap,
            ovation,
            land: Arc::clone(&self.land_mask),
            terrain,
            terrain_b,
            ground_points: None,
            soil_moisture,
        };
        let mut field = |on: [bool; 3]| {
            data.glotec = live.0.clone().filter(|_| on[0]);
            data.model_file = live.1.clone().filter(|_| on[1]);
            data.stations = match &live.2 {
                Some(st) if on[2] => data.station_calibration(st),
                _ => Vec::new(),
            };
            data.build_correction();
            data.correction.take()
        };
        let fo = field(fo_src);
        let hm = if hm_src == fo_src {
            None
        } else {
            field(hm_src)
        };
        data.correction = if hm_src == fo_src {
            fo
        } else {
            crate::iono::CorrectionGrid::combine(fo.as_ref(), hm.as_ref())
        };
        (data, notes)
    }

    /// Run every selected model with its own settings, off the UI thread.
    /// `only` names the configurations to run again for what a new selection
    /// needs; the others keep their results.
    fn models2_calculate(&mut self, ctx: &egui::Context, only: Option<Vec<u64>>) {
        use crate::models2::{self, Results, Run};
        if self.models2.rows.is_empty() || self.models2.running.is_some() {
            return;
        }
        self.refresh_terrain_result();
        let now = Utc::now();
        let (center, radius_deg, tx_is_a) =
            (self.center, self.models2_range(), self.tx_is_a);
        let edge_km = radius_deg.to_radians() * EARTH_RADIUS_KM;
        let (az_path, max_km) = self.models2_path();
        let target_km = self.slice_target_km();
        let long_path = self.slice_long_path;
        let antennas = self.station_antennas();
        let partial = only.is_some();
        let jobs: Vec<_> = self
            .models2
            .rows
            .iter()
            .filter(|row| only.as_ref().is_none_or(|ids| ids.contains(&row.id)))
            .map(|row| {
                // What the selections need of this configuration; a partial
                // run keeps what the configuration already has.
                let (mut maps, mut table) = self.models2_needs(row.id);
                if partial {
                    let (have_maps, have_table) = self.models2_have(row.id);
                    for o in have_maps {
                        if !maps.contains(&o) {
                            maps.push(o);
                        }
                    }
                    table |= have_table;
                }
                let (data, notes) = self.models2_data(row, now);
                let mut roles = self.roles();
                roles.settings = row.settings();
                roles.antennas = Some(antennas.clone());
                (row.clone(), data, roles, notes, maps, table)
            })
            .collect();
        let soil_cache = Arc::clone(&self.models2.soil_cache);
        let want_hops = self.models2.outputs.mirror_hops;
        let land = Arc::clone(&self.land_mask);
        let (tx, rx) = std::sync::mpsc::channel();
        self.models2.running = Some(rx);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.models2_stop = Some(Arc::clone(&stop));
        let preempted = crate::priority::interrupted_since_now();
        let ctx = ctx.clone();
        std::thread::spawn(move || crate::priority::background(|| models2::pool().install(move || {
            let interrupted = || stop.load(std::sync::atomic::Ordering::Relaxed) || preempted();
            let names = jobs.iter().map(|(row, ..)| row.name.as_str()).collect::<Vec<_>>().join(", ");
            let activity = crate::job_log::Job::start(format!("Propagation models · {names}"));
            let dist = target_km.map_or(max_km.max(50.0), |d| d.min(max_km).max(0.0));
            let circumference = 2.0 * std::f64::consts::PI * EARTH_RADIUS_KM;
            // The slice path already runs the chosen way round: on the long
            // way its bearing and length are the long ones.
            let path_circuit_of = |roles: &RoleCircuits, d: f64| {
                if long_path {
                    roles.circuit_long_way(
                        (az_path + 180.0).rem_euclid(360.0),
                        (circumference - d).max(0.0),
                    )
                } else {
                    roles.circuit(az_path, d, false)
                }
            };
            let results = |runs: Vec<Run>, part: models2::Part| Results {
                when: now,
                center,
                radius_deg,
                tx_is_a,
                long_path,
                az_deg: az_path,
                max_km,
                target_km,
                runs,
                stats: Vec::new(),
                hists: Vec::new(),
                partial,
                part,
            };
            // Send the path, mirror hops and table before computing the maps.
            let mut early: Vec<Run> = Vec::new();
            let prepared: Vec<_> = jobs
                .into_iter()
                .take_while(|_| !interrupted())
                .map(|(row, mut data, roles, mut notes, maps, want_table)| {
                    let t0 = std::time::Instant::now();
                    let settings = roles.settings.clone();
                    let path_circuit = |d: f64| path_circuit_of(&roles, d);
                    if row.wants_soilgrids() {
                        // Land reflection points of the slice path's modes.
                        let prep = predict::prepare(&path_circuit(dist), &data.env(now));
                        let mut wanted: Vec<LatLon> = Vec::new();
                        for p in prep.bounce_points() {
                            if land.is_land(p.lat as f32, p.lon as f32)
                                && !wanted
                                    .iter()
                                    .any(|q| models2::soil_key(*q) == models2::soil_key(p))
                            {
                                wanted.push(p);
                            }
                        }
                        let started = std::time::Instant::now();
                        let (mut fetched, mut failed, mut skipped) = (0, 0, 0);
                        for p in &wanted {
                            if interrupted() { break; }
                            let key = models2::soil_key(*p);
                            if soil_cache.lock().unwrap().contains_key(&key) {
                                continue;
                            }
                            if started.elapsed().as_secs() > 120 {
                                skipped += 1;
                                continue;
                            }
                            let label = format!("SoilGrids · {:.4}, {:.4}", p.lat, p.lon);
                            let got = crate::job_log::download_task(label, || crate::soil::fetch_soilgrids(*p));
                            if interrupted() { break; }
                            match &got {
                                Ok(_) => fetched += 1,
                                Err(e) => {
                                    log::warn!("propagation models soil lookup: {e}");
                                    failed += 1;
                                }
                            }
                            soil_cache
                                .lock()
                                .unwrap()
                                .insert(key, got.ok().map(|g| (g.eps_r, g.sigma)));
                        }
                        // Every point looked up so far serves the map too.
                        let cache = soil_cache.lock().unwrap();
                        let points: Vec<(LatLon, f64, f64)> = cache
                            .iter()
                            .filter_map(|((la, lo), v)| {
                                v.map(|(e, s)| {
                                    (LatLon::new(*la as f64 / 20.0, *lo as f64 / 20.0), e, s)
                                })
                            })
                            .collect();
                        let on_path = wanted
                            .iter()
                            .filter(|p| {
                                matches!(cache.get(&models2::soil_key(**p)), Some(Some(_)))
                            })
                            .count();
                        drop(cache);
                        notes.push(format!(
                            "SoilGrids ground at {on_path} of {} land reflection points of the slice path ({fetched} looked up now{}{})",
                            wanted.len(),
                            if failed > 0 {
                                format!(", {failed} failed")
                            } else {
                                String::new()
                            },
                            if skipped > 0 {
                                format!(", {skipped} left for the next run")
                            } else {
                                String::new()
                            },
                        ));
                        data.ground_points = Some(Arc::new(predict::GroundPoints(points)));
                    }
                    let data = Arc::new(data);
                    let circuit = path_circuit(dist);
                    let env = data.env(now);
                    let prediction = Arc::new(predict::predict(&circuit, &env, row.f_mhz));
                    let mirror_hops = want_hops.then(|| {
                        MirrorHops::new(row.name.clone(), &circuit, &env, Arc::clone(&prediction))
                    });
                    let path = Some(prediction);
                    let table = want_table.then(|| {
                        let today = now.date_naive();
                        let envs: Vec<predict::ModelEnv> = (0..24)
                            .map(|h| data.env(today.and_hms_opt(h, 0, 0).unwrap().and_utc()))
                            .collect();
                        (
                            predict::day_table(&path_circuit(dist), &envs, &settings.freqs(30)),
                            settings.clone(),
                        )
                    });
                    early.push(Run {
                        id: row.id,
                        name: row.name.clone(),
                        f_mhz: row.f_mhz,
                        grids: Vec::new(),
                        mirror_hops,
                        table,
                        path,
                        asked_maps: maps.clone(),
                        asked_table: want_table,
                        notes,
                        took_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    });
                    (row, data, roles, maps, want_table, settings)
                })
                .collect();
            if interrupted() {
                activity.cancel();
                ctx.request_repaint();
                return;
            }
            // A run of the whole selection sends the path ahead; one that
            // only adds a layer or table keeps everything together.
            let mut held = Vec::new();
            if partial {
                held = early;
            } else {
                let _ = tx.send(results(early, models2::Part::Path));
                ctx.request_repaint();
            }
            let mut held = held.into_iter();
            let runs = prepared
                .into_iter()
                .map(|(row, data, roles, maps, want_table, settings)| {
                    let t0 = std::time::Instant::now();
                    // The map follows the slice's choice of way round for
                    // every point.
                    let map_circuit = |az: f64, d: f64| {
                        if long_path {
                            roles.circuit_long_way(az, d)
                        } else {
                            roles.circuit(az, d, false)
                        }
                    };
                    let wanted: Vec<(Overlay, String)> = maps
                        .iter()
                        .filter(|o| !tx_is_a || !o.rx_only())
                        .map(|&o| {
                            let f_txt = if o.needs_frequency() {
                                format!(" at {:.1} MHz", row.f_mhz)
                            } else {
                                String::new()
                            };
                            let caption = format!(
                                "{}: {}{f_txt}, {}{} UTC",
                                row.name,
                                o.label_for(tx_is_a),
                                if long_path { "long path, " } else { "" },
                                now.format("%H:%M"),
                            );
                            (o, caption)
                        })
                        .collect();
                    // Superseded: skip the maps, nobody is waiting for them.
                    let grids = if interrupted() {
                        Vec::new()
                    } else {
                        CoverageGrid::compute_set(
                            &settings,
                            &data,
                            now,
                            &map_circuit,
                            edge_km,
                            &wanted,
                            &interrupted,
                        )
                    };
                    // With the path parts when they were held back; else
                    // they are already with the results.
                    let (mirror_hops, table, path, notes, took) = match held.next() {
                        Some(e) => (e.mirror_hops, e.table, e.path, e.notes, e.took_ms),
                        None => (None, None, None, Vec::new(), 0.0),
                    };
                    Run {
                        id: row.id,
                        name: row.name.clone(),
                        f_mhz: row.f_mhz,
                        grids,
                        mirror_hops,
                        table,
                        path,
                        asked_maps: maps,
                        asked_table: want_table,
                        notes,
                        took_ms: took + t0.elapsed().as_secs_f64() * 1000.0,
                    }
                })
                .collect();
            let part = if partial {
                models2::Part::All
            } else {
                models2::Part::Maps
            };
            if interrupted() || tx.send(results(runs, part).with_stats()).is_err()
            {
                activity.cancel();
            } else {
                activity.succeed();
            }
            ctx.request_repaint();
        })));
    }

    /// What the selections on show need of one configuration: the map
    /// quantities and whether its hour × frequency table. A layer or table
    /// of one configuration needs that one only; a statistic or the H3
    /// histograms need every configuration.
    fn models2_needs(&self, row: u64) -> (Vec<Overlay>, bool) {
        let m = &self.models2;
        let concerns = |id: u64| id == row || !m.rows.iter().any(|r| r.id == id);
        let maps = match m.show {
            Some((id, o))
                if !m.hide_layer && concerns(id) && !(self.tx_is_a && o.rx_only()) =>
            {
                vec![o]
            }
            _ => Vec::new(),
        };
        (maps, m.panel.is_some_and(|(id, _)| concerns(id)))
    }

    /// What the results hold of one configuration.
    fn models2_have(&self, row: u64) -> (Vec<Overlay>, bool) {
        self.models2
            .results
            .as_ref()
            .and_then(|res| res.runs.iter().find(|r| r.id == row))
            .map_or((Vec::new(), false), |r| (r.asked_maps.clone(), r.asked_table))
    }

    /// Configurations whose results lack something the selections need.
    fn models2_missing(&self) -> Vec<u64> {
        self.models2
            .rows
            .iter()
            .map(|r| r.id)
            .filter(|&id| {
                let (maps, table) = self.models2_needs(id);
                let (have_maps, have_table) = self.models2_have(id);
                (table && !have_table) || maps.iter().any(|o| !have_maps.contains(o))
            })
            .collect()
    }

    /// The range the map layers are calculated for.
    fn models2_range(&self) -> f64 {
        if self.models2_range_deg > 0.0 {
            self.models2_range_deg
        } else {
            self.radius_deg
        }
    }

    /// The slice path the configurations are run for. With a station B it is
    /// the slice path; without one it runs to the edge of the calculated
    /// range, not of the map as zoomed.
    fn models2_path(&self) -> (f64, f64) {
        let (az, max_km) = self.slice_path();
        if self.slice_target.is_some() {
            return (az, max_km);
        }
        let edge_km = self.models2_range().to_radians() * EARTH_RADIUS_KM;
        if self.slice_long_path {
            (az, 2.0 * std::f64::consts::PI * EARTH_RADIUS_KM - edge_km)
        } else {
            (az, edge_km)
        }
    }

    /// Everything a calculation depends on: a change in any of it runs the
    /// configurations again.
    fn models2_key(&self) -> Models2Key {
        let m2 = &self.models2;
        let (az, max_km) = self.models2_path();
        let on = |wanted: bool, generation: u64| if wanted { generation } else { 0 };
        let (r12, kp) = self.live_r12_kp();
        Models2Key {
            rows: m2.rows.clone(),
            outputs: m2.outputs.clone(),
            place: [
                self.center.lat.to_bits(),
                self.center.lon.to_bits(),
                self.models2_range().to_bits(),
                az.to_bits(),
                max_km.to_bits(),
                self.slice_target_km().map_or(u64::MAX, f64::to_bits),
            ],
            tx_is_a: self.tx_is_a,
            long_path: self.slice_long_path,
            // Who the stations are, their antennas and their noise.
            stations: self.models2_station_lines(),
            terrain_gen: self.terrain_gen,
            feeds: [
                on(m2.wants(|i| i.ovation()), self.feeds.ovation.generation()),
                on(m2.wants(|i| i.drap()), self.feeds.drap.generation()),
                on(
                    m2.wants(|i| i.soil_moisture()),
                    self.feeds.soil_moisture.generation(),
                ),
                on(m2.wants(|i| i.glotec()), self.feeds.glotec.generation()),
                on(
                    m2.wants(|i| i.wamipe() || i.profiles()),
                    self.feeds.wamipe.generation(),
                ),
                on(
                    m2.wants(|i| i.ionosondes()),
                    self.feeds.stations.generation(),
                ),
            ],
            // The indices feed polls often; only a changed value matters.
            indices: [
                r12.map_or(u64::MAX, |x| x.0.to_bits()),
                self.live_r5().map_or(u64::MAX, f64::to_bits),
                kp.map_or(u64::MAX, f64::to_bits),
            ],
            // The sun moves on even when nothing else changes.
            slot: Utc::now().timestamp() / 600,
        }
    }

    /// Collect a finished calculation, and start a new one when anything it
    /// depends on has changed and then held still for a moment.
    fn models2_poll(&mut self, ctx: &egui::Context) {
        if crate::priority::active() {
            if self.models2.running.take().is_some() {
                if let Some(stop) = self.models2_stop.take() {
                    stop.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                // The ordinary invalidation path will rebuild from the latest selection.
                self.models2_ran = None;
            }
            return;
        }
        // Zoomed out past what was calculated: the layers must reach further.
        if self.radius_deg > self.models2_range_deg {
            self.models2_range_deg = self.radius_deg;
        }
        {
            // A selection of a configuration that has been removed goes too.
            let m = &mut self.models2;
            let stats = |id: u64| {
                id == crate::models2::HIST_ID
                    || crate::models2::Stat::ALL.iter().any(|s| s.id() == id)
            };
            let gone = |id: u64, rows: &[crate::models2::Row]| {
                if stats(id) {
                    rows.len() < 2 && id != crate::models2::HIST_ID
                } else {
                    !rows.iter().any(|r| r.id == id)
                }
            };
            if m.show.is_some_and(|(id, _)| gone(id, &m.rows)) {
                m.show = None;
            }
            if m.panel.is_some_and(|(id, _)| gone(id, &m.rows)) {
                m.panel = None;
            }
            if m.panel_last.is_some_and(|(id, _)| gone(id, &m.rows)) {
                m.panel_last = None;
            }
        }
        if self.models2.rows.is_empty() {
            self.models2.pending = false;
            self.models2_ran = None;
            self.models2_seen = None;
            if self.models2.running.is_none() {
                self.models2.results = None;
            }
        } else {
            let key = self.models2_key();
            let stale = self.models2_ran.as_ref() != Some(&key);
            // Nothing changed, but a layer or table was picked that the
            // results do not hold yet.
            let missing = if stale {
                Vec::new()
            } else {
                self.models2_missing()
            };
            self.models2.pending = stale || !missing.is_empty();
            if stale {
                // Wait out a drag or a run of key presses before starting.
                let since = match &self.models2_seen {
                    Some((k, t)) if *k == key => *t,
                    _ => {
                        let t = std::time::Instant::now();
                        self.models2_seen = Some((key.clone(), t));
                        t
                    }
                };
                // A change by the user (not the clock or a dataset) makes
                // the calculation in progress useless: give it up, so the
                // new one does not wait behind its maps.
                let by_user = self.models2_ran.as_ref().is_none_or(|ran| {
                    ran.rows != key.rows
                        || ran.outputs != key.outputs
                        || ran.place != key.place
                        || ran.tx_is_a != key.tx_is_a
                        || ran.long_path != key.long_path
                        || ran.stations != key.stations
                });
                let ready = since.elapsed() >= std::time::Duration::from_millis(600)
                    && self.feeds_settled();
                if ready && by_user && self.models2.running.is_some() {
                    if let Some(stop) = self.models2_stop.take() {
                        stop.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    self.models2.running = None;
                }
                if self.models2.running.is_none() && ready {
                    self.models2_ran = Some(key);
                    self.models2.pending = false;
                    self.models2_calculate(ctx, None);
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                }
            } else if !missing.is_empty() && self.models2.running.is_none() {
                self.models2_calculate(ctx, Some(missing));
            }
        }
        let Some(rx) = &self.models2.running else {
            return;
        };
        match rx.try_recv() {
            Ok(results) => {
                let m = &mut self.models2;
                for r in &results.runs {
                    log::debug!("propagation models: {} took {:.1} ms", r.name, r.took_ms);
                }
                use crate::models2::Part;
                let part = results.part;
                m.results = Some(match (m.results.take(), part) {
                    // The slice path comes ahead of the maps: the maps held
                    // stay on show until the new ones arrive.
                    (Some(old), Part::Path)
                        if old.map_matches(results.center, results.tx_is_a, results.long_path) =>
                    {
                        old.with_path(results)
                    }
                    // The maps, to go with the path parts sent ahead.
                    (Some(old), Part::Maps) => results.with_path_of(old),
                    // A partial run adds to results still current.
                    (Some(old), Part::All) if results.partial => old.merged(results),
                    _ => results,
                });
                if part == Part::Path {
                    // The maps are still to come.
                    self.slice_cache = None;
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                    return;
                }
                m.running = None;
                // New mirror hops for the slice.
                self.slice_cache = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100))
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.models2.running = None;
                self.models2_ran = None;
                ctx.request_repaint();
            }
        }
    }

    /// Spot filters, sources and band colours under Realtime propagation.
    fn spots_ui(ui: &mut egui::Ui, c: &mut crate::spots::Config) {
        use crate::spots::{self, End, Near};
        // The filters, applied in the app to everything fetched.
        egui::Grid::new("spots_filters").num_columns(2).show(ui, |ui| {
            ui.label(tr("Band")).reveal("Band");
            egui::ComboBox::from_id_salt("spots_band")
                .selected_text(c.band.unwrap_or("All bands"))
                .show_ui(ui, |ui| {
                    ui.dropdown_value(&mut c.band, None, tr("All bands"));
                    for b in spots::BANDS {
                        ui.dropdown_value(&mut c.band, Some(b.2), b.2);
                    }
                });
            ui.end_row();
            ui.label(tr("Callsign")).reveal("Callsign");
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut c.call)
                        .desired_width(90.0)
                        .hint_text(tr("all")),
                );
                if r.changed() {
                    c.call = spots::clean_call(&c.call);
                }
                r.on_hover_text(tr("Only spots with this callsign at either end; empty for all. The callsign is not sent anywhere."));
                if !c.call.is_empty() && close_button(ui, "Clear") {
                    c.call.clear();
                }
            });
            ui.end_row();
            ui.label(tr("Time window")).reveal("Time window");
            egui::ComboBox::from_id_salt("spots_window")
                .selected_text(crate::i18n::msg("last {0} min", &[&c.window_min]))
                .show_ui(ui, |ui| {
                    for m in spots::WINDOWS_MIN {
                        ui.dropdown_value(&mut c.window_min, m, crate::i18n::msg("last {0} min", &[&m]));
                    }
                });
            ui.end_row();
            ui.label(tr("Near a station")).reveal("Near a station")
                .on_hover_text(tr("Only paths with an end within the distance of station A or station B: the transmitter, the receiver, or either. Station B is the far end chosen under Stations or by clicking the map; without one, nothing is near it. The stations' positions are not sent anywhere."));
            egui::ComboBox::from_id_salt("spots_near")
                .selected_text(match c.near {
                    Near::Off => tr("Off"),
                    Near::A => tr("Station A"),
                    Near::B => tr("Station B"),
                    Near::Either => tr("Station A or B"),
                })
                .show_ui(ui, |ui| {
                    ui.dropdown_value(&mut c.near, Near::Off, tr("Off"));
                    ui.dropdown_value(&mut c.near, Near::A, tr("Station A"));
                    ui.dropdown_value(&mut c.near, Near::B, tr("Station B"));
                    ui.dropdown_value(&mut c.near, Near::Either, tr("Station A or B"));
                });
            ui.end_row();
            if c.near != Near::Off {
                ui.label(tr("End"));
                egui::ComboBox::from_id_salt("spots_near_end")
                    .selected_text(match c.near_end {
                        End::Either => tr("TX or RX"),
                        End::Tx => tr("TX (station heard)"),
                        End::Rx => tr("RX (station hearing)"),
                    })
                    .show_ui(ui, |ui| {
                        ui.dropdown_value(&mut c.near_end, End::Either, tr("TX or RX"));
                        ui.dropdown_value(&mut c.near_end, End::Tx, tr("TX (station heard)"));
                        ui.dropdown_value(&mut c.near_end, End::Rx, tr("RX (station hearing)"));
                    });
                ui.end_row();
                ui.label(tr("Within"));
                ui.add(
                    egui::DragValue::new(&mut c.near_miles)
                        .speed(5.0)
                        .range(1.0..=12500.0)
                        .max_decimals(0)
                        .with_unit(tr(" miles")),
                );
                ui.end_row();
            }
            // A filter that is off holds no value; ticking it starts from
            // a usual one.
            ui.label(tr("TX power")).reveal("TX power");
            ui.horizontal(|ui| {
                let mut on = c.max_power_w.is_some();
                ui.checkbox(&mut on, tr("at most"))
                    .on_hover_text(tr("Only stations sending with this power or less. Only WSPR reports say their power: with this on, RBN and PSK Reporter spots are hidden."));
                match (on, c.max_power_w.as_mut()) {
                    (true, Some(w)) => {
                        ui.add(egui::DragValue::new(w).speed(0.05).range(0.001..=1500.0).max_decimals(3).with_unit(" W"));
                    }
                    (true, None) => c.max_power_w = Some(1.0),
                    (false, _) => c.max_power_w = None,
                }
            });
            ui.end_row();
            ui.label("SNR").reveal("SNR");
            ui.horizontal(|ui| {
                let mut on = c.min_snr_db.is_some();
                ui.checkbox(&mut on, tr("at least"))
                    .on_hover_text(tr("Only paths heard at this signal-to-noise ratio or better. Each source measures it its own way: WSPR in 2.5 kHz, RBN as the skimmer gives it, PSK Reporter as the decoder reports it."));
                match (on, c.min_snr_db.as_mut()) {
                    (true, Some(v)) => {
                        ui.add(egui::DragValue::new(v).speed(0.5).range(-40.0..=60.0).max_decimals(0).with_unit(" dB"));
                    }
                    (true, None) => c.min_snr_db = Some(-10.0),
                    (false, _) => c.min_snr_db = None,
                }
            });
            ui.end_row();
            ui.label(tr("Path length")).reveal("Path length");
            ui.horizontal(|ui| {
                let mut on = c.min_km.is_some();
                ui.checkbox(&mut on, tr("from"));
                match (on, c.min_km.as_mut()) {
                    (true, Some(v)) => {
                        ui.add(egui::DragValue::new(v).speed(25.0).range(0.0..=20000.0).max_decimals(0).with_unit(" km"));
                    }
                    (true, None) => c.min_km = Some(1000.0),
                    (false, _) => c.min_km = None,
                }
                let mut on = c.max_km.is_some();
                ui.checkbox(&mut on, tr("to"));
                match (on, c.max_km.as_mut()) {
                    (true, Some(v)) => {
                        ui.add(egui::DragValue::new(v).speed(25.0).range(0.0..=20000.0).max_decimals(0).with_unit(" km"));
                    }
                    (true, None) => c.max_km = Some(5000.0),
                    (false, _) => c.max_km = None,
                }
            });
            ui.end_row();
        });
        if matches!(c.near, Near::B) && c.station_b.is_none() {
            crate::i18n::small(ui, "There is no station B: nothing passes this filter.");
        }
        ui.separator();
        find::check(ui, &mut c.wspr, "WSPR")
            .on_hover_text(tr("From the public wspr.live database, asked every two minutes. One line per pair of stations and band, all of them: without a filter that can be tens of thousands of lines and slow to draw. WSPR sends in two-minute slots and reports take a while to arrive, so the 1-minute window is often empty."));
        find::check(ui, &mut c.rbn, "Reverse Beacon Network")
            .on_hover_text(tr("CW and digital spots by the RBN skimmers, from the feed behind the RBN website's spot list, asked every 15 seconds. That feed gives the newest 100 spots per request, so the window fills as the app runs and busy periods are not complete."));
        find::check(ui, &mut c.psk, "PSK Reporter")
            .on_hover_text(tr("Every reception report sent to pskreporter.info (FT8, FT4, CW, WSPR and the rest), live over its MQTT feed: the whole feed is taken, a few hundred spots a second, one line is kept per pair of stations and band, and anything older than the time window is thrown away. So the window fills from the moment this is switched on. Without a filter that is a great many lines and slow to draw. The connection is not encrypted; it carries nothing about you.\n\nData from PSK Reporter by Philip Gladstone. Live spots from mqtt.pskreporter.info by Tom Fanning M0LTE."));
        if !c.wspr && !c.rbn && !c.psk {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for b in spots::BANDS {
                ui.small(
                    egui::RichText::new(b.2).color(Color32::from_rgb(b.3[0], b.3[1], b.3[2])),
                );
            }
        });
    }

    /// The spot paths to draw, put together again when the spots, the
    /// settings or the ten-second slot change.
    fn spot_paths(&self) -> Option<Arc<Vec<crate::spots::Spot>>> {
        let cfg = &self.spot_cfg;
        let feed = &self.spots;
        let mut cache = self.spot_paths.borrow_mut();
        if !cfg.wspr && !cfg.rbn && !cfg.psk {
            *cache = None;
            return None;
        }
        let now = Utc::now().timestamp();
        let key = (feed.generation(), cfg.clone(), now / 10);
        match &*cache {
            Some((k, paths)) if *k == key => Some(Arc::clone(paths)),
            _ => {
                let paths = Arc::new(feed.paths(cfg, now));
                *cache = Some((key, Arc::clone(&paths)));
                Some(paths)
            }
        }
    }

    /// The path to draw bold: the one the right-click menu is about while
    /// that is open, else the one whose line is under the pointer.
    fn spot_bold(
        &self,
        painter: &egui::Painter,
        view: &MapView,
        paths: &[crate::spots::Spot],
    ) -> Option<usize> {
        if let Some(m) = self.map_menu_spot.as_ref().filter(|_| self.map_menu.is_some()) {
            return paths
                .iter()
                .position(|s| s.tx == m.tx && s.rx == m.rx && s.source == m.source && s.khz == m.khz);
        }
        let pos = painter.ctx().pointer_hover_pos()?;
        if !painter.clip_rect().contains(pos) {
            return None;
        }
        crate::spots::pick_path(view, paths, pos)
    }

    fn spot_tooltip(&self, response: &egui::Response, view: &MapView, pos: Pos2) {
        let Some(paths) = self.spot_paths() else {
            return;
        };
        let now = Utc::now().timestamp();
        if let Some(lines) = crate::spots::hover_lines(view, &paths, pos, now) {
            response.clone().on_hover_ui_at_pointer(|ui| {
                for (k, line) in lines.iter().enumerate() {
                    if k == 0 {
                        ui.strong(line);
                    } else {
                        ui.label(line);
                    }
                }
            });
        }
    }

    fn hist_tooltip(&self, response: &egui::Response, p: LatLon) {
        if let Some(lines) = self.models2_hist_layer().and_then(|h| h.hover_lines(p)) {
            response.clone().on_hover_ui_at_pointer(|ui| {
                for (k, line) in lines.iter().enumerate() {
                    if k == 0 {
                        ui.strong(line);
                    } else {
                        ui.label(line);
                    }
                }
                crate::i18n::small(ui, "Counts are cells of the model map grid whose middle lies in this H3 cell.");
            });
        }
    }

    /// The picture of the map layer on show, made once per layer and results.
    fn models2_layer_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        let key = (
            self.models2.results.as_ref()?.when.timestamp_millis(),
            self.models2.show?,
        );
        if self.models2_layer_tex.as_ref().map(|t| &t.0) != Some(&key) {
            let image = self.models2_map_layer()?.image();
            let tex = ctx.load_texture("model_layer", image, TextureOptions::NEAREST);
            self.models2_layer_tex = Some((key, tex));
        }
        self.models2_map_layer()?;
        self.models2_layer_tex.as_ref().map(|t| t.1.id())
    }

    /// The range the map layers on show were calculated for, degrees.
    fn models2_layer_range(&self) -> f64 {
        self.models2
            .results
            .as_ref()
            .map_or(self.radius_deg, |r| r.radius_deg)
    }

    /// A raytrace takes precedence over a layer requested via --models2.
    fn models2_map_requested(&self) -> bool {
        self.models2.show.is_some()
            && !self.models2.hide_layer
            && !self.ray_maps.showing(self.center, self.tx_is_a)
    }

    /// The H3 histogram layer on show, if it was calculated for this map.
    fn models2_hist_layer(&self) -> Option<&crate::modelview::HexHist> {
        let r = self.models2.results.as_ref()?;
        if !self.models2_map_requested()
            || !r.map_matches(
                self.center,
                self.tx_is_a,
                self.slice_long_path,
            )
        {
            return None;
        }
        r.hist(self.models2.show?)
    }

    /// The Propagation models map layer on show, if it was calculated for this map.
    fn models2_map_layer(&self) -> Option<&CoverageGrid> {
        let r = self.models2.results.as_ref()?;
        if !r.map_matches(
            self.center,
            self.tx_is_a,
            self.slice_long_path,
        ) {
            return None;
        }
        if !self.models2_map_requested() {
            return None;
        }
        r.grid(self.models2.show?)
    }

    /// Mirror hops from predictions for the current slice path.
    fn models2_hops(&self, az: f64, max_km: f64, target_km: Option<f64>) -> Vec<&MirrorHops> {
        if !self.slice_mirror_hops {
            return Vec::new();
        }
        match &self.models2.results {
            Some(r) if r.path_matches(self.center, az, max_km, target_km) => {
                r.runs
                    .iter()
                    .filter_map(|x| x.mirror_hops.as_ref())
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn roles(&self) -> RoleCircuits {
        RoleCircuits {
            settings: self.model.clone(),
            center: self.center,
            centre_transmits: self.tx_is_a,
            centre_noise: self.station_noise(0).map(|(_, p)| p),
            far_noise: self.station_noise(1),
            antennas: None,
        }
    }

    /// The stations' antenna patterns, for Propagation models.
    fn station_antennas(&self) -> StationAntennas {
        let pattern = |slot: usize| {
            let pl = self.station_placement(slot)?;
            let pat = library::placement_pattern(&pl, &self.antennas, self.station_ground(slot))?;
            Some((pat, pl))
        };
        StationAntennas {
            centre: pattern(0),
            far: pattern(1).and_then(|(pat, pl)| {
                let at = self.stations[1]
                    .as_ref()
                    .and_then(|pick| self.locations.find_id(&pick.location))
                    .map(|i| self.locations.items()[i].center)?;
                Some((at, pat, pl))
            }),
        }
    }

    /// Where the Propagation models antennas and noise come from, one line each.
    fn models2_station_lines(&self) -> Vec<String> {
        let ant = self.station_antennas();
        let (tx, rx) = if self.tx_is_a { ("A", "B") } else { ("B", "A") };
        let has_ant = |name: &str| match name {
            "A" => ant.centre.is_some(),
            _ => ant.far.is_some(),
        };
        let has_noise = |name: &str| {
            self.station_noise(if name == "A" { 0 } else { 1 })
                .is_some()
        };
        let antenna = |name: &str| {
            if has_ant(name) {
                format!("station {name}'s antenna placement, by take-off angle")
            } else {
                format!("station {name} has no antenna placement: isotropic, 0 dBi")
            }
        };
        let mut v = vec![
            format!("Transmit antenna: {}.", antenna(tx)),
            format!("Receive antenna: {}.", antenna(rx)),
            format!(
                "Noise at the receiver: {}.",
                if has_noise(rx) {
                    format!("station {rx}'s noise mode")
                } else {
                    format!("station {rx} has no noise mode: rural man-made noise")
                }
            ),
        ];
        if !self.models2_map_requested() {
            return v;
        }
        if self.tx_is_a {
            v.push("On the map, station B's antenna and noise apply only at B; every other point is an isotropic receiver with rural noise.".to_owned());
        } else {
            v.push("On the map, station B's antenna applies only at B; every other point is an isotropic transmitter.".to_owned());
        }
        v
    }

    /// Use the same local SoilGrids estimates as propagation runs. No network
    /// operations are performed when inspecting or changing a slice.
    fn slice_soil_points(&self) -> Vec<(LatLon, f64, f64)> {
        let mut points = Vec::new();
        for loc in self.locations.items() {
            if let Some(g) = loc.soil.soilgrids_for(loc.center) {
                points.push((g.at, g.eps_r, g.sigma));
            }
        }
        for station in &self.adhoc {
            if let Some(g) = station.at.and_then(|p| station.soil.soilgrids_for(p)) {
                points.push((g.at, g.eps_r, g.sigma));
            }
        }
        let cache = self.models2.soil_cache.lock().unwrap();
        points.extend(cache.iter().filter_map(|(&(lat, lon), value)| {
            value.map(|(e, s)| (LatLon::new(lat as f64 / 20., lon as f64 / 20.), e, s))
        }));
        points
    }

    fn slice_with_buttons(&mut self, ui: &mut egui::Ui, indicator: &mut slice::MapIndicator) {
        let rect = ui.available_rect_before_wrap();
        self.slice_panel(ui, indicator);
        self.view_windows.expand_pane(ui, &mut self.expanded, Expanded::Slice, Some(rect.left_top() + Vec2::splat(3.)));
        if self.view_windows.contains(Expanded::Slice) {
            return;
        }
        let x = Rect::from_min_size(Pos2::new(rect.right() - 24., rect.top() + 2.), Vec2::splat(20.));
        let response = ui.allocate_rect(x, Sense::click());
        if paint_close_button(ui, response, "Close slice view") {
            self.slice_open = false;
            self.expanded = None;
        }
    }

    fn slice_panel(&mut self, ui: &mut egui::Ui, indicator: &mut slice::MapIndicator) {
        let rect = ui.available_rect_before_wrap();
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        self.slice_hover_km = None;
        if rect.height() < 60.0 || rect.width() < 150.0 {
            return;
        }
        if self.coincident_stations() {
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr("A and B coincide. Select a different station to show a path."),
                egui::FontId::proportional(crate::MIN_FONT_PT),
                Color32::LIGHT_GRAY,
            );
            return;
        }
        // Zoom about the pointer (scroll through the same dead zone as the map,
        // or pinch). Drag controls depend on the visible trace layers.
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let at = response.hover_pos().unwrap_or(rect.center());
            let now_i = std::time::Instant::now();
            if scroll != 0.0 {
                if self
                    .slice_scroll_at
                    .is_some_and(|t| now_i.duration_since(t) > Duration::from_millis(250))
                {
                    self.slice_scroll_accum = 0.0;
                }
                self.slice_scroll_accum += scroll;
                self.slice_scroll_at = Some(now_i);
                if self.slice_scroll_accum.abs() >= SCROLL_DEAD_ZONE {
                    let f = (self.slice_scroll_accum * 0.0025).exp();
                    self.slice_view.zoom_about(f, at, rect.center());
                    self.slice_scroll_accum = 0.0;
                }
            }
            if (pinch - 1.0).abs() > 1e-3 {
                self.slice_view.zoom_about(pinch, at, rect.center());
            }
        }
        self.refresh_terrain_result();
        self.sync_feeds();
        let now = Utc::now();
        let year = Wmm::decimal_year(now);
        let (az_path, max_km) = self.slice_path();
        let target_km = self.slice_target_km();
        let clim = self.climatology_grids(&[]);
        let anom = self.anomaly_grids(&[]);
        let sl = self.slice_l;
        let b_terrain = self.station_b_terrain().filter(|_| self.slice_terrain_b);
        let models = self.models2_hops(az_path, max_km, target_km);
        let model_layers = self.model.any_layer()
            || !self.slice_heights.is_empty()
            || !models.is_empty();
        let soil_points =
            if self.slice_soil && self.slice_soil_source == slice::SoilSource::Combined {
                self.slice_soil_points()
            } else {
                Vec::new()
            };
        let key = SliceKey {
            lat_bits: self.center.lat.to_bits(),
            lon_bits: self.center.lon.to_bits(),
            az_bits: az_path.to_bits(),
            max_km_bits: max_km.to_bits(),
            target_bits: target_km.map(f64::to_bits),
            midpoints: self.slice_midpoints,
            layers: sl,
            minute: now.timestamp() / 60,
            feeds: [
                self.feeds.ovation.generation(),
                self.feeds.drap.generation(),
                self.feeds.glotec.generation(),
                self.feeds.stations.generation(),
                self.feeds.gim.generation(),
                self.feeds.wamipe.generation(),
                self.feeds.geospace.generation().rotate_left(16)
                    ^ self.feeds.efield_1d.generation().rotate_left(32)
                    ^ self.feeds.efield_3d.generation().rotate_left(48),
            ],
            extra: self.slice_extra.clone(),
            flags: [
                self.slice_soil,
                self.slice_terrain_a,
                self.slice_terrain_b,
                self.slice_borders,
                model_layers,
            ],
            soil_source: self.slice_soil_source,
            soil_points,
            more: [
                self.feeds.soil_moisture.generation(),
                self.feeds.wam_anomaly.generation(),
                self.model.f_mhz.to_bits(),
            ],
            clim_gen: clim.as_ref().map_or(0, |c| c.0) ^ (anom.as_ref().map_or(0, |a| a.0) << 32),
            terrain_gen: self.terrain_gen,
            takeoff_bits: self.takeoff_min_deg.to_bits(),
            height: self.slice_height,
        };
        if self.slice_cache.as_ref().is_none_or(|(k, _)| *k != key) {
            let frame = self.dipole_frame(year);
            let ovation = sl.aurora.then(|| self.feeds.ovation.data()).flatten();
            let drap = sl.drap.then(|| self.feeds.drap.data()).flatten();
            let glotec = self.feeds.glotec.data();
            let stations = sl.ionosondes.then(|| self.feeds.stations.data()).flatten();
            let gim_maps = sl.gim.then(|| self.feeds.gim.data()).flatten();
            let gim_grid = gim_maps
                .as_deref()
                .and_then(|m| m.index_for_time_of_day(now.timestamp()).map(|i| &m.maps[i]));
            let wam = self.wamipe_now();
            let wamipe_tec = wam
                .as_deref()
                .and_then(|f| f.tec.as_ref())
                .filter(|_| sl.wamipe_tec);
            let wamipe_fof2 = wam
                .as_deref()
                .and_then(|f| f.fof2.as_ref())
                .filter(|_| sl.wamipe_fof2);
            let wamipe_hmf2 = wam
                .as_deref()
                .and_then(|f| f.hmf2.as_ref())
                .filter(|_| sl.wamipe_fof2);
            let moisture = self.feeds.soil_moisture.data();
            // The further maps are worked out here, for the slice alone.
            let wmm_now = self.wmm.at(year);
            let fh = |lat: f64, lon: f64, h: f64| {
                wmm_now.field(LatLon::new(lat, lon), h).gyrofrequency_mhz()
            };
            let wam_all = self.feeds.wamipe.data();
            let wam_maps = wam_all.as_deref().and_then(wamipe_maps);
            let profiles = wam_all.as_ref().and_then(|w| w.profiles.as_ref()?.now.clone());
            let swpc = self.feeds.wam_anomaly.data();
            let wanted: HashSet<u32> = self
                .slice_extra
                .iter()
                .filter_map(|r| match r {
                    Raster::Model(k) => Some(k.slot),
                    _ => None,
                })
                .collect();
            let model_maps: Vec<(u32, Arc<ModelMaps>)> = wanted
                .into_iter()
                .filter_map(|slot| Some((slot, self.model_maps(slot)?.1)))
                .collect();
            let made: Vec<(String, realtime::LatLonGrid, Colormap, &'static str)> = self
                .slice_extra
                .iter()
                .filter_map(|r| {
                    let (grid, map, unit) = match r {
                        Raster::Glotec(k) => {
                            (k.grid(glotec.as_deref()?, &fh)?, k.colormap(), k.unit())
                        }
                        Raster::Wamipe(k) => {
                            (k.grid(wam_maps.as_ref()?, &fh)?, k.colormap(), k.unit())
                        }
                        Raster::WamProfile(k) => {
                            use realtime::ProfileLayer as P;
                            let p = profiles.as_deref()?;
                            let g = match k {
                                P::FoE => &p.fo_e,
                                P::HmE => &p.hm_e,
                                P::FoF1 => &p.fo_f1,
                                P::HmF1 => &p.hm_f1,
                                P::YmF2 => &p.ym_f2,
                            };
                            (
                                g.with(g.values.clone()),
                                k.colormap(),
                                match k {
                                    P::FoE | P::FoF1 => "MHz",
                                    _ => "km",
                                },
                            )
                        }
                        Raster::Magnetic(k) => {
                            let m = self.feeds.magnetic(*k).data()?;
                            (m.grid.with(m.grid.values.clone()), k.colormap(), k.unit())
                        }
                        Raster::Model(k) => {
                            let m = &model_maps.iter().find(|(slot, _)| *slot == k.slot)?.1;
                            let (g, o) = (m.grids.get(k.out as usize)?, k.output()?);
                            (g.with(g.values.clone()), m.scales[k.out as usize].0, o.unit)
                        }
                        Raster::AnomSwpcTec | Raster::AnomSwpcMuf => {
                            use crate::swpcanom::{MUF_FULL, TEC_FULL};
                            let a = swpc.as_deref()?;
                            let (g, full, unit) = if *r == Raster::AnomSwpcTec {
                                (&a.tec, TEC_FULL, "TECU")
                            } else {
                                (&a.muf, MUF_FULL, "MHz")
                            };
                            (
                                g.with(g.values.clone()),
                                Colormap::Difference { full: full as i16 },
                                unit,
                            )
                        }
                        _ => return None,
                    };
                    Some((r.slice_title(), grid, map, unit))
                })
                .collect();
            let inputs = SliceInputs {
                center: self.center,
                az_deg: az_path,
                max_km,
                layers: &sl,
                subsolar: sun::subsolar_point(now),
                frame: &frame,
                wmm: &self.wmm,
                year,
                land_mask: &self.land_mask,
                borders: self.slice_borders.then(borders::land_boundaries),
                terrain: self.terrain_result.as_deref(),
                takeoff_min_deg: self.takeoff_min_deg,
                ovation: ovation.as_deref(),
                drap: drap.as_deref(),
                glotec: glotec.as_deref().filter(|_| sl.wants_glotec()),
                stations: stations.as_deref().map(|v| v.as_slice()),
                gim: gim_grid,
                wamipe_tec,
                wamipe_fof2,
                wamipe_hmf2,
                climatology: clim.as_ref().map(|c| c.1.as_ref()),
                anomalies: anom
                    .as_ref()
                    .map(|a| {
                        a.1.present_for(&sl)
                            .into_iter()
                            .filter_map(|(name, g, from_glotec)| {
                                let hm = if from_glotec {
                                    glotec.as_deref().map(|g| &g.hmf2)
                                } else {
                                    wam.as_deref().and_then(|f| f.hmf2.as_ref())
                                };
                                Some((name, g, hm?))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                noise_map: {
                    let (lo, hi) = crate::climatology::noise_range(self.model.f_mhz);
                    Colormap::Noise { lo, hi }
                },
                height_range: self.slice_height,
                target_km,
                midpoint: self.slice_midpoints,
                model_layers,
                terrain_a: self.slice_terrain_a,
                terrain_b: b_terrain.as_deref().zip(target_km),
                soil: self.slice_soil.then_some(self.slice_soil_source),
                soil_points: &predict::GroundPoints(key.soil_points.clone()),
                moisture: moisture.as_deref(),
                soil_moisture: moisture
                    .as_deref()
                    .map(|m| &*m.grid)
                    .filter(|_| sl.soil_moisture),
                extras: made
                    .iter()
                    .map(|(n, g, m, unit)| (n.clone(), g, *m, *unit))
                    .collect(),
            };
            let t0 = std::time::Instant::now();
            let data = slice::build(&inputs);
            log::debug!(
                "slice build took {:.1} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            );
            self.slice_cache = Some((key, data));
        }
        let layer_views = self.slice_layer_views(az_path, max_km);
        let section = raytraces::Section {
            center: self.center,
            az_deg: az_path,
            max_km,
        };
        self.raytraces.raster_slices.poll(ui.ctx(), &self.ray_maps, section);
        let traces = self.raytraces.visible(section);
        let half_width = slice::cross_track_extent(&traces);
        // Keep the chosen camera while a new bearing range is loading.
        self.slice_view.interact(
            &response,
            half_width.is_some() || self.raytraces.raster_slices.loading(),
        );
        let half_width = self.slice_view.surface_width(half_width, max_km);
        slice::Surface::update(
            &mut self.slice_surface,
            ui.ctx(),
            &self.basemap,
            section,
            half_width,
        );
        if let Some((_, data)) = &self.slice_cache {
            let painter = ui.painter_at(rect);
            let mut hover = slice::Hover::new(response.hover_pos().filter(|_| !response.dragged()));
            for layer in &traces {
                self.slice_rays.entry(layer.id).or_default().sync(
                    self.raytraces.revision, self.raytraces.raster_slices.generation,
                );
            }
            self.slice_hover_km = slice::draw(
                &painter,
                rect,
                data,
                self.slice_curved,
                &self.style,
                &mut hover,
                Some(indicator),
                &layer_views,
                &self.models2_hops(az_path, max_km, target_km),
                &traces,
                self.raytraces.color_by,
                self.slice_density.layer(),
                self.slice_surface.as_ref(),
                self.slice_view,
                Some(&self.slice_rays),
            );
            if !response.dragged() {
                hover.show(response);
            }
        } else {
            self.slice_hover_km = None;
        }
        self.slice_view
            .controls(ui, rect, self.slice_density.layer().is_some(), half_width);
    }
}

/// A small "x" button drawn directly with the painter (the default font has no
/// reliable glyph for it). Returns true when clicked.
/// An unsaved point as it is shown in station B's search box.
/// WAM-IPE's nowcast in GloTEC's form, with the hourly grid of at least an
/// hour (and at most three) before it for the rates.
fn wamipe_maps(w: &crate::wamipe::WamIpe) -> Option<realtime::Glotec> {
    let maps = |f: &IonoFile, prev| {
        realtime::Glotec::from_parts(
            f.tec.as_ref()?,
            f.fof2.as_ref()?,
            f.hmf2.as_ref()?,
            f.valid.map(|v| v.timestamp()),
            prev,
        )
    };
    let prev = w.now.valid.and_then(|now| {
        w.hours
            .iter()
            .rev()
            .find(|h| {
                h.valid
                    .is_some_and(|v| (now - v).num_seconds() >= 3600 && (now - v).num_hours() < 3)
            })
            .and_then(|h| maps(h, None))
            .map(Arc::new)
    });
    maps(&w.now, prev)
}

/// A config's bands for one layer at the slice's distances.
type SliceBands = Arc<Vec<crate::ionomodel::Bands>>;

/// What a config's slice bands were computed for.
#[derive(Clone, PartialEq)]
struct SliceBandKey {
    config: crate::ionoconfig::IonoConfig,
    drivers: crate::ionomodel::Drivers,
    center: (f64, f64),
    az: f64,
    max_km: f64,
}

/// The maps of one model config, in the order of its outputs.
struct ModelMaps {
    grids: Vec<realtime::LatLonGrid>,
    /// Colour map and legend computed together, once per grid.
    scales: Vec<(Colormap, String)>,
    /// What the model ran on.
    note: String,
}

/// What kind of map a raster layer is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RasterCategory {
    Raytrace,
    RealtimeIonosphere,
    RealtimeGround,
    RealtimeMagnetic,
    Model,
    Climatology,
    Anomaly,
}

impl RasterCategory {
    fn label(self) -> &'static str {
        match self {
            RasterCategory::Raytrace => "Raytracing",
            RasterCategory::RealtimeIonosphere => "Realtime ionosphere",
            RasterCategory::RealtimeGround => "Realtime ground",
            RasterCategory::RealtimeMagnetic => "Realtime geomagnetic",
            RasterCategory::Model => "Ionosphere model",
            RasterCategory::Climatology => "Climatology",
            RasterCategory::Anomaly => "Anomaly",
        }
    }

    fn color(self) -> Color32 {
        match self {
            RasterCategory::Raytrace => Color32::from_rgb(94, 210, 218),
            RasterCategory::RealtimeIonosphere => Color32::from_rgb(110, 190, 255),
            RasterCategory::RealtimeGround => Color32::from_rgb(120, 210, 140),
            RasterCategory::RealtimeMagnetic => Color32::from_rgb(200, 150, 255),
            RasterCategory::Model => Color32::from_rgb(255, 170, 90),
            RasterCategory::Climatology => Color32::from_rgb(230, 190, 90),
            RasterCategory::Anomaly => Color32::from_rgb(240, 130, 130),
        }
    }
}

/// The raster layers: one is drawn at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, serde::Serialize, serde::Deserialize)]
enum Raster {
    #[serde(skip)]
    Raytrace(raytraces::map::Output),
    Aurora,
    Drap,
    Tec,
    Fof2,
    Gim,
    WamipeTec,
    WamipeFof2,
    /// A further map from the GloTEC file.
    Glotec(realtime::GlotecLayer),
    /// The same from WAM-IPE's files.
    Wamipe(realtime::GlotecLayer),
    /// An E or F1 map from WAM-IPE's profiles.
    WamProfile(realtime::ProfileLayer),
    /// One of SWPC's geomagnetic maps.
    Magnetic(crate::geomag::MagLayer),
    /// One map of a Library ionosphere model config.
    Model(crate::ionomodel::ModelLayer),
    /// A horizontal slice or height integral of a 3D electron density field.
    Density(DensitySource),
    SoilMoisture,
    ClimCcir,
    ClimUrsi,
    ClimFoes,
    ClimNoiseAtmos,
    ClimNoiseTotal,
    AnomGlotecCcir,
    AnomGlotecUrsi,
    AnomWamipeCcir,
    AnomWamipeUrsi,
    AnomSwpcTec,
    AnomSwpcMuf,
}

impl Raster {
    /// In the order of the picker, a category at a time.
    fn all() -> Vec<Raster> {
        use realtime::GlotecLayer as G;
        let g = |a: &[G]| a.iter().map(|k| Raster::Glotec(*k)).collect::<Vec<_>>();
        let mut v = vec![Raster::Aurora, Raster::Drap, Raster::Tec, Raster::Fof2];
        v.extend(g(&[G::NmF2, G::HmF2, G::FxF2, G::M3000, G::Muf3000, G::Fot3000, G::Slab, G::HmF2Gradient]));
        v.extend(g(&[G::TecRate, G::Fof2Rate, G::HmF2Rate, G::Muf3000Rate, G::SlabRate]));
        v.extend([
            Raster::Gim,
            Raster::Density(DensitySource::WamIpe),
            Raster::WamipeTec,
            Raster::WamipeFof2,
        ]);
        v.extend(G::ALL.into_iter().filter(|k| !k.needs_anomaly()).map(Raster::Wamipe));
        v.extend(realtime::ProfileLayer::ALL.map(Raster::WamProfile));
        v.extend(crate::geomag::MagLayer::ALL.map(Raster::Magnetic));
        v.push(Raster::SoilMoisture);
        v.extend([Raster::ClimCcir, Raster::ClimUrsi, Raster::ClimFoes, Raster::ClimNoiseAtmos, Raster::ClimNoiseTotal]);
        v.extend([Raster::AnomGlotecCcir, Raster::AnomGlotecUrsi]);
        v.extend(g(&[G::TecAnomaly, G::TecPercent, G::TecAnomalyRate]));
        v.extend([Raster::AnomWamipeCcir, Raster::AnomWamipeUrsi, Raster::AnomSwpcTec, Raster::AnomSwpcMuf]);
        debug_assert_eq!(v.iter().filter(|r| matches!(r, Raster::Glotec(_))).count(), G::ALL.len());
        v.extend(DensitySource::BUILTINS.map(Raster::Density));
        // Every map of every saved model config that is computed.
        for e in crate::ionomodel::entries() {
            if crate::ionomodel::supports_density(&e.config) {
                v.push(Raster::Density(DensitySource::Saved(e.slot)));
            }
            v.extend((0..e.outputs.len()).map(|out| {
                Raster::Model(crate::ionomodel::ModelLayer { slot: e.slot, out: out as u16 })
            }));
        }
        v
    }

    fn slice_title(self) -> String {
        let fixed = match self {
            Raster::Raytrace(k) => return format!("{} ({})", k.parameter(), k.dataset()),
            Raster::Wamipe(k) => return k.label().replace("GloTEC", "WAM-IPE"),
            Raster::Model(k) => return k.label(),
            Raster::Density(DensitySource::WamIpe) => "WAM-IPE electron density (live)",
            Raster::Density(source) => return format!("Electron density · {}", source.label()),
            Raster::WamProfile(k) => k.label(),
            Raster::Magnetic(k) => k.label(),
            Raster::Aurora => "Aurora probability (SWPC OVATION)",
            Raster::Drap => "D-region absorption (SWPC D-RAP)",
            Raster::Tec => "Total electron content (SWPC GloTEC)",
            Raster::Fof2 => "foF2 from GloTEC NmF2",
            Raster::Gim => "GIM TEC (UPC rapid IONEX)",
            Raster::WamipeTec => "WAM-IPE TEC (NOAA NOMADS)",
            Raster::WamipeFof2 => "WAM-IPE foF2 from NmF2",
            Raster::Glotec(k) => k.label(),
            Raster::SoilMoisture => "Soil moisture content (ECMWF)",
            Raster::ClimCcir => "foF2 median, CCIR coefficients",
            Raster::ClimUrsi => "foF2 median, URSI-88 coefficients",
            Raster::ClimFoes => "Sporadic E foEs, median",
            Raster::ClimNoiseAtmos => "Atmospheric noise (CCIR 322)",
            Raster::ClimNoiseTotal => "Total noise (CCIR 322 + ITU-R P.372)",
            Raster::AnomGlotecCcir => "GloTEC foF2 − CCIR",
            Raster::AnomGlotecUrsi => "GloTEC foF2 − URSI-88",
            Raster::AnomWamipeCcir => "WAM-IPE foF2 − CCIR",
            Raster::AnomWamipeUrsi => "WAM-IPE foF2 − URSI-88",
            Raster::AnomSwpcTec => "WAM-IPE TEC anomaly (SWPC)",
            Raster::AnomSwpcMuf => "WAM-IPE MUF anomaly (SWPC)",
        };
        fixed.to_owned()
    }

    fn hint(self) -> String {
        let fixed = match self {
            Raster::Raytrace(k) if k.empty => "No data for this output in the completed raytrace.",
            Raster::Raytrace(_) => "Select this raytrace output and hover over a cell for link details.",
            Raster::Wamipe(k) => {
                return k
                    .hint()
                    .replace("as GloTEC gives it", "as WAM-IPE gives it")
                    .replace("over the last hour", "since the hourly grid before the nowcast, per hour")
            }
            Raster::WamProfile(k) => k.hint(),
            Raster::Magnetic(k) => k.hint(),
            Raster::Model(k) => return k.hint(),
            Raster::Density(DensitySource::WamIpe) => "Realtime electron density from WAM-IPE’s ipe10 nowcast. Set both handles to one height for density or select a range for vertical electron content.",
            Raster::Density(_) => "Set both handles to the same height for density, or select a range for vertical electron content.",
            Raster::Aurora => "Latest OVATION Prime output, 1° grid, about every 5 minutes.",
            Raster::Drap => "Highest affected frequency from the D-RAP model, 2°×4° grid.",
            Raster::Tec => "GloTEC 2.5°×5° grid, a map every 10 minutes.",
            Raster::Fof2 => "foF2 = 8.98·√NmF2, from the GloTEC grid.",
            Raster::Gim => "UPC-IonSAT rapid global ionosphere map, 2.5°×5°, 15-minute maps in IONEX format decoded from the .Z archive; one to two days behind real time, shown at the same UT.",
            Raster::Glotec(k) => k.hint(),
            Raster::WamipeTec => "NOAA's Whole Atmosphere Model – Ionosphere Plasmasphere Electrodynamics forecast system: 5-minute ipe05 output on a 2°×4° grid, from NCEP NOMADS (the real-time run first, else the forecast run; CCMC's iSWA mirror as fallback). One grid per hour of today is fetched too, for the propagation models' day tables.",
            Raster::WamipeFof2 => "foF2 = 8.98·√NmF2 from the WAM-IPE grid; with its hmF2 it corrects the propagation models' F2 layer alongside GloTEC and the ionosondes.",
            Raster::SoilMoisture => "Water content of the top 7 cm of soil from ECMWF's deterministic forecast (IFS, 0.25° grid, open data). Uses the latest available run and the 3-hour step valid at or just before the current time.",
            Raster::ClimCcir => "F2-layer critical frequency from the CCIR (Oslo 1966) coefficient maps, fitted to ionosonde records of the 1950s and 1960s. What prediction programs such as VOACAP work from.",
            Raster::ClimUrsi => "The 1988 URSI replacement for the CCIR foF2 maps, with better values over the oceans.",
            Raster::ClimFoes => "Median sporadic-E critical frequency from the coefficient maps VOACAP uses.",
            Raster::ClimNoiseAtmos => "Median noise from lightning, from the CCIR Report 322 maps, for the local time of each point.",
            Raster::ClimNoiseTotal => "The atmospheric noise with the P.372 man-made and galactic noise added, as power.",
            Raster::AnomGlotecCcir | Raster::AnomGlotecUrsi | Raster::AnomWamipeCcir | Raster::AnomWamipeUrsi => "How far the live foF2 is from the monthly median, as a percent of the median.",
            Raster::AnomSwpcTec | Raster::AnomSwpcMuf => "SWPC's own WAM-IPE anomaly map. The WAM-IPE data files carry no anomaly, so it is read back out of the picture SWPC publishes, by its colour scale: values come in steps of about 3 TECU or 2.6 MHz and stop at the ends of SWPC's scale.",
        };
        fixed.to_owned()
    }

    fn category(self) -> RasterCategory {
        match self {
            Raster::Raytrace(_) => RasterCategory::Raytrace,
            Raster::Aurora
            | Raster::Drap
            | Raster::Tec
            | Raster::Fof2
            | Raster::Gim
            | Raster::WamipeTec
            | Raster::WamipeFof2 => RasterCategory::RealtimeIonosphere,
            Raster::Wamipe(_) | Raster::WamProfile(_) | Raster::Density(DensitySource::WamIpe) => RasterCategory::RealtimeIonosphere,
            Raster::Glotec(k) => {
                use realtime::GlotecLayer as G;
                if matches!(k, G::TecAnomaly | G::TecPercent | G::TecAnomalyRate) {
                    RasterCategory::Anomaly
                } else {
                    RasterCategory::RealtimeIonosphere
                }
            }
            Raster::SoilMoisture => RasterCategory::RealtimeGround,
            Raster::Magnetic(_) => RasterCategory::RealtimeMagnetic,
            Raster::Model(_) | Raster::Density(_) => RasterCategory::Model,
            Raster::ClimCcir
            | Raster::ClimUrsi
            | Raster::ClimFoes
            | Raster::ClimNoiseAtmos
            | Raster::ClimNoiseTotal => RasterCategory::Climatology,
            _ => RasterCategory::Anomaly,
        }
    }

    fn uses_glotec(self) -> bool {
        matches!(
            self,
            Raster::Tec
                | Raster::Fof2
                | Raster::Glotec(_)
                | Raster::AnomGlotecCcir
                | Raster::AnomGlotecUrsi
        )
    }

    fn uses_wamipe(self) -> bool {
        matches!(
            self,
            Raster::WamipeTec
                | Raster::WamipeFof2
                | Raster::Wamipe(_)
                | Raster::WamProfile(_)
                | Raster::Density(DensitySource::WamIpe)
                | Raster::AnomWamipeCcir
                | Raster::AnomWamipeUrsi
        )
    }

    fn is_on(self, l: &Layers) -> bool {
        let mut l = *l;
        match self {
            Raster::Glotec(k) => l.glotec_extra == Some(k),
            Raster::Wamipe(k) => l.wamipe_extra == Some(k),
            Raster::WamProfile(k) => l.wamipe_profile == Some(k),
            Raster::Magnetic(k) => l.magnetic == Some(k),
            Raster::Model(k) => l.model == Some(k),
            Raster::Density(source) => l.density == Some(source),
            _ => self.flag(&mut l).is_some_and(|f| *f),
        }
    }

    /// Turn the layer on or off.
    fn set(self, l: &mut Layers, on: bool) {
        if let Raster::Glotec(k) = self {
            if on {
                l.glotec_extra = Some(k);
            } else if l.glotec_extra == Some(k) {
                l.glotec_extra = None;
            }
        } else if let Raster::Wamipe(k) = self {
            if on {
                l.wamipe_extra = Some(k);
            } else if l.wamipe_extra == Some(k) {
                l.wamipe_extra = None;
            }
        } else if let Raster::WamProfile(k) = self {
            if on {
                l.wamipe_profile = Some(k);
            } else if l.wamipe_profile == Some(k) {
                l.wamipe_profile = None;
            }
        } else if let Raster::Magnetic(k) = self {
            if on {
                l.magnetic = Some(k);
            } else if l.magnetic == Some(k) {
                l.magnetic = None;
            }
        } else if let Raster::Density(source) = self {
            if on {
                l.density = Some(source);
            } else if l.density == Some(source) {
                l.density = None;
            }
        } else if let Raster::Model(k) = self {
            if on {
                l.model = Some(k);
            } else if l.model == Some(k) {
                l.model = None;
            }
        } else if let Some(f) = self.flag(l) {
            *f = on;
        }
    }

    /// The layer's switch, when it has one of its own.
    fn flag(self, l: &mut Layers) -> Option<&mut bool> {
        Some(match self {
            Raster::Raytrace(_)
            | Raster::Glotec(_)
            | Raster::Wamipe(_)
            | Raster::WamProfile(_)
            | Raster::Magnetic(_)
            | Raster::Density(_)
            | Raster::Model(_) => {
                return None
            }
            Raster::Aurora => &mut l.aurora,
            Raster::Drap => &mut l.drap,
            Raster::Tec => &mut l.tec,
            Raster::Fof2 => &mut l.fof2,
            Raster::Gim => &mut l.gim,
            Raster::WamipeTec => &mut l.wamipe_tec,
            Raster::WamipeFof2 => &mut l.wamipe_fof2,
            Raster::SoilMoisture => &mut l.soil_moisture,
            Raster::ClimCcir => &mut l.clim_ccir,
            Raster::ClimUrsi => &mut l.clim_ursi,
            Raster::ClimFoes => &mut l.clim_foes,
            Raster::ClimNoiseAtmos => &mut l.clim_noise_atmos,
            Raster::ClimNoiseTotal => &mut l.clim_noise_total,
            Raster::AnomGlotecCcir => &mut l.anom_glotec_ccir,
            Raster::AnomGlotecUrsi => &mut l.anom_glotec_ursi,
            Raster::AnomWamipeCcir => &mut l.anom_wamipe_ccir,
            Raster::AnomWamipeUrsi => &mut l.anom_wamipe_ursi,
            Raster::AnomSwpcTec => &mut l.anom_swpc_tec,
            Raster::AnomSwpcMuf => &mut l.anom_swpc_muf,
        })
    }
}

fn load_map_settings(locations: &LocationStore) -> (f64, Option<String>, serde_json::Value) {
    let mut settings = locations
        .dir()
        .and_then(|dir| std::fs::read(dir.join("settings.json")).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or_default();
    let default = crate::cache::MAX_BYTES as f64 / 1048576.0;
    let limit = settings["cache_limit_mb"].as_f64()
        .map_or(default, |mb| mb.clamp(crate::cache::MIN_BYTES as f64 / 1048576.0, default));
    let station = settings["default_station_a"].as_str().map(str::to_owned);
    let menu = settings.get_mut("menu").map(serde_json::Value::take).unwrap_or_default();
    (limit, station, menu)
}

fn launch_station_a(
    startup: &crate::StartupOptions,
    locations: &LocationStore,
    saved_id: Option<&str>,
) -> Option<usize> {
    // --center and --locator both set center. --location may specify a placement.
    if startup.center.is_some() || startup.location.is_some() {
        return None;
    }
    locations.find_id(saved_id?)
}

fn startup_station_picker(
    ui: &mut egui::Ui,
    locations: &LocationStore,
    mut selected: Option<usize>,
) -> Option<usize> {
    let label = |i: usize| {
        let location = &locations.items()[i];
        format!("{} · {}", location.name, location.locator())
    };
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr("Station A at startup")).reveal("Station A at startup");
        ui.add_enabled_ui(!locations.is_empty(), |ui| {
            egui::ComboBox::from_id_salt("default_station_a")
                .width(260.).truncate()
                .height(320.)
                .selected_text(selected.map(label).unwrap_or_else(|| tr("None").to_owned()))
                .show_ui(ui, |ui| {
                    ui.dropdown_value(&mut selected, None, tr("None"));
                    for i in 0..locations.len() {
                        ui.dropdown_value(&mut selected, Some(i), label(i));
                    }
                });
        });
        if locations.is_empty() {
            ui.small(tr("No saved locations yet."));
        }
    });
    selected
}

fn point_text(p: LatLon) -> String {
    format!("{:.4}°, {:.4}°", p.lat, p.lon)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Expanded {
    Map(ViewKind),
    Slice,
    Charts,
    Prediction,
}

impl Expanded {
    fn toggle(self, focus: &mut Option<Self>) {
        *focus = (*focus != Some(self)).then_some(self);
    }
}

impl TrayzersApp {
    fn docked(&self, pane: Expanded) -> bool {
        self.pane_enabled(pane) && !self.view_windows.contains(pane)
    }

    // Full screen can temporarily show a hidden view. Keep the layout's
    // saved visibility flags unchanged so restoring it needs no snapshot.
    fn pane_enabled(&self, pane: Expanded) -> bool {
        let expanded = self.expanded == Some(pane);
        match pane {
            Expanded::Map(ViewKind::Azimuth) => true,
            Expanded::Map(ViewKind::Interactive) => self.interactive || expanded,
            Expanded::Map(ViewKind::Location) => self.location_view || expanded,
            Expanded::Slice => (self.slice_open || expanded) && self.slice_target.is_some(),
            Expanded::Charts => self.layers.indices || expanded,
            Expanded::Prediction => self.models2.panel.is_some(),
        }
    }
}

// Paint corner marks directly, independent of the selected language's font.
pub(crate) fn expand_button(ui: &mut egui::Ui, expanded: bool, at: Option<Pos2>) -> bool {
    expand_control(ui, expanded, at, false).clicked()
}

fn expand_control(ui: &mut egui::Ui, expanded: bool, at: Option<Pos2>, detachable: bool) -> egui::Response {
    let size = Vec2::splat(23.);
    let sense = if detachable { Sense::click_and_drag() } else { Sense::click() };
    let response = if let Some(pos) = at {
        ui.allocate_rect(Rect::from_min_size(pos, size), sense)
    } else {
        ui.allocate_response(size, sense)
    };
    let label = tr(if expanded { "Restore layout" } else { "Full screen" });
    let response = response.on_hover_ui(|ui| {
        ui.label(label);
        if detachable {
            ui.small(tr("Drag outside the window to open this view separately."));
        }
    }).on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let painter = ui.painter();
    let background = if response.hovered() { ui.visuals().selection.bg_fill } else { Color32::from_black_alpha(170) };
    painter.rect_filled(response.rect, 4., background);
    let stroke = Stroke::new(1.6, Color32::WHITE);
    for x in [-1., 1.] {
        for y in [-1., 1.] {
            let v = Vec2::new(x, y);
            let corner = response.rect.center() + v * if expanded { 2. } else { 6. };
            let arm = v * if expanded { 4. } else { -4. };
            painter.line_segment([corner, corner + Vec2::new(arm.x, 0.)], stroke);
            painter.line_segment([corner, corner + Vec2::new(0., arm.y)], stroke);
        }
    }
    response
}

pub(crate) fn back_arrow(ui: &mut egui::Ui) -> bool {
    let back = ui
        .add(egui::Button::new("").min_size(egui::vec2(36., 26.)))
        .on_hover_text(tr("Back"));
    back.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tr("Back")));
    let stroke = ui.style().interact(&back).fg_stroke;
    ui.painter().arrow(
        back.rect.center() + egui::vec2(9., 0.),
        egui::vec2(-18., 0.),
        egui::Stroke::new(1.8, stroke.color),
    );
    back.clicked()
}

/// Combine the full layer name and metadata in one tooltip, including for
/// checkbox rows where egui does not supply the elided text automatically.
pub(crate) fn row_hint(row: egui::Response, name: &str, hint: &str) -> egui::Response {
    row.on_hover_ui(|ui| {
        if hint.starts_with(name) {
            ui.label(hint);
            return;
        }
        ui.label(name);
        if !hint.is_empty() {
            ui.small(hint);
        }
    })
}

/// Leave enough room for the adjacent selector even with a long translation.
pub(crate) fn control_label(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let width = (ui.available_width() - 72. - ui.spacing().item_spacing.x).max(30.);
    ui.allocate_ui(egui::vec2(width, ui.spacing().interact_size.y), |ui| {
        ui.add(egui::Label::new(label).truncate())
    })
    .inner
}

/// Lay out the trailing controls first and give the title the remaining width.
/// A bounded row keeps the vertical alignment independent of scroll area height.
pub(crate) fn action_row<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), ui.spacing().interact_size.y),
        egui::Layout::right_to_left(egui::Align::Center),
        contents,
    )
    .inner
}

fn close_button(ui: &mut egui::Ui, tooltip: &str) -> bool {
    let response = ui.allocate_response(Vec2::splat(20.0), Sense::click());
    paint_close_button(ui, response, tooltip)
}

fn paint_close_button(ui: &egui::Ui, response: egui::Response, tooltip: &str) -> bool {
    let response = response.on_hover_text(tr(tooltip));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), tooltip));
    let rect = response.rect;
    let painter = ui.painter();
    let (bg, fg) = if response.hovered() {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 40),
            Color32::WHITE,
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(0, 0, 0, 90),
            Color32::from_gray(200),
        )
    };
    painter.rect_filled(rect, 3.0, bg);
    let r = rect.shrink(6.0);
    let stroke = Stroke::new(1.6, fg);
    painter.line_segment([r.left_top(), r.right_bottom()], stroke);
    painter.line_segment([r.right_top(), r.left_bottom()], stroke);
    response.clicked()
}

const MIN_SLICE_HEIGHT: f32 = 180.0;

fn raytrace_dock(ui: &mut egui::Ui, open: &mut bool, controls: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::right("raytrace_controls")
        .resizable(false)
        .default_size(330.0)
        .show_collapsible(ui, open, |ui| {
            ui.add_space(8.0);
            ui.heading(tr("Raytracing")).reveal("Raytracing");
            ui.separator();
            controls(ui);
        });
}

/// Anchor to the live panel boundary, including while egui animates it closed.
fn menu_handle(ui: &egui::Ui, left: bool, open: &mut bool) -> Rect {
    let area = ui.available_rect_before_wrap();
    let size = Vec2::new(18., 58.);
    let edge = if left { area.left_center() } else { area.right_center() };
    egui::Area::new(egui::Id::unique(("menu_handle", left)))
        .order(egui::Order::Foreground)
        // The area stays inside the window when the panel is fully closed.
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(edge)
        .default_size(size)
        .movable(false)
        .show(ui.ctx(), |ui| {
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let label = if *open { "Collapse this panel" } else if left { "Menu" } else { "Raytracing" };
            let response = response.on_hover_text(tr(label)).on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr(label)));
            let visuals = ui.style().interact(&response);
            ui.painter().rect_filled(rect, 5., visuals.bg_fill);
            let c = rect.center();
            let dx = if left == *open { -3. } else { 3. };
            for dy in [-6., 6.] {
                ui.painter().line_segment([c + Vec2::new(-dx, dy), c + Vec2::new(dx, 0.)], Stroke::new(2., visuals.text_color()));
            }
            if response.clicked() { *open = !*open; }
            rect
        }).inner
}

fn slice_dock(available: f32) -> egui::Panel {
    let max = (available - 96.0).max(MIN_SLICE_HEIGHT).min(available);
    egui::Panel::bottom("slice")
        .resizable(true)
        .default_size(300.0)
        .size_range(MIN_SLICE_HEIGHT.min(max)..=max)
}

impl eframe::App for TrayzersApp {
    fn on_exit(&mut self, gl: Option<&eframe::glow::Context>) {
        self.save_menu(true);
        if let Some(gl) = gl {
            self.map_rays.destroy(gl);
            self.graphs.release_unused(gl, true);
            for cache in self.slice_rays.values_mut() { cache.release(gl); }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.begin_view_frame(&ctx);
        let mut indicator = slice::MapIndicator::new(self.view_windows.contains(Expanded::Slice));
        self.main_ui(ui, frame, &mut indicator);
        self.show_view_windows(&ctx, &mut indicator);
        if let Some((_, data)) = &self.slice_cache {
            indicator.paint(data, &self.style);
        }
    }
}

impl TrayzersApp {
    fn main_ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame, indicator: &mut slice::MapIndicator) {
        let frame_start = std::time::Instant::now();
        // Keep all ordinary UI, shortcuts, worker polling and feed updates
        // out of the benchmark, including while its workers are cancelling.
        if self.benchmark.active() {
            egui::CentralPanel::default().show(ui, |ui| self.benchmark.running_ui(ui));
            return;
        }
        self.sync_feeds();
        let ctx = ui.ctx().clone();
        self.library.python.poll(&ctx);
        self.raytraces.poll(&ctx);
        self.live_verify.poll(&ctx);
        self.transfers.poll(&ctx, &mut self.raytraces, &mut self.ray_maps);
        self.ray_maps.poll(&ctx);
        self.algebra.retain_ray_outputs(&self.ray_maps, self.center, self.tx_is_a);
        self.map_rays.poll(&ctx, &self.raytraces, &self.ray_maps);
        if let Some(gl) = frame.gl() {
            let interactive = self.pane_enabled(Expanded::Map(ViewKind::Interactive));
            let location = self.pane_enabled(Expanded::Map(ViewKind::Location));
            let slice = self.pane_enabled(Expanded::Slice);
            self.map_rays.release_unused(gl, interactive, location);
            self.graphs.release_unused(gl, false);
            for cache in self.slice_rays.values_mut() { cache.release_unused(gl, slice); }
        }
        // The model configs' maps follow what is saved in the Library.
        self.iono_configs.poll_sami3();
        self.iono_configs.poll_archive();
        if crate::ionomodel::sync(self.iono_configs.items()) {
            self.algebra.retain_available();
            self.layers.density = self.layers.density.filter(|s| s.available());
            // The same slot and output can refer to a newly generated snapshot.
            self.slice_cache = None;
            self.iono_maps.retain(|_, (c, ..)| self.iono_configs.items().contains(c));
            self.slice_bands.retain(|_, (key, _)| self.iono_configs.items().contains(&key.config));
        }
        if self.layers.model.is_some_and(|k| k.output().is_none()) {
            self.layers.model = None;
        }
        self.slice_extra
            .retain(|r| !matches!(r, Raster::Model(k) if k.output().is_none()));
        self.slice_bands
            .retain(|id, _| self.iono_configs.items().iter().any(|e| &e.id == id));
        self.slice_heights.retain(|(row, src)| match src {
            LayerSource::Config { id, .. } => self.iono_configs.items().iter().any(|e| {
                &e.id == id && e.ready()
                    && crate::ionomodel::layer_support(e.model, &e.values)[row.band().index()]
            }),
            _ => true,
        });
        // Drop selections that no longer have a compatible config.
        for (i, src) in self.model.slice_layer_src.iter_mut().enumerate() {
            if let Some(crate::modelview::LayerSource::Config { id, .. }) = src {
                let ok = crate::ionomodel::entries().into_iter().any(|e| {
                    &e.config.id == id
                        && crate::ionomodel::layer_support(e.config.model, &e.config.values)
                            [crate::modelview::SliceLayer::ALL[i].band().index()]
                });
                if !ok {
                    self.model.slice_layer_on[i] = false;
                    *src = None;
                }
            }
        }
        if !self.models2.rows.is_empty() {
            self.refresh_terrain_result();
        }
        self.models2_poll(&ctx);
        // The spot filter follows the stations.
        self.spot_cfg.station_a = Some(self.center);
        self.spot_cfg.station_b = self.slice_target;
        self.save_menu(false);
        self.handle_screenshot(&ctx);
        // Antenna project files dropped on the window are imported.
        let dropped: Vec<std::path::PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        // A dropped LiDAR scan goes to the location form; the rest are
        // antenna projects.
        let (scans, dropped): (Vec<_>, Vec<_>) = dropped.into_iter().partition(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("laz") || e.eq_ignore_ascii_case("las"))
        });
        if let Some(scan) = scans.into_iter().next() {
            self.library.import_point_cloud(scan, &ctx);
        }
        if !dropped.is_empty() {
            self.import_antennas(&dropped);
            self.library.open = true;
        }
        for n in library::drain_solves(&mut self.antennas, &self.solver) {
            self.library.ant_notice = Some(n);
        }
        for n in self.library.drain_soil(&mut self.locations, &self.soil_fetch) {
            self.library.loc_notice = Some(n);
        }
        for n in self.library.drain_noise(&mut self.locations, &self.noise_fetch) {
            self.library.loc_notice = Some(n);
        }
        self.sync_adhoc();
        self.refresh_terrain_result();
        self.expanded = self.expanded.filter(|&pane| self.docked(pane));
        if self.expanded.is_some() && !egui::Popup::is_any_open(&ctx)
            && !ctx.egui_wants_keyboard_input() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.expanded = None;
        }
        if self.expanded.is_none()
            && !self.graphs.expanded()
            && !self.live_verify.expanded()
            && !self.library.expanded()
        {
            egui::Panel::bottom("utility")
                .resizable(false)
                .show(ui, |ui| self.utility_bar(ui));
        }
        if let Some(view) = self.transfers.dialog(&ctx, &mut self.raytraces, &self.ray_maps) {
            self.graphs.open = false;
            self.live_verify.open = false;
            self.job_log.open = false;
            self.library.open = false;
            self.settings_open = false;
            self.benchmark.open = false;
            self.show_raytrace(view);
        }
        if !self.settings_open {
            self.shortcuts.cancel_recording();
        }
        if !self.shortcuts.recording() {
            self.find_shortcut(ui);
        }

        // The cache is counted, and trimmed to its limit, now and then.
        if self.cache_checked.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) {
            self.cache_checked = Some(std::time::Instant::now());
            crate::cache::set_limit((self.cache_limit_mb * 1048576.0) as u64);
            let c = self.ctx.clone();
            crate::cache::check(move || c.request_repaint());
        }
        let actions = {
            let terrain_state = self.terrain_state_fn();
            let mut shared = library::Shared {
                locations: &mut self.locations,
                antennas: &mut self.antennas,
                solver: &self.solver,
                iono: &mut self.iono_configs,
                wam: &self.feeds.wamipe,
                indices: self.feeds.indices.data(),
                peaks: crate::ionoconfig::peaks::Feeds { glotec: self.feeds.glotec.data(), wam: self.feeds.wamipe.data() },
                tiles: &self.tiles,
                map_center: self.center,
                terrain_state: &terrain_state,
                soil_fetch: &self.soil_fetch,
                noise_fetch: &self.noise_fetch,
                dem: &self.dem_fetch,
            };
            if self.library.open {
                let mut acts = Vec::new();
                egui::CentralPanel::default().show(ui, |ui| {
                    acts = self.library.show(ui, &mut shared);
                });
                acts
            } else {
                Vec::new()
            }
        };
        let library_shown = self.library.open || !actions.is_empty();
        for a in actions {
            match a {
                LibAction::FetchTerrain(id) => {
                    self.terrain_failed.remove(&id);
                    self.apply_staged_terrain();
                    self.request_terrain(&id);
                }
                LibAction::FetchTerrainAt { id, center, height_m } => {
                    self.request_terrain_at(&id, center, height_m);
                }
                LibAction::PlacementsChanged => {
                    // A saved placement or a moved location gets another try.
                    self.terrain_failed.clear();
                    self.apply_staged_terrain();
                    self.slice_b_terrain = None;
                    self.refresh_station_placements();
                    self.ensure_placement_terrain();
                }
            }
        }
        if library_shown {
            self.benchmark.open = false;
            self.graphs.open = false;
            self.live_verify.open = false;
            self.job_log.open = false;
            self.settings_open = false;
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        if self.benchmark.open {
            let busy = self.ray_maps.running() || self.raytraces.running() || self.live_verify.running();
            let wam = self.live_density();
            let stations = self.stations.each_ref().map(|pick| {
                pick.as_ref().map(|p| (p.location.as_str(), p.placement.as_deref()))
            });
            let run = egui::CentralPanel::default().show(ui, |ui| {
                self.benchmark.show(
                    ui, &self.locations, self.iono_configs.items(), &self.antennas,
                    wam.as_ref(), stations, busy,
                )
            }).inner;
            if let Some(index) = run {
                let mut benchmark = std::mem::take(&mut self.benchmark);
                benchmark.start(
                    index, &self.locations, self.iono_configs.items(), &self.antennas, wam.as_ref(),
                    |input, time| self.ray_drivers_at(input, time),
                    |d| self.model_env(d), self.ray_ground(), Arc::clone(&self.voa),
                    busy,
                );
                self.benchmark = benchmark;
                ctx.request_repaint();
            }
            return;
        }
        if self.graphs.open {
            let mut graphs = std::mem::take(&mut self.graphs);
            egui::CentralPanel::default().show(ui, |ui| graphs.show(ui, self));
            self.graphs = graphs;
            return;
        }
        if self.live_verify.open {
            let available = self.live_density();
            let input = egui::CentralPanel::default().show(ui, |ui| {
                let sources = raytraces::verify::LocationSources {
                    stations: [Some(self.center), self.slice_target],
                    saved: self.locations.items(),
                };
                self.live_verify.show(ui, self.iono_configs.items(), available, sources)
            }).inner;
            if let Some(inputs) = input {
                let now = Utc::now();
                let scenarios = inputs.into_iter().map(|input| {
                    let drivers = self.ray_drivers_at(&input, now);
                    let env = self.model_env(&drivers);
                    raytraces::verify::Scenario { input, drivers, env }
                }).collect();
                self.live_verify.start(scenarios, self.ray_ground(), now);
                ctx.request_repaint();
            }
            return;
        }
        if self.job_log.open {
            egui::CentralPanel::default().show(ui, |ui| self.job_log.show(ui));
            return;
        }
        if self.settings_open {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.settings_page(ui));
            });
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        self.workspace_shortcuts(&ctx);
        if !self.pane_enabled(Expanded::Slice) {
            self.slice_hover_km = None;
        }
        if let Some(pane) = self.expanded {
            self.spots.set_config(&self.spot_cfg);
            self.sync_slice_density(&ctx);
            egui::CentralPanel::default().show(ui, |ui| match pane {
                Expanded::Slice => self.slice_with_buttons(ui, indicator),
                Expanded::Charts => self.charts_panel(ui),
                Expanded::Prediction => self.models2_panel(ui),
                Expanded::Map(_) => {
                    if !self.view_windows.contains(Expanded::Slice) {
                        self.slice_hover_km = None;
                    }
                    self.map_area(&ctx, ui, indicator);
                }
            });
            ctx.request_repaint_after(Duration::from_secs(1));
            return;
        }
        let mut open = self.panel_open;
        egui::Panel::left("controls")
            .resizable(false)
            .default_size(320.0)
            .show_collapsible(ui, &mut open, |ui| {
                self.panel_header(ui);
                egui::ScrollArea::vertical().show(ui, |ui| self.side_panel(ui));
            });
        // Keep the spot workers in sync even when the map isn't drawing paths.
        self.spots.set_config(&self.spot_cfg);
        self.panel_open = open;

        let mut open = self.right_panel_open;
        raytrace_dock(ui, &mut open, |ui| {
            self.transfers.footer(ui);
            egui::ScrollArea::vertical().show(ui, |ui| self.raytracing_section(ui));
        });
        self.right_panel_open = open;
        menu_handle(ui, true, &mut self.panel_open);
        menu_handle(ui, false, &mut self.right_panel_open);

        // Dock above the utility bar, below the resizable charts and slice.
        let now = Utc::now();
        let frame = self.dipole_frame(Wmm::decimal_year(now));
        self.time_panel.show(ui, now, [Some(self.center), self.slice_target], &frame);

        // A saved location or an unsaved map point can supply station B.
        let has_b = self.slice_target.is_some();
        self.slice_open &= has_b;
        // Earlier bottom panels would otherwise consume the entire map before
        // the slice gets a chance to enforce its own minimum.
        let reserve = if self.docked(Expanded::Slice) {
            MIN_SLICE_HEIGHT + 96.0
        } else {
            96.0
        };
        if !self.view_windows.contains(Expanded::Prediction) {
            let mut predict2_open = self.models2.panel.is_some();
            egui::Panel::bottom("predict_models2")
                .resizable(true)
                .default_size(300.0)
                .max_size((ui.available_height() - reserve).max(0.0))
                .show_collapsible(ui, &mut predict2_open, |ui| {
                    self.models2_panel(ui);
                });
        }

        if !self.view_windows.contains(Expanded::Charts) {
            let mut charts_open = self.layers.indices;
            egui::Panel::bottom("timeseries")
                .resizable(true)
                .default_size(420.0)
                .max_size((ui.available_height() - reserve).max(0.0))
                .show_collapsible(ui, &mut charts_open, |ui| {
                    self.charts_panel(ui);
                });
            if !charts_open {
                self.layers.indices = false;
            }
        }

        self.sync_slice_density(&ctx);
        // Skip the dock entirely without B, including its drag-to-open handle.
        if has_b && !self.view_windows.contains(Expanded::Slice) {
            let mut slice_open = self.slice_open;
            slice_dock(ui.available_height()).show_collapsible(ui, &mut slice_open, |ui| {
                self.slice_with_buttons(ui, indicator);
            });
            self.slice_open &= slice_open;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.map_area(&ctx, ui, indicator));

        // Keep the clock and terminator moving.
        ctx.request_repaint_after(Duration::from_secs(1));
        log::trace!(
            "frame took {:.1} ms",
            frame_start.elapsed().as_secs_f64() * 1000.0
        );
    }
}

/// What a prediction table says for the cell under the pointer.
fn cell_readout(ui: &mut egui::Ui, t: &predict::DayTable, h: usize, k: usize) {
    let p = &t.grid[h.min(t.grid.len() - 1)][k];
    ui.small(
        egui::RichText::new(format!(
            "{h:02}:00 UTC  {:.1} MHz   LUF {}  MUF {:.1}",
            t.freqs[k],
            t.luf[h].map(|v| format!("{v:.1}")).unwrap_or("—".into()),
            t.muf[h]
        ))
        .strong(),
    );
    for line in modelview::summary_lines(p) {
        ui.small(line);
    }
    let open: Vec<String> = p
        .modes
        .iter()
        .filter(|m| m.blocked.is_none() && !m.screened)
        .map(|m| format!("{} {:.0}° {:+.0}dB", m.name(), m.takeoff_deg, m.snr_db))
        .collect();
    if !open.is_empty() {
        ui.small(crate::i18n::msg("open modes: {0}", &[&open.join("  ")]));
    }
    let shut: Vec<String> = p
        .modes
        .iter()
        .filter(|m| m.blocked.is_some() || m.screened)
        .map(|m| {
            format!(
                "{} ({})",
                m.name(),
                m.blocked.or(m.closed).unwrap_or("E-screened")
            )
        })
        .collect();
    if !shut.is_empty() {
        ui.small(
            egui::RichText::new(crate::i18n::msg("unavailable: {0}", &[&shut.join(", ")]))
                .color(Color32::from_gray(150)),
        );
    }
}

#[cfg(test)]
mod startup_station_tests {
    use super::*;

    #[test]
    fn startup_uses_the_saved_id_unless_overridden_or_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let open = || LocationStore::open(Some(dir.path().to_owned()));
        let mut store = open();
        let home = store.create("Home", LatLon::new(39., -77.), 10.).unwrap();
        let id = store.items()[home].id.clone();
        let startup = crate::StartupOptions::default();
        assert_eq!(load_map_settings(&store).1, None);
        let settings = serde_json::json!({"cache_limit_mb": 240, "default_station_a": id});
        std::fs::write(dir.path().join("settings.json"), settings.to_string()).unwrap();
        store.rename(home, "Z / Station").unwrap();
        store.create("Home", LatLon::new(52., 20.), 8.).unwrap();

        let mut store = open();
        let (mb, saved, _) = load_map_settings(&store);
        assert_eq!(mb, 240.);
        let selected = launch_station_a(&startup, &store, saved.as_deref()).unwrap();
        assert_eq!(store.items()[selected].name, "Z / Station");
        let mut args = crate::StartupOptions::default();
        args.location = Some("Home".into());
        assert!(launch_station_a(&args, &store, saved.as_deref()).is_none());
        args.location = None;
        args.center = Some(LatLon::new(0., 0.));
        assert!(launch_station_a(&args, &store, saved.as_deref()).is_none());

        store.remove(selected).unwrap();
        assert!(launch_station_a(&startup, &open(), saved.as_deref()).is_none());
    }

    #[test]
    fn swap_stations_accepts_saved_and_unsaved_endpoints() {
        const CHILD: &str = "TRAYZERS_SWAP_TEST_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let folder = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "app::startup_station_tests::swap_stations_accepts_saved_and_unsaved_endpoints"])
                .env("TRAYZERS_CONFIG_DIR", folder.path())
                .env("TRAYZERS_CACHE_DIR", folder.path().join("cache"))
                .env(CHILD, "1")
                .status().unwrap();
            assert!(status.success());
            return;
        }
        let _pause = crate::priority::trace();
        let ctx = egui::Context::default();
        let icon = egui::IconData { rgba: vec![255; 4], width: 1, height: 1 };
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = TrayzersApp::new(&cc, Default::default(), &icon);
        let click_swap = |app: &mut TrayzersApp| {
            let mut frame = |events| {
                let mut out = ctx.run_ui(egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320., 900.))),
                    events,
                    ..Default::default()
                }, |ui| app.stations_section(ui));
                out.textures_delta.clear();
                out.shapes
            };
            frame(vec![]);
            let pos = frame(vec![]).into_iter().find_map(|s| match s.shape {
                egui::Shape::Text(t) if t.galley.text() == tr("Swap stations") =>
                    Some(t.visual_bounding_rect().center()),
                _ => None,
            }).unwrap();
            for pressed in [true, false] {
                frame(layer_picker::input::click(pos, pressed));
            }
        };
        let a = LatLon::new(43., -70.);
        let b = LatLon::new(46., -13.764189);
        app.clear_station_a();
        app.set_station_b_point(b);
        let tx = app.tx_is_a;
        click_swap(&mut app);
        assert!(app.station_pair().is_none());
        assert_eq!(app.tx_is_a, tx);

        app.set_station_a_point(a);
        app.sync_adhoc();
        app.adhoc[1].errors.push("B".into());
        app.adhoc_want[1] = [true, false, false];
        let key_b = app.adhoc_keys[1];
        click_swap(&mut app);
        app.sync_adhoc();
        assert_eq!(app.station_pair(), Some([b, a]));
        assert_eq!(app.slice_az_deg, bearing(b, a));
        assert_eq!(app.tx_is_a, !tx);
        assert_eq!(app.adhoc[0].errors, ["B"]);
        assert_eq!(app.adhoc_keys[0], key_b);
        assert_eq!(app.adhoc_want[0], [true, false, false]);
        click_swap(&mut app);
        assert_eq!(app.station_pair(), Some([a, b]));

        let i = app.locations.create("Home", a, 8.).unwrap();
        app.locations.add_placement(i, "test", 90., 22.).unwrap();
        app.use_station(0, app.locations.items()[i].id.clone(), None);
        let selected = app.stations[0].clone();
        assert!(app.station_placement(0).is_some());
        app.sync_adhoc();
        click_swap(&mut app);
        assert_eq!(app.station_point(0), Some(b));
        assert_eq!(app.stations[1], selected);
        assert_eq!(app.station_placement(1).unwrap().height_agl_m, 22.);
        click_swap(&mut app);
        assert_eq!(app.stations[0], selected);
        assert_eq!(app.tx_is_a, tx);
        assert_eq!(app.terrain_height_m, 22.);

        let i = app.locations.create("Far", b, 7.).unwrap();
        app.use_station(1, app.locations.items()[i].id.clone(), None);
        app.stations[0].as_mut().unwrap().placement = None;
        click_swap(&mut app);
        assert_eq!(app.station_name(0).as_deref(), Some("Far"));
        assert_eq!(app.station_name(1).as_deref(), Some("Home"));
        assert!(app.station_placement(1).is_none());
        assert_eq!(app.terrain_height_m, 7.);
        app.clear_station_b();
        assert!(app.station_pair().is_none());
    }

    #[test]
    fn startup_picker_selects_and_clears_a_saved_location() {
        let mut locations = LocationStore::open(None);
        let index = locations.create("Home", LatLon::new(39., -77.), 10.).unwrap();
        let home = format!("Home · {}", locations.items()[index].locator());
        let ctx = egui::Context::default();
        let mut selected = None;
        let mut click = |label: &str| {
            let mut frame = |events| {
                let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                    selected = startup_station_picker(ui, &locations, selected);
                });
                output.textures_delta.clear();
                output.shapes
            };
            frame(vec![]);
            let pos = frame(vec![]).into_iter().find_map(|shape| match shape.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.visual_bounding_rect().center()),
                _ => None,
            }).unwrap_or_else(|| panic!("missing {label}"));
            for pressed in [true, false] {
                frame(layer_picker::input::click(pos, pressed));
            }
            selected
        };
        click(tr("None"));
        assert_eq!(click(&home), Some(index));
        click(&home);
        assert_eq!(click(tr("None")), None);
    }
}

#[cfg(test)]
mod terrain_color_tests {
    use super::*;

    #[test]
    fn gain_modes_follow_the_placement_and_each_bearings_horizon() {
        let placement = crate::locations::Placement {
            id: "east".into(),
            antenna_id: "test".into(),
            azimuth_deg: 90.,
            height_agl_m: 10.,
        };
        let mut pattern = crate::antenna::Pattern::empty(14., 0);
        for az in [0, 90] {
            for (el, gain) in [(2, 15.), (4, 2.), (5, 4.), (10, 7.), (20, 5.)] {
                let i = pattern.index(el, az);
                pattern.total[i] = gain;
            }
        }
        let mut t = TerrainResult::synthetic(LatLon::new(0., 0.), 10.);
        t.horizon_angle_deg.fill(4.5);
        let east = TerrainResult::az_index(90.);
        t.horizon_angle_deg[east] = 20.;
        let scale = |mode| {
            let gain = terrain_gain_ring(mode, &pattern, &placement, &t.horizon_angle_deg, 2.);
            RingScale::with(&t, RingColor::Gain(mode), 2., Some(gain))
        };
        let fixed = scale(GainMode::AtAngle);
        let at = scale(GainMode::AtHorizon);
        let peak = scale(GainMode::PeakAboveHorizon);
        assert_eq!(fixed.value(&t, 0), 15.);
        assert_eq!(at.value(&t, 0), 3.);
        assert_eq!(peak.value(&t, 0), 7.);
        assert_eq!(at.value(&t, east), 5.);
        assert_eq!(peak.value(&t, east), 5.);
        assert_eq!(at.value(&t, TerrainResult::az_index(270.)), -60.);
        assert_eq!(at.format(at.value(&t, 0)), "+3 dBi");
    }

    #[test]
    fn gain_colours_require_a_directional_antenna() {
        let t = TerrainResult::synthetic(LatLon::new(0., 0.), 10.);
        for mode in RingColor::ALL {
            assert!(mode.available(true));
            let fallback = RingScale::with(&t, mode, 0., None);
            if matches!(mode, RingColor::Gain(_)) {
                assert!(!mode.available(false));
                assert_eq!(fallback.mode, RingColor::AngularElevation);
            } else {
                assert!(mode.available(false));
                assert_eq!(fallback.mode, mode);
            }
        }
    }
}

#[test]
fn spot_sources_show_only_the_band_key_when_enabled() {
    let ctx = egui::Context::default();
    let bands = crate::spots::BANDS.map(|b| b.2);
    for mask in 0..8 {
        let mut cfg = crate::spots::Config {
            wspr: mask & 1 != 0,
            rbn: mask & 2 != 0,
            psk: mask & 4 != 0,
            ..Default::default()
        };
        let mut output = ctx.run_ui(Default::default(), |ui| {
            ui.set_width(290.0);
            TrayzersApp::spots_ui(ui, &mut cfg);
        });
        output.textures_delta.clear();
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some(t.galley.text()),
                _ => None,
            })
            .collect();
        let last = labels.iter().position(|&s| s == "PSK Reporter").unwrap();
        let expected: &[&str] = if mask == 0 { &[] } else { &bands };
        assert_eq!(&labels[last + 1..], expected);
    }
}

#[cfg(test)]
mod slice_layout_tests {
    use super::*;

    #[test]
    fn paused_downloads_keep_the_terrain_cancel_button() {
        let ctx = egui::Context::default();
        let tasks = [("Terrain, centre: tiles 2/30".to_string(), Some(0.07)), ("WAM-IPE".to_string(), None)];
        for queued in [&tasks[..], &tasks[1..]] {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                ui.horizontal(|ui| { paused_downloads(ui, queued); });
            });
            out.textures_delta.clear();
            let shown = |label: &str| out.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == label)
            });
            assert!(shown("Downloads paused"));
            assert_eq!(shown("×"), queued.len() == 2);
        }
    }

    #[test]
    fn loaded_spots_keep_only_selected_placements_at_the_reported_positions() {
        let spot = crate::spots::parse_wspr("123\tTX\t40\t-75\tRX\t51\t-3\t14097100\t-14\t1\t33")
            .pop()
            .unwrap();
        let pick = |name: &str| StationPick {
            location: name.into(),
            placement: Some(name.into()),
        };
        let (tx, rx) = (pick("tx"), pick("rx"));
        let selected = [Some((spot.tx_pos, &tx)), Some((spot.rx_pos, &rx))];
        let forward = spot_endpoints(&spot, true, selected);
        assert_eq!(forward[0], (spot.tx_pos, Some(tx.clone())));
        assert_eq!(forward[1], (spot.rx_pos, Some(rx.clone())));
        let reverse = spot_endpoints(&spot, false, selected);
        assert_eq!(reverse, [forward[1].clone(), forward[0].clone()]);
        let other = spot_endpoints(&spot, true, [Some((LatLon::new(40., -75.1), &tx)), None]);
        assert!(other.iter().all(|(_, pick)| pick.is_none()));
    }

    #[test]
    fn copying_a_highlighted_label_emits_native_clipboard_text() {
        use crate::app::layer_picker::input::click;
        let ctx = egui::Context::default();
        configure_style(&ctx);
        let frame = |events| {
            let mut area = Rect::NOTHING;
            let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
                area = ui.label("North 45°").rect;
            });
            output.textures_delta.clear();
            (area, output.platform_output.commands)
        };
        let (label, _) = frame(vec![]);
        let start = label.left_center() + Vec2::new(0.5, 0.);
        let end = label.right_center() - Vec2::new(0.5, 0.);
        frame(click(start, true));
        frame(vec![egui::Event::PointerMoved(end)]);
        frame(click(end, false));
        let (_, commands) = frame(vec![egui::Event::Copy]);
        assert!(commands.iter().any(|cmd| {
            matches!(cmd, egui::OutputCommand::CopyText(text) if text == "North 45°")
        }));
    }

    #[test]
    fn menu_handles_straddle_the_dividers_and_reopen_from_the_window_edges() {
        use crate::app::layer_picker::input::click;
        for left in [true, false] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 600.));
            let frame = |open: &mut bool, events| {
                let mut handle = Rect::NOTHING;
                let mut output = ctx.run_ui(
                    egui::RawInput { events, screen_rect: Some(screen), ..Default::default() },
                    |ui| {
                        if *open {
                            let panel = if left { egui::Panel::left("left") } else { egui::Panel::right("right") };
                            panel.exact_size(300.).show(ui, |_| {});
                        }
                        handle = menu_handle(ui, left, open);
                    },
                );
                output.textures_delta.clear();
                handle
            };
            let mut open = true;
            for was_open in [true, false] {
                frame(&mut open, vec![]);
                let handle = frame(&mut open, vec![]);
                let inset = if was_open { 300. } else { handle.width() / 2. };
                let expected = if left { screen.left() + inset } else { screen.right() - inset };
                assert!((handle.center().x - expected).abs() < 1.);
                assert!(screen.contains_rect(handle));
                frame(&mut open, click(handle.center(), true));
                frame(&mut open, click(handle.center(), false));
                assert_ne!(open, was_open);
            }
        }
    }

    #[test]
    fn right_dock_pins_title_footer_and_centered_handle() {
        use crate::app::layer_picker::input::click;
        let ctx = egui::Context::default();
        let mut open = true;
        let frame = |open: &mut bool, events| {
            let mut control = None;
            let mut handle = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 600.))),
                    ..Default::default()
                },
                |ui| {
                    raytrace_dock(ui, open, |ui| {
                        raytraces::transfer::Transfers::default().footer(ui);
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            control = Some(ui.label("Run raytrace").rect);
                            ui.add_space(1000.);
                        });
                    });
                    handle = menu_handle(ui, false, open);
                },
            );
            output.textures_delta.clear();
            let text = |label: &str| output.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == label => Some(t.galley.rect.translate(t.pos.to_vec2())),
                _ => None,
            });
            if let Some(import) = text("Import") {
                assert!(import.bottom() > 560. && import.right() < text("Export").unwrap().left() && text("Export").unwrap().right() > 960.);
            } else {
                assert!(text("Raytracing").is_none());
            }
            assert!(text("Hide").is_none());
            (control, text("Raytracing"), handle)
        };
        let (control, heading, handle) = frame(&mut open, vec![]);
        let (control, heading) = (control.unwrap(), heading.unwrap());
        assert!(heading.top() >= 8.);
        assert!((handle.center().y - 300.).abs() < 2.);
        assert!(control.top() > heading.bottom() && control.top() < 100.);
        assert!((control.left() - heading.left()).abs() < 2.);
        find::navigate(&ctx, find::Target::Control("Raytracing", "Raytracing"));
        assert!(frame(&mut open, vec![]).0.is_some());
        frame(&mut open, click(heading.center(), true));
        frame(&mut open, click(heading.center(), false));
        assert!(frame(&mut open, vec![]).0.is_some());
        frame(&mut open, click(handle.center(), true));
        frame(&mut open, click(handle.center(), false));
        assert!(!open);
    }

    #[test]
    fn ray_controls_preserve_slice_and_map_heights() {
        for width in [245., 410., 900.] {
            let ctx = egui::Context::default();
            configure_style(&ctx);
            ctx.all_styles_mut(|style| {
                style.animation_time = 0.;
                style
                    .text_styles
                    .get_mut(&egui::TextStyle::Button)
                    .unwrap()
                    .size = 18.;
            });
            let mut view = slice::SliceTransform::default();
            let mut frame = |initial: bool, rays: bool| {
                let mut heights = (0., 0.);
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 700.))),
                        ..Default::default()
                    },
                    |ui| {
                        let mut dock = slice_dock(ui.available_height());
                        if initial {
                            dock = dock.exact_size(234.);
                        }
                        dock.show_collapsible(ui, &mut true, |ui| {
                            let rect = ui.available_rect_before_wrap();
                            let response = ui.allocate_rect(rect, Sense::click_and_drag());
                            view.interact(&response, rays);
                            view.controls(ui, rect, false, rays.then_some(50.));
                            heights.0 = rect.height();
                        });
                        heights.1 = ui.available_height();
                    },
                );
                output.textures_delta.clear();
                heights
            };
            let expected = frame(true, false);
            for rays in [false, true, true, true, false] {
                assert_eq!(frame(false, rays), expected, "width {width}, rays {rays}");
            }
        }
    }

    #[test]
    fn reopening_slice_clamps_a_previously_tiny_panel() {
        let ctx = egui::Context::default();
        let frame = |tiny: bool| {
            let mut height = 0.;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 600.))),
                    ..Default::default()
                },
                |ui| {
                    let dock = if tiny {
                        egui::Panel::bottom("slice").exact_size(30.)
                    } else {
                        slice_dock(ui.available_height())
                    };
                    height = dock
                        .show(ui, |ui| {
                            ui.allocate_rect(ui.available_rect_before_wrap(), Sense::hover());
                        })
                        .response
                        .rect
                        .height();
                },
            );
            output.textures_delta.clear();
            height
        };
        assert!(frame(true) <= 32.);
        let height = frame(false);
        assert!((MIN_SLICE_HEIGHT..=504.).contains(&height), "{height}");
    }
}
