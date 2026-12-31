use super::super::{DensitySource, Raster, TrayzersApp};
use super::schema::*;
use crate::{
    geo::{self, LatLon, EARTH_RADIUS_KM as R},
    modelview::{LayerSource, SliceLayer},
    raster::{Grid, Polar},
    raytraces::{LayerId, Ray, RayPoint, Section},
    slice_density::Input,
};

use rayon::prelude::*;
use std::sync::{atomic::AtomicBool, Arc};

pub const C: f64 = 299.792458; // km per millisecond
pub fn plasma(n: f64) -> f64 {
    8.97866e-6 * n.sqrt()
}

pub struct Paths {
    pub section: Section,
    pub from_b: bool,
    pub time: Option<i64>,
    pub mhz: f64,
    pub solver: String,
    pub rays: Vec<Ray>,
}

impl Paths {
    pub fn tx(&self) -> LatLon {
        if self.from_b {
            geo::destination(
                self.section.center,
                self.section.az_deg,
                self.section.max_km / R,
            )
        } else {
            self.section.center
        }
    }
    pub fn azimuth(&self) -> f64 {
        if self.from_b {
            (geo::bearing(self.tx(), self.section.center)
                + if self.section.max_km > std::f64::consts::PI * R {
                    180.
                } else {
                    0.
                })
            .rem_euclid(360.)
        } else {
            self.section.az_deg
        }
    }
    pub fn location(&self, p: &RayPoint) -> LatLon {
        self.section.location(p, self.from_b)
    }
}

impl Metric {
    pub fn value(self, r: &Ray) -> Option<f64> {
        let m = r.metrics;
        if !arrival(r) && !matches!(self, Self::Elevation | Self::Peak) {
            return None;
        }
        let v = match self {
            Self::Delay => m.delay_ms?,
            Self::Power => m.signal_dbm?,
            Self::Elevation => m.elevation_deg,
            Self::Absorption => m.absorption_db?,
            Self::Loss => m.loss_db?,
            Self::Group => m.delay_ms? * C,
            Self::Ground => m.surface_km?,
            Self::Peak => apex(r)?.height_km,
        };
        v.is_finite().then_some(v)
    }
}
pub fn apex(r: &Ray) -> Option<&RayPoint> {
    let (i, p) = r
        .points
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.height_km.total_cmp(&b.1.height_km))?;
    (i > 0 && i + 1 < r.points.len() && p.height_km > 0.).then_some(p)
}
pub fn arrival(r: &Ray) -> bool {
    r.metrics.arrival_hop.is_none_or(|hop| hop == r.metrics.hop)
}
pub fn vertical(r: &Ray) -> bool {
    arrival(r)
        && r.metrics.hop == 1
        && (r.metrics.elevation_deg - 90.).abs() < 1e-5
        && r.metrics.delay_ms.is_some()
}

