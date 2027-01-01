//! Vertical slice along one azimuth: ground profile, ionospheric heights and
//! every active map layer projected onto the distance/height plane.

use crate::app::Layers;
use crate::geo::{self, angular_distance, bearing, destination, AzEq, LatLon, EARTH_RADIUS_KM};
use crate::layers::{
    self, Labeler, Style, E_HOP_KM, E_LAYER_KM, F2_HOP_KM, F2_LAYER_KM, LAYER_HEIGHTS_KM,
};
use crate::raster::LandMask;
use crate::raytraces::{cross_track_side, ColorBy, RayPoint, RayScale};
use crate::realtime::{self, Colormap};
use crate::terrain::{self, TerrainResult, K_FACTOR};
use crate::wmm::{DipoleFrame, Wmm};
use egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};

pub mod density;
mod orbit;
mod rays;
mod surface;
pub use orbit::half_width as cross_track_extent;
pub(crate) type RayCaches = std::collections::HashMap<crate::raytraces::LayerId, rays::RayCache>;
pub use surface::Surface;

/// Number of samples along the path.
const N: usize = 512;

/// Includes equivalent longitudes at the antimeridian and at the poles.
pub fn coincident(a: LatLon, b: LatLon) -> bool {
    angular_distance(a, b) * EARTH_RADIUS_KM < 1e-6
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HeightRange {
    Auto,
    Km2,
    Km20,
    Km100,
    Km500,
    Km1000,
}

impl HeightRange {
    pub const ALL: [HeightRange; 6] = [
        HeightRange::Auto,
        HeightRange::Km2,
        HeightRange::Km20,
        HeightRange::Km100,
        HeightRange::Km500,
        HeightRange::Km1000,
    ];
    pub fn label(self) -> &'static str {
        match self {
            HeightRange::Auto => "Auto",
            HeightRange::Km2 => "2 km",
            HeightRange::Km20 => "20 km",
            HeightRange::Km100 => "100 km",
            HeightRange::Km500 => "500 km",
            HeightRange::Km1000 => "1,000 km",
        }
    }
    fn km(self) -> Option<f64> {
        match self {
            HeightRange::Auto => None,
            HeightRange::Km2 => Some(2.0),
            HeightRange::Km20 => Some(20.0),
            HeightRange::Km100 => Some(100.0),
            HeightRange::Km500 => Some(500.0),
            HeightRange::Km1000 => Some(1000.0),
        }
    }
}

/// Ground data shared by the slice strip and ray reflections.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum SoilSource {
    Combined,
    LandSea,
}

impl SoilSource {
    pub const ALL: [Self; 2] = [Self::Combined, Self::LandSea];

    pub fn label(self) -> &'static str {
        match self {
            Self::Combined => "SoilGrids 250 m + ECMWF",
            Self::LandSea => "Average land / sea",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Combined => "SoilGrids supplies the conductivity estimate. ECMWF moisture updates only the permittivity at sampled sites. Land without a sample within 30 km uses average ground.",
            Self::LandSea => "Use fixed ground constants for average land and seawater.",
        }
    }

    /// Relative permittivity, conductivity (S/m) and the source at this point.
    pub fn ground_at(
        self,
        p: LatLon,
        mask: &LandMask,
        points: &crate::predict::GroundPoints,
        moisture: Option<&crate::ecmwf::SoilMoisture>,
    ) -> ((f64, f64), &'static str) {
        let samples = (self == Self::Combined).then_some(points);
        let ground = crate::predict::Ground::sample(p, mask, samples, moisture);
        ((ground.eps_r, ground.sigma), ground.source())
    }
}

pub struct SliceInputs<'a> {
    pub center: LatLon,
    pub az_deg: f64,
    pub max_km: f64,
    pub layers: &'a Layers,
    pub subsolar: LatLon,
    pub frame: &'a DipoleFrame,
    pub wmm: &'a Wmm,
    pub year: f64,
    pub land_mask: &'a LandMask,
    pub borders: Option<&'a [Vec<LatLon>]>,
    pub terrain: Option<&'a TerrainResult>,
    pub takeoff_min_deg: f32,
    pub ovation: Option<&'a realtime::OvationGrid>,
    pub drap: Option<&'a realtime::DrapGrid>,
    pub glotec: Option<&'a realtime::Glotec>,
    pub stations: Option<&'a [realtime::Station]>,
    /// IONEX GIM TEC map for the current time of day.
    pub gim: Option<&'a realtime::LatLonGrid>,
    /// WAM-IPE nowcast: TEC, foF2 and hmF2 grids.
    pub wamipe_tec: Option<&'a realtime::LatLonGrid>,
    pub wamipe_fof2: Option<&'a realtime::LatLonGrid>,
    pub wamipe_hmf2: Option<&'a realtime::LatLonGrid>,
    /// Climatology maps for the layers that are on, and the colour scale of
    /// the noise ones.
    pub climatology: Option<&'a crate::climatology::Grids>,
    pub noise_map: Colormap,
    /// foF2 anomaly maps: name, percent map, and the live hmF2 to draw at.
    pub anomalies: Vec<(
        &'static str,
        &'a realtime::LatLonGrid,
        &'a realtime::LatLonGrid,
    )>,
    pub height_range: HeightRange,
    /// Distance along the path of the clicked target point, if any.
    pub target_km: Option<f64>,
    /// Mark the midpoint of the path.
    pub midpoint: bool,
    /// The HF model's layer bands will be drawn: size the height axis for them.
    pub model_layers: bool,
    /// Show A's ground profile and horizon ray.
    pub terrain_a: bool,
    /// Station B's terrain profile and its distance along the path, to
    /// draw its horizon back towards A.
    pub terrain_b: Option<(&'a TerrainResult, f64)>,
    pub soil: Option<SoilSource>,
    pub soil_points: &'a crate::predict::GroundPoints,
    pub moisture: Option<&'a crate::ecmwf::SoilMoisture>,
    /// Soil moisture as a ground strip.
    pub soil_moisture: Option<&'a realtime::LatLonGrid>,
    /// Further maps, each a line above the F layer: name with its colour
    /// scale, map, colours.
    pub extras: Vec<(String, &'a realtime::LatLonGrid, Colormap, &'static str)>,
}

/// Heights at which map layers without a height of their own are drawn, km.
const D_REGION_KM: f64 = 75.0;
const ES_KM: f64 = 110.0;
const AURORA_KM: f64 = 120.0;
/// TEC lines sit above the F layer, this far apart.
const TEC_BASE_KM: f64 = 520.0;
const TEC_STEP_KM: f64 = 25.0;

/// The hmF2 height along the path as a curve coloured by foF2.
fn fof2_height_curve(
    points: &[LatLon],
    sample_km: &[f64],
    fof2: &realtime::LatLonGrid,
    hmf2: &realtime::LatLonGrid,
    label: &str,
) -> Curve {
    let colors = points
        .iter()
        .map(
            |p| match Colormap::Fof2.rgba(fof2.sample(p.lat as f32, p.lon as f32)) {
                Some((c, _)) => c32(c, 240),
                None => Color32::TRANSPARENT,
            },
        )
        .collect();
    Curve {
        pts: points
            .iter()
            .zip(sample_km)
            .map(|(p, &d)| {
                let h = hmf2.sample(p.lat as f32, p.lon as f32);
                (d, h.is_finite().then_some(h as f64))
            })
            .collect(),
        colors: Some(colors),
        values: points
            .iter()
            .map(|p| fof2.sample(p.lat as f32, p.lon as f32))
            .collect(),
        unit: "MHz",
        stroke: Stroke::new(2.0, Color32::WHITE),
        label: Some(label.to_owned()),
        dashed: false,
    }
}

/// A coloured ribbon hugging the ground.
pub struct Strip {
    pub name: &'static str,
    pub colors: Vec<Color32>,
    pub values: Vec<String>,
}

/// A mark on the ground at one distance.
pub struct Tick {
    pub d_km: f64,
    pub label: String,
    pub color: Color32,
    pub major: bool,
}

/// A shaded range of distances on the ground.
pub struct Band {
    pub d0: f64,
    pub d1: f64,
    pub color: Color32,
    pub label: String,
}

/// A curve in the distance/height plane; `None` heights break the line.
pub struct Curve {
    pub pts: Vec<(f64, Option<f64>)>,
    pub colors: Option<Vec<Color32>>,
    pub values: Vec<f32>,
    pub unit: &'static str,
    pub stroke: Stroke,
    /// Unlabelled curves draw only their stroke, without a caption or hover text.
    pub label: Option<String>,
    pub dashed: bool,
}

pub struct Marker {
    pub d_km: f64,
    pub h_km: f64,
    pub label: String,
    pub color: Color32,
}

pub struct SliceData {
    pub center: LatLon,
    pub az_deg: f64,
    pub max_km: f64,
    pub h_max_km: f64,
    auto_height: bool,
    /// Ground height above the station's ground, km, per sample.
    pub ground_km: Vec<f64>,
    pub sample_km: Vec<f64>,
    pub strips: Vec<Strip>,
    pub ticks: Vec<Tick>,
    pub bands: Vec<Band>,
    pub curves: Vec<Curve>,
    pub markers: Vec<Marker>,
    pub terrain_source: Vec<&'static str>,
}

/// A ray-only plot, independent of the app's live overlays.
pub(crate) fn trace_axes(path: crate::raytraces::Section) -> SliceData {
    SliceData {
        center: path.center,
        az_deg: path.az_deg,
        max_km: path.max_km,
        h_max_km: 400.,
        auto_height: true,
        ground_km: vec![0.; N],
        sample_km: (0..N).map(|i| path.max_km * i as f64 / (N-1) as f64).collect(),
        strips: vec![],
        ticks: vec![],
        bands: vec![],
        curves: vec![],
        markers: vec![],
        terrain_source: vec![""; N],
    }
}

fn c32(c: [f32; 3], a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0] as u8, c[1] as u8, c[2] as u8, a)
}

/// Where a sampled scalar crosses multiples of `step`, between consecutive samples.
fn crossings(values: &[f64], d: &[f64], step: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for i in 1..values.len() {
        let (a, b) = (values[i - 1], values[i]);
        if !(a.is_finite() && b.is_finite()) || (a - b).abs() > 10.0 * step {
            continue;
        }
        let (lo, hi) = (a.min(b), a.max(b));
        let mut k = (lo / step).ceil() * step;
        while k <= hi + 1e-9 {
            if k > lo && k <= hi || (k - lo).abs() < 1e-9 && i == 1 {
                let t = if (b - a).abs() < 1e-12 {
                    0.0
                } else {
                    (k - a) / (b - a)
                };
                out.push((d[i - 1] + (d[i] - d[i - 1]) * t, k));
            }
            k += step;
        }
    }
    out
}

