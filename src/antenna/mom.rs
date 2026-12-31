//! Thin-wire method-of-moments solver: turns an [`AntennaModel`] into currents,
//! feed-point impedances and a far-field gain pattern.
//!
//! # Method
//!
//! The wires are cut into straight segments (the requested count per wire, or
//! about λ/20 when a wire asks for automatic segmentation), and a segment is
//! split wherever a source, load or transmission-line end sits so that a
//! current node lands exactly there. The current is expanded in
//! piecewise-linear (triangle) basis functions on the nodes: one per interior
//! node, k − 1 at a junction of k arms (each rising on one arm and falling on
//! the last, so Kirchhoff's law holds by construction) and one half-triangle
//! per arm at a node that touches the ground (its image supplies the other
//! half). Free wire ends carry no current.
//!
//! Galerkin testing of the mixed-potential electric-field integral equation
//! with the thin-wire reduced kernel (observation on the axis, source on the
//! surface, `R = sqrt(d² + a²)`) gives the impedance matrix
//!
//! `Z_mn = jωμ ∬ f_m·f_n G − (j/ωε) ∬ f_m' f_n' G`, `G = e^{−jkR} / 4πR`.
//!
//! The outer (test) integral uses Gauss-Legendre quadrature; the inner
//! (source) integral extracts the static `1/4πR` part and integrates it in
//! closed form along the segment, leaving a smooth remainder for quadrature.
//! Conductor loss enters as a distributed series resistance, lumped loads,
//! current sources (through a Thevenin equivalent) and lossless transmission
//! lines as two-port impedance stamps on the node currents. The dense complex
//! system is solved by LU decomposition with partial pivoting.
//!
//! Ground is handled MININEC/EZNEC-"MININEC ground" style: for `Perfect` and
//! `Real` ground the currents are found over a perfect conductor by image
//! theory (horizontal image currents reversed, vertical ones kept). The soil
//! of a `Real` ground enters only the far field, through the Fresnel
//! reflection coefficients at the elevation angle, so a real-ground pattern
//! has a null on the horizon and the radiated power is below the input power.
//!
//! The pattern is gain (it includes conductor and load loss), computed as
//! `4πU / P_in` on a 1° grid; `vertical` is the E_θ part and `horizontal` the
//! E_φ part.
//!
//! # Limits
//!
//! * No Sommerfeld-Norton ground: near-field ground loss, ground screens and
//!   buried or very low wires are not modelled beyond the far-field
//!   reflection coefficient; the efficiency over real ground is a far-field
//!   quantity, not a conductor loss.
//! * No wire insulation, no stepped-radius correction, no tapered segments.
//! * No networks beyond lossless transmission lines (stubs included); a line
//!   whose electrical length is a multiple of π is perturbed slightly.
//! * Thin-wire kernel: segments should be longer than the wire radius and
//!   wires further apart than a few radii.
//! * At most 3000 current unknowns.
//!
//! # Conventions
//!
//! Metres, z up, z = 0 the ground surface. Model azimuth φ runs from +x
//! towards +y; elevation is measured above the x-y plane. Sources drive the
//! current in the a → b direction of their wire; phasors are peak amplitudes
//! and powers are `½ Re(V I*)`.

use super::model::{AntennaModel, Ground, LineEnd, Place, SourceKind, C0_M_S, EPS0, ETA0, MU0};
use super::pattern::{self, Pattern, Solution, N_AZ};
use num_complex::Complex64;
use rayon::prelude::*;
use std::f64::consts::PI;

/// Hard cap on the number of current unknowns.
const MAX_UNKNOWNS: usize = 3000;
/// Positions along a wire closer than this fraction of its length are the same node.
const T_TOL: f64 = 1e-6;
/// Series resistance of the Thevenin equivalent that emulates a current source, ohms.
const CURRENT_SOURCE_R: f64 = 1e6;
/// Largest lumped impedance magnitude stamped into the matrix, ohms.
const Z_CLAMP: f64 = 1e9;

type V3 = [f64; 3];

#[inline]
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Mirror image in the ground plane z = 0.
#[inline]
fn mirror(a: V3) -> V3 {
    [a[0], a[1], -a[2]]
}

/// Nodes and weights of the n-point Gauss-Legendre rule on [−1, 1], by
/// Newton iteration on the Legendre polynomial.
fn gauss_legendre(n: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(n);
    let nf = n as f64;
    for i in 0..n {
        let mut x = (PI * (i as f64 + 0.75) / (nf + 0.5)).cos();
        let mut dp = 1.0;
        for _ in 0..100 {
            let (mut p0, mut p1) = (1.0, x);
            for k in 2..=n {
                let kf = k as f64;
                let p2 = ((2.0 * kf - 1.0) * x * p1 - (kf - 1.0) * p0) / kf;
                p0 = p1;
                p1 = p2;
            }
            dp = nf * (x * p1 - p0) / (x * x - 1.0);
            let dx = p1 / dp;
            x -= dx;
            if dx.abs() < 1e-15 {
                break;
            }
        }
        let w = 2.0 / ((1.0 - x * x) * dp * dp);
        out.push((x, w));
    }
    out
}

/// The quadrature rules the solver uses, built once per solve.
struct Quad {
    g4: Vec<(f64, f64)>,
    g6: Vec<(f64, f64)>,
    g12: Vec<(f64, f64)>,
}

impl Quad {
    fn new() -> Self {
        Self {
            g4: gauss_legendre(4),
            g6: gauss_legendre(6),
            g12: gauss_legendre(12),
        }
    }
}

/// One straight piece of wire between two nodes.
struct Segment {
    p0: V3,
    /// Unit vector from `p0` towards the far end.
    tan: V3,
    len: f64,
    radius: f64,
    wire: usize,
    /// Series loss resistance per metre, ohms (0 = lossless).
    r_per_m: f64,
}

impl Segment {
    #[inline]
    fn point(&self, l: f64) -> V3 {
        add(self.p0, scale(self.tan, l))
    }

    fn centre(&self) -> V3 {
        self.point(0.5 * self.len)
    }
}

/// A current node: where segments meet, or a wire end.
struct Node {
    /// (segment, node is at the segment's far end `p1`).
    arms: Vec<(usize, bool)>,
    /// Touches the ground plane (over `Perfect` or `Real` ground).
    grounded: bool,
}

/// A linear current `c0 + c1·l` on segment `seg`, positive in the segment's
/// `tan` direction, as one piece of a basis function.
#[derive(Clone, Copy)]
struct Piece {
    seg: usize,
    c0: f64,
    c1: f64,
}

impl Piece {
    /// Unit current flowing *towards* the node at the given end of the
    /// segment, rising from 0 at the other end.
    fn toward(seg: usize, len: f64, at_end: bool) -> Self {
        if at_end {
            Self {
                seg,
                c0: 0.0,
                c1: 1.0 / len,
            }
        } else {
            Self {
                seg,
                c0: -1.0,
                c1: 1.0 / len,
            }
        }
    }

    /// Unit current flowing *away* from the node at the given end.
    fn away(seg: usize, len: f64, at_end: bool) -> Self {
        let t = Self::toward(seg, len, at_end);
        Self {
            seg,
            c0: -t.c0,
            c1: -t.c1,
        }
    }
}

struct Mesh {
    segments: Vec<Segment>,
    nodes: Vec<Node>,
    /// Basis functions, each a list of pieces.
    bases: Vec<Vec<Piece>>,
    /// Per segment: (basis index, c0, c1) of every piece living on it.
    on_segment: Vec<Vec<(usize, f64, f64)>>,
    /// Per wire: sorted (t, node) break points.
    wire_nodes: Vec<Vec<(f64, usize)>>,
    notes: Vec<String>,
}

/// Signed amplitudes of the basis functions at a node, seen through one arm:
/// the current through a gap there, per unit basis coefficient.
type Port = Vec<(usize, f64)>;

