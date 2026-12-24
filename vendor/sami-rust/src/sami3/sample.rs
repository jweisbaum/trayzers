//! Geographic sampling on the deformed magnetic grid.
use super::*;
use crate::apex::Apex;

/// How to sample within a quasi-dipole meridian. Longitude is periodic
/// and linear for both methods. These choices only affect diagnostics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    /// Cut the enclosing mesh cell at the requested altitude, then
    /// interpolate between the two edge crossings in quasi-dipole latitude.
    #[default]
    AtAltitude,
    /// First interpolate on adjacent shells at fixed quasi-dipole latitude,
    /// then interpolate vertically. Retained for reproducing earlier maps.
    /// Shells can be very far apart in altitude near their footpoints.
    AlongLatitude,
}

pub struct Sampler<'a> {
    model: &'a Sami3,
    apex: Apex,
    interpolation: Interpolation,
}
impl Sami3 {
    /// Reuse one coordinate workspace per sampling thread.
    pub fn sampler(&self) -> Result<Sampler<'_>> {
        Ok(Sampler {
            model: self,
            apex: Apex::new(self.magnetic_epoch())?,
            interpolation: Interpolation::default(),
        })
    }
}
impl Sampler<'_> {
    pub fn with_interpolation(mut self, interpolation: Interpolation) -> Self {
        self.interpolation = interpolation;
        self
    }
    /// Linear electron-density interpolation in cm^-3. Reject requests
    /// outside the mesh instead of extrapolating values across the poles.
    pub fn electron_density_cm3(&mut self, position: Position) -> Result<f64> {
        self.sample_density(position)?
            .ok_or(InvalidState("position outside SAMI3 interpolation domain"))
    }
    /// Preserve a geometric coverage miss as None. Malformed inputs are errors.
    pub fn sample_density(&mut self, position: Position) -> Result<Option<f64>> {
        Ok(self.stencil(position)?.map(|s| s.value(self.model)))
    }
    pub(super) fn stencil(&mut self, mut position: Position) -> Result<Option<Stencil>> {
        if self.model.configuration().corotation {
            position.longitude_deg =
                (position.longitude_deg + self.model.epoch.utc_seconds / 240.).rem_euclid(360.);
        }
        // The Apex Fourier series at ±180° can differ by several ulps.
        // Use one representative of each meridian, including the wrap.
        if !(-180. ..180.).contains(&position.longitude_deg) {
            position.longitude_deg = position.longitude_deg.rem_euclid(360.);
            if position.longitude_deg >= 180. {
                position.longitude_deg -= 360.;
            }
        }
        let [lat, lon] = self.apex.quasi_only(position)?;
        let c = self.model.configuration();
        let x = (lon.rem_euclid(360.) * c.longitudes as f64 / 360. - 0.5)
            .rem_euclid(c.longitudes as f64);
        let k = x.floor() as usize % c.longitudes;
        Ok(self.quasi(lat, position.altitude_km).map(|cut| Stencil {
            west: k * c.plane(),
            east: ((k + 1) % c.longitudes) * c.plane(),
            fraction: x.fract(),
            cut,
        }))
    }
    fn quasi(&self, lat: f64, alt: f64) -> Option<Cut> {
        let m = self.model;
        let g = &m.grid;
        let c = g.config;
        let mesh = &g.mesh;
        let n = c.points_per_line();
        let mut below = None;
        // A latitude cuts the lower edge of the grid between the two
        // footpoints when only the outer shell reaches it. Include that
        // edge in the vertical bracket, without extending either line.
        let mut previous_end = None;
        for j in 0..c.field_lines {
            let base = j * n;
            let latitudes = &mesh.m[mesh.o[mesh::BLATS] + base..][..n];
            let end = base + if lat < 0. { 0 } else { n - 1 };
            if lat < latitudes[0] || lat > latitudes[n - 1] {
                previous_end = Some(end);
                continue;
            }
            if let Some(inner) = previous_end.take() {
                let a = mesh.at(mesh::BLATS, inner);
                let b = mesh.at(mesh::BLATS, end);
                let w = (lat - a) / (b - a);
                if (0. ..=1.).contains(&w) {
                    let h = (1. - w) * mesh.at(mesh::ALTS, inner) + w * mesh.at(mesh::ALTS, end);
                    if h <= alt {
                        let i = if lat < 0. { 1 } else { n - 1 };
                        below = Some((h, Edge(inner, end, w), i));
                    }
                }
            }
            let i = latitudes.partition_point(|&a| a < lat).clamp(1, n - 1);
            let f = (lat - latitudes[i - 1]) / (latitudes[i] - latitudes[i - 1]);
            let q = base + i;
            let h = (1. - f) * mesh.at(mesh::ALTS, q - 1) + f * mesh.at(mesh::ALTS, q);
            let v = Edge(q - 1, q, f);
            if h == alt {
                return Some(Cut::One(v));
            }
            if h < alt {
                below = Some((h, v, i));
            } else if let Some((a, b, inner)) = below {
                if self.interpolation == Interpolation::AlongLatitude {
                    return Some(Cut::Vertical(b, v, (alt - a) / (h - a)));
                }
                // The meridian crosses cells between the two along-line
                // indices. A single inter-shell step may span many cells
                // and hundreds of thousands of km at high latitude.
                for z in inner.min(i)..=inner.max(i) {
                    let p = base - n + z - 1;
                    let corners = [p, p + 1, p + n + 1, p + n];
                    let heights = corners.map(|q| mesh.at(mesh::ALTS, q));
                    if heights.iter().all(|&h| h < alt) || heights.iter().all(|&h| h > alt) {
                        continue;
                    }
                    let lats = corners.map(|q| mesh.at(mesh::BLATS, q));
                    if let Some(value) = cell_cut(lats, heights, lat, alt, corners) {
                        return Some(value);
                    }
                }
                return None;
            }
        }
        None
    }
}