pub fn build(inp: &SliceInputs) -> SliceData {
    let l = inp.layers;
    let r = EARTH_RADIUS_KM;
    let sample_km: Vec<f64> = (0..N)
        .map(|i| inp.max_km * i as f64 / (N - 1) as f64)
        .collect();
    let points: Vec<LatLon> = sample_km
        .iter()
        .map(|&d| destination(inp.center, inp.az_deg, d / r))
        .collect();

    // Ground from the terrain analysis where it covers this azimuth.
    let terrain_here = inp
        .terrain
        .filter(|t| angular_distance(t.center, inp.center) * r < 0.5);
    let ground_m0 = terrain_here.map(|t| t.ground_m as f64).unwrap_or(0.0);
    let b_profile = inp.terrain_b.and_then(|(tb, length)| {
        let end = destination(inp.center, inp.az_deg, length / r);
        if angular_distance(tb.center, end) * r >= 0.5 {
            return None;
        }
        // Look back along the actual arc, including on the long path.
        let back = bearing(
            end,
            destination(inp.center, inp.az_deg, (length - length.min(1.0)) / r),
        );
        Some((tb, length, back))
    });
    let (ground_km, terrain_source): (Vec<f64>, Vec<_>) = sample_km
        .iter()
        .map(|&d| {
            let at = |t: &TerrainResult, az: f64, x: f64| {
                if !(0.0..=terrain::MAX_RANGE_KM).contains(&x) {
                    return None;
                }
                if x < 1e-6 {
                    return Some(t.ground_m as f64);
                }
                t.sample(az, x).map(|(e, _)| e.max(0.0) as f64)
            };
            let a = terrain_here
                .filter(|_| inp.terrain_a)
                .and_then(|t| at(t, inp.az_deg, d))
                .map(|h| (h, "Terrain at A"));
            let b = b_profile
                .and_then(|(t, len, az)| at(t, az, len - d))
                .map(|h| (h, "Terrain at B"));
            let (h, source) = if d <= inp.max_km / 2.0 {
                a.or(b)
            } else {
                b.or(a)
            }
            .unwrap_or((0., "Sea level reference"));
            ((h - ground_m0) / 1000., source)
        })
        .unzip();

    let mut strips = Vec::new();
    let mut ticks = Vec::new();
    let mut bands = Vec::new();
    let mut curves = Vec::new();
    let mut markers = Vec::new();
    let mut want_ionosphere = inp.model_layers;

    // ---- Land / sea
    if l.land_sea {
        strips.push(Strip {
            name: "land/sea",
            values: points
                .iter()
                .map(|p| {
                    if inp.land_mask.is_land(p.lat as f32, p.lon as f32) {
                        "Land".into()
                    } else {
                        "Sea".into()
                    }
                })
                .collect(),
            colors: points
                .iter()
                .map(|p| {
                    if inp.land_mask.is_land(p.lat as f32, p.lon as f32) {
                        Color32::from_rgb(120, 95, 60)
                    } else {
                        Color32::from_rgb(40, 110, 200)
                    }
                })
                .collect(),
        });
    }

    // ---- Sun: zenith angle along the path
    let chi: Vec<f64> = points
        .iter()
        .map(|p| angular_distance(inp.subsolar, *p).to_degrees())
        .collect();
    if l.day_night {
        strips.push(Strip {
            name: "day/night",
            values: chi
                .iter()
                .map(|&c| {
                    format!(
                        "{} · solar zenith {c:.1}°",
                        if c < 90. { "Day" } else { "Night" }
                    )
                })
                .collect(),
            colors: chi
                .iter()
                .map(|&c| {
                    let t = ((c - 84.0) / 18.0).clamp(0.0, 1.0) as f32; // 84° day … 102° night
                    let v = 235.0 - 195.0 * t;
                    Color32::from_rgb((v * 1.0) as u8, (v * 0.95) as u8, (v * 0.6 + 40.0) as u8)
                })
                .collect(),
        });
    }
    if l.solar_zenith {
        for (d, k) in crossings(&chi, &sample_km, 15.0) {
            ticks.push(Tick {
                d_km: d,
                label: format!("χ {k:.0}°"),
                color: Color32::from_rgb(255, 220, 120),
                major: (k - 90.0).abs() < 1e-6,
            });
        }
    }
    if l.alt_terminators {
        want_ionosphere = true;
        for (name, h) in LAYER_HEIGHTS_KM {
            let limit = layers::terminator_radius_deg(h);
            let colors: Vec<Color32> = chi
                .iter()
                .map(|&c| {
                    if c < limit {
                        Color32::from_rgb(255, 210, 90)
                    } else {
                        Color32::from_rgba_unmultiplied(120, 110, 90, 150)
                    }
                })
                .collect();
            curves.push(Curve {
                pts: sample_km.iter().map(|&d| (d, Some(h))).collect(),
                colors: Some(colors),
                values: chi.iter().map(|&v| v as f32).collect(),
                unit: "° solar zenith",
                stroke: Stroke::new(1.2, Color32::WHITE),
                label: Some(format!("{name} (bright = sunlit)")),
                dashed: false,
            });
        }
    }

    // ---- Distance rings and hop ranges
    if l.rings {
        let step = layers::ring_step_km(inp.max_km, 6.0);
        let mut d = step;
        while d < inp.max_km {
            ticks.push(Tick {
                d_km: d,
                label: format!("{} km", d.round() as i64),
                color: Color32::from_rgb(255, 230, 120),
                major: false,
            });
            d += step;
        }
    }
    if l.hops {
        want_ionosphere = true;
        // These are generic ranges from the centre, not paths to B.
        let horizon = terrain_here.and_then(|t| t.horizon_at(inp.az_deg));
        let gate = |takeoff: f64| {
            !l.hops_terrain || horizon.is_none_or(|floor| takeoff >= floor)
        };
        let mut n = 1u32;
        while n <= 3 && (n as f64) * F2_HOP_KM.0 < inp.max_km {
            let (lo, hi) = (n as f64 * F2_HOP_KM.0, n as f64 * F2_HOP_KM.1);
            let takeoff = layers::takeoff_angle_deg((lo + hi) / 2.0, n, F2_LAYER_KM);
            let ok = gate(takeoff);
            bands.push(Band {
                d0: lo,
                d1: hi.min(inp.max_km),
                color: if ok {
                    Color32::from_rgba_unmultiplied(255, 140, 255, 40)
                } else {
                    Color32::from_rgba_unmultiplied(255, 140, 255, 10)
                },
                label: format!(
                    "{n} F2 hop{}{}",
                    if n > 1 { "s" } else { "" },
                    if ok { "" } else { " (blocked)" }
                ),
            });
            curves.push(hop_path(
                (lo + hi) / 2.0,
                n,
                F2_LAYER_KM,
                ground_m0,
                inp,
                if ok { 200 } else { 50 },
                Color32::from_rgb(255, 160, 255),
            ));
            n += 1;
        }
        let mut n = 1u32;
        while n <= 4 && (n as f64) * E_HOP_KM < inp.max_km {
            let d = n as f64 * E_HOP_KM;
            let takeoff = layers::takeoff_angle_deg(d, n, E_LAYER_KM);
            let ok = gate(takeoff);
            ticks.push(Tick {
                d_km: d,
                label: format!("{n} E hop{}", if n > 1 { "s" } else { "" }),
                color: Color32::from_rgb(120, 255, 220),
                major: false,
            });
            curves.push(hop_path(
                d,
                n,
                E_LAYER_KM,
                ground_m0,
                inp,
                if ok { 200 } else { 50 },
                Color32::from_rgb(120, 255, 220),
            ));
            n += 1;
        }
        if inp.max_km >= std::f64::consts::PI * r - 1.0 {
            ticks.push(Tick {
                d_km: std::f64::consts::PI * r,
                label: "antipode".into(),
                color: Color32::from_rgb(255, 120, 120),
                major: true,
            });
        }
    }

    if let Some(d) = inp.target_km.filter(|d| (0.0..=inp.max_km).contains(d)) {
        ticks.push(Tick {
            d_km: d,
            label: format!("target {d:.0} km"),
            color: Color32::from_rgb(80, 220, 255),
            major: true,
        });
    }
    if inp.midpoint {
        let mid = inp.max_km / 2.0;
        let p = destination(inp.center, inp.az_deg, mid / r);
        ticks.push(Tick {
            d_km: mid,
            label: format!("midpoint {mid:.0} km, {}", geo::maidenhead::encode(p, 6)),
            color: Color32::from_rgb(255, 215, 120),
            major: true,
        });
    }

    // ---- Graticule, Maidenhead
    let lats: Vec<f64> = points.iter().map(|p| p.lat).collect();
    let lons: Vec<f64> = points.iter().map(|p| p.lon).collect();
    let spacing = layers::graticule_spacing(inp.max_km / r * 180.0 / std::f64::consts::PI);
    if l.latitude {
        for (d, k) in crossings(&lats, &sample_km, spacing) {
            ticks.push(Tick {
                d_km: d,
                label: fmt_lat(k),
                color: Color32::from_rgb(150, 180, 255),
                major: false,
            });
        }
    }
    if l.longitude {
        for (d, k) in crossings(&lons, &sample_km, spacing) {
            ticks.push(Tick {
                d_km: d,
                label: fmt_lon(k),
                color: Color32::from_rgb(150, 180, 255),
                major: false,
            });
        }
    }
    if l.maidenhead {
        let mut last = String::new();
        let mut start = 0.0;
        for (i, p) in points.iter().enumerate() {
            let code = geo::maidenhead::encode(*p, if inp.max_km < 1500.0 { 4 } else { 2 });
            if code != last {
                if !last.is_empty() {
                    ticks.push(Tick {
                        d_km: (start + sample_km[i]) / 2.0,
                        label: last.clone(),
                        color: Color32::from_rgb(255, 120, 200),
                        major: false,
                    });
                }
                last = code;
                start = sample_km[i];
            }
        }
        if !last.is_empty() {
            ticks.push(Tick {
                d_km: (start + inp.max_km) / 2.0,
                label: last,
                color: Color32::from_rgb(255, 120, 200),
                major: false,
            });
        }
    }

    // ---- Borders: intersections of the radial with projected boundary segments.
    if let Some(borders) = inp.borders {
        let proj = AzEq::new(inp.center);
        let max_c = inp.max_km / r;
        let az = inp.az_deg.to_radians();
        let (ux, uy) = (az.sin(), az.cos());
        let mut hits: Vec<f64> = Vec::new();
        for line in borders {
            let mut prev: Option<(f64, f64)> = None;
            for p in line {
                let q = proj.forward(*p);
                if let Some(a) = prev {
                    let sa = ux * a.1 - uy * a.0;
                    let sb = ux * q.1 - uy * q.0;
                    let len = ((q.0 - a.0).powi(2) + (q.1 - a.1).powi(2)).sqrt();
                    if sa.signum() != sb.signum() && len < 0.3 {
                        let t = sa / (sa - sb);
                        let (px, py) = (a.0 + (q.0 - a.0) * t, a.1 + (q.1 - a.1) * t);
                        let along = px * ux + py * uy;
                        if along > 0.0 && along <= max_c {
                            hits.push(along * r);
                        }
                    }
                }
                prev = Some(q);
            }
        }
        hits.sort_by(|a, b| a.partial_cmp(b).unwrap());
        hits.dedup_by(|a, b| (*a - *b).abs() < inp.max_km / 400.0);
        for d in hits {
            ticks.push(Tick {
                d_km: d,
                label: "border".into(),
                color: Color32::from_rgb(230, 200, 160),
                major: false,
            });
        }
    }

    // ---- Geomagnetic
    if l.geomagnetic || l.mlt || l.conjugate {
        let mlat: Vec<f64> = points.iter().map(|p| inp.frame.to_magnetic(*p).0).collect();
        if l.geomagnetic {
            for (d, k) in crossings(&mlat, &sample_km, 10.0) {
                ticks.push(Tick {
                    d_km: d,
                    label: format!("{} mag", fmt_lat(k)),
                    color: Color32::from_rgb(80, 230, 120),
                    major: k.abs() < 1e-6,
                });
            }
        }
        if l.mlt {
            let sub_mlon = inp.frame.to_magnetic(inp.subsolar).1;
            let mlt: Vec<f64> = points
                .iter()
                .map(|p| ((inp.frame.to_magnetic(*p).1 - sub_mlon) / 15.0 + 12.0).rem_euclid(24.0))
                .collect();
            for (d, k) in crossings(&mlt, &sample_km, 3.0) {
                ticks.push(Tick {
                    d_km: d,
                    label: format!("{:02} MLT", k.round() as i64 % 24),
                    color: Color32::from_rgb(190, 150, 255),
                    major: false,
                });
            }
        }
        if l.conjugate {
            let (cl, cn) = inp.frame.to_magnetic(inp.center);
            let conj = inp.frame.to_geographic(-cl, cn);
            let d_conj = angular_distance(inp.center, conj) * r;
            let off = (bearing(inp.center, conj) - inp.az_deg + 180.0).rem_euclid(360.0) - 180.0;
            if off.abs() < 3.0 && d_conj <= inp.max_km {
                markers.push(Marker {
                    d_km: d_conj,
                    h_km: 0.0,
                    label: format!("conjugate point ({off:+.1}° off-path)"),
                    color: Color32::from_rgb(255, 110, 255),
                });
            }
        }
    }
    if l.dip || l.gyro {
        let epoch = inp.wmm.at(inp.year);
        let step = 4;
        let (mut d_s, mut incl, mut gyro) = (Vec::new(), Vec::new(), Vec::new());
        for (i, p) in points.iter().enumerate().step_by(step) {
            d_s.push(sample_km[i]);
            let b0 = epoch.field(*p, 0.0);
            incl.push(b0.inclination_deg());
            gyro.push(epoch.field(*p, 100.0).gyrofrequency_mhz());
        }
        if l.dip {
            for (d, k) in crossings(&incl, &d_s, 10.0) {
                let eq = k.abs() < 1e-6;
                ticks.push(Tick {
                    d_km: d,
                    label: if eq {
                        "dip equator".into()
                    } else {
                        format!("I {k:+.0}°")
                    },
                    color: Color32::from_rgb(255, 120, 100),
                    major: eq,
                });
            }
        }
        if l.gyro {
            want_ionosphere = true;
            let colors: Vec<Color32> = (0..N)
                .map(|i| {
                    let j = (i / step).min(gyro.len() - 1);
                    let t = ((gyro[j] - 0.7) / 1.1).clamp(0.0, 1.0) as f32;
                    c32(realtime::spectral(t), 220)
                })
                .collect();
            curves.push(Curve {
                pts: sample_km.iter().map(|&d| (d, Some(100.0))).collect(),
                colors: Some(colors),
                values: (0..N)
                    .map(|i| gyro[(i / step).min(gyro.len() - 1)] as f32)
                    .collect(),
                unit: "MHz",
                stroke: Stroke::new(3.0, Color32::WHITE),
                label: Some("fH at 100 km (0.7 blue to 1.8 MHz red)".into()),
                dashed: false,
            });
        }
    }

    // ---- Realtime
    let grid_strip = |name: &'static str, grid: &realtime::LatLonGrid, map: Colormap| Strip {
        name,
        values: points
            .iter()
            .map(|p| {
                let value = grid.sample(p.lat as f32, p.lon as f32);
                if !value.is_finite() {
                    "No data".into()
                } else if matches!(map, Colormap::SoilMoisture) {
                    format!("{value:.3} m³/m³")
                } else {
                    format!("{value:.1} dB")
                }
            })
            .collect(),
        colors: points
            .iter()
            .map(
                |p| match map.rgba(grid.sample(p.lat as f32, p.lon as f32)) {
                    Some((c, a)) => c32(c, (a * 255.0) as u8),
                    None => Color32::TRANSPARENT,
                },
            )
            .collect(),
    };
    // A map layer that belongs to a height: a line there, coloured by value.
    let at_height = |grid: &realtime::LatLonGrid,
                     map: Colormap,
                     height: &dyn Fn(&LatLon) -> Option<f64>,
                     width: f32,
                     label: &str| Curve {
        pts: points
            .iter()
            .zip(&sample_km)
            .map(|(p, &d)| (d, height(p)))
            .collect(),
        colors: Some(
            points
                .iter()
                .map(
                    |p| match map.rgba(map.sample(grid, p.lat as f32, p.lon as f32)) {
                        Some((c, _)) => c32(c, 240),
                        None => Color32::TRANSPARENT,
                    },
                )
                .collect(),
        ),
        values: points
            .iter()
            .map(|p| map.sample(grid, p.lat as f32, p.lon as f32))
            .collect(),
        unit: match map {
            Colormap::Aurora | Colormap::Anomaly => "%",
            Colormap::Tec => "TECU",
            _ => "MHz",
        },
        stroke: Stroke::new(width, Color32::WHITE),
        label: Some(label.to_owned()),
        dashed: false,
    };
    let fixed = |km: f64| move |_: &LatLon| Some(km);
    // foF2 anomalies: a broad line at the live F2 peak height, drawn first
    // so the live foF2 line, when on, runs along its middle.
    for (name, anomaly, hmf2) in &inp.anomalies {
        want_ionosphere = true;
        let at_peak = |p: &LatLon| {
            let h = hmf2.sample(p.lat as f32, p.lon as f32);
            h.is_finite().then_some(h as f64)
        };
        curves.push(at_height(anomaly, Colormap::Anomaly, &at_peak, 7.0, name));
    }
    if let Some(g) = inp.soil_moisture {
        strips.push(grid_strip("soil moisture", g, Colormap::SoilMoisture));
    }
    if let Some(source) = inp.soil {
        let (colors, values) = points
            .iter()
            .map(|&p| {
                let ((eps_r, sigma), origin) =
                    source.ground_at(p, inp.land_mask, inp.soil_points, inp.moisture);
                let t = ((sigma.max(1e-4).log10() + 4.0) / 4.7).clamp(0.0, 1.0) as f32;
                let color = c32(
                    [
                        150.0 - 120.0 * t,
                        95.0 + 240.0 * t * (1.0 - t) - 15.0 * t,
                        40.0 + 180.0 * t,
                    ],
                    235,
                );
                (
                    color,
                    format!("{} · εr {eps_r:.1} · {origin}", crate::modelview::format_sigma(sigma)),
                )
            })
            .unzip();
        strips.push(Strip {
            name: "Soil conductivity",
            colors,
            values,
        });
    }
    if let Some(c) = inp.climatology {
        // Noise is what a receiver on the ground hears: ground strips.
        for (name, grid) in [
            ("noise, total dB", c.noise_total.as_ref().filter(|_| l.clim_noise_total)),
            ("noise, CCIR 322 dB", c.noise_atmos.as_ref().filter(|_| l.clim_noise_atmos)),
        ] {
            if let Some(g) = grid {
                strips.push(grid_strip(name, g, inp.noise_map));
            }
        }
        for (fo, hm, label) in [
            (
                c.fof2_ccir.as_ref().filter(|_| l.clim_ccir),
                &c.hmf2_ccir,
                "hmF2 (CCIR), coloured by foF2",
            ),
            (
                c.fof2_ursi.as_ref().filter(|_| l.clim_ursi),
                &c.hmf2_ursi,
                "hmF2 (URSI-88), coloured by foF2",
            ),
        ] {
            if let (Some(fo), Some(hm)) = (fo, hm) {
                want_ionosphere = true;
                curves.push(fof2_height_curve(&points, &sample_km, fo, hm, label));
            }
        }
        if let Some(g) = c.foes.as_ref().filter(|_| l.clim_foes) {
            want_ionosphere = true;
            curves.push(at_height(
                g,
                Colormap::FoEs,
                &fixed(ES_KM),
                3.0,
                "median foEs at 110 km (1 blue to 9 MHz red)",
            ));
        }
    }
    if l.aurora {
        if let Some(o) = inp.ovation {
            want_ionosphere = true;
            curves.push(at_height(
                &o.grid,
                Colormap::Aurora,
                &fixed(AURORA_KM),
                4.0,
                "aurora probability at 120 km",
            ));
        }
    }
    if l.drap {
        if let Some(d) = inp.drap {
            want_ionosphere = true;
            curves.push(at_height(
                &d.grid,
                Colormap::Absorption,
                &fixed(D_REGION_KM),
                4.0,
                "D-RAP absorption at 75 km",
            ));
        }
    }
    if let Some(m) = inp.wamipe_fof2 {
        want_ionosphere = true;
        if let Some(hm) = inp.wamipe_hmf2 {
            curves.push(fof2_height_curve(
                &points,
                &sample_km,
                m,
                hm,
                "hmF2 (WAM-IPE), coloured by foF2",
            ));
        }
    }
    if let Some(g) = inp.glotec.filter(|_| l.fof2) {
        want_ionosphere = true;
        curves.push(fof2_height_curve(
            &points,
            &sample_km,
            &g.fof2,
            &g.hmf2,
            "hmF2 (GloTEC), coloured by foF2",
        ));
    }
    // TEC is a total through the whole ionosphere: one line per TEC layer,
    // stacked above the F layer.
    let tec_layers = [
        ("GloTEC TEC", inp.glotec.filter(|_| l.tec).map(|g| &g.tec)),
        ("WAM-IPE TEC", inp.wamipe_tec),
        ("GIM TEC", inp.gim),
    ];
    let mut n_tec = 0;
    for (name, grid) in tec_layers {
        if let Some(g) = grid {
            let km = TEC_BASE_KM + n_tec as f64 * TEC_STEP_KM;
            n_tec += 1;
            curves.push(at_height(
                g,
                Colormap::Tec,
                &fixed(km),
                5.0,
                &format!("{name} (0 blue to 80 TECU red)"),
            ));
        }
    }
    // The further maps: one line each, above the TEC lines.
    for (name, g, map, unit) in &inp.extras {
        let km = TEC_BASE_KM + n_tec as f64 * TEC_STEP_KM;
        n_tec += 1;
        let mut curve = at_height(g, *map, &fixed(km), 5.0, name);
        curve.unit = unit;
        curves.push(curve);
    }
    if l.ionosondes {
        if let Some(st) = inp.stations {
            want_ionosphere = true;
            for s in st.iter().filter(|s| s.age_min <= 180.0) {
                let d = angular_distance(inp.center, s.pos) * r;
                if d > inp.max_km {
                    continue;
                }
                let off =
                    (bearing(inp.center, s.pos) - inp.az_deg + 180.0).rem_euclid(360.0) - 180.0;
                let cross_km = (off.to_radians().sin() * d).abs();
                if off.abs() < 90.0 && cross_km <= (inp.max_km * 0.04).max(150.0) {
                    let txt = match (s.muf3000_mhz, s.fof2_mhz) {
                        (Some(m), Some(f)) => {
                            format!("{} MUF {m:.1} foF2 {f:.1} ({cross_km:.0} km off)", s.code)
                        }
                        _ => format!("{} ({cross_km:.0} km off)", s.code),
                    };
                    let col = s
                        .muf3000_mhz
                        .map(|m| c32(realtime::spectral(((m - 5.0) / 35.0).clamp(0.0, 1.0)), 255))
                        .unwrap_or(Color32::GRAY);
                    markers.push(Marker {
                        d_km: d,
                        h_km: s.hmf2_km.unwrap_or(300.0) as f64,
                        label: txt,
                        color: col,
                    });
                }
            }
        }
    }

    // ---- Terrain rays
    if let Some(t) = terrain_here {
        let h_a = t.height_agl_m / 1000.0;
        let ray = |angle_deg: f64, color: Color32, label: Option<String>, dashed: bool| {
            let tan = angle_deg.to_radians().tan();
            let pts: Vec<(f64, Option<f64>)> = sample_km
                .iter()
                .map(|&d| {
                    (
                        d,
                        Some(h_a + d * tan + d * d / (2.0 * r) * (1.0 - 1.0 / K_FACTOR)),
                    )
                })
                .collect();
            Curve {
                pts,
                colors: None,
                values: Vec::new(),
                unit: "",
                stroke: Stroke::new(1.2, color),
                label,
                dashed,
            }
        };
        if inp.terrain_a {
            curves.push(ray(
                t.horizon_angle_deg[TerrainResult::az_index(inp.az_deg)] as f64,
                Color32::from_rgb(255, 180, 60),
                None,
                false,
            ));
        }
        if l.takeoff {
            curves.push(ray(
                inp.takeoff_min_deg as f64,
                Color32::from_rgb(40, 210, 90),
                Some(format!("take-off {:.1}°", inp.takeoff_min_deg)),
                true,
            ));
        }
    }

    if let Some((tb, d_b, back)) = b_profile {
        let j = TerrainResult::az_index(back);
        let angle = tb.horizon_angle_deg[j] as f64;
        // Heights here are above station A's ground.
        let h_b = (tb.height_agl_m + tb.ground_m as f64 - ground_m0) / 1000.0;
        let tan = angle.to_radians().tan();
        curves.push(Curve {
            pts: sample_km
                .iter()
                .map(|&d| {
                    let x = d_b - d;
                    (
                        d,
                        (x >= 0.0)
                            .then(|| h_b + x * tan + x * x / (2.0 * r) * (1.0 - 1.0 / K_FACTOR)),
                    )
                })
                .collect(),
            colors: None,
            values: Vec::new(),
            unit: "",
            stroke: Stroke::new(1.2, Color32::from_rgb(120, 200, 255)),
            label: None,
            dashed: false,
        });
    }

    let h_max_km = inp.height_range.km().unwrap_or_else(|| {
        let tmax = ground_km.iter().cloned().fold(0.0, f64::max);
        if n_tec > 0 {
            TEC_BASE_KM + n_tec as f64 * TEC_STEP_KM
        } else if want_ionosphere {
            450.0
        } else if tmax > 0.01 {
            (tmax * 1.4).max(0.5)
        } else {
            20.0
        }
    });

    SliceData {
        center: inp.center,
        az_deg: inp.az_deg,
        max_km: inp.max_km,
        h_max_km,
        auto_height: inp.height_range == HeightRange::Auto,
        ground_km,
        sample_km,
        strips,
        ticks,
        bands,
        curves,
        markers,
        terrain_source,
    }
}