impl Mesh {
    fn build(model: &AntennaModel) -> Result<Self, String> {
        let wires = &model.wires;
        let lam = model.wavelength_m();
        let f_hz = model.freq_hz();
        let ground = model.ground.has_ground();
        let mut notes = Vec::new();
        let wire_tol = |i: usize, j: usize| -> f64 {
            1e-6f64.max(1e-6 * wires[i].length_m().max(wires[j].length_m()))
        };

        if ground {
            for (i, w) in wires.iter().enumerate() {
                let tol = wire_tol(i, i);
                if w.a[2].abs() <= tol && w.b[2].abs() <= tol {
                    return Err(format!(
                        "wire {} lies on the ground surface; raise it or remove it",
                        i + 1
                    ));
                }
            }
        }

        // Segment counts.
        let mut auto_wires = 0usize;
        let mut fat_wires = Vec::new();
        let mut counts = Vec::with_capacity(wires.len());
        for (i, w) in wires.iter().enumerate() {
            let l = w.length_m();
            let n = if w.segments > 0 {
                w.segments
            } else {
                auto_wires += 1;
                let n_lam = (l / (lam / 20.0)).ceil().max(1.0) as usize;
                let n_rad = (l / (4.0 * w.radius_m)).floor() as usize;
                if n_rad < 3 {
                    fat_wires.push(i + 1);
                }
                n_lam.min(n_rad).max(3)
            };
            counts.push(n);
        }
        if auto_wires > 0 {
            notes.push(format!(
                "Automatic segmentation used for {auto_wires} wire{}: segments of about λ/20, at least 3 per wire.",
                if auto_wires == 1 { "" } else { "s" }
            ));
        }
        if !fat_wires.is_empty() {
            notes.push(format!(
                "Wire{} {} too short for the radius to keep segments longer than 4 radii; the thin-wire kernel is strained there.",
                if fat_wires.len() == 1 { " is" } else { "s are" },
                fat_wires.iter().map(|w| w.to_string()).collect::<Vec<_>>().join(", ")
            ));
        }

        // Break points: uniform grid plus every position that needs a node.
        let mut breaks: Vec<Vec<f64>> = counts
            .iter()
            .map(|&n| (0..=n).map(|k| k as f64 / n as f64).collect())
            .collect();
        let mut insert = |wire: usize, t: f64| -> bool {
            let bp = &mut breaks[wire];
            if bp.iter().any(|&b| (b - t).abs() <= T_TOL) {
                return false;
            }
            let pos = bp.partition_point(|&b| b < t);
            bp.insert(pos, t.clamp(0.0, 1.0));
            true
        };
        for s in &model.sources {
            insert(s.at.wire, s.at.t);
        }
        for l in &model.loads {
            insert(l.at.wire, l.at.t);
        }
        for line in &model.lines {
            for e in [line.a, line.b] {
                if let LineEnd::At(p) = e {
                    insert(p.wire, p.t);
                }
            }
        }
        // A wire end lying on another wire away from its nodes: split the
        // other wire there so the two connect (a T junction).
        let mut t_splits = Vec::new();
        for i in 0..wires.len() {
            for end in [wires[i].a, wires[i].b] {
                for (j, v) in wires.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let lv = v.length_m();
                    let tol = wire_tol(i, j);
                    let d = sub(end, v.a);
                    let u = v.direction();
                    let p = dot(d, u);
                    if p <= tol || p >= lv - tol {
                        continue;
                    }
                    if norm(sub(d, scale(u, p))) <= tol && insert(j, p / lv) {
                        t_splits.push((i + 1, j + 1));
                    }
                }
            }
        }
        for (i, j) in t_splits {
            notes.push(format!(
                "An end of wire {i} lies on wire {j} between its segment ends; wire {j} was split there to connect them."
            ));
        }

        // Raw nodes, one per break point, then merge coincident ones.
        let mut raw_pos: Vec<V3> = Vec::new();
        let mut raw_wire: Vec<usize> = Vec::new();
        let mut raw_is_end: Vec<bool> = Vec::new();
        let mut wire_raw: Vec<Vec<(f64, usize)>> = Vec::with_capacity(wires.len());
        for (wi, w) in wires.iter().enumerate() {
            let bp = &breaks[wi];
            let mut list = Vec::with_capacity(bp.len());
            for (k, &t) in bp.iter().enumerate() {
                list.push((t, raw_pos.len()));
                raw_pos.push(w.point(t));
                raw_wire.push(wi);
                raw_is_end.push(k == 0 || k + 1 == bp.len());
            }
            wire_raw.push(list);
        }
        let mut parent: Vec<usize> = (0..raw_pos.len()).collect();
        fn find(parent: &mut [usize], mut x: usize) -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        }
        for e in 0..raw_pos.len() {
            if !raw_is_end[e] {
                continue;
            }
            for r in 0..raw_pos.len() {
                if raw_wire[r] == raw_wire[e] {
                    continue;
                }
                let tol = wire_tol(raw_wire[e], raw_wire[r]);
                if norm(sub(raw_pos[e], raw_pos[r])) <= tol {
                    let (a, b) = (find(&mut parent, e), find(&mut parent, r));
                    if a != b {
                        parent[a.max(b)] = a.min(b);
                    }
                }
            }
        }
        let mut node_of_raw = vec![usize::MAX; raw_pos.len()];
        let mut nodes: Vec<Node> = Vec::new();
        for r in 0..raw_pos.len() {
            let root = find(&mut parent, r);
            if node_of_raw[root] == usize::MAX {
                let tol = wire_tol(raw_wire[root], raw_wire[root]);
                node_of_raw[root] = nodes.len();
                nodes.push(Node {
                    arms: Vec::new(),
                    grounded: ground && raw_pos[root][2].abs() <= tol,
                });
            }
            node_of_raw[r] = node_of_raw[root];
        }
        let wire_nodes: Vec<Vec<(f64, usize)>> = wire_raw
            .iter()
            .map(|list| list.iter().map(|&(t, r)| (t, node_of_raw[r])).collect())
            .collect();

        // Segments.
        let mut segments = Vec::new();
        let mut short_segments = 0usize;
        let mut long_segments = 0usize;
        for (wi, w) in wires.iter().enumerate() {
            let l = w.length_m();
            let r_per_m = match w.conductivity.or(model.conductivity) {
                Some(sigma) if sigma > 0.0 => {
                    let skin = 1.0 / (PI * f_hz * MU0 * sigma).sqrt();
                    if skin < w.radius_m {
                        (PI * f_hz * MU0 / sigma).sqrt() / (2.0 * PI * w.radius_m)
                    } else {
                        1.0 / (sigma * PI * w.radius_m * w.radius_m)
                    }
                }
                _ => 0.0,
            };
            let list = &wire_nodes[wi];
            for k in 0..list.len() - 1 {
                let (t0, n0) = list[k];
                let (t1, n1) = list[k + 1];
                let len = (t1 - t0) * l;
                if len < 2.0 * w.radius_m {
                    short_segments += 1;
                }
                if len > lam / 8.0 {
                    long_segments += 1;
                }
                let seg = segments.len();
                segments.push(Segment {
                    p0: w.point(t0),
                    tan: w.direction(),
                    len,
                    radius: w.radius_m,
                    wire: wi,
                    r_per_m,
                });
                nodes[n0].arms.push((seg, false));
                nodes[n1].arms.push((seg, true));
            }
        }
        if short_segments > 0 {
            notes.push(format!(
                "{short_segments} segment{} shorter than twice the wire radius (usually a source or load placed very near a segment end); the thin-wire approximation is strained there.",
                if short_segments == 1 { " is" } else { "s are" }
            ));
        }
        if long_segments > 0 {
            notes.push(format!(
                "{long_segments} segment{} longer than λ/8; the piecewise-linear current is coarse there.",
                if long_segments == 1 { " is" } else { "s are" }
            ));
        }

        // Basis functions.
        let mut bases: Vec<Vec<Piece>> = Vec::new();
        for node in &nodes {
            let k = node.arms.len();
            if node.grounded {
                for &(seg, at_end) in &node.arms {
                    bases.push(vec![Piece::toward(seg, segments[seg].len, at_end)]);
                }
            } else if k >= 2 {
                let (last, last_end) = node.arms[k - 1];
                for &(seg, at_end) in &node.arms[..k - 1] {
                    bases.push(vec![
                        Piece::toward(seg, segments[seg].len, at_end),
                        Piece::away(last, segments[last].len, last_end),
                    ]);
                }
            }
        }
        if bases.is_empty() {
            return Err("the structure has no current unknowns: every wire end is free and no wire has an interior node".into());
        }
        if bases.len() > MAX_UNKNOWNS {
            return Err(format!(
                "the model needs {} current unknowns, more than the limit of {MAX_UNKNOWNS}; use fewer segments",
                bases.len()
            ));
        }
        let mut on_segment: Vec<Vec<(usize, f64, f64)>> = vec![Vec::new(); segments.len()];
        for (b, pieces) in bases.iter().enumerate() {
            for p in pieces {
                on_segment[p.seg].push((b, p.c0, p.c1));
            }
        }

        Ok(Self {
            segments,
            nodes,
            bases,
            on_segment,
            wire_nodes,
            notes,
        })
    }

    /// The node at a place on a wire (every source, load and line end has one).
    fn node_at(&self, p: Place) -> Option<usize> {
        self.wire_nodes
            .get(p.wire)?
            .iter()
            .find(|&&(t, _)| (t - p.t).abs() <= 1.5 * T_TOL)
            .map(|&(_, n)| n)
    }

    /// The signed basis amplitudes through a gap at `place`, in the a → b
    /// direction of its wire. Empty at a free wire end.
    fn port(&self, place: Place) -> Option<Port> {
        let node = self.node_at(place)?;
        let arms = &self.nodes[node].arms;
        let &(seg, at_end) = arms
            .iter()
            .find(|&&(s, _)| self.segments[s].wire == place.wire)
            .or_else(|| arms.first())?;
        let len = self.segments[seg].len;
        let l = if at_end { len } else { 0.0 };
        let port: Port = self.on_segment[seg]
            .iter()
            .map(|&(b, c0, c1)| (b, c0 + c1 * l))
            .filter(|&(_, s)| s.abs() > 1e-9)
            .collect();
        Some(port)
    }
}

