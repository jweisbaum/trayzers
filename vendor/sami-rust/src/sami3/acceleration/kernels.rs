//! Shared Rust kernels. The checked CubeCL entry points take safe tensor
//! handles. The exporter lowers the same slice bodies for direct wgpu.
use cubecl::prelude::*;

#[cube]
fn longitude(n: &[f32], west: usize, east: usize, q: usize, f: f32) -> f32 {
    n[west + q] * (1.0 - f) + n[east + q] * f
}

/// The first index is the tile offset into the complete output.
/// Geographic plan records contain the two sector bases, the two pairs
/// of edge indices, and a tag distinguishing a gap, a cut and a vertical.
#[cube]
fn geographic(n: &[f32], ids: &[u32], weights: &[f32], out: &mut [f32]) {
    let i = ABSOLUTE_POS;
    if i < weights.len() / 4 {
        let target = ids[0] as usize + i;
        let j = i * 7 + 1;
        let kind = ids[j + 6];
        if kind == 0u32 {
            out[target] = -1.0f32;
        } else {
            let west = ids[j] as usize;
            let east = ids[j + 1] as usize;
            let f = weights[4 * i];
            let a = longitude(n, west, east, ids[j + 2] as usize, f);
            let b = longitude(n, west, east, ids[j + 3] as usize, f);
            let c = longitude(n, west, east, ids[j + 4] as usize, f);
            let d = longitude(n, west, east, ids[j + 5] as usize, f);
            let u = weights[4 * i + 1];
            let v = weights[4 * i + 2];
            let w = weights[4 * i + 3];
            let low = (1.0 - u) * a + u * b;
            let high = (1.0 - v) * c + v * d;
            if kind == 2u32 {
                // Interpolate from the nearer endpoint to limit f32 cancellation.
                if w <= 0.5 {
                    out[target] = low + (high - low) * w;
                } else {
                    out[target] = high + (low - high) * (1.0 - w);
                }
            } else {
                out[target] = (1.0 - w) * low + w * high;
            }
        }
    }
}

#[cube]
fn sector(n: &[f32], ids: &[u32], weights: &[f32], out: &mut [f32]) {
    let i = ABSOLUTE_POS;
    if i < weights.len() / 4 {
        let target = ids[4] as usize + i;
        let id = ids[i + 5] as usize;
        if id == 0 {
            out[target] = 1.0;
        } else {
            let q = id - 1;
            let nz = ids[3] as usize;
            let a = weights[4 * i];
            let b = weights[4 * i + 1];
            let c = weights[4 * i + 2];
            let d = weights[4 * i + 3];
            out[target] =
                (a * n[q] + b * n[q + 1] + d * n[q + nz] + c * n[q + nz + 1]) / (a + b + c + d);
        }
    }
}

#[cube]
fn smooth(n: &[f32], ids: &[u32], out: &mut [f32], #[comptime] axis: u32) {
    let i = ABSOLUTE_POS;
    if i < out.len() {
        let nx = ids[0] as usize;
        let ny = ids[1] as usize;
        let nl = ids[2] as usize;
        let mut lo = i;
        let mut hi = i;
        if comptime!(axis == 0) {
            let x = i % nx;
            if x > 0 {
                lo = i - 1;
            }
            if x + 1 < nx {
                hi = i + 1;
            }
        } else if comptime!(axis == 1) {
            let y = (i / nx) % ny;
            if y > 0 {
                lo = i - nx;
            }
            if y + 1 < ny {
                hi = i + nx;
            }
        } else {
            let plane = nx * ny;
            if i < plane {
                lo = i + (nl - 1) * plane;
            } else {
                lo = i - plane;
            }
            // The archived eastern halo duplicates sector 2.
            if i >= (nl - 1) * plane {
                hi = i - (nl - 2) * plane;
            } else {
                hi = i + plane;
            }
        }
        out[i] = 0.5 * (0.5 * (n[i] + n[hi]) + 0.5 * (n[lo] + n[i]));
    }
}

