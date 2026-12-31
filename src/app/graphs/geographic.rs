//! Turn a stored geographic run into graph inputs without touching Station A/B.
//! Read paths only on the graph worker. Catalogue refreshes use the index.
use super::{data::*, schema::*};
use crate::{
    geo::LatLon,
    raytraces::{
        map::paths::{delta, MapPaths},
        Ray, RayPoint, Section,
    },
};
use hf_raytracers::{Geo, Vec3, EARTH};
use std::sync::Arc;

pub fn offer(map: MapPaths, previous: &[Offer]) -> Option<Offer> {
    let key = map.identity();
    if let Some(old) = previous
        .iter()
        .find(|a| a.meta.key == key && matches!(a.pick,Pick::Geographic(run,_) if run==map.run))
    {
        return Some(old.clone());
    }
    let records = map.archive.legs();
    if !records.iter().any(|r| r.count >= 2) {
        return None;
    }
    let mhz = map.archive.mhz;
    let name = format!(
        "{} rays #{} · {} · {} MHz · {} legs · {}",
        map.dimension(),
        map.run,
        map.solver(),
        crate::layers::fmt_deg(mhz),
        records.len(),
        stamp(map.utc)
    );
    let name = crate::raytraces::named(&map.name, name);
    let route = format!("geographic/{:.7}/{:.7}", map.center.lat, map.center.lon);
    let schema = ray_schema(
        map.volume,
        route,
        mhz,
        true,
        records.iter().map(|leg| {
            (
                leg.mode,
                leg.metrics,
                leg.peak > 0 && leg.peak + 1 < leg.count,
            )
        }),
    );
    let section = Section {
        center: map.center,
        az_deg: 0.,
        max_km: map.radius_deg.to_radians() * EARTH,
    };
    Some(Offer {
        meta: Meta { key, name, schema },
        pick: Pick::Geographic(map.run, section),
    })
}

/// Use an orthonormal frame through the transmitter, with cross range
/// positive to the left. Do not crop the trajectory at the raster radius.
struct Basis {
    up: Vec3,
    along: Vec3,
    left: Vec3,
}
impl Basis {
    fn new(center: LatLon, az: f64) -> Self {
        let origin = Geo::new(center.lat, center.lon);
        let up = origin.ecef(0.).unit();
        let along = origin.direction(az, 0.);
        Self {
            up,
            along,
            left: up.cross(along),
        }
    }
    fn project(&self, p: Vec3, previous: f64) -> RayPoint {
        let x = p.dot(self.up);
        let y = p.dot(self.along);
        let angle = y.atan2(x);
        let cycles = ((previous / EARTH - angle) / std::f64::consts::TAU).round();
        RayPoint {
            distance_km: (angle + cycles * std::f64::consts::TAU) * EARTH,
            cross_km: p.dot(self.left).atan2(x.hypot(y)) * EARTH,
            height_km: (p.norm() - EARTH).max(0.),
        }
    }
}

pub fn load(map: &MapPaths, mut meta: Meta, o: &Options) -> Result<Arc<Sample>, String> {
    use Kind::*;
    let records = map.archive.legs();
    let section_plot = matches!(o.kind, Section | Curved);
    let draw = matches!(
        o.kind,
        Section | Curved | Local3 | Geo3 | Ortho | Iso | Coast
    );
    let need_peak = draw
        || o.kind == Metrics
        || (o.kind == Scatter && (o.x == Metric::Peak || o.y == Metric::Peak));
    let single = o.launch.filter(|_| draw);
    let nearest = section_plot || o.sector == 0. || single.is_some();
    let bearing = if let Some(id) = single {
        records
            .iter()
            .filter(|r| r.count >= 2 && r.launch == id)
            .find_map(|r| r.metrics.launch_az_deg)
            .ok_or("No matching launch in this run. Check the number shown in the ray tooltip.")?
            .rem_euclid(360.)
    } else if nearest {
        map.archive
            .nearest_bearing(o.bearing)
            .ok_or("No recorded rays for this run.")?
    } else {
        o.bearing
    };
    let width = if section_plot { 0. } else { o.sector };
    let included = |r: &crate::raytraces::map::paths::LegInfo| {
        if let Some(id) = single {
            return r.count >= 2 && r.launch == id;
        }
        !draw
            || (r.count >= 2
                && delta(r.metrics.launch_az_deg.unwrap_or(0.), bearing) <= width * 0.5 + 1e-7
                && (o.elevations[0]..=o.elevations[1]).contains(&r.metrics.elevation_deg))
    };
    let points = records
        .iter()
        .filter(|r| included(r))
        .map(|r| r.count)
        .sum::<usize>();
    // Keep every selected leg. On large figures thin only the display
    // vertices, always retaining the endpoints and the exact sampled apex.
    let stride = points.div_ceil(600_000).max(1);
    let mut reader = map.archive.reader().map_err(|e| e.to_string())?;
    let basis = Basis::new(map.center, bearing);
    let mut ends = vec![0.; records.len()];
    let mut rays = vec![];
    let mut max_km = map.radius_deg.to_radians() * EARTH;
    for (j, r) in records.iter().enumerate() {
        if crate::priority::active() { return Err("Graph interrupted.".into()); }
        if !included(r) {
            continue;
        }
        let m = r.metrics;
        let mut pts = vec![];
        if need_peak {
            let mut previous = r.parent.map_or(0., |i| ends[i]);
            reader
                .points(r, |i, p| {
                    if i == 0 || i + 1 == r.count || i == r.peak || (draw && i % stride == 0) {
                        let point = basis.project(p, previous);
                        previous = point.distance_km;
                        if section_plot {
                            max_km = max_km.max(previous);
                        }
                        pts.push(point);
                    }
                })
                .map_err(|e| e.to_string())?;
            ends[j] = previous;
        }
        let label = if draw {
            format!(
                "Launch {} · {:.3}° az · {:.3}° el · hop {} · {:?} · {:?}",
                r.launch,
                m.launch_az_deg.unwrap_or_default(),
                m.elevation_deg,
                m.hop,
                r.source,
                r.stop
            )
        } else {
            String::new()
        };
        rays.push(Ray {
            ionosphere: None,
            points: pts,
            mode: r.mode,
            metrics: m,
            label,
        });
    }
    if rays.is_empty() {
        return Err("No rays in this bearing and elevation range. Widen the selection.".into());
    }
    if let Some(id) = single {
        meta.name.push_str(&format!(" · Launch {id}"));
    }
    if nearest && draw {
        meta.name.push_str(&format!(" · {bearing:.3}° az"));
    }
    let section = crate::raytraces::Section {
        center: map.center,
        az_deg: bearing,
        max_km,
    };
    Ok(Arc::new(Sample {
        meta,
        stamp: stamp(map.utc),
        data: Data::Paths(Paths {
            section,
            from_b: false,
            time: Some(map.utc),
            mhz: map.archive.mhz,
            solver: map.solver(),
            rays,
        }),
    }))
}