fn hop_path(
    range_km: f64,
    hops: u32,
    layer_km: f64,
    _ground_m0: f64,
    inp: &SliceInputs,
    alpha: u8,
    color: Color32,
) -> Curve {
    let leg = range_km / hops as f64;
    let mut pts = Vec::new();
    for h in 0..hops {
        let start = h as f64 * leg;
        for k in 0..=16 {
            let f = k as f64 / 16.0;
            let d = start + leg * f;
            // Triangle up to the layer and back; the sine shape mimics the real arc.
            let height = layer_km * (std::f64::consts::PI * f).sin();
            if d <= inp.max_km {
                pts.push((d, Some(height)));
            }
        }
    }
    let takeoff = layers::takeoff_angle_deg(range_km, hops, layer_km);
    Curve {
        pts,
        colors: None,
        values: Vec::new(),
        unit: "",
        stroke: Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha),
        ),
        label: Some(format!(
            "{hops} hop{} via {layer_km:.0} km, take-off {takeoff:.1}°",
            if hops > 1 { "s" } else { "" }
        )),
        dashed: alpha < 100,
    }
}

fn fmt_lat(lat: f64) -> String {
    if lat.abs() < 1e-9 {
        "0°".into()
    } else if lat > 0.0 {
        format!("{}°N", lat)
    } else {
        format!("{}°S", -lat)
    }
}