/// Each thread reduces one profile. A nonpositive final value distinguishes
/// missing coverage (-1), ambiguous f32 comparisons (-2) and boundary maxima
/// (-3 or -4). Zero is invalid, including a zero-filled readback. The host
/// fits the winning three samples in f64 and resolves near ties in f64.
// The device must not load params[5 + top] after the final top.
// Keep that load inside a separate conditional in the generated shader.
#[allow(clippy::collapsible_if)]
#[cube]
fn vertical(n: &[f32], params: &[u32], dz: &[f32], out: &mut [f32]) {
    let i = ABSOLUTE_POS;
    let nz = params[0] as usize;
    let count = params[1] as usize;
    if i < n.len() / nz {
        let start = params[2] as usize;
        let end = params[3] as usize;
        let trap = params[4];
        let target = i * (count + 1);
        let mut total = 0.0f32;
        let mut valid = true;
        let mut covered = true;
        let mut best = f32::new(-1.0f32);
        let mut second = f32::new(-1.0f32);
        let mut index = 0usize;
        let mut top = 0usize;
        let mut prev = 0.0f32;
        for z in 0..nz {
            let value = n[i * nz + z];
            if value < 0.0 {
                valid = false;
            }
            if z > 0 && valid {
                let mut density = prev;
                if trap != 0u32 {
                    density = 0.5 * prev + 0.5 * value;
                }
                total += density * dz[z] * 1.0e-7;
            }
            if top < count {
                if z == params[5 + top] as usize {
                    if valid {
                        out[target + top] = total;
                    } else {
                        out[target + top] = -1.0f32;
                    }
                    top += 1;
                }
            }
            if z >= start && z < end {
                if value < 0.0 {
                    covered = false;
                }
                if value >= best {
                    second = best;
                    best = value;
                    index = z;
                } else if value > second {
                    second = value;
                }
            }
            prev = value;
        }
        let mut peak = f32::new(-1.0f32);
        if covered && end >= start + 3 {
            if best - second <= best * 0.00002 {
                peak = -2.0f32;
            } else if index == start {
                peak = -3.0f32;
            } else if index + 1 == end {
                peak = -4.0f32;
            } else {
                peak = index as f32;
            }
        }
        out[target + count] = peak;
    }
}

#[cube(launch)]
pub(super) fn gather_kernel(
    n: &Tensor<f32>,
    ids: &Tensor<u32>,
    weights: &Tensor<f32>,
    out: &mut Tensor<f32>,
    #[comptime] is_sector: bool,
) {
    if comptime!(is_sector) {
        sector(
            n.as_slice(),
            ids.as_slice(),
            weights.as_slice(),
            out.as_mut_slice(),
        );
    } else {
        geographic(
            n.as_slice(),
            ids.as_slice(),
            weights.as_slice(),
            out.as_mut_slice(),
        );
    }
}

#[cube(launch)]
pub(super) fn smooth_kernel(
    n: &Tensor<f32>,
    ids: &Tensor<u32>,
    out: &mut Tensor<f32>,
    #[comptime] axis: u32,
) {
    smooth(n.as_slice(), ids.as_slice(), out.as_mut_slice(), axis);
}

#[cube(launch)]
pub(super) fn vertical_kernel(
    n: &Tensor<f32>,
    params: &Tensor<u32>,
    dz: &Tensor<f32>,
    out: &mut Tensor<f32>,
) {
    vertical(
        n.as_slice(),
        params.as_slice(),
        dz.as_slice(),
        out.as_mut_slice(),
    );
}