/// Geometry of a source segment (a real segment or its ground image).
struct SrcGeom {
    q0: V3,
    u: V3,
    len: f64,
    radius: f64,
    centre: V3,
}

impl SrcGeom {
    fn real(s: &Segment) -> Self {
        Self {
            q0: s.p0,
            u: s.tan,
            len: s.len,
            radius: s.radius,
            centre: s.centre(),
        }
    }

    fn image(s: &Segment) -> Self {
        Self {
            q0: mirror(s.p0),
            u: mirror(s.tan),
            len: s.len,
            radius: s.radius,
            centre: mirror(s.centre()),
        }
    }
}

/// `∫ G dl'` and `∫ l' G dl'` over a source segment for the observation point
/// `r`, with `G = e^{−jkR}/4πR`, `R² = |r − r'|² + a²`. The static part is
/// integrated in closed form, the remainder with `gl`.
#[inline]
fn inner_integrals(r: V3, src: &SrcGeom, k: f64, gl: &[(f64, f64)]) -> (Complex64, Complex64) {
    let d = sub(r, src.q0);
    let p = dot(d, src.u);
    let rho2 = (dot(d, d) - p * p).max(0.0) + src.radius * src.radius;
    let rho = rho2.sqrt();
    let len = src.len;
    // Static part: ∫ dl'/R0 and ∫ l' dl'/R0 with R0 = sqrt((l'−p)² + ρ²).
    let s0 = ((len - p) / rho).asinh() + (p / rho).asinh();
    let s1 = ((len - p) * (len - p) + rho2).sqrt() - (p * p + rho2).sqrt() + p * s0;
    // Smooth remainder (e^{−jkR} − 1)/R, written to avoid cancellation.
    let half = 0.5 * len;
    let mut g0 = Complex64::new(0.0, 0.0);
    let mut g1 = Complex64::new(0.0, 0.0);
    for &(x, w) in gl {
        let l = half * (1.0 + x);
        let dl = l - p;
        let rr = (dl * dl + rho2).sqrt();
        let kr = k * rr;
        let sh = (0.5 * kr).sin();
        let g = Complex64::new(-2.0 * sh * sh, -kr.sin()) / rr;
        g0 += w * g;
        g1 += (w * l) * g;
    }
    let inv4pi = 1.0 / (4.0 * PI);
    (
        (Complex64::new(s0, 0.0) + half * g0) * inv4pi,
        (Complex64::new(s1, 0.0) + half * g1) * inv4pi,
    )
}

/// The four double integrals `∬ {1, l, l', l l'} G dl dl'` over a test
/// segment (outer, `l`) and a source segment (inner, `l'`), with quadrature
/// orders chosen from how close the two segments are.
fn pair_moments(test: &Segment, src: &SrcGeom, k: f64, q: &Quad) -> [Complex64; 4] {
    let sep = norm(sub(test.centre(), src.centre));
    let size = test.len + src.len;
    let (outer, inner) = if sep < size {
        (&q.g12, &q.g6)
    } else if sep < 3.0 * size {
        (&q.g6, &q.g4)
    } else {
        (&q.g4, &q.g4)
    };
    let half = 0.5 * test.len;
    let mut m = [Complex64::new(0.0, 0.0); 4];
    for &(x, w) in outer.iter() {
        let l = half * (1.0 + x);
        let (i0, i1) = inner_integrals(test.point(l), src, k, inner);
        let w = w * half;
        m[0] += w * i0;
        m[1] += (w * l) * i0;
        m[2] += w * i1;
        m[3] += (w * l) * i1;
    }
    m
}

/// Fill the Galerkin impedance matrix, rows in parallel.
fn fill_matrix(mesh: &Mesh, f_hz: f64, ground: bool, stop: fn() -> bool) -> Result<Vec<Vec<Complex64>>, String> {
    let omega = 2.0 * PI * f_hz;
    let k = omega / C0_M_S;
    let j_omega_mu = Complex64::new(0.0, omega * MU0);
    let j_over_omega_eps = Complex64::new(0.0, 1.0 / (omega * EPS0));
    let q = Quad::new();
    let n = mesh.bases.len();
    let image_geoms: Vec<SrcGeom> = if ground {
        mesh.segments.iter().map(SrcGeom::image).collect()
    } else {
        Vec::new()
    };
    let real_geoms: Vec<SrcGeom> = mesh.segments.iter().map(SrcGeom::real).collect();

    (0..n)
        .into_par_iter()
        .map(|m| {
            if stop() { return Err("Antenna solve interrupted.".into()); }
            let mut row = vec![Complex64::new(0.0, 0.0); n];
            for p in &mesh.bases[m] {
                let ts = &mesh.segments[p.seg];
                for (qi, qs) in mesh.segments.iter().enumerate() {
                    let mut stamp = |geo: &SrcGeom, sign: f64| {
                        let mom = pair_moments(ts, geo, k, &q);
                        let tt = dot(ts.tan, geo.u) * sign;
                        for &(nb, c0q, c1q) in &mesh.on_segment[qi] {
                            let vec_term = tt
                                * (p.c0 * c0q * mom[0]
                                    + p.c1 * c0q * mom[1]
                                    + p.c0 * c1q * mom[2]
                                    + p.c1 * c1q * mom[3]);
                            let charge_term = (sign * p.c1 * c1q) * mom[0];
                            row[nb] += j_omega_mu * vec_term - j_over_omega_eps * charge_term;
                        }
                    };
                    stamp(&real_geoms[qi], 1.0);
                    if ground {
                        // Image currents: mirrored geometry, negated coefficients.
                        stamp(&image_geoms[qi], -1.0);
                    }
                    if qi == p.seg && qs.r_per_m > 0.0 {
                        let l = qs.len;
                        for &(nb, c0q, c1q) in &mesh.on_segment[qi] {
                            let overlap = p.c0 * c0q * l
                                + (p.c1 * c0q + p.c0 * c1q) * l * l / 2.0
                                + p.c1 * c1q * l * l * l / 3.0;
                            row[nb] += qs.r_per_m * overlap;
                        }
                    }
                }
            }
            Ok(row)
        })
        .collect()
}

/// Columns factored together in [`lu_solve`]: the trailing matrix is updated
/// once per panel instead of once per column, which keeps a large matrix out
/// of the memory-bandwidth limit.
const LU_PANEL: usize = 32;