fn fmt_lon(lon: f64) -> String {
    let l = geo::normalize_lon(lon);
    if l.abs() < 1e-9 || (l - 180.0).abs() < 1e-9 {
        format!("{}°", l)
    } else if l > 0.0 {
        format!("{}°E", l)
    } else {
        format!("{}°W", -l)
    }
}

// ------------------------------------------------------------------ drawing

/// User zoom, pan and optional rotation about the panel centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliceTransform {
    pub zoom: f32,
    pub pan: Vec2,
    // None while the visible layers are all 2D. A zero angle explicitly
    // selects the side view while retaining rotation controls.
    orbit: Option<orbit::Orbit>,
    wide_map: bool,
}

impl Default for SliceTransform {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vec2::ZERO,
            orbit: None,
            wide_map: false,
        }
    }
}

impl SliceTransform {
    pub const MIN_ZOOM: f32 = 0.5;
    pub const MAX_ZOOM: f32 = 40.0;

    pub fn is_identity(&self) -> bool {
        *self == Self::default()
    }

    /// Zoom by `factor` keeping the screen point `at` (relative to the panel
    /// centre `c`) fixed.
    pub fn zoom_about(&mut self, factor: f32, at: Pos2, c: Pos2) {
        let new = (self.zoom * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        if new == self.zoom {
            return;
        }
        let q = at - c;
        self.pan = q - (q - self.pan) * (new / self.zoom);
        self.zoom = new;
    }
}

pub struct SliceView {
    rect: Rect,
    max_km: f64,
    h_max_km: f64,
    curved: bool,
    view: SliceTransform,
    camera: Option<orbit::Camera>,
    profile_size: Vec2,
    /// Vertical exaggeration applied to heights in curved mode.
    ex: f64,
    /// Earth centre and pixels per km in curved mode.
    earth_center: Pos2,
    scale: f64,
}

impl SliceView {
    /// Angle of a point on the path from the earth centre, measured so that the
    /// path midpoint is straight up: the arc is symmetric about the panel centre.
    /// A long path keeps its true angle and wraps round the earth as a ring.
    fn phi(&self, d_km: f64) -> f64 {
        (d_km - self.max_km / 2.0) / EARTH_RADIUS_KM
    }

    pub fn new(rect: Rect, max_km: f64, h_max_km: f64, curved: bool, view: SliceTransform) -> Self {
        let r = EARTH_RADIUS_KM;
        let ex = if curved {
            let by_span = (max_km * 0.45) / h_max_km;
            // Past half the globe the arc wraps into a ring: keep the height
            // range within half an earth radius so the ring stays recognisable.
            let by_ring = 0.5 * r / h_max_km;
            if max_km > std::f64::consts::PI * r {
                by_span.min(by_ring)
            } else {
                by_span
            }
            .clamp(1.0, 200.0)
        } else {
            1.0
        };
        let mut v = Self {
            rect,
            max_km,
            h_max_km,
            curved,
            view,
            camera: None,
            profile_size: rect.shrink2(Vec2::new(70., 24.)).size(),
            ex,
            earth_center: Pos2::ZERO,
            scale: 1.0,
        };
        if curved {
            // Fit the arc (surface and top of the height range) into the rect.
            let mut min = Vec2::new(f32::INFINITY, f32::INFINITY);
            let mut max = Vec2::new(f32::NEG_INFINITY, f32::NEG_INFINITY);
            let mut consider = |d: f64, h: f64| {
                let phi = (d - max_km / 2.0) / r;
                let rr = r + h * ex;
                let p = Vec2::new((rr * phi.sin()) as f32, (-rr * phi.cos()) as f32);
                min = min.min(p);
                max = max.max(p);
            };
            for i in 0..=256 {
                let d = max_km * i as f64 / 256.0;
                consider(d, 0.0);
                consider(d, h_max_km);
            }
            let inner = rect.shrink2(Vec2::new(70.0, 24.0));
            let size = max - min;
            let scale =
                (inner.width() / size.x.max(1e-6)).min(inner.height() / size.y.max(1e-6)) as f64;
            // Place so the bounding box is centred horizontally and top-aligned.
            let box_px = Vec2::new(size.x * scale as f32, size.y * scale as f32);
            v.profile_size = box_px;
            let origin = Pos2::new(
                inner.center().x - box_px.x / 2.0,
                inner.top() + (inner.height() - box_px.y).max(0.0) / 2.0,
            );
            v.earth_center = origin - min * scale as f32;
            v.scale = scale;
        }
        v
    }

    /// Apply the user zoom and pan to a laid-out screen position.
    fn transformed(&self, p: Pos2) -> Pos2 {
        let c = self.rect.center();
        c + (p - c) * self.view.zoom + self.view.pan
    }

    fn untransformed(&self, p: Pos2) -> Pos2 {
        let c = self.rect.center();
        c + (p - c - self.view.pan) / self.view.zoom
    }

    pub fn to_screen(&self, d_km: f64, h_km: f64) -> Pos2 {
        self.project(d_km, h_km, 0.)
    }

    fn base(&self, d_km: f64, h_km: f64) -> Pos2 {
        if self.curved {
            let phi = self.phi(d_km);
            let rr = EARTH_RADIUS_KM + h_km * self.ex;
            self.earth_center
                + Vec2::new(
                    (rr * phi.sin() * self.scale) as f32,
                    (-rr * phi.cos() * self.scale) as f32,
                )
        } else {
            let inner = self.rect.shrink2(Vec2::new(70.0, 24.0));
            Pos2::new(
                inner.left() + (d_km / self.max_km) as f32 * inner.width(),
                inner.bottom() - (h_km / self.h_max_km) as f32 * inner.height(),
            )
        }
    }

    fn project(&self, d_km: f64, h_km: f64, cross_km: f64) -> Pos2 {
        let base = self.base(d_km, h_km);
        if let Some(camera) = &self.camera {
            let center = self.rect.center();
            self.transformed(center + camera.project(base - center, cross_km))
        } else {
            self.transformed(base)
        }
    }

    /// Unit vector pointing "up" (away from the earth) at distance `d_km`.
    pub fn up(&self, d_km: f64) -> Vec2 {
        let up = if self.curved {
            let phi = self.phi(d_km);
            Vec2::new(phi.sin() as f32, -(phi.cos() as f32))
        } else {
            Vec2::new(0.0, -1.0)
        };
        self.camera
            .as_ref()
            .map_or(up, |c| c.project(up, 0.).normalized())
    }