// Each cell combines collisions, chemistry and EUV with the host's f64
// background. Write the sweep equations directly in altitude-major order.
// Input columns and the matching host constants are in fields.rs.
#[cube]
fn field_sources(x: &[f32], chem: &[u32], table: &[f32], out: &mut [f32]) {
    let cell = ABSOLUTE_POS;
    let cells = x.len() / 92;
    if cell < cells {
        let p = cell * 92;
        let n = chem[63] as usize;
        let lines = cells / n;
        let q = (cell % n) * lines + cell / n;
        // Keep repeated additions private until all reactions and bands
        // have been evaluated. Each thread writes each result only once.
        let mut sums = Array::<f32>::new(33usize);
        for j in 0..33usize {
            sums[j] = 0.0;
        }
        // Count each unordered Coulomb pair once, in the CPU species order.
        for i in 0..7usize {
            let mi = table[i];
            let ti = x[p + 7 + i];
            let di = x[p + i];
            let si = (ti * ti * ti).sqrt();
            for j in (i + 1)..7usize {
                let mj = table[j];
                let tj = x[p + 7 + j];
                let dj = x[p + j];
                let a = (mi + mj) * 11604.0 / (mi * tj + mj * ti);
                let factor =
                    0.092 * (23.0 - (a * (di * 11604.0 / ti + dj * 11604.0 / tj).sqrt()).ln());
                let ij = factor * table[7 + i * 7 + j] * dj / si;
                let ji = factor * table[7 + j * 7 + i] * di / (tj * tj * tj).sqrt();
                sums[i] += ij;
                sums[j] += ji;
                sums[7 + i] += ij * x[p + 14 + j];
                sums[7 + j] += ji * x[p + 14 + i];
            }
        }
        for k in 0..21usize {
            let removed = chem[k] as usize;
            let neutral = chem[k + 21] as usize;
            let added = chem[k + 42] as usize;
            let rate = x[p + removed] * (x[p + 21 + neutral] * x[p + 31 + k]);
            sums[14 + removed] += rate;
            sums[21 + added] += rate;
        }
        if x[p + 28] >= 0.0 {
            for b in 0..((table.len() - 59) / 9) {
                let h = 56 + b * 9;
                let tau =
                    x[p + 28] * table[h] + x[p + 29] * table[h + 1] + x[p + 30] * table[h + 2];
                let flux = table[h + 3] * (-tau.min(22.0)).exp();
                #[unroll]
                for s in 0..5usize {
                    sums[28 + s] += table[h + 4 + s] * flux;
                }
            }
        }
        // Match the five species in physics::DAY. Return just the daytime
        // rates for the host's temperature equations, never the sweep scratch.
        let mut valid = true;
        for j in 0..33usize {
            if !(sums[j].abs() <= 3.4028234e38f32) {
                valid = false;
            }
        }
        for j in 0..5usize {
            out[45 * cells + q * 5 + j] = sums[28 + j];
        }
        if !valid {
            out[45 * cells + q * 5] = -1.0f32;
        }
        for j in 0..3usize {
            out[(42 + j) * cells + q] = x[p + 80 + j];
        }
        let span = cells * 7;
        for s in 0..7usize {
            let i = q * 7 + s;
            let mut photo = f32::new(0.0f32);
            if s == 6 {
                photo = sums[28];
            }
            if s == 1 {
                photo = sums[29] * x[p + 83];
            }
            if s == 4 {
                photo = sums[30];
            }
            if s == 5 {
                photo = sums[31] * x[p + 83];
            }
            if s == 3 {
                photo = sums[32] * 1.2f32;
            }
            // Below 90 km H+ and NO+ use the O2+ loss frequency.
            let mut loss_ion = s;
            if x[p + 84] > 0.0 && (s == 0 || s == 2) {
                loss_ion = 3;
            }
            out[i] = x[p + 14 + s];
            out[span + i] = x[p + s];
            // Preserve the low part of the host force when momentum cancels it.
            out[2 * span + i] = (x[p + 52 + s] + sums[7 + s]) + x[p + 85 + s];
            out[3 * span + i] = x[p + 59 + s] + sums[s];
            out[4 * span + i] = x[p + 66 + s] + sums[21 + s] + photo * x[p + 21 + s];
            out[5 * span + i] = x[p + 73 + s] + sums[14 + loss_ion] / x[p + loss_ion];
        }
    }
}

