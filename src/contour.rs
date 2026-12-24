//! Scalar fields on a lat/lon grid and marching-squares iso-lines.

use crate::geo::{normalize_lon, LatLon};
use rayon::prelude::*;
use std::collections::HashMap;

/// Regular lat/lon grid of a scalar. Longitude wraps; latitude does not.
pub struct ScalarGrid {
    pub nlat: usize,
    pub nlon: usize,
    pub lat0: f64,
    pub dlat: f64,
    pub lon0: f64,
    pub dlon: f64,
    /// Row-major, `nlat * nlon`, row = latitude index.
    pub values: Vec<f64>,
}

impl ScalarGrid {
    /// Sample `f` on a global grid with `step_deg` spacing (latitude stays
    /// strictly inside the poles).
    pub fn sample(step_deg: f64, f: impl Fn(LatLon) -> f64 + Sync) -> Self {
        let nlon = (360.0 / step_deg).round() as usize;
        let nlat = ((180.0 - step_deg) / step_deg).round() as usize + 1;
        let lat0 = -90.0 + step_deg / 2.0 + (180.0 - step_deg - (nlat - 1) as f64 * step_deg) / 2.0;
        let lon0 = -180.0;
        let values: Vec<f64> = (0..nlat * nlon)
            .into_par_iter()
            .map(|k| {
                let j = k / nlon;
                let i = k % nlon;
                f(LatLon::new(
                    lat0 + j as f64 * step_deg,
                    lon0 + i as f64 * step_deg,
                ))
            })
            .collect();
        Self {
            nlat,
            nlon,
            lat0,
            dlat: step_deg,
            lon0,
            dlon: step_deg,
            values,
        }
    }

    #[inline]
    fn at(&self, j: usize, i: usize) -> f64 {
        self.values[j * self.nlon + (i % self.nlon)]
    }

    fn lat(&self, j: usize) -> f64 {
        self.lat0 + j as f64 * self.dlat
    }

    fn lon(&self, i: usize) -> f64 {
        self.lon0 + i as f64 * self.dlon
    }

    /// Iso-lines at `level`, joined into polylines.
    pub fn contour(&self, level: f64) -> Vec<Vec<LatLon>> {
        let mut segs: Vec<[LatLon; 2]> = Vec::new();
        // Edge ids: 0 = ab (south), 1 = bc (east), 2 = cd (north), 3 = da (west).
        const TABLE: [&[(u8, u8)]; 16] = [
            &[],
            &[(3, 0)],
            &[(0, 1)],
            &[(3, 1)],
            &[(1, 2)],
            &[(3, 0), (1, 2)],
            &[(0, 2)],
            &[(3, 2)],
            &[(2, 3)],
            &[(0, 2)],
            &[(0, 1), (2, 3)],
            &[(1, 2)],
            &[(1, 3)],
            &[(0, 1)],
            &[(3, 0)],
            &[],
        ];
        for j in 0..self.nlat - 1 {
            for i in 0..self.nlon {
                let va = self.at(j, i);
                let vb = self.at(j, i + 1);
                let vc = self.at(j + 1, i + 1);
                let vd = self.at(j + 1, i);
                if !(va.is_finite() && vb.is_finite() && vc.is_finite() && vd.is_finite()) {
                    continue;
                }
                let case = (va >= level) as usize
                    | ((vb >= level) as usize) << 1
                    | ((vc >= level) as usize) << 2
                    | ((vd >= level) as usize) << 3;
                if case == 0 || case == 15 {
                    continue;
                }
                let (lat_s, lat_n) = (self.lat(j), self.lat(j + 1));
                let (lon_w, lon_e) = (self.lon(i), self.lon(i + 1));
                let interp = |edge: u8| -> LatLon {
                    let (p, vp, q, vq) = match edge {
                        0 => (LatLon::new(lat_s, lon_w), va, LatLon::new(lat_s, lon_e), vb),
                        1 => (LatLon::new(lat_s, lon_e), vb, LatLon::new(lat_n, lon_e), vc),
                        2 => (LatLon::new(lat_n, lon_e), vc, LatLon::new(lat_n, lon_w), vd),
                        _ => (LatLon::new(lat_n, lon_w), vd, LatLon::new(lat_s, lon_w), va),
                    };
                    let t = if (vq - vp).abs() < 1e-12 {
                        0.5
                    } else {
                        ((level - vp) / (vq - vp)).clamp(0.0, 1.0)
                    };
                    LatLon::new(
                        p.lat + (q.lat - p.lat) * t,
                        normalize_lon(p.lon + (q.lon - p.lon) * t),
                    )
                };
                for &(e1, e2) in TABLE[case] {
                    segs.push([interp(e1), interp(e2)]);
                }
            }
        }
        join_segments(segs)
    }
}

fn key(p: LatLon) -> (i64, i64) {
    (
        (p.lat * 1e4).round() as i64,
        (normalize_lon(p.lon) * 1e4).round() as i64,
    )
}

/// Chain segments that share endpoints into polylines.
fn join_segments(segs: Vec<[LatLon; 2]>) -> Vec<Vec<LatLon>> {
    let mut by_end: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        by_end.entry(key(s[0])).or_default().push(i);
        by_end.entry(key(s[1])).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    let extend = |start: LatLon, used: &mut Vec<bool>| -> Vec<LatLon> {
        let mut chain = Vec::new();
        let mut cur = start;
        loop {
            let k = key(cur);
            let next = by_end
                .get(&k)
                .and_then(|v| v.iter().copied().find(|&t| !used[t]));
            let Some(t) = next else { break };
            used[t] = true;
            let [p, q] = segs[t];
            cur = if key(p) == k { q } else { p };
            chain.push(cur);
        }
        chain
    };
    for s in 0..segs.len() {
        if used[s] {
            continue;
        }
        used[s] = true;
        let [a, b] = segs[s];
        let forward = extend(b, &mut used);
        let mut backward = extend(a, &mut used);
        backward.reverse();
        let mut line = backward;
        line.push(a);
        line.push(b);
        line.extend(forward);
        if line.len() >= 2 {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contours_of_latitude_field_are_parallels() {
        let g = ScalarGrid::sample(2.0, |p| p.lat);
        let lines = g.contour(30.0);
        assert!(!lines.is_empty());
        let pts: usize = lines.iter().map(|l| l.len()).sum();
        assert!(
            pts >= 180,
            "expected a full parallel, got {pts} points in {} lines",
            lines.len()
        );
        for l in &lines {
            for p in l {
                assert!((p.lat - 30.0).abs() < 1e-9, "{p:?}");
            }
        }
    }

    #[test]
    fn contours_of_distance_field_are_closed_loops() {
        let c = LatLon::new(20.0, 40.0);
        let g = ScalarGrid::sample(1.0, |p| crate::geo::angular_distance(c, p).to_degrees());
        let lines = g.contour(25.0);
        // One loop around the centre; every point roughly 25 degrees away.
        assert_eq!(lines.len(), 1, "lines = {}", lines.len());
        for p in &lines[0] {
            let d = crate::geo::angular_distance(c, *p).to_degrees();
            assert!((d - 25.0).abs() < 0.3, "d = {d}");
        }
        let first = lines[0][0];
        let last = *lines[0].last().unwrap();
        assert!(crate::geo::angular_distance(first, last).to_degrees() < 1.5);
    }
}