    /// Inverse of `to_screen` for hover readouts.
    pub fn unproject(&self, p: Pos2) -> Option<(f64, f64)> {
        let mut p = self.untransformed(p);
        if let Some(camera) = &self.camera {
            let center = self.rect.center();
            p = center + camera.plane(p - center)?;
        }
        if self.curved {
            let v = p - self.earth_center;
            let rr = (v.length() as f64) / self.scale;
            let phi = (v.x as f64).atan2(-(v.y as f64));
            let d = phi * EARTH_RADIUS_KM + self.max_km / 2.0;
            let h = (rr - EARTH_RADIUS_KM) / self.ex;
            (d >= 0.0 && d <= self.max_km).then_some((d, h))
        } else {
            let inner = self.rect.shrink2(Vec2::new(70.0, 24.0));
            let d = ((p.x - inner.left()) / inner.width()) as f64 * self.max_km;
            let h = ((inner.bottom() - p.y) / inner.height()) as f64 * self.h_max_km;
            (d >= 0.0 && d <= self.max_km).then_some((d, h))
        }
    }
}

fn nice_step(range: f64, target: f64) -> f64 {
    if !range.is_finite() || range <= 0.0 {
        return 1.0;
    }
    let raw = range / target;
    let mag = 10f64.powf(raw.log10().floor());
    [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|c| c * mag)
        .min_by(|a, b| (a - raw).abs().partial_cmp(&(b - raw).abs()).unwrap())
        .unwrap()
}

/// Hit tests are done in screen space so the picking tolerance stays the
/// same when the user pans, zooms or switches Earth geometry.
pub struct Hover {
    pub pos: Option<Pos2>,
    pub details: Vec<String>,
}

impl Hover {
    pub fn new(pos: Option<Pos2>) -> Self {
        Self {
            pos,
            details: Vec::new(),
        }
    }

    pub fn show(self, response: egui::Response) {
        if !self.details.is_empty() {
            response.on_hover_ui_at_pointer(|ui| {
                ui.set_max_width(355.);
                for line in self.details {
                    ui.label(line);
                }
            });
        }
    }

    pub fn segment(&self, a: Pos2, b: Pos2, radius: f32) -> Option<f32> {
        let p = self.pos?;
        let v = b - a;
        let t = ((p - a).dot(v) / v.length_sq().max(1e-9)).clamp(0., 1.);
        (p.distance(a + v * t) <= radius).then_some(t)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct TracePoint {
    pos: Pos2,
    cross_km: f64,
    distance_km: f64,
    height_km: f64,
}

impl TracePoint {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            pos: self.pos.lerp(other.pos, t),
            cross_km: self.cross_km + (other.cross_km - self.cross_km) * f64::from(t),
            distance_km: self.distance_km + (other.distance_km - self.distance_km) * f64::from(t),
            height_km: self.height_km + (other.height_km - self.height_km) * f64::from(t),
        }
    }
}

fn clipped(p: RayPoint, other: RayPoint, top: f64) -> RayPoint {
    if p.height_km <= top {
        return p;
    }
    let t = (top - p.height_km) / (other.height_km - p.height_km);
    RayPoint {
        distance_km: p.distance_km + t * (other.distance_km - p.distance_km),
        height_km: top,
        cross_km: p.cross_km + t * (other.cross_km - p.cross_km),
    }
}

/// Distances have already been clipped to the section. Interpolate crossings
/// of the height limit so a fixed range shows both sides of a high arc, with
/// no horizontal line connecting them. Cull offscreen segments before dashing.
fn ray_runs(
    view: &SliceView,
    points: &[RayPoint],
    from_b: bool,
    mut emit: impl FnMut(Vec<TracePoint>),
) {
    let rect = view.rect.expand(4.);
    let top = view.h_max_km;
    let project = |p: RayPoint, other: RayPoint| {
        let RayPoint {
            distance_km,
            height_km,
            cross_km,
        } = clipped(p, other, top);
        // Offsets in the tooltip are TX-relative. World coordinates are
        // always relative to A → B, including when B transmitted.
        let z = if from_b { -cross_km } else { cross_km };
        TracePoint {
            pos: view.project(distance_km, height_km, z),
            distance_km,
            height_km,
            cross_km,
        }
    };
    let mut run = Vec::new();
    let mut flush = |run: &mut Vec<TracePoint>| {
        if run.len() >= 2 {
            emit(std::mem::take(run));
        }
        run.clear();
    };
    for segment in points.windows(2) {
        let (a, b) = (segment[0], segment[1]);
        if a.height_km > top && b.height_km > top {
            continue;
        }
        let from = run.last().copied().unwrap_or_else(|| project(a, b));
        let to = project(b, a);
        if !rect.intersects(Rect::from_two_pos(from.pos, to.pos)) {
            flush(&mut run);
            continue;
        }
        if run.is_empty() {
            run.push(from);
        }
        if from.pos != to.pos {
            run.push(to);
        }
        if b.height_km > top {
            flush(&mut run);
        }
    }
    flush(&mut run);
}

fn draw_trace_layer<'a>(
    painter: &Painter,
    view: &SliceView,
    (name, layer_color, from_b): (&str, Color32, bool),
    rays: impl IntoIterator<Item = &'a crate::raytraces::Ray>,
    scale: &RayScale,
    hover: &mut Hover,
    show_tracks: bool,
) -> Option<(f32, TracePoint)> {
    let shadow = Stroke::new(3.0, Color32::from_black_alpha(125));
    let mut lines = Vec::new();
    let mut pick = TracePicker::new();
    for ray in rays {
        let color = scale.color(layer_color, &ray.metrics);
        let stroke = Stroke::new(1.5, color);
        if show_tracks {
            view.ground_track(painter, &ray.points, from_b, color);
        }
        ray_runs(view, &ray.points, from_b, |run| {
            pick.check(hover, ray, &run);
            let run: Vec<_> = run.into_iter().map(|p| p.pos).collect();
            if ray.mode == hf_raytracers::Mode::X {
                Shape::dashed_line_many(&run, stroke, 8., 4., &mut lines);
                painter.add(Shape::line(run, shadow));
            } else {
                painter.add(Shape::line(run.clone(), shadow));
                lines.push(Shape::line(run, stroke));
            }
        });
    }
    painter.extend(lines);
    pick.paint(
        painter,
        view,
        (name, layer_color, from_b),
        scale,
        hover,
        show_tracks,
    )
}

// A whole fan shares the launch point. Report only the closest path per
// layer so the tooltip stays useful there and at ground reflections.
struct TracePicker<'a> {
    nearest: f32,
    hit: Option<(TracePoint, &'a crate::raytraces::Ray)>,
}

impl<'a> TracePicker<'a> {
    fn new() -> Self {
        Self {
            nearest: 5.,
            hit: None,
        }
    }

    fn check(&mut self, hover: &Hover, ray: &'a crate::raytraces::Ray, run: &[TracePoint]) {
        let Some(pos) = hover.pos else { return };
        for pair in run.windows(2) {
            if let Some(t) = hover.segment(pair[0].pos, pair[1].pos, self.nearest) {
                let p = pair[0].lerp(pair[1], t);
                self.nearest = pos.distance(p.pos);
                self.hit = Some((p, ray));
            }
        }
    }

    fn paint(
        self,
        painter: &Painter,
        view: &SliceView,
        (name, layer_color, from_b): (&str, Color32, bool),
        scale: &RayScale,
        hover: &mut Hover,
        show_tracks: bool,
    ) -> Option<(f32, TracePoint)> {
        let (p, ray) = self.hit?;
        let color = scale.color(layer_color, &ray.metrics);
        if view.camera.is_some() {
            if !show_tracks {
                view.ground_track(painter, &ray.points, from_b, color);
            }
            let z = if from_b { -p.cross_km } else { p.cross_km };
            let foot = view.project(p.distance_km, 0., z);
            painter.extend(Shape::dashed_line(
                &[p.pos, foot],
                Stroke::new(1., color.gamma_multiply(0.7)),
                3.,
                3.,
            ));
            painter.circle_filled(foot, 2.5, color);
        }
        painter.circle_filled(p.pos, 3.5, color);
        painter.circle_stroke(p.pos, 3.5, Stroke::new(1., Color32::BLACK));
        let local = if let Some(side) = cross_track_side(p.cross_km) {
            format!(" · {:.2} km {side} of slice here", p.cross_km.abs())
        } else if ray
            .points
            .iter()
            .any(|p| cross_track_side(p.cross_km).is_some())
        {
            " · on slice here".to_owned()
        } else {
            String::new()
        };
        let extra = scale.by.hover_suffix(&ray.metrics);
        hover
            .details
            .push(format!("{name}{local} · {}{extra}", ray.label));
        Some((self.nearest, p))
    }
}