// One lane per field line and ion. No lane consumes another lane's
// partially solved system. The two Thomas sweeps reuse alpha and beta.
#[cube]
#[allow(unused_assignments)]
fn ion_sweeps(x: &[f32], dims: &[u32], geom: &[f32], out: &mut [f32]) {
    let lane = ABSOLUTE_POS;
    let n = dims[63] as usize;
    let passes = dims[64] as usize;
    let cells = x.len() / 50;
    let lines = cells / n;
    let lanes = lines * 7;
    let span = cells * 7;
    if lane < lanes {
        let mass = geom[lane % 7];
        let inv_dt = geom[geom.len() - 3];
        let drag = geom[geom.len() - 2];
        let floor = geom[geom.len() - 1];
        let g = 42 * cells + lane / 7;
        let p = lane;
        let end = n - 1;
        let v = lane;
        let d = v + span;
        let u = 19 * cells + lane;
        let w = u + span;
        if lane % 7 < 5 {
            for i in 0..n {
                let j = (i * lines + lane / 7) * 5 + lane % 7;
                out[14 * cells + j] = x[45 * cells + j];
            }
        }
        // Velocity, in-place smoothing, then density with the new velocity.
        for stage in 0..2usize {
            let mut dst = v;
            let mut first = f32::new(0.0f32);
            let mut last = f32::new(0.0f32);
            if stage == 1 {
                dst = d;
                first = (x[p + span] * x[p + 4 * span] / x[p + 5 * span]).sqrt() + floor;
                last = (x[p + span + end * lanes] * x[p + 4 * span + end * lanes]
                    / x[p + 5 * span + end * lanes])
                    .sqrt()
                    + floor;
            }
            let mut alpha = f32::new(0.0f32);
            let mut beta = first;
            for i in 1..end {
                let bms = x[g + i * lines];
                let ds = x[g + cells + i * lines];
                let mut left = f32::new(0.0f32);
                let mut right = f32::new(0.0f32);
                let mut damping = f32::new(0.0f32);
                let mut rhs = f32::new(0.0f32);
                let mut scale = f32::new(0.0f32);
                if stage == 0 {
                    let speed = x[p + i * lanes];
                    left = 0.25 * (speed + x[p + (i - 1) * lanes]);
                    right = 0.25 * (speed + x[p + (i + 1) * lanes]);
                    let cs = 979000.0
                        * (1.6667f32 * 8.6174e-5f32 * x[g + 2 * cells + i * lines] / mass).sqrt();
                    let a = (speed - 0.9 * cs) / (0.1 * cs);
                    let b = (speed + 0.9 * cs) / (0.1 * cs);
                    // At rest tanh(±9) rounds to ±1 on some GPUs. Losing
                    // the tails matters when scaled by the large drag term.
                    // Evaluate (1 ± tanh(x))/2 without subtracting from 1.
                    let pos = 1.0 / (1.0 + (-2.0f32 * a).min(80.0).exp());
                    let neg = 1.0 / (1.0 + (2.0f32 * b).min(80.0).exp());
                    damping = x[p + 3 * span + i * lanes] + drag * (pos + neg);
                    scale = bms / ds;
                    rhs = x[p + 2 * span + i * lanes];
                } else {
                    let speed = out[v + i * lanes] / bms;
                    left = 0.5 * (speed + out[v + (i - 1) * lanes] / x[g + (i - 1) * lines]);
                    right = 0.5 * (speed + out[v + (i + 1) * lanes] / x[g + (i + 1) * lines]);
                    damping = x[p + 5 * span + i * lanes];
                    scale = bms * bms / ds;
                    rhs = x[p + span + i * lanes] * inv_dt + x[p + 4 * span + i * lanes];
                }
                let low = -left.max(0.0) * scale;
                let mid = inv_dt + damping + (right.max(0.0) - left.min(0.0)) * scale;
                let high = right.min(0.0) * scale;
                let inv = 1.0 / (mid + low * alpha);
                alpha = -high * inv;
                beta = (rhs - low * beta) * inv;
                out[u + i * lanes] = alpha;
                out[w + i * lanes] = beta;
            }
            out[dst] = first;
            out[dst + end * lanes] = last;
            let mut next = last;
            for r in 1..end {
                let i = end - r;
                next = next * out[u + i * lanes] + out[w + i * lanes];
                out[dst + i * lanes] = next;
            }
            if stage == 0 {
                for _pass in 0..passes {
                    for i in 0..n {
                        let prev = (i + end) % n;
                        let after = (i + 1) % n;
                        out[u + i * lanes] = 0.25
                            * (out[v + prev * lanes]
                                + 2.0 * out[v + i * lanes]
                                + out[v + after * lanes]);
                    }
                    let k = 1.20710695f32;
                    for i in 0..end {
                        out[v + i * lanes] =
                            k * (out[u + i * lanes] - 0.171573 * out[u + (i + 1) * lanes]);
                    }
                    out[v + end * lanes] = k * (out[u + end * lanes] - 0.171573 * out[v]);
                    for r in 0..end {
                        let i = end - r;
                        out[v + i * lanes] =
                            k * (out[v + i * lanes] - 0.171573 * out[v + (i - 1) * lanes]);
                    }
                    out[v] = k * (out[v] - 0.171573 * out[v + end * lanes]);
                }
            }
        }
    }
}