// Resolve the physical values before map colour and clipping transforms.
pub struct Field {
    pub nx: usize,
    pub ny: usize,
    pub origin: [f64; 2],
    pub step: [f64; 2],
    pub radius: Option<f64>,
    pub values: Vec<f32>,
    pub labels: Vec<String>,
}
impl Field {
    fn from_grid(grid: Grid, labels: Vec<String>) -> Self {
        match grid {
            Grid::Regular(g) => Self {
                nx: g.nlon,
                ny: g.nlat,
                origin: [g.lon0, g.lat0],
                step: [g.dlon, g.dlat],
                radius: None,
                values: Arc::unwrap_or_clone(g).values,
                labels,
            },
            Grid::Polar(p, v) => Self {
                nx: p.ranges,
                ny: p.columns,
                origin: [p.center.lon, p.center.lat],
                step: [p.radius_deg / p.ranges as f64, 360. / p.columns as f64],
                radius: Some(p.radius_deg),
                values: v.to_vec(),
                labels,
            },
        }
    }
    pub fn polar(&self) -> Option<Polar> {
        Some(Polar {
            center: LatLon::new(self.origin[1], self.origin[0]),
            radius_deg: self.radius?,
            columns: self.ny,
            ranges: self.nx,
        })
    }
    pub fn at(&self, x: f64, y: f64) -> Option<f64> {
        let i = if let Some(p) = self.polar() {
            p.index(LatLon::new(y, x))?
        } else {
            let wrap = self.step[0] * self.nx as f64 >= 359.99;
            let dx = if wrap {
                (x - self.origin[0]).rem_euclid(360.)
            } else {
                x - self.origin[0]
            };
            let ix = (dx / self.step[0]).round();
            let iy = ((y - self.origin[1]) / self.step[1]).round();
            if ix < 0. || (!wrap && ix >= self.nx as f64) || iy < 0. || iy >= self.ny as f64 {
                return None;
            }
            iy as usize * self.nx + ix as usize % self.nx
        };
        self.values
            .get(i)
            .map(|v| *v as f64)
            .filter(|v| v.is_finite())
    }
    pub fn point(&self, i: usize) -> [f64; 2] {
        if let Some(p) = self.polar() {
            let p = p.point(i);
            [p.lon, p.lat]
        } else {
            [
                geo::normalize_lon(self.origin[0] + self.step[0] * (i % self.nx) as f64),
                self.origin[1] + self.step[1] * (i / self.nx) as f64,
            ]
        }
    }
}

pub enum Data {
    Paths(Paths),
    Map(Field),
    Slice(Field),
    Profile(Vec<[f64; 2]>),
    Surfaces([Field; 2]),
    Bands(Vec<Option<[f64; 4]>>),
}

pub struct Sample {
    pub meta: Meta,
    pub stamp: String,
    pub data: Data,
}

