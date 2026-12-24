//! Weimer W05sc electric potential (weimer_phi.f90) and the radial
//! solar-wind case of SUN_08 / RECALC_08 in weimer_omni.f.
use super::*;
use crate::inputs::SolarWind;
use std::sync::LazyLock;

fn numbers(file: &str) -> Vec<f64> {
    file.split_whitespace()
        .skip(1)
        .map(|s| s.parse().unwrap())
        .collect()
}
static FIT: LazyLock<Vec<f64>> =
    LazyLock::new(|| numbers(include_str!("../../reference/sami3-3.22/W05scEpot.inp")));
static CAP: LazyLock<Vec<f64>> =
    LazyLock::new(|| numbers(include_str!("../../reference/sami3-3.22/SCHAtable.inp")));
static BOUNDARY: LazyLock<Vec<f64>> =
    LazyLock::new(|| numbers(include_str!("../../reference/sami3-3.22/W05scBndy.inp")));

#[allow(clippy::approx_constant)] // Reproduce the degree conversion in WEIMER_OMNI.
pub(super) fn tilt(t: Epoch) -> Result<f64> {
    let [x, y, z] = ModelTime::utc(t)?.dipole_axis();
    let year = t.year;
    let f = (t.utc_seconds / 60.).floor() / 1440.;
    let jd = (365 * (year - 1900) + (year - 1901) / 4 + t.day as i32) as f64 - 0.5 + f;
    let rad = 57.295779513;
    let gst = (279.690983 + 0.9856473354 * jd + 360. * f + 180.) % 360. / rad;
    let g = (358.475845 + 0.985600267 * jd) % 360. / rad;
    let mut sl = ((279.696678 + 0.9856473354 * jd) % 360.
        + (1.91946 - 0.004789 * jd / 36525.) * g.sin()
        + 0.020094 * (2. * g).sin())
        / rad;
    // Use SUN_08's rounded full turn and right ascension. The longitude
    // wrap near the March equinox otherwise changes the Weimer potential.
    if sl > 6.2831853 {
        sl -= 6.2831853;
    } else if sl < 0. {
        sl += 6.2831853;
    }
    sl -= 9.924e-5;
    let ob = (23.45229 - 0.0130125 * jd / 36525.) / rad;
    let sin_dec = ob.sin() * sl.sin();
    let cos_dec = (1. - sin_dec * sin_dec).sqrt();
    let right_ascension = 3.141592654 - (ob.cos() * sl.sin()).atan2(-sl.cos());
    let (s, c) = gst.sin_cos();
    let dot = (x * c - y * s) * right_ascension.cos() * cos_dec
        + (x * s + y * c) * right_ascension.sin() * cos_dec
        + z * sin_dec;
    Ok((dot / (x * x + y * y + z * z).sqrt()).asin() * 180. / 3.14159)
}

fn interpolate(x: &[f64], v: impl Fn(usize) -> f64, u: f64) -> f64 {
    let i = x.partition_point(|&t| t < u).saturating_sub(1);
    if u < x[0] || i + 1 >= x.len() {
        return 0.;
    }
    if i == 0 {
        return (v(1) - v(0)) / (x[1] - x[0]) * (u - x[0]) + v(0);
    }
    let (a, b, c) = (x[i - 1], x[i], x[i + 1]);
    v(i - 1) * (u - b) * (u - c) / ((a - b) * (a - c))
        + v(i) * (u - a) * (u - c) / ((b - a) * (b - c))
        + v(i + 1) * (u - a) * (u - b) / ((c - a) * (c - b))
}

fn lngamma(x: f64) -> f64 {
    // W05sc uses the first five Lanczos coefficients.
    let mut ser = 1.000000000190015;
    for (i, v) in [
        76.18009172947146,
        -86.50532032941677,
        24.01409824083091,
        -1.231739572450155,
        0.1208650973866179e-2,
    ]
    .iter()
    .enumerate()
    {
        ser += v / (x + (i + 1) as f64);
    }
    let t = x + 5.5;
    -(t - (x + 0.5) * t.ln()) + (2.5066282746310005 * ser / x).ln()
}
fn legendre(m: i32, r: f64, cos: &[f64]) -> Result<Vec<f64>> {
    let mut a: Vec<_> = cos.iter().map(|c| (1. - c * c).sqrt().powi(m)).collect();
    let mut sum = a.clone();
    let order = m as f64;
    for k in 1..=512 {
        let k = k as f64;
        let mut done = true;
        for i in 0..a.len() {
            a[i] *= (1. - cos[i]) / 2. * ((k + order - 1.) * (k + order) - r * (r + 1.))
                / (k * (k + order));
            sum[i] += a[i];
            if a[i].abs() / sum[i].abs().max(1e-6) >= 1e-6 {
                done = false
            }
        }
        if done {
            if m > 0 {
                let scale = (2. * (lngamma(r + order + 1.) - lngamma(r - order + 1.)).exp()).sqrt()
                    / (2_f64.powi(m) * (1..=m).product::<i32>() as f64);
                for v in &mut sum {
                    *v *= scale;
                }
            }
            return Ok(sum);
        }
    }
    Err(InvalidState("Weimer harmonic expansion did not converge"))
}