/// Solve `a x = b` by blocked LU decomposition with partial pivoting; `a` is
/// consumed. L (unit diagonal) and U are stored in place, with the row
/// permutation applied to `b` as it is found.
fn lu_solve(mut a: Vec<Vec<Complex64>>, mut b: Vec<Complex64>, stop: fn() -> bool) -> Result<Vec<Complex64>, String> {
    let n = b.len();
    if a.len() != n || a.iter().any(|r| r.len() != n) {
        return Err("the linear system is not square".into());
    }
    let scale = a
        .iter()
        .flat_map(|r| r.iter())
        .fold(0.0f64, |acc, z| acc.max(z.norm()));
    if !(scale.is_finite() && scale > 0.0) {
        return Err("the impedance matrix is empty or not finite".into());
    }
    let mut k0 = 0;
    while k0 < n {
        if stop() { return Err("Antenna solve interrupted.".into()); }
        let k1 = (k0 + LU_PANEL).min(n);
        // Factor the panel columns k0..k1, updating only the panel itself.
        for k in k0..k1 {
            let mut p = k;
            let mut best = a[k][k].norm_sqr();
            for (i, row) in a.iter().enumerate().skip(k + 1) {
                let v = row[k].norm_sqr();
                if v > best {
                    best = v;
                    p = i;
                }
            }
            if best.sqrt() <= 1e-14 * scale {
                return Err(format!(
                    "the impedance matrix is singular (pivot {} of {n} vanished); the structure is probably degenerate",
                    k + 1
                ));
            }
            if p != k {
                a.swap(k, p);
                b.swap(k, p);
            }
            let (top, rest) = a.split_at_mut(k + 1);
            let pivot_row = &top[k];
            let pivot = pivot_row[k];
            for row in rest.iter_mut() {
                let f = row[k] / pivot;
                row[k] = f;
                if f.norm_sqr() > 0.0 {
                    for j in k + 1..k1 {
                        row[j] -= f * pivot_row[j];
                    }
                }
            }
        }
        if k1 == n {
            break;
        }
        // The panel's block row of U: a forward substitution with the unit
        // lower-triangular panel block.
        for k in k0 + 1..k1 {
            let (above, below) = a.split_at_mut(k);
            let row = &mut below[0];
            for m in k0..k {
                let f = row[m];
                if f.norm_sqr() > 0.0 {
                    let u = &above[m];
                    for j in k1..n {
                        row[j] -= f * u[j];
                    }
                }
            }
        }
        // Trailing update, rows in parallel.
        let (top, rest) = a.split_at_mut(k1);
        let u_rows = &top[k0..k1];
        let update = |row: &mut Vec<Complex64>| {
            for (m, u) in (k0..k1).zip(u_rows) {
                let f = row[m];
                if f.norm_sqr() > 0.0 {
                    for j in k1..n {
                        row[j] -= f * u[j];
                    }
                }
            }
        };
        if rest.len() >= 64 {
            rest.par_iter_mut().for_each(update);
        } else {
            rest.iter_mut().for_each(update);
        }
        k0 = k1;
    }
    // Forward substitution with the unit-diagonal L, then back substitution.
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= a[i][k] * b[k];
        }
        b[i] = s;
    }
    for i in (0..n).rev() {
        let mut s = b[i];
        for k in i + 1..n {
            s -= a[i][k] * b[k];
        }
        b[i] = s / a[i][i];
    }
    if b.iter().any(|z| !z.re.is_finite() || !z.im.is_finite()) {
        return Err("the solution is not finite".into());
    }
    Ok(b)
}

/// Add `z · s_m s_n` for a lumped impedance in series at a port.
fn stamp_impedance(a: &mut [Vec<Complex64>], port: &Port, z: Complex64) {
    for &(m, sm) in port {
        for &(n, sn) in port {
            a[m][n] += z * (sm * sn);
        }
    }
}

/// Add the coupling `z · s1_m s2_n` between two ports.
fn stamp_coupling(a: &mut [Vec<Complex64>], p1: &Port, p2: &Port, z: Complex64) {
    for &(m, sm) in p1 {
        for &(n, sn) in p2 {
            a[m][n] += z * (sm * sn);
        }
    }
}

/// Clamp a lumped impedance so that it stays representable in the matrix.
fn clamp_z(z: Complex64, notes: &mut Vec<String>, what: &str) -> Complex64 {
    if !(z.re.is_finite() && z.im.is_finite()) || z.norm() > Z_CLAMP {
        notes.push(format!(
            "{what} is effectively an open circuit; it was limited to {Z_CLAMP:.0e} Ω."
        ));
        let arg = if z.re.is_finite() && z.im.is_finite() {
            z.arg()
        } else {
            0.0
        };
        Complex64::from_polar(Z_CLAMP, arg)
    } else {
        z
    }
}

/// The currents and the per-source bookkeeping of a solved model.
struct Currents {
    i: Vec<Complex64>,
    impedances: Vec<Complex64>,
    input_power_w: f64,
}

/// A transmission-line port connected across a voltage source: its current
/// does not flow through the wire gap, so it is accounted to the source.
enum PortCurrent {
    /// Known outright.
    Fixed(Complex64),
    /// `(v − z12 · I_far) / z11`, with `I_far` the wire current at the other end.
    FromFar {
        v: Complex64,
        z11: Complex64,
        z12: Complex64,
        far: Port,
    },
}

