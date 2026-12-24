//! Conservatively discard cells for blocks of sector output points.
//! Keep the half-plane tests, including their non-strict edge handling:
//! a bounding box of a cell alone can miss points on extended edges.
use super::{Geometry, Position, SectorNode, Xz};
use std::ops::Range;

struct Bounds {
    low: Xz,
    high: Xz,
}
impl Bounds {
    // Each term of a.cross(b, p) is monotone in one component of p.
    // Evaluate at the two opposite corners giving its extrema with the
    // same operation order as the scalar predicate, even at a zero.
    fn interval(&self, a: Xz, b: Xz) -> (f64, f64) {
        let (mut left, mut right) = (self.low, self.high);
        if b.1 > a.1 {
            std::mem::swap(&mut left.0, &mut right.0);
        }
        if b.0 < a.0 {
            std::mem::swap(&mut left.1, &mut right.1);
        }
        (a.cross(b, left), a.cross(b, right))
    }

    // Only reject if the same comparison in Xz::weights rejects the
    // entire rectangle. In particular a zero cross product is retained.
    fn possible(&self, [a, b, c, d]: [Xz; 4]) -> bool {
        let (min, max) = self.interval(a, b);
        if min > 0. || (max < 0. && max * self.interval(a, d).1 > 0.) {
            return false;
        }
        let (min, max) = self.interval(c, b);
        !(max < 0. || (min > 0. && min * self.interval(c, d).0 > 0.))
    }
}

pub(super) struct Row {
    pub start: usize,
    pub first: usize,
}

pub(super) struct Search<'a> {
    pub geometry: Geometry,
    pub base: usize,
    pub positions: &'a [Position],
    pub source: &'a [Xz],
    pub targets: &'a [Xz],
    pub rows: &'a mut [Row],
    pub out: &'a mut [SectorNode],
}
impl Search<'_> {
    fn indices(&self, a: usize) -> [usize; 4] {
        let nz = self.geometry.nz;
        [a, a + 1, a + nz + 1, a + nz]
    }

    pub(super) fn solve(&mut self, filter: bool) {
        let Geometry { nx, ny, nz, nf } = self.geometry;
        // Preserve the original shell-major, then along-line search order.
        if filter && nx * ny >= 64 {
            let cells: Vec<_> = (0..nf - 1)
                .flat_map(|j| (0..nz - 1).map(move |i| j * nz + i))
                .collect();
            self.visit(0..nx, 0..ny, &cells);
        } else {
            // Small products and the exhaustive test oracle.
            for y in 0..ny {
                for x in 0..nx {
                    let first = self.rows[y].first;
                    'cell: for j in self.rows[y].start / nz..nf - 1 {
                        for i in first..nz - 1 {
                            if self.locate(x + nx * y, y, i + j * nz) {
                                break 'cell;
                            }
                        }
                    }
                }
            }
        }
    }

    fn visit(&mut self, x: Range<usize>, y: Range<usize>, cells: &[usize]) {
        let nx = self.geometry.nx;
        let mut bounds = Bounds {
            low: Xz(f64::INFINITY, f64::INFINITY),
            high: Xz(f64::NEG_INFINITY, f64::NEG_INFINITY),
        };
        for j in y.clone() {
            for &Xz(x, z) in &self.targets[j * nx + x.start..j * nx + x.end] {
                bounds.low.0 = bounds.low.0.min(x);
                bounds.low.1 = bounds.low.1.min(z);
                bounds.high.0 = bounds.high.0.max(x);
                bounds.high.1 = bounds.high.1.max(z);
            }
        }
        let start = self.rows[y.clone()].iter().map(|r| r.start).min().unwrap();
        let candidates: Vec<_> = cells
            .iter()
            .copied()
            .filter(|&a| a >= start && bounds.possible(self.indices(a).map(|q| self.source[q])))
            .collect();
        if candidates.is_empty() {
            return;
        }
        if candidates.len() <= 12 || x.len() * y.len() <= 16 {
            self.exact(x, y, &candidates);
        } else if x.len() >= y.len() {
            // Visit lower latitudes first. The lower index for the
            // next search depends on the most recent hit in this row.
            let mid = x.start + x.len() / 2;
            self.visit(x.start..mid, y.clone(), &candidates);
            self.visit(mid..x.end, y, &candidates);
        } else {
            let mid = y.start + y.len() / 2;
            self.visit(x.clone(), y.start..mid, &candidates);
            self.visit(x, mid..y.end, &candidates);
        }
    }

    fn exact(&mut self, x: Range<usize>, y: Range<usize>, cells: &[usize]) {
        let Geometry { nx, nz, .. } = self.geometry;
        for j in y {
            let start = cells.partition_point(|&a| a < self.rows[j].start);
            for i in x.clone() {
                let point = j * nx + i;
                for &a in &cells[start..] {
                    if a % nz >= self.rows[j].first && self.locate(point, j, a) {
                        break;
                    }
                }
            }
        }
    }

    #[inline]
    fn locate(&mut self, point: usize, row: usize, a: usize) -> bool {
        let ids = self.indices(a);
        let Some(weights) = self.targets[point].weights(ids.map(|q| self.source[q])) else {
            return false;
        };
        let data = &mut self.out[point];
        data.first = self.base + a;
        data.weights = weights;
        let mut lon = ids.map(|q| self.positions[q].longitude_deg);
        // Original seam guard and neighbor convention.
        if lon.iter().any(|v| *v > 355.) && lon.iter().sum::<f64>() < 1200. {
            lon = [lon[0]; 4];
        }
        data.position.longitude_deg = data.combine(lon);
        self.rows[row].first = (a % self.geometry.nz).saturating_sub(2);
        true
    }
}
