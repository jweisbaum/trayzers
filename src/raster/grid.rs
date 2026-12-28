//! Native grid layouts used by the map, raster algebra and H3 histograms.
use crate::{
    geo::{self, LatLon},
    realtime::{Colormap, LatLonGrid},
};
use std::sync::Arc;

/// Polar raytrace cells are stored bearing first, then range from station A.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polar {
    pub center: LatLon,
    pub radius_deg: f64,
    pub columns: usize,
    pub ranges: usize,
}

impl Polar {
    pub fn point(self, i: usize) -> LatLon {
        let bearing = (i / self.ranges) as f64 + 0.5;
        let radial = (i % self.ranges) as f64 + 0.5;
        geo::destination(
            self.center,
            360. * bearing / self.columns as f64,
            self.radius_deg.to_radians() * radial / self.ranges as f64,
        )
    }

    pub fn index(self, p: LatLon) -> Option<usize> {
        let d = geo::angular_distance(self.center, p).to_degrees() / self.radius_deg;
        // Allow roundoff in a destination computed exactly on the outer rim.
        if !(0.0..=1. + 1e-10).contains(&d) || self.columns == 0 || self.ranges == 0 {
            return None;
        }
        let az = geo::bearing(self.center, p);
        let col = (az / 360. * self.columns as f64) as usize % self.columns;
        let row = ((d * self.ranges as f64) as usize).min(self.ranges - 1);
        Some(col * self.ranges + row)
    }
}

#[derive(Clone)]
pub enum Grid {
    Regular(Arc<LatLonGrid>),
    Polar(Polar, Arc<[f32]>),
}

impl Grid {
    pub fn values(&self) -> &[f32] {
        match self {
            Self::Regular(grid) => &grid.values,
            Self::Polar(_, values) => values,
        }
    }

    pub fn point(&self, i: usize) -> LatLon {
        match self {
            Self::Regular(g) => LatLon::new(
                g.lat0 + (i / g.nlon) as f64 * g.dlat,
                geo::normalize_lon(g.lon0 + (i % g.nlon) as f64 * g.dlon),
            ),
            Self::Polar(layout, _) => layout.point(i),
        }
    }

    pub fn aligned(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Regular(a), Self::Regular(b)) => {
                a.nlat == b.nlat
                    && a.nlon == b.nlon
                    && a.lat0 == b.lat0
                    && a.lon0 == b.lon0
                    && a.dlat == b.dlat
                    && a.dlon == b.dlon
            }
            (Self::Polar(a, _), Self::Polar(b, _)) => a == b,
            _ => false,
        }
    }

    #[inline]
    pub fn sample(&self, map: Colormap, p: LatLon) -> f32 {
        match self {
            Self::Regular(g) => map.sample(g, p.lat as f32, p.lon as f32),
            Self::Polar(layout, values) => layout.index(p).map_or(f32::NAN, |i| values[i]),
        }
    }
}