#[cube(launch)]
pub(super) fn field_kernel(
    x: &Tensor<f32>,
    ids: &Tensor<u32>,
    weights: &Tensor<f32>,
    out: &mut Tensor<f32>,
    #[comptime] solve: bool,
) {
    if comptime!(solve) {
        ion_sweeps(
            x.as_slice(),
            ids.as_slice(),
            weights.as_slice(),
            out.as_mut_slice(),
        );
    } else {
        field_sources(
            x.as_slice(),
            ids.as_slice(),
            weights.as_slice(),
            out.as_mut_slice(),
        );
    }
}

#[cfg(test)]
mod export {
    use super::*;
    use cubecl::ir::settings::Dim3;
    use cubecl::{wgpu::WgslCompiler, Compiler, WgpuCompilationOptions};
    use std::path::Path;

    fn shader(op: usize) -> String {
        let mut builder = KernelBuilder::new(
            KernelSettings::new(Dim3::new_1d(64), ExecutionMode::Checked, AddressType::U32)
                .kernel_name("main"),
        );
        let arg = BufferCompilationArg { inplace: None };
        let n = <[f32]>::expand(&arg, &mut builder);
        let ids = <[u32]>::expand(&arg, &mut builder);
        if (3..6).contains(&op) {
            let mut out = <[f32]>::expand(&arg, &mut builder);
            smooth::expand(&builder.scope, &n, &ids, &mut out, (op - 3) as u32);
        } else {
            let w = <[f32]>::expand(&arg, &mut builder);
            let mut out = <[f32]>::expand(&arg, &mut builder);
            match op {
                0 => geographic::expand(&builder.scope, &n, &ids, &w, &mut out),
                1 => sector::expand(&builder.scope, &n, &ids, &w, &mut out),
                6 => field_sources::expand(&builder.scope, &n, &ids, &w, &mut out),
                7 => ion_sweeps::expand(&builder.scope, &n, &ids, &w, &mut out),
                _ => vertical::expand(&builder.scope, &n, &ids, &w, &mut out),
            }
        }
        let kernel = WgslCompiler
            .compile(builder.build(), &WgpuCompilationOptions::default())
            .unwrap();
        format!(
            "// Generated from kernels.rs with CubeCL 0.11.4. Do not edit.
{kernel}
"
        )
    }

    #[test]
    fn portable_shaders_match_rust() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/sami3/acceleration/wgsl");
        let write =
            std::env::var_os("SAMI3_EXPORT_WGSL").as_deref() == Some(std::ffi::OsStr::new("1"));
        if write {
            std::fs::create_dir_all(&dir).unwrap();
        }
        for (op, name) in [
            "geographic",
            "sector",
            "vertical",
            "latitude",
            "height",
            "longitude",
            "field_sources",
            "ion_sweeps",
        ]
        .iter()
        .enumerate()
        {
            let path = dir.join(format!("{name}.wgsl"));
            let source = shader(op);
            if write {
                std::fs::write(&path, &source).unwrap();
            }
            assert_eq!(
                source,
                std::fs::read_to_string(path).unwrap(),
                "regenerate {name} from Rust"
            );
        }
    }
}