fn trace_legend(
    painter: &Painter,
    rect: Rect,
    traces: &[&crate::raytraces::Layer],
    scales: &[RayScale],
    labels: &mut Labeler,
    font: &FontId,
) {
    if traces.is_empty() {
        return;
    }
    // Use the top margin and leave room for the close button on the right.
    let mut pos = rect.left_top() + Vec2::new(40., 4.);
    let area = Rect::from_min_max(pos, rect.right_bottom() - Vec2::new(32., 0.));
    for (i, (layer, scale)) in traces.iter().zip(scales).enumerate() {
        pos.x += scale.legend(painter, Rect::from_min_max(pos, area.max), font);
        if pos.x + 28. > area.right() {
            break;
        }
        let color = if scale.by == ColorBy::Layer {
            layer.color
        } else {
            Color32::LIGHT_GRAY
        };
        let width = painter
            .layout_no_wrap(layer.name.clone(), font.clone(), color)
            .size()
            .x;
        if pos.x + width > rect.right() - 66. {
            let extra = format!("+{}", traces.len() - i);
            labels.place(
                painter,
                pos,
                Align2::LEFT_TOP,
                &extra,
                font,
                Color32::LIGHT_GRAY,
            );
            break;
        }
        labels.place(painter, pos, Align2::LEFT_TOP, &layer.name, font, color);
        pos.x += width + 16.;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_profile(
    painter: &Painter,
    view: &SliceView,
    data: &SliceData,
    style: &Style,
    labels: &mut Labeler,
    hover: &mut Hover,
    at: Option<(f64, f64)>,
    layer_views: &[crate::modelview::LayerView],
    mirror_hops: &[&crate::modelview::MirrorHops],
) {
    let h_max_km = view.h_max_km;
    let small = &style.small_font;
    // Ground: fill between the terrain and the bottom of the height range (or below the surface).
    let mut ground = Vec::new();
    for (i, &d) in data.sample_km.iter().enumerate() {
        ground.push(view.to_screen(d, data.ground_km[i]));
    }
    let mut poly = ground.clone();
    let floor = -h_max_km * 0.06;
    for &d in data.sample_km.iter().rev() {
        poly.push(view.to_screen(d, floor));
    }
    let mut mesh = egui::Mesh::default();
    let fill = Color32::from_rgb(70, 62, 52);
    for i in 0..data.sample_km.len() {
        let k = mesh.vertices.len() as u32;
        mesh.colored_vertex(ground[i], fill);
        mesh.colored_vertex(poly[poly.len() - 1 - i], Color32::from_rgb(40, 36, 32));
        if i > 0 {
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    painter.add(Shape::mesh(mesh));
    painter.add(Shape::line(
        ground.clone(),
        Stroke::new(1.5, Color32::from_rgb(200, 180, 150)),
    ));

    // Strips stacked just above the ground (screen-space thickness).
    let strip_h = 7.0;
    for (si, s) in data.strips.iter().enumerate() {
        let off0 = 2.0 + si as f32 * (strip_h + 1.0);
        if let (Some(pos), Some((d, _))) = (hover.pos, at) {
            let k = (d / data.max_km * (ground.len() - 1) as f64).round() as usize;
            let offset = (pos - view.to_screen(d, data.ground_km[k])).dot(view.up(d));
            if (off0..=off0 + strip_h).contains(&offset) {
                hover.details.push(format!("{} · {}", s.name, s.values[k]));
            }
        }
        let mut mesh = egui::Mesh::default();
        for (i, &d) in data.sample_km.iter().enumerate() {
            let up = view.up(d);
            let base = ground[i];
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(base + up * off0, s.colors[i]);
            mesh.colored_vertex(base + up * (off0 + strip_h), s.colors[i]);
            if i > 0 {
                mesh.add_triangle(k - 2, k - 1, k);
                mesh.add_triangle(k - 1, k + 1, k);
            }
        }
        painter.add(Shape::mesh(mesh));
    }
    let strips_px = 2.0 + data.strips.len() as f32 * (strip_h + 1.0);

    // Ticks on the ground.
    for t in &data.ticks {
        let i = ((t.d_km / data.max_km) * (data.sample_km.len() - 1) as f64).round() as usize;
        let g = data.ground_km[i.min(data.ground_km.len() - 1)];
        let base = view.to_screen(t.d_km, g);
        let up = view.up(t.d_km);
        let len = if t.major { 22.0 } else { 14.0 };
        if hover
            .segment(base + up * strips_px, base + up * (strips_px + len), 4.)
            .is_some()
        {
            hover
                .details
                .push(format!("{} · {:.1} km from A", t.label, t.d_km));
        }
        painter.line_segment(
            [base + up * strips_px, base + up * (strips_px + len)],
            Stroke::new(if t.major { 1.6 } else { 0.9 }, t.color),
        );
        labels.place(
            painter,
            base + up * (strips_px + len + 3.0),
            Align2::CENTER_BOTTOM,
            &t.label,
            small,
            t.color,
        );
    }

    // Curves.
    for c in &data.curves {
        if let (Some(pos), Some(label)) = (hover.pos, &c.label) {
            // Choose the closest segment, even on a steep terrain ray.
            let mut nearest = 5.0 + 0.5 * c.stroke.width;
            let mut hit = None;
            for (i, w) in c.pts.windows(2).enumerate() {
                let (Some(h0), Some(h1)) = (w[0].1, w[1].1) else {
                    continue;
                };
                if h0.max(h1) > h_max_km * 1.02 {
                    continue;
                }
                let a = view.to_screen(w[0].0, h0);
                let b = view.to_screen(w[1].0, h1);
                if let Some(t) = hover.segment(a, b, nearest) {
                    nearest = pos.distance(a + (b - a) * t);
                    hit = Some((i, h0 + (h1 - h0) * t as f64));
                }
            }
            if let Some((i, h)) = hit {
                let value = c
                    .values
                    .get(i)
                    .map(|v| {
                        if v.is_finite() {
                            format!(" · {v:.3} {}", c.unit)
                        } else {
                            " · No data".to_owned()
                        }
                    })
                    .unwrap_or_default();
                hover.details.push(format!("{label}{value} · {h:.1} km"));
            }
        }
        let mut run: Vec<Pos2> = Vec::new();
        let mut run_cols: Vec<Color32> = Vec::new();
        let flush = |run: &mut Vec<Pos2>, cols: &mut Vec<Color32>| {
            if run.len() >= 2 {
                if cols.is_empty() {
                    if c.dashed {
                        for s in Shape::dashed_line(run, c.stroke, 6.0, 4.0) {
                            painter.add(s);
                        }
                    } else {
                        painter.add(Shape::line(std::mem::take(run), c.stroke));
                    }
                } else {
                    for w in 0..run.len() - 1 {
                        painter.line_segment(
                            [run[w], run[w + 1]],
                            Stroke::new(c.stroke.width, cols[w]),
                        );
                    }
                }
            }
            run.clear();
            cols.clear();
        };
        for (i, (d, h)) in c.pts.iter().enumerate() {
            match h {
                Some(h) if *h <= h_max_km * 1.02 => {
                    run.push(view.to_screen(*d, *h));
                    if let Some(cols) = &c.colors {
                        run_cols.push(cols[i.min(cols.len() - 1)]);
                    }
                }
                _ => flush(&mut run, &mut run_cols),
            }
        }
        flush(&mut run, &mut run_cols);
        let Some(label) = &c.label else { continue };
        if let Some((d, Some(h))) = c.pts.iter().find(|(_, h)| h.is_some()) {
            let p = view.to_screen(*d + data.max_km * 0.02, *h);
            labels.place(
                painter,
                p + Vec2::new(4.0, -2.0),
                Align2::LEFT_BOTTOM,
                label,
                small,
                c.stroke.color.gamma_multiply(1.6).to_opaque(),
            );
        }
    }

    // Layer bands and schematic mirror hops.
    crate::modelview::draw_layers(
        layer_views,
        painter,
        view,
        data.max_km,
        h_max_km,
        style,
        labels,
        hover,
    );
    let mut bounces = Vec::new();
    for m in mirror_hops {
        m.draw(painter, view, h_max_km, style, labels, &mut bounces, hover);
    }
    let bounce_note = crate::modelview::draw_bounces(painter, view, &bounces, style, labels);

    for b in &bounces {
        let p = view.to_screen(b.d_km, 0.);
        if hover.segment(p, p - view.up(b.d_km) * 9., 5.).is_some() {
            hover
                .details
                .push(format!("Reflection at {:.1} km · {}", b.d_km, b.text));
            if let Some(note) = &bounce_note {
                if !hover.details.contains(note) {
                    hover.details.push(note.clone());
                }
            }
        }
    }
}

fn draw_axes_and_markers(
    painter: &Painter,
    view: &SliceView,
    data: &SliceData,
    small: &FontId,
    labels: &mut Labeler,
    hover: &mut Hover,
) {
    let h_max_km = view.h_max_km;
    // Markers.
    for m in &data.markers {
        let p = view.to_screen(m.d_km, m.h_km.min(h_max_km));
        if hover.pos.is_some_and(|pos| p.distance(pos) <= 7.) {
            hover.details.push(format!(
                "{} · {:.1} km along path · {:.1} km high",
                m.label, m.d_km, m.h_km
            ));
        }
        painter.circle_filled(p, 4.0, m.color);
        painter.circle_stroke(p, 4.0, Stroke::new(1.0, Color32::BLACK));
        labels.place(
            painter,
            p + Vec2::new(7.0, 0.0),
            Align2::LEFT_CENTER,
            &m.label,
            small,
            m.color,
        );
    }

    // Axes: distance along the ground, height at the station.
    let d_step = nice_step(data.max_km, 8.0);
    let mut d = 0.0;
    while d <= data.max_km * (1.0 + 1e-9) {
        let p = view.to_screen(d, 0.0);
        let up = view.up(d);
        painter.line_segment([p, p - up * 6.0], Stroke::new(1.0, Color32::from_gray(150)));
        painter.text(
            p - up * 8.0 + Vec2::new(0.0, 2.0),
            Align2::CENTER_TOP,
            format!("{}", d.round() as i64),
            FontId::proportional(crate::MIN_FONT_PT),
            Color32::from_gray(190),
        );
        d += d_step;
    }
    let h_step = nice_step(h_max_km, 5.0);
    let mut h = 0.0;
    while h <= h_max_km + 1e-6 {
        let p = view.to_screen(0.0, h);
        painter.line_segment(
            [p, p + Vec2::new(-6.0, 0.0)],
            Stroke::new(1.0, Color32::from_gray(150)),
        );
        let txt = if h_max_km < 5.0 {
            format!("{:.0} m", h * 1000.0)
        } else {
            format!("{:.0} km", h)
        };
        painter.text(
            p + Vec2::new(-9.0, 0.0),
            Align2::RIGHT_CENTER,
            txt,
            FontId::proportional(crate::MIN_FONT_PT),
            Color32::from_gray(190),
        );
        h += h_step;
    }
    // Height grid lines (faint) at each step.
    let mut h = h_step;
    while h <= h_max_km + 1e-6 {
        let pts: Vec<Pos2> = (0..=64)
            .map(|k| view.to_screen(data.max_km * k as f64 / 64.0, h))
            .collect();
        painter.add(Shape::line(
            pts,
            Stroke::new(0.4, Color32::from_rgba_unmultiplied(255, 255, 255, 40)),
        ));
        h += h_step;
    }
}

/// The dock is laid out before the maps. Finish the indicator in the same
/// frame, once we know whether the pointer hit a visible guide stroke.
#[derive(Default)]
pub struct MapIndicator {
    separate_slice: bool,
    slice: Option<(Painter, SliceView)>,
    hit: Option<LatLon>,
}

impl MapIndicator {
    /// A detached slice is drawn after the maps, in its own viewport.
    pub fn new(separate_slice: bool) -> Self {
        Self { separate_slice, ..Self::default() }
    }

    pub fn guide(
        &mut self,
        painter: &Painter,
        map: &layers::MapView,
        pointer: Option<Pos2>,
        shapes: impl IntoIterator<Item = Shape>,
    ) {
        let pointer = pointer.filter(|&p| {
            (self.slice.is_some() || self.separate_slice) && map.bounds().contains(p) && map.unproject(p).is_some()
        });
        let hover = Hover::new(pointer);
        let mut nearest = f32::INFINITY;
        painter.extend(shapes.into_iter().inspect(|shape| {
            let Some(pos) = pointer else { return };
            let mut check = |a: Pos2, b: Pos2, width: f32| {
                if let Some(t) = hover.segment(a, b, width * 0.5) {
                    let point = a.lerp(b, t);
                    let distance = point.distance_sq(pos);
                    if distance < nearest {
                        self.hit = map.unproject(point).or_else(|| map.unproject(pos));
                        nearest = distance;
                    }
                }
            };
            match shape {
                Shape::LineSegment { points, stroke } => check(points[0], points[1], stroke.width),
                Shape::Path(path) => {
                    for pair in path.points.windows(2) {
                        check(pair[0], pair[1], path.stroke.width);
                    }
                }
                _ => {}
            }
        }));
    }

    pub fn paint(self, data: &SliceData, style: &Style) {
        let (Some((painter, view)), Some(hit)) = (self.slice, self.hit) else {
            return;
        };
        let d = angular_distance(data.center, hit) * EARTH_RADIUS_KM;
        let off = (bearing(data.center, hit) - data.az_deg).to_radians();
        let d =
            if d > 1e-6 && data.max_km > std::f64::consts::PI * EARTH_RADIUS_KM && off.cos() < 0. {
                std::f64::consts::TAU * EARTH_RADIUS_KM - d
            } else {
                d
            };
        let d = d.min(data.max_km);
        let i = (d / data.max_km * (data.sample_km.len() - 1) as f64).round() as usize;
        let g = data.ground_km[i.min(data.ground_km.len() - 1)];
        let painter = &painter;
        let small = &style.small_font;
        let h_max_km = view.h_max_km;
        let gp = view.to_screen(d, g);
        let cyan = Color32::from_rgb(80, 220, 255);
        painter.line_segment(
            [gp, view.to_screen(d, h_max_km)],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(80, 220, 255, 150)),
        );
        painter.circle_filled(gp, 4.0, cyan);
        painter.circle_stroke(gp, 4.0, Stroke::new(1.0, Color32::BLACK));
        layers::label(
            painter,
            gp + view.up(d) * 10.0 + Vec2::new(6.0, 0.0),
            Align2::LEFT_CENTER,
            &format!("map pointer {d:.0} km"),
            small,
            cyan,
        );
    }
}

/// Draw the slice and return the distance under the pointer when it is over the slice.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    painter: &Painter,
    rect: Rect,
    data: &SliceData,
    curved: bool,
    style: &Style,
    hover: &mut Hover,
    indicator: Option<&mut MapIndicator>,
    layer_views: &[crate::modelview::LayerView],
    mirror_hops: &[&crate::modelview::MirrorHops],
    traces: &[&crate::raytraces::Layer],
    color_by: ColorBy,
    density: Option<&density::Layer>,
    surface: Option<&Surface>,
    transform: SliceTransform,
    ray_cache: Option<&RayCaches>,
) -> Option<f64> {
    if !data.max_km.is_finite() || data.max_km <= 0.0 {
        return None;
    }
    // Finished traces and their visibility can change independently of the
    // cached slice. Only expand the automatic range, leaving room at the top.
    let mut h_max_km = data.h_max_km;
    if data.auto_height {
        if density.is_some() {
            h_max_km = h_max_km.max(500.);
        }
        for layer in traces {
            h_max_km = h_max_km.max(layer.peak_km * 1.05);
        }
    }
    // Leave room for endpoint tick labels beside the density scale. Use
    // equal insets so the centre for cursor-anchored zoom stays fixed.
    let plot = if density.is_some() && rect.width() > 320. {
        rect.shrink2(Vec2::new(32., 0.))
    } else {
        rect
    };
    let view = SliceView::new(plot, data.max_km, h_max_km, curved, transform)
        .with_depth(surface.map(|s| s.half_km));
    painter.rect_filled(rect, 0.0, Color32::from_rgb(14, 16, 22));
    let mut labels = Labeler::default();
    let small = &style.small_font;

    let profile = view.shows_profile();
    let density = density.filter(|_| profile);
    let at = hover.pos.and_then(|p| view.unproject(p));
    if let Some(layer) = density {
        layer.paint(painter, &view, at, hover);
    }
    // Bands.
    for b in data.bands.iter().filter(|_| profile) {
        if at.is_some_and(|(d, h)| (b.d0..=b.d1).contains(&d) && (0.0..=h_max_km).contains(&h)) {
            hover
                .details
                .push(format!("{} · {:.0}–{:.0} km", b.label, b.d0, b.d1));
        }
        let mut poly = Vec::new();
        let n = 24;
        for k in 0..=n {
            poly.push(view.to_screen(b.d0 + (b.d1 - b.d0) * k as f64 / n as f64, 0.0));
        }
        for k in (0..=n).rev() {
            poly.push(view.to_screen(b.d0 + (b.d1 - b.d0) * k as f64 / n as f64, h_max_km));
        }
        painter.add(Shape::convex_polygon(poly, b.color, Stroke::NONE));
        labels.place(
            painter,
            view.to_screen((b.d0 + b.d1) / 2.0, h_max_km * 0.92),
            Align2::CENTER_CENTER,
            &b.label,
            small,
            Color32::from_rgb(255, 170, 255),
        );
    }

    if let Some(surface) = surface {
        surface.paint(painter, &view);
    }

    if profile {
        draw_profile(
            painter,
            &view,
            data,
            style,
            &mut labels,
            hover,
            at,
            layer_views,
            mirror_hops,
        );
    }

    let cache_for = |l: &crate::raytraces::Layer| ray_cache.and_then(|cs| cs.get(&l.id));
    let default_filter = rays::RayFilter::default();
    let filter_for = |l: &crate::raytraces::Layer| cache_for(l).map_or(&default_filter, |c| &c.filter);
    let scales: Vec<_> = traces.iter().map(|l| {
        let by = cache_for(l).map_or(color_by, |c| c.color_by);
        by.scale(filter_for(l).rays(l, view.max_km).map(|r| &r.metrics))
    }).collect();
    let show_tracks = view.camera.is_some() && traces.iter()
        .flat_map(|l| filter_for(l).rays(l, view.max_km)).take(9).count() <= 8;
    let plane_details = hover.details.len();
    let picked = traces.iter().zip(&scales).filter_map(|(layer, scale)| {
        let one = std::slice::from_ref(layer);
        if let Some(batch) = cache_for(layer).and_then(|c| c.draw(painter, &view, one, scale)) {
            batch.pick(painter, &view, one, scale, hover)
        } else {
            draw_trace_layer(
                painter, &view, (&layer.name, layer.color, layer.from_b),
                filter_for(layer).rays(layer, view.max_km), scale, hover, show_tracks,
            )
        }
    }).min_by(|a, b| a.0.total_cmp(&b.0));

    if profile {
        draw_axes_and_markers(painter, &view, data, small, &mut labels, hover);
    }
    // A rotated ray can be far from the reference plane under the cursor.
    // Link the map to the actual along-path sample and mark its projection.
    let at = if let Some((_, p)) = picked.filter(|_| view.camera.is_some()) {
        hover.details.drain(..plane_details);
        let anchor = view.to_screen(p.distance_km, p.height_km);
        if anchor.distance(p.pos) > 4. {
            painter.extend(Shape::dashed_line(
                &[p.pos, anchor],
                Stroke::new(1., Color32::from_white_alpha(150)),
                3.,
                3.,
            ));
            painter.circle_stroke(anchor, 2.5, Stroke::new(1., Color32::WHITE));
        }
        Some((p.distance_km, p.height_km))
    } else {
        at
    };

    // Hover readout.
    if let Some((d, h)) = at {
        let i = (d / data.max_km * (data.sample_km.len() - 1) as f64).round() as usize;
        let g = data.ground_km[i.min(data.ground_km.len() - 1)];
        let p = destination(data.center, data.az_deg, d / EARTH_RADIUS_KM);
        hover.details.push(format!(
                "{d:.1} km from A · {h:.2} km above A’s ground\n{} {:+.0} m relative to A\n{}°, {}° · {}",
                data.terrain_source[i], g * 1000., layers::fmt_deg(p.lat), layers::fmt_deg(p.lon),
                crate::geo::maidenhead::encode(p, 6)
            ));
        let gp = view.to_screen(d, g);
        painter.line_segment(
            [gp, view.to_screen(d, h_max_km)],
            Stroke::new(0.6, Color32::from_rgba_unmultiplied(255, 255, 255, 90)),
        );
        painter.circle_filled(gp, 3.0, Color32::WHITE);
    }
    let legend_area = density.map_or(rect, |layer| layer.legend(painter, rect, style));
    trace_legend(
        painter,
        legend_area,
        traces,
        &scales,
        &mut labels,
        &style.label_font,
    );
    if let Some(indicator) = indicator {
        indicator.slice = Some((painter.clone(), view));
    }
    at.map(|(d, _)| d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_pointer_requires_a_visible_slice_stroke_this_frame() {
        use layers::{Alt, MapView};
        let ctx = egui::Context::default();
        let center = LatLon::new(0., 0.);
        let origin = Pos2::new(300., 300.);
        let view = MapView {
            center_px: origin,
            radius_px: 300.,
            proj: AzEq::new(center),
            max_c: std::f64::consts::PI,
            top_az_deg: 0.,
            viewport: None,
            rim_label_offset: 0.,
            alt: None,
        };
        let stroke = Stroke::new(2.5, Color32::WHITE);
        let check = |map: &MapView, pos: Pos2, shapes: &[Shape], long: bool| {
            let data = trace_axes(crate::raytraces::Section {
                center,
                az_deg: if long { 270. } else { 90. },
                max_km: if long { 330_f64 } else { 90_f64 }.to_radians() * EARTH_RADIUS_KM,
            });
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 900.))),
                    ..Default::default()
                },
                |ui| {
                    let painter = ui.painter();
                    let rect = Rect::from_min_max(Pos2::new(10., 610.), Pos2::new(790., 880.));
                    let mut marker = MapIndicator::default();
                    let style = Style::default();
                    draw(
                        painter,
                        rect,
                        &data,
                        false,
                        &style,
                        &mut Hover::new(None),
                        Some(&mut marker),
                        &[],
                        &[],
                        &[],
                        ColorBy::Layer,
                        None,
                        None,
                        SliceTransform::default(),
                        None,
                    );
                    marker.guide(painter, map, Some(pos), shapes.iter().cloned());
                    marker.paint(&data, &style);
                },
            );
            out.textures_delta.clear();
            out.shapes.iter().find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text().starts_with("map pointer ") => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
        };
        let line = [Shape::line_segment([origin, Pos2::new(450., 300.)], stroke)];
        let hit = Pos2::new(390., 300.);
        assert!(check(&view, hit, &line, false).is_some());
        assert_eq!(check(&view, Pos2::new(300., 390.), &line, false), None);
        assert_eq!(check(&view, hit + Vec2::new(0., 2.), &line, false), None);
        assert_eq!(check(&view, Pos2::new(460., 300.), &line, false), None);
        let return_leg = Shape::dashed_line(
            &[Pos2::new(600., 300.), Pos2::new(350., 300.)],
            stroke,
            6.,
            4.,
        );
        assert!(check(&view, Pos2::new(397., 300.), &return_leg, true)
            .is_some_and(|text| text.starts_with("map pointer 33")));
        assert_eq!(check(&view, Pos2::new(392., 300.), &return_leg, true), None);
        let mercator = MapView {
            alt: Some(Alt::Mercator {
                lon0: 0.,
                y0: 0.,
                world_px: 600.,
            }),
            max_c: f64::INFINITY,
            ..view
        };
        let arc = [LatLon::new(0., 170.), LatLon::new(0., -170.)];
        let path: Vec<_> = layers::path_shapes(&mercator, &arc, stroke, 1.).collect();
        assert_eq!(check(&mercator, origin, &path, true), None);
        assert!(check(&mercator, Pos2::new(595., 300.), &path, true).is_some());
        let globe = MapView {
            alt: Some(Alt::Globe {
                center,
                radius_px: 300.,
            }),
            max_c: std::f64::consts::FRAC_PI_2,
            ..view
        };
        let hidden: Vec<_> = layers::path_shapes(&globe, &arc, stroke, 1.).collect();
        assert_eq!(check(&globe, origin, &hidden, true), None);
    }

    #[test]
    fn crossings_find_multiples() {
        let d = vec![0.0, 10.0, 20.0, 30.0];
        let v = vec![1.0, 12.0, 19.0, 31.0];
        let c = crossings(&v, &d, 10.0);
        let ks: Vec<f64> = c.iter().map(|x| x.1).collect();
        assert_eq!(ks, vec![10.0, 20.0, 30.0]);
        assert!((c[0].0 - 8.18).abs() < 0.1);
    }

    #[test]
    fn flat_and_curved_views_round_trip() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 300.0));
        for curved in [false, true] {
            let v = SliceView::new(rect, 4000.0, 450.0, curved, SliceTransform::default());
            for (d, h) in [(0.0, 0.0), (1000.0, 100.0), (3999.0, 440.0)] {
                let p = v.to_screen(d, h);
                assert!(rect.expand(1.0).contains(p), "{curved} {d} {h} -> {p:?}");
                let (d2, h2) = v.unproject(p).unwrap();
                assert!(
                    (d2 - d).abs() < 1.0 && (h2 - h).abs() < 0.5,
                    "{curved}: {d},{h} -> {d2},{h2}"
                );
            }
        }
    }

    #[test]
    fn zoom_and_pan_keep_the_pointer_fixed_and_round_trip() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(900.0, 300.0));
        for curved in [false, true] {
            let mut t = SliceTransform::default();
            let base = SliceView::new(rect, 6000.0, 400.0, curved, t);
            let anchor = base.to_screen(2500.0, 120.0);
            t.zoom_about(2.5, anchor, rect.center());
            t.pan += Vec2::new(-30.0, 12.0);
            let v = SliceView::new(rect, 6000.0, 400.0, curved, t);
            // The anchored point moved only by the pan.
            let moved = v.to_screen(2500.0, 120.0) - anchor;
            assert!(
                (moved - Vec2::new(-30.0, 12.0)).length() < 1e-3,
                "{moved:?}"
            );
            // Screen distances grew by the zoom factor.
            let a = base.to_screen(1000.0, 0.0) - base.to_screen(4000.0, 0.0);
            let b = v.to_screen(1000.0, 0.0) - v.to_screen(4000.0, 0.0);
            assert!((b.length() / a.length() - 2.5).abs() < 1e-4);
            // unproject inverts to_screen under the transform.
            let (d, h) = v.unproject(v.to_screen(3300.0, 90.0)).unwrap();
            assert!(
                (d - 3300.0).abs() < 0.5 && (h - 90.0).abs() < 0.5,
                "{d} {h}"
            );
        }
        let mut t = SliceTransform::default();
        t.zoom_about(1000.0, Pos2::ZERO, Pos2::ZERO);
        assert_eq!(t.zoom, SliceTransform::MAX_ZOOM);
        assert!(!t.is_identity());
    }

    fn sample(distance_km: f64, height_km: f64, cross_km: f64) -> RayPoint {
        RayPoint {
            distance_km,
            height_km,
            cross_km,
        }
    }

    #[test]
    fn ray_segments_end_at_the_height_limit_and_resume_on_descent() {
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 360.));
        let arc = [
            sample(0., 0., 0.),
            sample(500., 200., 8.),
            sample(1500., 200., -6.),
            sample(2000., 0., 0.),
        ];
        for curved in [false, true] {
            let view = SliceView::new(rect, 2000., 100., curved, SliceTransform::default());
            let mut runs = Vec::new();
            ray_runs(&view, &arc, false, |r| runs.push(r));
            assert_eq!(runs.len(), 2);
            assert_eq!(
                [runs[0][0].pos, runs[0][1].pos],
                [view.to_screen(0., 0.), view.to_screen(250., 100.)]
            );
            assert_eq!(
                [runs[1][0].pos, runs[1][1].pos],
                [view.to_screen(1750., 100.), view.to_screen(2000., 0.)]
            );
            assert_eq!(runs[0][1].cross_km, 4.);
            assert_eq!(runs[1][0].cross_km, -3.);
        }
    }

    #[test]
    fn rotated_ray_hover_follows_the_visible_segment_without_letter_markers() {
        use crate::raytraces::Ray;
        let rays = [Ray {
            ionosphere: None,
            label: "path".into(),
            mode: hf_raytracers::Mode::X,
            metrics: Default::default(),
            points: vec![
                sample(0., 0., 0.),
                sample(500., 200., 8.),
                sample(1500., 200., -8.),
                sample(2000., 0., 0.),
            ],
        }];
        let scale = ColorBy::Layer.scale(rays.iter().map(|r| &r.metrics));
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 360.));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for curved in [false, true] {
                for from_b in [false, true] {
                    let transform = SliceTransform {
                        zoom: 1.25,
                        pan: Vec2::new(12., -7.),
                        orbit: Some(orbit::Orbit::oblique()),
                        ..Default::default()
                    };
                    let view =
                        SliceView::new(rect, 2000., 400., curved, transform).with_depth(Some(10.));
                    let z = if from_b { -8. } else { 8. };
                    let start = view.project(500., 200., z);
                    let end = view.project(1500., 200., -z);
                    for (t, expected) in [
                        (0.25, "4.00 km left of slice here"),
                        (0.5, "on slice here"),
                        (0.75, "4.00 km right of slice here"),
                    ] {
                        let mut hover = Hover::new(Some(start.lerp(end, t)));
                        let (_, pick) = draw_trace_layer(
                            ui.painter(),
                            &view,
                            ("D", Color32::CYAN, from_b),
                            &rays,
                            &scale,
                            &mut hover,
                            true,
                        )
                        .unwrap();
                        assert_eq!(hover.details, [format!("D · {expected} · path")]);
                        assert!((pick.distance_km - (500. + f64::from(t) * 1000.)).abs() < 0.001);
                        assert_eq!(pick.height_km, 200.);
                    }
                }
            }
        });
        output.textures_delta.clear();
        assert!(!output
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, Shape::Text(t) if matches!(t.galley.text(), "L" | "R"))));
    }

    #[test]
    fn hover_picks_closest_ray_for_each_layer_under_zoom_and_pan() {
        use crate::raytraces::{Ray, RayMetrics};
        use hf_raytracers::Mode;

        let rays = [("X", Mode::X, 202.), ("O", Mode::O, 200.)].map(|(label, mode, h)| Ray {
            ionosphere: None,
            label: label.to_owned(),
            mode,
            metrics: RayMetrics {
                loss_db: Some(h - 80.),
                ..Default::default()
            },
            points: vec![
                sample(0., 0., 0.),
                sample(1000., h, 1e-10),
                sample(2000., 0., 0.),
            ],
        });
        let scale = ColorBy::Layer.scale(rays.iter().map(|r| &r.metrics));
        let loss = ColorBy::Loss.scale(rays.iter().map(|r| &r.metrics));
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 360.));
            let transform = SliceTransform {
                zoom: 1.5,
                pan: Vec2::new(24., -17.),
                ..Default::default()
            };
            for curved in [false, true] {
                let view = SliceView::new(rect, 2000., 450., curved, transform);
                let mut hover = Hover::new(Some(view.to_screen(1000., 202.)));
                for name in ["D", "I"] {
                    draw_trace_layer(
                        ui.painter(),
                        &view,
                        (name, Color32::CYAN, false),
                        &rays,
                        &scale,
                        &mut hover,
                        false,
                    );
                }
                assert_eq!(hover.details, ["D · X", "I · X"]);
                let mut colored = Hover::new(hover.pos);
                draw_trace_layer(
                    ui.painter(),
                    &view,
                    ("D", Color32::CYAN, false),
                    &rays,
                    &loss,
                    &mut colored,
                    false,
                );
                assert_eq!(colored.details, ["D · X · path loss 122.0 dB"]);
                let mut miss = Hover::new(Some(view.to_screen(1000., 50.)));
                draw_trace_layer(
                    ui.painter(),
                    &view,
                    ("D", Color32::CYAN, false),
                    &rays,
                    &scale,
                    &mut miss,
                    false,
                );
                assert!(miss.details.is_empty());
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn moisture_can_only_update_permittivity_at_valid_soilgrids_samples() {
        use crate::predict::{Ground, GroundPoints};
        use SoilSource::*;
        let mask = LandMask::embedded();
        let land = LatLon::new(40., -100.);
        let far = LatLon::new(41., -100.);
        let sea = LatLon::new(0., -150.);
        let points = GroundPoints(vec![(land, 22., 0.02), (sea, 30., 0.04)]);
        let moisture = |value| crate::ecmwf::SoilMoisture {
            init: chrono::DateTime::UNIX_EPOCH,
            step_h: 0,
            grid: std::sync::Arc::new(realtime::LatLonGrid {
                nlat: 3,
                nlon: 4,
                lat0: -90.,
                lon0: 0.,
                dlat: 90.,
                dlon: 90.,
                values: vec![value; 12],
            }),
        };
        for water in [0.125, 0.375] {
            let live = moisture(water);
            let at = |source: SoilSource, p| source.ground_at(p, &mask, &points, Some(&live));
            let live_eps = crate::soil::topp_permittivity(water as f64);
            assert_eq!(at(Combined, land), ((live_eps, 0.02), Ground::COMBINED));
            assert_eq!(at(Combined, far), (GroundPoints::LAND, "Average land"));
            assert_eq!(at(LandSea, land), (GroundPoints::LAND, "Average land"));
            for source in SoilSource::ALL {
                assert_eq!(at(source, sea), (GroundPoints::SEA, "Sea water"));
            }
            let invalid = GroundPoints(vec![(land, 22., f64::NAN)]);
            assert_eq!(
                Combined.ground_at(land, &mask, &invalid, Some(&live)).0,
                GroundPoints::LAND
            );
        }
        for missing in [None, Some(moisture(f32::NAN))] {
            assert_eq!(
                Combined.ground_at(land, &mask, &points, missing.as_ref()),
                ((22., 0.02), Ground::SOILGRIDS)
            );
            assert_eq!(
                Combined.ground_at(far, &mask, &points, missing.as_ref()).0,
                GroundPoints::LAND
            );
        }
    }

    #[test]
    fn hover_finds_height_comparisons_and_split_layers() {
        use crate::ionomodel::Band;
        use crate::modelview::{slice_distances, LayerView, SliceLayer};
        let n = slice_distances(2500.).len();
        let layers = vec![
            LayerView {
                row: SliceLayer::F,
                name: "Model A".into(),
                comparison: None,
                bands: vec![Band::new(300., 160., 400., 9.); n],
                f1: Some(vec![Band::new(175., 145., 185., 4.); n]),
            },
            LayerView {
                row: SliceLayer::F,
                name: "Model B".into(),
                comparison: Some(0),
                bands: vec![Band::line(301., 8.); n],
                f1: None,
            },
            LayerView {
                row: SliceLayer::F,
                name: "Model C".into(),
                comparison: Some(1),
                bands: vec![Band::line(299., 8.5); n],
                f1: None,
            },
        ];
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            for curved in [false, true] {
                let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 360.));
                let view = SliceView::new(
                    rect,
                    2500.,
                    450.,
                    curved,
                    SliceTransform {
                        zoom: 1.5,
                        pan: Vec2::new(30., 40.),
                        ..Default::default()
                    },
                );
                let read = |h| {
                    let mut hover = Hover::new(Some(view.to_screen(1200., h)));
                    crate::modelview::draw_layers(
                        &layers,
                        ui.painter(),
                        &view,
                        2500.,
                        450.,
                        &Style::default(),
                        &mut Labeler::default(),
                        &mut hover,
                    );
                    hover.details.join(" ")
                };
                let f1 = read(170.);
                assert!(f1.contains("F1 peak 175.0") && !f1.contains("F2"), "{f1}");
                let f2 = read(300.);
                for expected in [
                    "Model A",
                    "F2 peak 300.0",
                    "Model B",
                    "Model C",
                    "8.500 MHz",
                ] {
                    assert!(f2.contains(expected), "{f2}");
                }
                assert!(read(50.).is_empty());
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn coincident_stations_have_no_slice() {
        let p = LatLon::new(41., -73.);
        assert!(coincident(p, p));
        assert!(coincident(LatLon::new(1., -180.), LatLon::new(1., 180.)));
        assert!(coincident(LatLon::new(90., 8.), LatLon::new(90., 92.)));
        assert!(!coincident(p, LatLon::new(41.000001, -73.)));
        assert!(nice_step(0., 8.) > 0.);
    }

    #[test]
    fn nice_steps() {
        assert_eq!(nice_step(400.0, 8.0), 50.0);
        assert_eq!(nice_step(20015.0, 8.0), 2500.0);
    }
}