// Intersect the four edges in meridian order. Horizontal edges at the
// query height and exact vertices are handled explicitly. The cut stays
// inside this cell, including beside the equatorial apex and lower rim.
fn cell_cut(
    latitudes: [f64; 4],
    heights: [f64; 4],
    lat: f64,
    alt: f64,
    corners: [usize; 4],
) -> Option<Cut> {
    let mut hits = [(0., Edge(0, 0, 0.)); 4];
    let mut count = 0;
    for i in 0..4 {
        let j = (i + 1) % 4;
        let (a, b) = (heights[i], heights[j]);
        let (x, y) = (latitudes[i], latitudes[j]);
        if a == alt && x == lat {
            return Some(Cut::Vertex(corners[i]));
        }
        if a == alt && b == alt && x != y && (x.min(y)..=x.max(y)).contains(&lat) {
            let f = (lat - x) / (y - x);
            return Some(Cut::One(Edge(corners[i], corners[j], f)));
        }
        // Half-open edges count a vertex shared by two crossing edges once.
        if (a > alt) != (b > alt) {
            let f = (alt - a) / (b - a);
            let l = (1. - f) * x + f * y;
            let v = Edge(corners[i], corners[j], f);
            if l == lat {
                return Some(Cut::One(v));
            }
            hits[count] = (l, v);
            count += 1;
        }
    }
    hits[..count].sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for pair in hits[..count].chunks_exact(2) {
        let ((x, a), (y, b)) = (pair[0], pair[1]);
        if x < lat && lat < y {
            let f = (lat - x) / (y - x);
            return Some(Cut::Blend(a, b, f));
        }
    }
    None
}

// The expression used for a vertical bracket differs from a weighted
// sum on a cut. Keep both to preserve the floating point evaluation order.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge(pub usize, pub usize, pub f64);
#[derive(Clone, Copy, Debug)]
pub(super) enum Cut {
    Vertex(usize),
    One(Edge),
    Blend(Edge, Edge, f64),
    Vertical(Edge, Edge, f64),
}
impl Cut {
    fn value(self, density: impl Fn(usize) -> f64) -> f64 {
        let mix = |a: f64, b: f64, w: f64| (1. - w) * a + w * b;
        let edge = |Edge(a, b, w)| mix(density(a), density(b), w);
        match self {
            Cut::Vertex(q) => density(q),
            Cut::One(a) => edge(a),
            Cut::Blend(a, b, w) => mix(edge(a), edge(b), w),
            Cut::Vertical(a, b, w) => {
                let x = edge(a);
                x + (edge(b) - x) * w
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Stencil {
    pub west: usize,
    pub east: usize,
    pub fraction: f64,
    pub cut: Cut,
}
impl Stencil {
    pub(super) fn value(&self, model: &Sami3) -> f64 {
        self.value_with(|q| model.plasma[q].ions_cm3.iter().sum())
    }
    pub(super) fn value_with(&self, get: impl Fn(usize) -> f64) -> f64 {
        self.cut.value(|q| {
            get(self.west + q) * (1. - self.fraction) + get(self.east + q) * self.fraction
        })
    }
}

#[cfg(test)]
mod tests {
    use super::cell_cut;

    #[test]
    fn cut_preserves_affine_fields_and_rejects_points_outside_the_cell() {
        // Sheared quadrilateral, with one horizontal edge. The field is
        // linear in both coordinates, so every possible cut must be exact.
        let lat = [60., 62., 70., 66.];
        let h = [1200., 300., 300., 1600.];
        let value = |x, z| 200. * x + 0.25 * z + 0.5;
        let sample = |x, z| {
            cell_cut(lat, h, x, z, [0, 1, 2, 3]).map(|cut| cut.value(|i| value(lat[i], h[i])))
        };
        for (x, z) in [
            (60., 1200.),
            (62., 300.),
            (70., 300.),
            (66., 1600.),
            (64., 300.),
            (63., 600.),
            (65., 1200.),
            (65., 1400.),
        ] {
            assert!((sample(x, z).unwrap() - value(x, z)).abs() < 1e-10);
        }
        for (x, z) in [(64., 299.), (64., 1600.), (62., 1400.), (70., 700.)] {
            assert_eq!(sample(x, z), None);
        }
    }
}