/// Build the right-hand side and the lumped-element stamps, then solve.
fn solve_currents(
    model: &AntennaModel,
    mesh: &Mesh,
    mut a: Vec<Vec<Complex64>>,
    notes: &mut Vec<String>,
    stop: fn() -> bool,
) -> Result<Currents, String> {
    let n = mesh.bases.len();
    let f_hz = model.freq_hz();
    let zero = Complex64::new(0.0, 0.0);
    let mut rhs = vec![zero; n];

    // Sources. Several voltage sources at one node are in series in its gap.
    let mut ports = Vec::with_capacity(model.sources.len());
    let mut source_nodes = Vec::with_capacity(model.sources.len());
    let mut emf_at_node = vec![zero; mesh.nodes.len()];
    let mut voltage_source_at = vec![false; mesh.nodes.len()];
    let mut current_sources = 0usize;
    for (si, s) in model.sources.iter().enumerate() {
        let node = mesh.node_at(s.at);
        let port = node.and_then(|_| mesh.port(s.at)).filter(|p| !p.is_empty()).ok_or_else(|| {
            format!(
                "source {} sits at a free end of wire {} where no current can flow; move it onto the wire",
                si + 1,
                s.at.wire + 1
            )
        })?;
        let node = node.unwrap_or(usize::MAX);
        let v = s.phasor();
        match s.kind {
            SourceKind::Voltage => {
                for &(m, sm) in &port {
                    rhs[m] += v * sm;
                }
                emf_at_node[node] += v;
                voltage_source_at[node] = true;
            }
            SourceKind::Current => {
                current_sources += 1;
                stamp_impedance(&mut a, &port, Complex64::new(CURRENT_SOURCE_R, 0.0));
                for &(m, sm) in &port {
                    rhs[m] += v * (CURRENT_SOURCE_R * sm);
                }
            }
        }
        ports.push(port);
        source_nodes.push(node);
    }
    if current_sources > 0 {
        notes.push(format!(
            "{current_sources} current source{} emulated by a voltage source behind {CURRENT_SOURCE_R:.0e} Ω (the delivered current is within 0.1% of the set value).",
            if current_sources == 1 { " was" } else { "s were" }
        ));
    }

    // Loads, in series with the wire.
    for (li, l) in model.loads.iter().enumerate() {
        match mesh.port(l.at).filter(|p| !p.is_empty()) {
            Some(port) => {
                let z = clamp_z(l.kind.impedance(f_hz), notes, &format!("load {}", li + 1));
                stamp_impedance(&mut a, &port, z);
            }
            None => notes.push(format!(
                "Load {} sits at a free end of wire {} where no current flows; it has no effect.",
                li + 1,
                l.at.wire + 1
            )),
        }
    }

    // Transmission lines. A line end on a node without a voltage source is in
    // series with the wire (the wire current flows through the port); on a
    // node with a voltage source it is connected across the source, as in
    // NEC and EZNEC, so a source on a short "virtual" wire drives the line.
    let mut pinned_ports: Vec<(usize, PortCurrent)> = Vec::new();
    let mut across_sources = 0usize;
    for (ti, line) in model.lines.iter().enumerate() {
        let what = format!("transmission line {}", ti + 1);
        let mut bl = line.beta_length(f_hz, &model.wires);
        let z0 = line.z0_ohm;
        let j = Complex64::new(0.0, 1.0);
        // (node, port) of a line end on a wire, or None (and a note) when it carries no current.
        let end_port = |e: LineEnd, notes: &mut Vec<String>| -> Option<(usize, Port)> {
            let LineEnd::At(p) = e else { return None };
            match mesh.node_at(p).zip(mesh.port(p)) {
                Some((_, ref port)) if port.is_empty() => {
                    notes.push(format!(
                        "{what} ends at a free end of wire {} where no current flows; the line was left out.",
                        p.wire + 1
                    ));
                    None
                }
                other => other,
            }
        };
        match (line.a, line.b) {
            (LineEnd::At(_), LineEnd::At(_)) => {
                let (Some((n1, p1)), Some((n2, p2))) =
                    (end_port(line.a, notes), end_port(line.b, notes))
                else {
                    continue;
                };
                let pinned = (voltage_source_at[n1], voltage_source_at[n2]);
                if bl.sin().abs() < 1e-6 || (pinned.0 != pinned.1 && bl.cos().abs() < 1e-6) {
                    notes.push(format!(
                        "{what} is an exact multiple of a quarter wavelength ({:.4} λ); its length was perturbed slightly so that the two-port stays representable.",
                        bl / (2.0 * PI)
                    ));
                    bl += 1e-6;
                }
                let z11 = -j * z0 * bl.cos() / bl.sin();
                let mut z12 = -j * z0 / bl.sin();
                if line.reversed {
                    z12 = -z12;
                }
                // The port voltage is the drop in the wire direction; a source
                // EMF lifts the far side, so a pinned port sees −EMF.
                let (v1, v2) = (-emf_at_node[n1], -emf_at_node[n2]);
                match pinned {
                    (false, false) => {
                        stamp_impedance(&mut a, &p1, z11);
                        stamp_impedance(&mut a, &p2, z11);
                        stamp_coupling(&mut a, &p1, &p2, z12);
                        stamp_coupling(&mut a, &p2, &p1, z12);
                    }
                    (true, true) => {
                        across_sources += 2;
                        let det = z11 * z11 - z12 * z12;
                        pinned_ports.push((n1, PortCurrent::Fixed((z11 * v1 - z12 * v2) / det)));
                        pinned_ports.push((n2, PortCurrent::Fixed((z11 * v2 - z12 * v1) / det)));
                    }
                    (one, _) => {
                        across_sources += 1;
                        // Port "near" is pinned to the source EMF, port "far" is in series.
                        let (n_near, v_near, p_far) =
                            if one { (n1, v1, &p2) } else { (n2, v2, &p1) };
                        stamp_impedance(&mut a, p_far, z11 - z12 * z12 / z11);
                        for &(m, sm) in p_far {
                            rhs[m] -= sm * (z12 / z11) * v_near;
                        }
                        pinned_ports.push((
                            n_near,
                            PortCurrent::FromFar {
                                v: v_near,
                                z11,
                                z12,
                                far: p_far.clone(),
                            },
                        ));
                    }
                }
            }
            (LineEnd::At(_), other) | (other, LineEnd::At(_)) => {
                let at = if matches!(line.a, LineEnd::At(_)) {
                    line.a
                } else {
                    line.b
                };
                let Some((node, port)) = end_port(at, notes) else {
                    continue;
                };
                let z = match other {
                    LineEnd::Open => -j * z0 * bl.cos() / bl.sin(),
                    _ => j * z0 * bl.tan(),
                };
                let z = clamp_z(z, notes, &format!("{what} (stub)"));
                if voltage_source_at[node] {
                    across_sources += 1;
                    pinned_ports.push((node, PortCurrent::Fixed(-emf_at_node[node] / z)));
                } else {
                    stamp_impedance(&mut a, &port, z);
                }
            }
            _ => notes.push(format!("{what} touches no wire and was ignored.")),
        }
    }
    if across_sources > 0 {
        notes.push(format!(
            "{across_sources} transmission-line end{} connected across a voltage source (NEC/EZNEC convention): the source sees the line in parallel with its wire.",
            if across_sources == 1 { " is" } else { "s are" }
        ));
    }

    let i = lu_solve(a, rhs, stop)?;

    // Power and impedance per source.
    let gap_current = |port: &Port| -> Complex64 { port.iter().map(|&(m, sm)| i[m] * sm).sum() };
    let mut impedances = Vec::with_capacity(model.sources.len());
    let mut input_power_w = 0.0;
    for ((s, port), &node) in model.sources.iter().zip(&ports).zip(&source_nodes) {
        let mut i_src = gap_current(port);
        let v_src = match s.kind {
            SourceKind::Voltage => {
                for (_, pc) in pinned_ports.iter().filter(|(pn, _)| *pn == node) {
                    i_src -= match pc {
                        PortCurrent::Fixed(c) => *c,
                        PortCurrent::FromFar { v, z11, z12, far } => {
                            (v - z12 * gap_current(far)) / z11
                        }
                    };
                }
                s.phasor()
            }
            SourceKind::Current => s.phasor() * CURRENT_SOURCE_R - i_src * CURRENT_SOURCE_R,
        };
        if i_src.norm() < 1e-300 {
            return Err(
                "a source drives no current at all; the feed point is open-circuited".into(),
            );
        }
        impedances.push(v_src / i_src);
        input_power_w += 0.5 * (v_src * i_src.conj()).re;
    }
    if !(input_power_w.is_finite() && input_power_w > 0.0) {
        return Err(format!(
            "the sources deliver no net power ({input_power_w:.3e} W); check the source placement and phasing"
        ));
    }
    Ok(Currents {
        i,
        impedances,
        input_power_w,
    })
}

/// Feed-point impedance seen by the first source, without the far field:
/// the cheap part of [`solve`], for tuning a model to resonance.
pub fn feed_impedance(model: &AntennaModel) -> Result<Complex64, String> {
    model.validate()?;
    let mesh = Mesh::build(model)?;
    let mut notes = Vec::new();
    let matrix = fill_matrix(&mesh, model.freq_hz(), model.ground.has_ground(), || false)?;
    let currents = solve_currents(model, &mesh, matrix, &mut notes, || false)?;
    currents
        .impedances
        .first()
        .copied()
        .ok_or_else(|| "the model has no source".to_string())
}

/// Solve `model` for its currents and far field.
pub fn solve(model: &AntennaModel) -> Result<Solution, String> {
    // A trace itself may need a fresh pattern at its operating frequency.
    solve_with(model, || false)
}

pub(super) fn solve_with(model: &AntennaModel, stop: fn() -> bool) -> Result<Solution, String> {
    model.validate()?;
    let mesh = Mesh::build(model)?;
    let mut notes = mesh.notes.clone();
    let ground = model.ground.has_ground();
    let matrix = fill_matrix(&mesh, model.freq_hz(), ground, stop)?;
    let currents = solve_currents(model, &mesh, matrix, &mut notes, stop)?;
    let (pattern, radiated_w) = far_field(model, &mesh, &currents.i, currents.input_power_w, stop)?;
    if let Ground::Real { eps_r, sigma } = model.ground {
        notes.push(format!(
            "Real ground (εr {eps_r}, σ {sigma} S/m) treated MININEC-style: currents computed over a perfect ground, soil applied to the far field through the Fresnel reflection coefficients; the efficiency includes that far-field ground reflection loss."
        ));
    }
    let efficiency = (radiated_w / currents.input_power_w).min(1.0001);
    Ok(Solution {
        pattern,
        impedances: currents.impedances,
        input_power_w: currents.input_power_w,
        efficiency,
        unknowns: mesh.bases.len(),
        notes,
    })
}

/// One quadrature node of the current distribution, for the far field.
struct FarNode {
    pos: V3,
    u: V3,
    /// Current times quadrature weight, amperes·metres.
    cur: Complex64,
}

/// Fresnel reflection coefficients of the soil at grazing angle `psi`
/// (vertical, horizontal polarisation), both → −1 as `psi` → 0.
fn fresnel(eps_r: f64, sigma: f64, omega: f64, psi: f64) -> (Complex64, Complex64) {
    let eps_c = Complex64::new(eps_r, -sigma / (omega * EPS0));
    let (s, c) = psi.sin_cos();
    let root = (eps_c - c * c).sqrt();
    let rv = (eps_c * s - root) / (eps_c * s + root);
    let rh = (s - root) / (s + root);
    (rv, rh)
}