pub struct Graph {
    pub options: Options,
    pub inputs: Vec<Arc<Sample>>,
}
#[derive(Clone)]
pub enum Pick {
    Trace(LayerId),
    Geographic(u64, Section),
    Raster(Raster),
    Band(SliceLayer, LayerSource),
}
#[derive(Clone)]
pub struct Offer {
    pub meta: Meta,
    pub pick: Pick,
}
fn path_key(s: Section) -> String {
    format!(
        "{:.6},{:.6}/{:.6}/{:.4}/",
        s.center.lat, s.center.lon, s.az_deg, s.max_km
    )
}
pub fn return_key(mhz: f64, r: &Ray) -> ReturnKey {
    (
        (mhz * 1e6).round() as i64,
        (r.metrics.elevation_deg * 1e5).round() as i64,
        r.mode as u8,
        r.metrics.hop,
        r.metrics
            .launch_az_deg
            .map(|az| (az.rem_euclid(360.) * 1e5).round() as i64),
    )
}
pub fn stamp(utc: i64) -> String {
    chrono::DateTime::from_timestamp(utc, 0)
        .map(|d| d.format("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_default()
}

pub fn ray_schema(
    volume: bool,
    route: String,
    mhz: f64,
    time: bool,
    samples: impl Iterator<Item = (hf_raytracers::Mode, crate::raytraces::RayMetrics, bool)>,
) -> Schema {
    let mut pairs = 0u64;
    let mut keys = vec![];
    let mut metrics = 0;
    let mut matched = false;
    let mut escaped = false;
    let mut vert = false;
    let mut oblique = false;
    for (mode, metrics_for_leg, has_peak) in samples {
        let ray = Ray {
            ionosphere: None,
            points: vec![],
            mode,
            label: String::new(),
            metrics: metrics_for_leg,
        };
        let r = &ray;
        let mut available = 0u16;
        for m in Metric::ALL {
            if (m == Metric::Peak && has_peak) || m.value(r).is_some() {
                available |= m.bit()
            }
        }
        metrics |= available;
        for m in Metric::ALL {
            if available & m.bit() != 0 {
                pairs |= (available as u64) << (m as u8 * 8)
            }
        }
        if !arrival(r) {
            continue;
        }
        if r.metrics.delay_ms.is_some() {
            keys.push(return_key(mhz, r))
        }
        matched |= r.metrics.hop == 1
            && r.metrics.delay_ms.is_some()
            && r.metrics.surface_km.is_some()
            && has_peak;
        escaped |= r.metrics.hop == 1 && r.metrics.escaped;
        vert |= vertical(r);
        oblique |= r.metrics.delay_ms.is_some() && r.metrics.elevation_deg < 89.99999;
    }
    keys.sort_unstable();
    Schema::Rays {
        volume,
        keys: Arc::new(keys),
        pairs,
        metrics,
        vertical: vert,
        oblique,
        matched,
        escaped,
        time,
        route,
    }
}

pub fn catalogue(app: &TrayzersApp, previous: &[Offer]) -> Vec<Offer> {
    let mut out = vec![];
    for (s, l, mhz, volume) in app.raytraces.graph_layers() {
        if l.rays.is_empty() {
            continue;
        }
        let route = format!("{}{}", path_key(s), l.from_b);
        let when = l.utc.map(stamp).unwrap_or_default();
        let key = format!(
            "trace/{}/{route}/{mhz}/{:?}/{}",
            l.id.method_name(app.raytraces.settings(l.id)),
            l.utc,
            l.details
        );
        let name = format!(
            "{} · {} · {:.1}° · {:.0} km · {when}",
            l.name,
            if l.from_b { "B → A" } else { "A → B" },
            s.az_deg,
            s.max_km
        );
        let schema = ray_schema(
            volume,
            route,
            mhz,
            l.utc.is_some(),
            l.rays
                .iter()
                .map(|r| (r.mode, r.metrics, apex(r).is_some())),
        );
        out.push(Offer {
            meta: Meta { key, name, schema },
            pick: Pick::Trace(l.id),
        });
    }
    out.extend(
        app.ray_maps
            .graph_paths()
            .filter_map(|map| super::geographic::offer(map, previous)),
    );
    for (r, site) in app
        .ray_maps
        .graph_outputs()
        .map(|(o, p)| (Raster::Raytrace(o), format!("{:.6},{:.6}", p.lat, p.lon)))
        .chain(Raster::all().into_iter().map(|r| (r, String::new())))
    {
        let f = &app.feeds;
        let ready = match r {
            Raster::Aurora => f.ovation.data().is_some(),
            Raster::Drap => f.drap.data().is_some(),
            Raster::Gim => f.gim.data().is_some(),
            Raster::SoilMoisture => f.soil_moisture.data().is_some(),
            Raster::Magnetic(k) => f.magnetic(k).data().is_some(),
            Raster::AnomSwpcTec | Raster::AnomSwpcMuf => f.wam_anomaly.data().is_some(),
            Raster::WamProfile(_) => app.wamipe_profiles().is_some(),
            Raster::Density(DensitySource::WamIpe) => app.live_density().is_some(),
            _ if r.uses_glotec() => f.glotec.data().is_some(),
            _ if r.uses_wamipe() => app.wamipe_now().is_some(),
            _ => true,
        };
        if !ready {
            continue;
        }
        let read = r.readout(&app.raster_density);
        let mut name = r.label();
        let key = match r {
            Raster::Density(d @ DensitySource::Saved(_)) => {
                format!("density/{}", d.config().unwrap().id)
            }
            Raster::Model(m) => format!(
                "model/{}/{}/{}",
                m.entry().unwrap().config.id,
                read.parameter,
                read.unit
            ),
            Raster::Raytrace(o) => format!(
                "map/{site}/{:?}/{}",
                app.ray_maps.valid(o),
                app.ray_maps.graph_key(o)
            ),
            _ => format!("layer/{r:?}"),
        };
        let schema = match r {
            Raster::Density(s) => {
                if s == DensitySource::WamIpe && app.live_density().is_none() {
                    continue;
                }
                name = format!("Electron density · {} · 3D", s.label());
                Schema::Volume
            }
            _ => {
                let polar = matches!(r, Raster::Raytrace(_));
                let categories = if let Raster::Raytrace(o) = r {
                    !app.ray_maps.categories(o).is_empty()
                } else {
                    false
                };
                Schema::Map {
                    quantity: read.parameter,
                    unit: read.unit.into(),
                    categories,
                    polar,
                    site,
                }
            }
        };
        out.push(Offer {
            meta: Meta { key, name, schema },
            pick: Pick::Raster(r),
        });
    }
    if app.center_set && app.slice_target.is_some() {
        let (az_deg, max_km) = app.slice_path();
        let path = path_key(Section {
            center: app.center,
            az_deg,
            max_km,
        });
        for row in SliceLayer::ALL {
            let mut choices = LayerSource::fixed_for(row.band())
                .into_iter()
                .map(|(s, name, _)| (s, name.to_string()))
                .collect::<Vec<_>>();
            for entry in crate::ionomodel::entries() {
                let c = &entry.config;
                if crate::ionomodel::layer_support(c.model, &c.values)[row.band().index()] {
                    choices.push((
                        LayerSource::Config {
                            id: c.id.clone(),
                            thickness: true,
                        },
                        crate::ionomodel::config_label(c),
                    ));
                }
            }
            for (src, name) in choices {
                if matches!(src, LayerSource::Glotec { .. }) && app.feeds.glotec.data().is_none()
                    || matches!(src, LayerSource::Wamipe { .. }) && app.wamipe_now().is_none()
                {
                    continue;
                }
                let key = format!("band/{row:?}/{src:?}");
                let name = format!("{} layer · {name} · km", row.label());
                out.push(Offer {
                    meta: Meta {
                        key,
                        name,
                        schema: Schema::Band(path.clone()),
                    },
                    pick: Pick::Band(row, src),
                });
            }
        }
    }
    let mut counts = std::collections::HashMap::new();
    for item in &mut out {
        let count = counts.entry(item.meta.key.clone()).or_insert(0);
        *count += 1;
        if *count > 1 {
            item.meta.key.push_str(&format!("/copy-{count}"));
        }
    }
    out
}

#[derive(Clone)]
pub enum Work {
    Geographic(Meta, crate::raytraces::map::paths::MapPaths),
    Ready(Arc<Sample>),
    Density(Meta, String, Box<Input>),
    Model(
        Meta,
        String,
        Box<(
            crate::ionomodel::Entry,
            usize,
            crate::ionomodel::Drivers,
            crate::ionomodel::Env,
        )>,
    ),
}
impl Offer {
    pub fn prepare(&self, app: &mut TrayzersApp, section: Option<Section>) -> Result<Work, String> {
        let meta = self.meta.clone();
        let mut stamp_text = String::new();
        let unavailable = || format!("No data currently available for {}.", self.meta.name);
        let data = match &self.pick {
            Pick::Geographic(id, _) => {
                let map = app
                    .ray_maps
                    .graph_paths()
                    .find(|m| {
                        m.run == *id
                            && meta.key.split("/copy-").next() == Some(m.identity().as_str())
                    })
                    .ok_or_else(unavailable)?;
                return Ok(Work::Geographic(meta, map));
            }
            Pick::Trace(id) => {
                let (section, l, mhz, _) = app
                    .raytraces
                    .graph_layers()
                    .find(|(_, l, _, _)| l.id == *id)
                    .ok_or_else(unavailable)?;
                stamp_text = l.utc.map(stamp).unwrap_or_default();
                Data::Paths(Paths {
                    section,
                    from_b: l.from_b,
                    time: l.utc,
                    mhz,
                    solver: id.method_name(app.raytraces.settings(*id)),
                    rays: l
                        .rays
                        .iter()
                        .cloned()
                        .map(|mut r| {
                            if !arrival(&r) {
                                r.metrics.delay_ms = None;
                                r.metrics.surface_km = None;
                                r.metrics.absorption_db = None;
                                r.metrics.signal_dbm = None;
                                r.metrics.loss_db = None;
                            }
                            r
                        })
                        .collect(),
                })
            }
            Pick::Raster(r) => {
                stamp_text = app.raster_valid_time(*r).unwrap_or_default();
                match *r {
                    Raster::Density(s) => {
                        let input = if s == DensitySource::WamIpe {
                            Input::WamIpe(app.live_density().ok_or_else(unavailable)?)
                        } else {
                            let c = s.config().ok_or_else(unavailable)?;
                            let d = app.config_drivers(&c);
                            let env = app.model_env(&d);
                            Input::Config(c, d, env)
                        };
                        return Ok(Work::Density(meta, stamp_text, Box::new(input)));
                    }
                    Raster::Model(k) => {
                        let e = k.entry().ok_or_else(unavailable)?;
                        let d = app.config_drivers(&e.config);
                        let env = app.model_env(&d);
                        return Ok(Work::Model(
                            meta,
                            stamp_text,
                            Box::new((e, k.out as usize, d, env)),
                        ));
                    }
                    _ => {
                        let grid = app.graph_grid(*r).ok_or_else(unavailable)?;
                        let labels = if let Raster::Raytrace(o) = *r {
                            app.ray_maps.categories(o).to_vec()
                        } else {
                            vec![]
                        };
                        Data::Map(Field::from_grid(grid, labels))
                    }
                }
            }
            Pick::Band(row, src) => {
                let s = section.ok_or("Select a station path first.")?;
                let (az, km) = app.slice_path();
                if s.center != app.center
                    || (az - s.az_deg).abs() > 1e-6
                    || (s.max_km - km).abs() > 1e-3
                {
                    return Err(
                        "Choose the current station path for the selected slice band.".into(),
                    );
                }
                let layer = row.band();
                let bands = match src {
                    LayerSource::Config { id, .. } => app
                        .slice_layer_bands(layer, id, az, km)
                        .ok_or_else(unavailable)?
                        .1
                        .iter()
                        .map(|b| b[layer.index()])
                        .collect(),
                    _ => {
                        app.feed_layer_bands(layer, src, az, km)
                            .ok_or_else(unavailable)?
                            .1
                    }
                };
                let distances = crate::modelview::slice_distances(km);
                Data::Bands(
                    bands
                        .into_iter()
                        .zip(distances)
                        .map(|(b, d)| b.map(|b| [d, b.hm, b.lo, b.hi]))
                        .collect(),
                )
            }
        };
        Ok(Work::Ready(Arc::new(Sample {
            meta,
            stamp: stamp_text,
            data,
        })))
    }
}

pub fn section(app: &TrayzersApp, selected: &[Offer]) -> Option<Section> {
    selected
        .iter()
        .find_map(|s| match &s.pick {
            Pick::Geographic(_, s) => Some(*s),
            Pick::Trace(id) => app
                .raytraces
                .graph_layers()
                .find(|(_, l, _, _)| l.id == *id)
                .map(|(s, ..)| s),

            _ => None,
        })
        .or_else(|| {
            let (az_deg, max_km) = app.slice_path();
            (app.center_set && app.slice_target.is_some()).then_some(Section {
                center: app.center,
                az_deg,
                max_km,
            })
        })
}

// First upward crossing. Never interpolate through missing levels.
fn crossing(profile: &[f64], heights: &[f64], target: f64) -> Option<f64> {
    profile
        .windows(2)
        .zip(heights.windows(2))
        .find_map(|(n, h)| {
            (n[0] >= 0. && n[0] < target && n[1] >= target)
                .then(|| h[0] + (h[1] - h[0]) * (target - n[0]) / (n[1] - n[0]))
        })
}
fn sample_density(
    input: &Input,
    options: &Options,
    section: Option<Section>,
    paths: &[&Paths],
) -> Result<Data, String> {
    use Kind::*;
    let kind = options.kind;
    if matches!(kind, Section | Curved) {
        let s = section.ok_or("Choose a raytrace or set both stations to sample this section.")?;
        let g = crate::slice_density::sample(s, input, &AtomicBool::new(false))?;
        return Ok(Data::Slice(Field {
            nx: g.nx,
            ny: g.nz,
            origin: [0., 0.],
            step: [g.max_km / (g.nx - 1) as f64, g.top_km / (g.nz - 1) as f64],
            radius: None,
            values: g.values,
            labels: vec![],
        }));
    }
    let map = matches!(kind, Map | Distribution | Errors);
    let heights = if map {
        vec![options.alt as f64]
    } else {
        (0..=500).map(|i| 2. * i as f64).collect()
    };
    let column = match input {
        Input::WamIpe(d) => crate::ionomodel::wam::wam_column(d, &heights)?,
        Input::Config(c, d, e) => crate::ionomodel::density_column(c, d, e, &heights)?,
    };
    if map {
        let mut grid = crate::ionomodel::sami3::grid(vec![]);
        grid.values = (0..grid.nlat * grid.nlon)
            .into_par_iter()
            .map(|i| {
                let p = LatLon::new(
                    grid.lat0 + grid.dlat * (i / grid.nlon) as f64,
                    grid.lon0 + grid.dlon * (i % grid.nlon) as f64,
                );
                column(p).first().copied().unwrap_or(f64::NAN) as f32
            })
            .collect();
        return Ok(Data::Map(Field::from_grid(
            crate::raster::Grid::Regular(Arc::new(grid)),
            vec![],
        )));
    }
    if kind == Iso {
        let origin = paths.first().ok_or("No 3D ray path.")?.tx();
        let (mut x0, mut x1, mut y0, mut y1) = (origin.lon, origin.lon, origin.lat, origin.lat);
        for path in paths {
            for p in path.rays.iter().flat_map(|r| r.points.iter()) {
                let p = path.location(p);
                let lon = origin.lon + geo::normalize_lon(p.lon - origin.lon);
                x0 = x0.min(lon);
                x1 = x1.max(lon);
                y0 = y0.min(p.lat);
                y1 = y1.max(p.lat);
            }
        }
        x0 -= 0.6;
        x1 += 0.6;
        y0 = (y0 - 0.6).max(-90.);
        y1 = (y1 + 0.6).min(90.);
        let size = 25;
        let step = [(x1 - x0) / (size - 1) as f64, (y1 - y0) / (size - 1) as f64];
        let ns = [options.low, options.high].map(|f| (f / 8.97866e-6).powi(2));
        let samples: Vec<_> = (0..size * size)
            .into_par_iter()
            .map(|i| {
                let p = LatLon::new(
                    y0 + step[1] * (i / size) as f64,
                    geo::normalize_lon(x0 + step[0] * (i % size) as f64),
                );
                let col = column(p);
                ns.map(|n| crossing(&col, &heights, n).unwrap_or(f64::NAN) as f32)
            })
            .collect();
        for i in 0..2 {
            if !samples.iter().any(|v| v[i].is_finite()) {
                return Err(format!(
                    "No crossing at {} MHz. Choose a lower surface frequency or another profile.",
                    [options.low, options.high][i]
                ));
            }
        }
        return Ok(Data::Surfaces([0, 1].map(|i| Field {
            nx: size,
            ny: size,
            origin: [x0, y0],
            step,
            radius: None,
            values: samples.iter().map(|v| v[i]).collect(),
            labels: vec![],
        })));
    }
    let point = if kind == Coast {
        paths[0].tx()
    } else {
        LatLon::new(options.site[0], options.site[1])
    };
    let profile: Vec<_> = column(point)
        .into_iter()
        .zip(heights.iter())
        .skip_while(|(n, _)| !n.is_finite() || *n < 0.)
        .take_while(|(n, _)| n.is_finite() && *n >= 0.)
        .map(|(n, &z)| [z, n])
        .collect();
    if !profile.iter().any(|p| p[1] > 0.) {
        return Err("No density profile at this site.".into());
    }
    Ok(Data::Profile(profile))
}

pub fn sample(
    options: Options,
    section: Option<Section>,
    jobs: Vec<Work>,
) -> Result<Graph, String> {
    let mut section = section;
    let mut map_section: Option<Section> = None;
    // Choose the measured bearing before sampling any density background.
    let mut jobs = jobs;
    for job in &mut jobs {
        let Work::Geographic(meta, map) = job else {
            continue;
        };
        let loaded = super::geographic::load(map, meta.clone(), &options)?;
        if matches!(options.kind, Kind::Section | Kind::Curved) {
            if let Data::Paths(p) = &loaded.data {
                let mut s = p.section;
                if let Some(first) = map_section {
                    if crate::geo::normalize_lon(s.az_deg - first.az_deg).abs() > 1e-5 {
                        return Err("These runs have different launch bearings. Choose a bearing shared by both.".into());
                    }
                    s.max_km = s.max_km.max(first.max_km);
                }
                map_section = Some(s);
                section = Some(s);
            }
        }
        *job = Work::Ready(loaded);
    }
    let paths: Vec<_> = jobs
        .iter()
        .filter_map(|j| {
            if let Work::Ready(s) = j {
                if let Data::Paths(p) = &s.data {
                    Some(p)
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect();
    let mut inputs = Vec::new();
    for job in &jobs {
        let (meta, stamp, data) = match job {
            Work::Geographic(..) => {
                unreachable!("geographic paths loaded before dependent density sections")
            }
            Work::Ready(s) => {
                inputs.push(s.clone());
                continue;
            }
            Work::Density(m, t, input) => (m, t, sample_density(input, &options, section, &paths)?),
            Work::Model(m, t, input) => {
                let (e, i, d, env) = input.as_ref();
                let (mut grids, _) =
                    crate::ionomodel::grids(&e.config, d, env).ok_or("Model grid unavailable.")?;
                if *i >= grids.len() {
                    return Err("The selected model output has changed.".into());
                }
                (
                    m,
                    t,
                    Data::Map(Field::from_grid(
                        crate::raster::Grid::Regular(Arc::new(grids.swap_remove(*i))),
                        vec![],
                    )),
                )
            }
        };
        inputs.push(Arc::new(Sample {
            meta: meta.clone(),
            stamp: stamp.clone(),
            data,
        }));
    }
    for input in &inputs {
        match &input.data {
            Data::Map(f) if !f.values.iter().any(|v| v.is_finite()) => {
                return Err(format!("No finite values for {}.", input.meta.name))
            }
            Data::Bands(v) if !v.iter().any(Option::is_some) => {
                return Err(format!("No height data for {}.", input.meta.name))
            }
            _ => {}
        }
    }
    Ok(Graph { options, inputs })
}

// Feed generations also detect corrected data issued for the same valid time.
pub fn revision(app: &TrayzersApp, selected: &[Offer], kind: Kind) -> String {
    use Raster::*;
    let f = &app.feeds;
    let mut key = String::new();
    let model = || {
        format!(
            "{:?}/{}/{}/{}",
            TrayzersApp::model_time(),
            f.indices.generation(),
            f.glotec.generation(),
            f.wamipe.generation()
        )
    };
    if matches!(kind, Kind::Section | Kind::Curved) {
        key.push_str(&format!("{:?}", section(app, selected)))
    }
    for a in selected {
        key.push('|');
        match &a.pick {
            Pick::Geographic(run, _) => key.push_str(&format!("map/{run}")),
            Pick::Trace(id) => key.push_str(&format!("{id:?}")),
            Pick::Band(..) => key.push_str(&model()),
            Pick::Raster(r) => {
                let rev = match *r {
                    Raytrace(_) => app.ray_maps.revision(),
                    Aurora => f.ovation.generation(),
                    Drap => f.drap.generation(),
                    SoilMoisture => f.soil_moisture.generation(),
                    Gim => f.gim.generation(),
                    Tec | Fof2 | Glotec(_) => f.glotec.generation(),
                    WamipeTec
                    | WamipeFof2
                    | Wamipe(_)
                    | WamProfile(_)
                    | Density(DensitySource::WamIpe) => f.wamipe.generation(),
                    Magnetic(k) => f.magnetic(k).generation(),
                    AnomSwpcTec | AnomSwpcMuf => f.wam_anomaly.generation(),
                    _ => {
                        key.push_str(&model());
                        0
                    }
                };
                key.push_str(&format!("{rev}/{:?}", app.raster_valid_time(*r)));
            }
        }
    }
    key
}