pub(super) struct Weimer {
    x: Vec<f64>,
    terms: Vec<(i32, f64, f64, Vec<f64>)>,
}
impl Weimer {
    pub fn new(w: SolarWind, tilt: f64) -> Result<Self> {
        let bt = w.by_gsm_nt.hypot(w.bz_gsm_nt);
        let angle = w.by_gsm_nt.atan2(w.bz_gsm_nt);
        let speed = w.speed_km_s;
        let pressure = speed * speed * w.proton_density_cm3 * 1.6726e-6;
        let mut btx = 1. - (-bt * BOUNDARY[15]).exp();
        let mut ca = angle.cos();
        if bt > 1. {
            btx *= bt.powf(BOUNDARY[16]);
        } else {
            ca = 1. + bt * (ca - 1.);
        }
        let radius: f64 = [1., ca, btx, btx * ca, speed, pressure]
            .iter()
            .zip(&BOUNDARY[2..8])
            .map(|(x, y)| x * y)
            .sum();
        if !(8.0..=66.).contains(&radius) {
            return Err(InvalidState("Weimer cap outside harmonic table"));
        }
        let count = 3 * radius.round() as usize;
        let x: Vec<_> = (0..count)
            .map(|i| i as f64 * (radius / (count - 1) as f64))
            .collect();
        let cos: Vec<_> = x.iter().map(|t| t.to_radians().cos()).collect();
        let sw = bt * speed / 1000.;
        let st = tilt.to_radians().sin();
        // Skip the unused 18-coefficient AL fit. Read EX_POT, LS, MS, SCHFITS.
        let ep = &FIT[28 + 3 + 28 * 18..];
        let e = (1. - (-sw * ep[1]).exp()) * sw.powf(ep[0]);
        let f = bt.min(1.);
        let (s, c) = (angle.sin() * f, -1. + f * (angle.cos() + 1.));
        let (s2, c2) = ((2. * angle).sin() * f, 1. + f * ((2. * angle).cos() - 1.));
        let a = [
            1.,
            e,
            st,
            st * st,
            pressure,
            e * c,
            st * c,
            st * st * c,
            pressure * c,
            e * s,
            st * s,
            st * st * s,
            pressure * s,
            e * c2,
            e * s2,
        ];
        let coef = |j: usize| {
            a.iter()
                .zip(&ep[60 + 15 * j..])
                .map(|(x, y)| x * y)
                .sum::<f64>()
        };
        let mut terms = Vec::new();
        for j in 0..28 {
            if FIT[j] == 0. {
                continue;
            }
            let l = ep[2 + j] as usize;
            let m = ep[32 + j] as usize;
            let r = interpolate(
                &CAP[2 + 19 * 7 * 68..],
                |i| CAP[2 + l + 19 * (m + 7 * i)],
                radius,
            );
            terms.push((
                m as i32,
                coef(j),
                if m == 0 { 0. } else { coef(j + 1) },
                legendre(m as i32, r, &cos)?,
            ));
        }
        Ok(Self { x, terms })
    }
    pub fn kv(&self, lat: f64, lon: f64) -> f64 {
        let (s, c) = lat.to_radians().sin_cos();
        let (sl, cl) = lon.to_radians().sin_cos();
        let (st, ct) = 4.2_f64.to_radians().sin_cos();
        let colat = 90. - (st * c * cl + ct * s).clamp(-1., 1.).asin().to_degrees();
        if colat > self.x[self.x.len() - 1] {
            return 1e-6;
        }
        let phi = (c * sl).atan2(ct * c * cl - st * s);
        self.terms
            .iter()
            .map(|(m, a, b, v)| {
                let (sm, cm) = (phi * (*m as f64)).sin_cos();
                interpolate(&self.x, |i| v[i], colat) * (a * cm + b * sm)
            })
            .sum()
    }
}