/// Gain pattern from the solved currents, and the radiated power (watts)
/// obtained by integrating it.
fn far_field(model: &AntennaModel, mesh: &Mesh, i: &[Complex64], p_in: f64, stop: fn() -> bool) -> Result<(Pattern, f64), String> {
    let ground = model.ground.has_ground();
    let el_min = if ground { 0 } else { -90 };
    let mut pat = Pattern::empty(model.freq_mhz, el_min);
    let omega = 2.0 * PI * model.freq_hz();
    let k = omega / C0_M_S;
    let g3 = gauss_legendre(3);
    let mut nodes = Vec::with_capacity(3 * mesh.segments.len());
    for (si, s) in mesh.segments.iter().enumerate() {
        let half = 0.5 * s.len;
        for &(x, w) in &g3 {
            let l = half * (1.0 + x);
            let cur: Complex64 = mesh.on_segment[si]
                .iter()
                .map(|&(b, c0, c1)| i[b] * (c0 + c1 * l))
                .sum();
            nodes.push(FarNode {
                pos: s.point(l),
                u: s.tan,
                cur: cur * (w * half),
            });
        }
    }
    // E = −jωμ/(4π) · Σ ∫ [I t̂ − (I t̂·r̂) r̂] e^{jk r̂·r'} dl', with 1/r dropped.
    let c_e = Complex64::new(0.0, -omega * MU0 / (4.0 * PI));
    let n_el = pat.n_el();
    let rows: Vec<Vec<(f64, f64)>> = (0..n_el)
        .into_par_iter()
        .map(|ei| {
            if stop() { return Err("Antenna solve interrupted.".to_owned()); }
            let el_deg = el_min + ei as i32;
            let el = (el_deg as f64).to_radians();
            let (sin_el, cos_el) = el.sin_cos();
            let (rv, rh) = match model.ground {
                Ground::FreeSpace => (Complex64::new(0.0, 0.0), Complex64::new(0.0, 0.0)),
                Ground::Perfect => (Complex64::new(1.0, 0.0), Complex64::new(-1.0, 0.0)),
                Ground::Real { eps_r, sigma } => fresnel(eps_r, sigma, omega, el),
            };
            let mut row = Vec::with_capacity(N_AZ);
            for az_i in 0..N_AZ {
                let az = (az_i as f64).to_radians();
                let (sin_az, cos_az) = az.sin_cos();
                let rhat = [cos_el * cos_az, cos_el * sin_az, sin_el];
                let theta = [sin_el * cos_az, sin_el * sin_az, -cos_el];
                let phi = [-sin_az, cos_az, 0.0];
                let zero = Complex64::new(0.0, 0.0);
                let (mut dt, mut dp, mut it, mut ip) = (zero, zero, zero, zero);
                for nd in &nodes {
                    let ph = k * dot(rhat, nd.pos);
                    let c = nd.cur * Complex64::from_polar(1.0, ph);
                    dt += c * dot(nd.u, theta);
                    dp += c * dot(nd.u, phi);
                    if ground {
                        // Perfect-ground image: mirrored position, horizontal
                        // current reversed, vertical kept.
                        let ci =
                            nd.cur * Complex64::from_polar(1.0, ph - 2.0 * k * nd.pos[2] * sin_el);
                        let ui = [-nd.u[0], -nd.u[1], nd.u[2]];
                        it += ci * dot(ui, theta);
                        ip += ci * dot(ui, phi);
                    }
                }
                let (e_t, e_p) = if ground {
                    (c_e * (dt + rv * it), c_e * (dp - rh * ip))
                } else {
                    (c_e * dt, c_e * dp)
                };
                row.push((e_t.norm_sqr() / (2.0 * ETA0), e_p.norm_sqr() / (2.0 * ETA0)));
            }
            Ok(row)
        })
        .collect::<Result<_,_>>()?;

    let g_scale = 4.0 * PI / p_in;
    let d = PI / 180.0;
    let mut p_rad = 0.0;
    for (ei, row) in rows.iter().enumerate() {
        let el_deg = el_min + ei as i32;
        let w_el = if ei == 0 || ei + 1 == n_el { 0.5 } else { 1.0 };
        let cos_el = (el_deg as f64).to_radians().cos();
        for (az, &(ut, up)) in row.iter().enumerate() {
            let idx = pat.index(el_deg, az as i32);
            pat.total[idx] = pattern::to_dbi((ut + up) * g_scale);
            pat.vertical[idx] = pattern::to_dbi(ut * g_scale);
            pat.horizontal[idx] = pattern::to_dbi(up * g_scale);
            p_rad += (ut + up) * cos_el * d * d * w_el;
        }
    }
    Ok((pat, p_rad))
}

#[cfg(test)]
mod tests {
    use super::super::model::{Load, LoadKind, Source, TransmissionLine, Wire};
    use super::super::pattern::GAIN_FLOOR_DBI;
    use super::*;
    use std::time::Instant;

    const F_MHZ: f64 = 14.1;

    fn lambda() -> f64 {
        C0_M_S / (F_MHZ * 1e6)
    }

    fn wire(a: V3, b: V3, radius: f64, segments: usize) -> Wire {
        Wire {
            a,
            b,
            radius_m: radius,
            segments,
            conductivity: None,
        }
    }

    fn source(wire: usize, t: f64, kind: SourceKind, phase_deg: f64) -> Source {
        Source {
            at: Place { wire, t },
            kind,
            magnitude: 1.0,
            phase_deg,
        }
    }

    fn model(wires: Vec<Wire>, sources: Vec<Source>, ground: Ground) -> AntennaModel {
        AntennaModel {
            title: "test".into(),
            freq_mhz: F_MHZ,
            wires,
            sources,
            loads: Vec::new(),
            lines: Vec::new(),
            ground,
            conductivity: None,
            notes: Vec::new(),
        }
    }

    fn solved(m: &AntennaModel) -> (Solution, f64) {
        let t0 = Instant::now();
        let s = solve(m).unwrap_or_else(|e| panic!("solve failed: {e}"));
        let dt = t0.elapsed().as_secs_f64();
        let (g, el, az) = s.pattern.peak();
        let z = s.impedances[0];
        println!(
            "{}: {} unknowns, {:.3} s; peak {g:.2} dBi at el {el} az {az}; Z = {:.2} {:+.2}j Ω; P_in {:.4} W; efficiency {:.5}",
            m.title, s.unknowns, dt, z.re, z.im, s.input_power_w, s.efficiency
        );
        for n in &s.notes {
            println!("  note: {n}");
        }
        (s, dt)
    }

    fn describe(s: &Solution) -> String {
        let (g, el, az) = s.pattern.peak();
        let z = s.impedances[0];
        format!(
            "peak {g:.2} dBi at el {el} az {az}, Z = {:.2} {:+.2}j Ω, efficiency {:.5}, {} unknowns",
            z.re, z.im, s.efficiency, s.unknowns
        )
    }

    #[test]
    fn gauss_legendre_rules_are_exact() {
        for n in [2usize, 3, 4, 6, 12] {
            let rule = gauss_legendre(n);
            let sum: f64 = rule.iter().map(|&(_, w)| w).sum();
            assert!((sum - 2.0).abs() < 1e-13, "n = {n}: weights sum to {sum}");
            // Exact for polynomials up to degree 2n − 1: ∫ x^(2n−2) dx = 2/(2n−1).
            let deg = 2 * n - 2;
            let got: f64 = rule.iter().map(|&(x, w)| w * x.powi(deg as i32)).sum();
            let want = 2.0 / (deg as f64 + 1.0);
            assert!(
                (got - want).abs() < 1e-12,
                "n = {n}: ∫x^{deg} = {got}, want {want}"
            );
        }
    }

    #[test]
    fn lu_reproduces_known_solution() {
        let j = Complex64::new(0.0, 1.0);
        let a = vec![
            vec![Complex64::new(2.0, 0.0), 1.0 + j, Complex64::new(0.0, 0.0)],
            vec![1.0 - j, Complex64::new(3.0, 0.0), j],
            vec![Complex64::new(0.0, 0.0), -j, Complex64::new(1.0, 0.0)],
        ];
        let x = vec![Complex64::new(1.0, 0.0), j, Complex64::new(-1.0, 0.0)];
        let b: Vec<Complex64> = a
            .iter()
            .map(|row| row.iter().zip(&x).map(|(aij, xj)| aij * xj).sum())
            .collect();
        let got = lu_solve(a.clone(), b, || false).unwrap();
        for (g, w) in got.iter().zip(&x) {
            assert!((g - w).norm() < 1e-12, "got {got:?}, want {x:?}");
        }
        // A singular matrix is reported, not solved.
        let sing = vec![vec![Complex64::new(1.0, 0.0); 2]; 2];
        assert!(lu_solve(sing, vec![Complex64::new(1.0, 0.0); 2], || false).is_err());
    }

    #[test]
    fn lu_handles_a_large_system() {
        // Several panels and the parallel trailing update: check the residual.
        let n = 257;
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let a: Vec<Vec<Complex64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        let diag = if i == j { 4.0 } else { 0.0 };
                        Complex64::new(rnd() + diag, rnd())
                    })
                    .collect()
            })
            .collect();
        let x: Vec<Complex64> = (0..n).map(|_| Complex64::new(rnd(), rnd())).collect();
        let b: Vec<Complex64> = a
            .iter()
            .map(|row| row.iter().zip(&x).map(|(aij, xj)| aij * xj).sum())
            .collect();
        let got = lu_solve(a, b, || false).unwrap();
        let err = got
            .iter()
            .zip(&x)
            .map(|(g, w)| (g - w).norm())
            .fold(0.0f64, f64::max);
        assert!(err < 1e-10, "largest error {err:e}");
    }

    #[test]
    fn half_wave_dipole_in_free_space() {
        let m = AntennaModel::dipole(F_MHZ, 0.0, Ground::FreeSpace);
        let (s, _) = solved(&m);
        let d = describe(&s);
        // Every direction perpendicular to the wire is a maximum; `peak()`
        // reports the first one (el −90), so check broadside at el 0 as well.
        let (g, _, _) = s.pattern.peak();
        let broadside = s.pattern.at(0, 90);
        assert!(
            (2.0..=2.3).contains(&broadside),
            "broadside {broadside} dBi; {d}"
        );
        assert!((g - broadside).abs() < 0.01, "{d}");
        let z = s.impedances[0];
        assert!((60.0..=85.0).contains(&z.re), "{d}");
        // A 1 mm wire at 14.1 MHz resonates near 0.485 λ, so this 0.4758 λ
        // dipole is about −30 Ω (the induced-EMF method gives −31 Ω).
        assert!(z.im.abs() < 40.0, "{d}");
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
        let null = s.pattern.at(0, 0);
        assert!(g - null >= 25.0, "gain along the wire axis {null} dBi; {d}");
        // A horizontal wire radiates only E_φ broadside.
        assert!(s.pattern.vertical[s.pattern.index(0, 90)] < -40.0, "{d}");
        assert_eq!(s.pattern.el_min_deg, -90);
        assert_eq!(s.impedances.len(), 1);
        // Lengthened to 0.485 λ the same wire is resonant.
        let mut r = m.clone();
        let half = 0.485 * lambda() / 2.0;
        r.wires[0].a[0] = -half;
        r.wires[0].b[0] = half;
        r.title = "0.485 λ dipole".into();
        let (s, _) = solved(&r);
        let z = s.impedances[0];
        assert!(
            z.im.abs() < 10.0 && (60.0..=85.0).contains(&z.re),
            "{}",
            describe(&s)
        );
    }

    #[test]
    fn dipole_half_wave_above_perfect_ground() {
        let m = AntennaModel::dipole(F_MHZ, 0.5 * lambda(), Ground::Perfect);
        let (s, _) = solved(&m);
        let d = describe(&s);
        let (g, el, _) = s.pattern.peak();
        assert!((7.5..=8.7).contains(&g), "{d}");
        assert!((20..=40).contains(&el), "{d}");
        assert_eq!(s.pattern.el_min_deg, 0);
        let horizon = s.pattern.at(0, 90);
        assert!(
            horizon <= GAIN_FLOOR_DBI + 1e-3,
            "horizon gain {horizon} dBi; {d}"
        );
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
    }

    fn monopole(ground: Ground) -> AntennaModel {
        let h = 0.24 * lambda();
        let mut m = model(
            vec![wire([0.0, 0.0, 0.0], [0.0, 0.0, h], 0.001, 12)],
            vec![source(0, 0.5 / 12.0, SourceKind::Voltage, 0.0)],
            ground,
        );
        m.title = format!("quarter-wave monopole over {}", ground.label());
        m
    }

    #[test]
    fn monopole_over_perfect_ground() {
        let (s, _) = solved(&monopole(Ground::Perfect));
        let d = describe(&s);
        let (g, el, _) = s.pattern.peak();
        assert!((4.6..=5.7).contains(&g), "{d}");
        assert!((0..=5).contains(&el), "{d}");
        let z = s.impedances[0];
        assert!((30.0..=45.0).contains(&z.re), "{d}");
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
        // Pure vertical polarisation.
        assert!(s.pattern.horizontal[s.pattern.index(10, 0)] < -40.0, "{d}");
    }

    #[test]
    fn monopole_over_real_ground() {
        let (s, _) = solved(&monopole(Ground::Real {
            eps_r: 13.0,
            sigma: 0.005,
        }));
        let d = describe(&s);
        let (g, el, _) = s.pattern.peak();
        let horizon = s.pattern.at(0, 0);
        assert!(horizon < -30.0, "horizon gain {horizon} dBi; {d}");
        assert!((15..=35).contains(&el), "{d}");
        assert!((-2.0..=2.0).contains(&g), "{d}");
        assert!(s.efficiency < 1.0, "{d}");
        assert!(
            s.notes.iter().any(|n| n.contains("MININEC")),
            "{:?}",
            s.notes
        );
    }

    fn yagi() -> AntennaModel {
        let lam = lambda();
        let el = |x: f64, len: f64| {
            wire(
                [x * lam, -0.5 * len * lam, 0.0],
                [x * lam, 0.5 * len * lam, 0.0],
                0.005,
                15,
            )
        };
        let mut m = model(
            vec![el(-0.2, 0.51), el(0.0, 0.475), el(0.2, 0.45)],
            vec![source(1, 0.5, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        m.title = "3-element Yagi".into();
        m
    }

    #[test]
    fn three_element_yagi() {
        let (s, dt) = solved(&yagi());
        let d = describe(&s);
        let (g, _, _) = s.pattern.peak();
        let fwd = s.pattern.at(0, 0);
        let back = s.pattern.at(0, 180);
        let fb = (fwd - back).abs();
        println!("  Yagi front {fwd:.2} dBi, back {back:.2} dBi, F/B {fb:.2} dB, solve {dt:.3} s");
        assert!((6.5..=9.0).contains(&g), "{d}");
        assert!(
            fb >= 10.0,
            "front {fwd:.2} dBi, back {back:.2} dBi, F/B {fb:.2} dB; {d}"
        );
        assert!(
            fwd > back,
            "director side should be forward: front {fwd:.2}, back {back:.2}; {d}"
        );
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
        assert!(dt < 1.0, "solve took {dt:.3} s");
    }

    #[test]
    fn phased_pair_is_a_cardioid() {
        let lam = lambda();
        let half = 0.4758 * lam / 2.0;
        let mut m = model(
            vec![
                wire([0.0, -half, 0.0], [0.0, half, 0.0], 0.001, 21),
                wire([0.25 * lam, -half, 0.0], [0.25 * lam, half, 0.0], 0.001, 21),
            ],
            vec![
                source(0, 0.5, SourceKind::Current, 0.0),
                source(1, 0.5, SourceKind::Current, 90.0),
            ],
            Ground::FreeSpace,
        );
        m.title = "phased pair".into();
        let (s, _) = solved(&m);
        let d = describe(&s);
        let a = s.pattern.at(0, 0);
        let b = s.pattern.at(0, 180);
        assert!(
            (a - b).abs() >= 8.0,
            "az 0: {a:.2} dBi, az 180: {b:.2} dBi; {d}"
        );
        assert_eq!(s.impedances.len(), 2);
        assert!(
            s.impedances
                .iter()
                .all(|z| z.re.is_finite() && z.im.is_finite()),
            "{:?}",
            s.impedances
        );
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
        assert!(
            s.notes.iter().any(|n| n.contains("current source")),
            "{:?}",
            s.notes
        );
    }

    #[test]
    fn automatic_segmentation_and_loading() {
        let lam = lambda();
        let half = 0.15 * lam;
        let mut plain = model(
            vec![wire([-half, 0.0, 0.0], [half, 0.0, 0.0], 0.001, 0)],
            vec![source(0, 0.5, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        plain.title = "short dipole, automatic segments".into();
        let (s0, _) = solved(&plain);
        assert!(
            s0.notes
                .iter()
                .any(|n| n.contains("Automatic segmentation")),
            "{:?}",
            s0.notes
        );
        let z0 = s0.impedances[0];
        assert!(z0.im < 0.0, "a short dipole is capacitive: {z0}");

        let mut loaded = plain.clone();
        loaded.title = "short dipole with a loading coil".into();
        loaded.loads.push(Load {
            at: Place { wire: 0, t: 0.25 },
            kind: LoadKind::SeriesRlc {
                r: 0.0,
                l_h: 2e-6,
                c_f: 0.0,
            },
        });
        let (s1, _) = solved(&loaded);
        let z1 = s1.impedances[0];
        assert!(z1.im > z0.im + 10.0, "unloaded {z0}, loaded {z1}");
        assert!(
            (s1.efficiency - 1.0).abs() < 1e-3,
            "lossless coil: {}",
            describe(&s1)
        );

        // A lossy coil and resistive wire lower the efficiency.
        let mut lossy = loaded.clone();
        lossy.loads[0].kind = LoadKind::SeriesRlc {
            r: 20.0,
            l_h: 2e-6,
            c_f: 0.0,
        };
        lossy.conductivity = Some(5.8e7);
        let (s2, _) = solved(&lossy);
        assert!(
            s2.efficiency < 0.95 && s2.efficiency > 0.2,
            "{}",
            describe(&s2)
        );
    }

    #[test]
    fn junction_split_dipole_matches_single_wire() {
        let lam = lambda();
        let half = 0.4758 * lam / 2.0;
        let (s_one, _) = solved(&AntennaModel::dipole(F_MHZ, 0.0, Ground::FreeSpace));
        // The same dipole as two wires meeting at the centre, fed at the junction.
        let mut m = model(
            vec![
                wire([-half, 0.0, 0.0], [0.0, 0.0, 0.0], 0.001, 10),
                wire([0.0, 0.0, 0.0], [half, 0.0, 0.0], 0.001, 10),
            ],
            vec![source(0, 1.0, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        m.title = "dipole as two wires".into();
        let (s_two, _) = solved(&m);
        let (z1, z2) = (s_one.impedances[0], s_two.impedances[0]);
        assert!(
            (z1 - z2).norm() < 0.1 * z1.norm(),
            "one wire {z1}, two wires {z2}"
        );
        assert!((s_one.pattern.peak().0 - s_two.pattern.peak().0).abs() < 0.1);
        assert_eq!(s_two.unknowns, 19);
    }

    #[test]
    fn elevated_ground_plane_junction() {
        let lam = lambda();
        let q = 0.25 * lam;
        let mut wires = vec![wire([0.0, 0.0, 0.0], [0.0, 0.0, q], 0.002, 10)];
        for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            wires.push(wire([0.0, 0.0, 0.0], [dx * q, dy * q, 0.0], 0.002, 10));
        }
        let mut m = model(
            wires,
            vec![source(0, 0.05, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        m.title = "ground-plane antenna in free space".into();
        let (s, _) = solved(&m);
        let d = describe(&s);
        // 5 arms at the hub: 4 basis functions there, 9 interior per wire, plus the feed node.
        assert_eq!(s.unknowns, 5 * 9 + 4 + 1, "{d}");
        let z = s.impedances[0];
        assert!((15.0..=40.0).contains(&z.re), "{d}");
        assert!((s.efficiency - 1.0).abs() < 1e-3, "{d}");
        // Symmetric radials: the azimuth pattern is nearly round.
        let cut = s.pattern.azimuth_cut(10.0);
        let (lo, hi) = cut
            .iter()
            .fold((f32::MAX, f32::MIN), |(lo, hi), &g| (lo.min(g), hi.max(g)));
        assert!(hi - lo < 0.5, "azimuth ripple {:.2} dB; {d}", hi - lo);
    }

    #[test]
    fn transmission_line_feeds_through() {
        // A dipole fed through a quarter-wave 50 Ω line from a short "virtual" wire.
        let lam = lambda();
        let half = 0.4758 * lam / 2.0;
        let mut m = model(
            vec![
                wire([-half, 0.0, 0.0], [half, 0.0, 0.0], 0.001, 21),
                wire(
                    [0.0, 5.0 * lam, 0.0],
                    [0.0, 5.0 * lam + 0.02 * lam, 0.0],
                    0.001,
                    1,
                ),
            ],
            vec![source(1, 0.5, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        m.lines.push(TransmissionLine {
            a: LineEnd::At(Place { wire: 1, t: 0.5 }),
            b: LineEnd::At(Place { wire: 0, t: 0.5 }),
            z0_ohm: 50.0,
            length_m: Some(0.25 * lam),
            velocity_factor: 1.0,
            reversed: false,
        });
        m.title = "dipole fed through a quarter-wave line".into();
        let (s, _) = solved(&m);
        let d = describe(&s);
        let (s_direct, _) = solved(&AntennaModel::dipole(F_MHZ, 0.0, Ground::FreeSpace));
        let z_ant = s_direct.impedances[0];
        let z_in = s.impedances[0];
        // Quarter-wave transformer: Z_in ≈ Z0² / Z_ant (the virtual wire adds a little reactance).
        let want = 2500.0 / z_ant;
        assert!(
            (z_in - want).norm() < 0.15 * want.norm(),
            "Z_in {z_in}, expected about {want}; {d}"
        );
        assert!((s.efficiency - 1.0).abs() < 2e-3, "{d}");
        assert!(
            (s.pattern.peak().0 - s_direct.pattern.peak().0).abs() < 0.2,
            "{d}"
        );
        assert!(
            s.notes
                .iter()
                .any(|n| n.contains("across a voltage source")),
            "{:?}",
            s.notes
        );
        // Crossing the conductors changes nothing for a single feed.
        let mut rev = m.clone();
        rev.lines[0].reversed = true;
        let (s_rev, _) = solved(&rev);
        assert!(
            (s_rev.impedances[0] - z_in).norm() < 1e-6 * z_in.norm(),
            "{}",
            describe(&s_rev)
        );

        // A shorted λ/8 stub on the source node is a hairpin: Z_src = Z_ant ∥ jZ0.
        let mut hairpin = AntennaModel::dipole(F_MHZ, 0.0, Ground::FreeSpace);
        hairpin.title = "dipole with a hairpin stub".into();
        hairpin.lines.push(TransmissionLine {
            a: LineEnd::At(Place { wire: 0, t: 0.5 }),
            b: LineEnd::Short,
            z0_ohm: 300.0,
            length_m: Some(0.125 * lam),
            velocity_factor: 1.0,
            reversed: false,
        });
        let (s_h, _) = solved(&hairpin);
        let z_stub = Complex64::new(0.0, 300.0);
        let want = z_ant * z_stub / (z_ant + z_stub);
        let got = s_h.impedances[0];
        assert!(
            (got - want).norm() < 1e-3 * want.norm(),
            "hairpin Z {got}, expected {want}"
        );
        assert!((s_h.efficiency - 1.0).abs() < 1e-3, "{}", describe(&s_h));
    }

    #[test]
    fn unsolvable_models_are_reported() {
        let lam = lambda();
        // Source at a free wire end.
        let m = model(
            vec![wire([0.0, 0.0, 0.0], [0.5 * lam, 0.0, 0.0], 0.001, 9)],
            vec![source(0, 0.0, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        let e = solve(&m).unwrap_err();
        assert!(e.contains("free end"), "{e}");
        // Too many unknowns.
        let m = model(
            vec![wire([0.0, 0.0, 0.0], [0.5 * lam, 0.0, 0.0], 0.001, 3001)],
            vec![source(0, 0.5, SourceKind::Voltage, 0.0)],
            Ground::FreeSpace,
        );
        let e = solve(&m).unwrap_err();
        assert!(e.contains("3000"), "{e}");
        // A wire lying on the ground.
        let m = model(
            vec![wire([0.0, 0.0, 0.0], [0.5 * lam, 0.0, 0.0], 0.001, 9)],
            vec![source(0, 0.5, SourceKind::Voltage, 0.0)],
            Ground::Perfect,
        );
        let e = solve(&m).unwrap_err();
        assert!(e.contains("ground surface"), "{e}");
    }
}
