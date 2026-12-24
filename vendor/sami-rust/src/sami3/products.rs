//! Geographic electron-density profiles and vertical ionospheric products.
//!
//! A profile is sampled on a fixed geodetic vertical. Missing mesh coverage
//! is preserved. In particular, no TEC integral bridges a gap.
use super::*;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quadrature {
    /// Lower rectangles as in tec_nmf2_hmf2-3dG.f.
    Sami3,
    Trapezoidal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peak {
    pub nmf2_cm3: f64,
    pub hmf2_km: f64,
    /// False indicates a resolved mesh maximum with no reliable sub-grid fit.
    pub interpolated: bool,
}

/// A vertical cut. Heights are strictly increasing and may be nonuniform.
#[derive(Clone, Debug)]
pub struct Profile {
    heights: Arc<[f64]>,
    density: Vec<Option<f64>>,
}

fn check_heights(heights: &[f64]) -> Result<()> {
    if heights.is_empty()
        || !heights.iter().all(|h| h.is_finite() && *h >= 0.)
        || heights.windows(2).any(|x| x[0] >= x[1])
    {
        return Err(InvalidState("expected finite, increasing profile heights"));
    }
    Ok(())
}

impl Profile {
    pub fn new(altitudes_km: Vec<f64>, densities_cm3: Vec<Option<f64>>) -> Result<Self> {
        check_heights(&altitudes_km)?;
        Self::from_levels(altitudes_km.into(), densities_cm3)
    }
    pub(super) fn from_levels(
        altitudes_km: Arc<[f64]>,
        densities_cm3: Vec<Option<f64>>,
    ) -> Result<Self> {
        if densities_cm3.len() != altitudes_km.len()
            || densities_cm3
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || *v < 0.)
        {
            return Err(InvalidState("invalid vertical electron densities"));
        }
        Ok(Self {
            heights: altitudes_km,
            density: densities_cm3,
        })
    }
    pub fn altitudes_km(&self) -> &[f64] {
        &self.heights
    }
    pub fn densities_cm3(&self) -> &[Option<f64>] {
        &self.density
    }

    /// Vertical content between the first and last requested heights, in
    /// 10^16 electrons/m^2. Returns None for a gap or fewer than two levels.
    pub fn tec(&self, method: Quadrature) -> Option<f64> {
        self.tec_to(self.heights.len() - 1, method)
    }

    /// Integrate up to and including a selected top level.
    pub fn tec_to(&self, top: usize, method: Quadrature) -> Option<f64> {
        self.tec_at([top], method)[0]
    }

    /// Integrate any set of top indices in one pass. Results follow the
    /// input order. A gap invalidates the affected and all higher tops.
    pub fn tec_at<const N: usize>(&self, tops: [usize; N], method: Quadrature) -> [Option<f64>; N] {
        let mut order: [usize; N] = std::array::from_fn(|i| i);
        order.sort_unstable_by_key(|&i| tops[i]);
        let mut result = [None; N];
        let mut value = 0.;
        let mut previous = 0;
        for j in order {
            let top = tops[j];
            if top == 0 || top >= self.heights.len() {
                continue;
            }
            for i in previous..top {
                let (Some(a), Some(b)) = (self.density[i], self.density[i + 1]) else {
                    return result;
                };
                let n = match method {
                    Quadrature::Sami3 => a,
                    Quadrature::Trapezoidal => 0.5 * a + 0.5 * b,
                };
                value += n * (self.heights[i + 1] - self.heights[i]) * 1e-7;
            }
            result[j] = value.is_finite().then_some(value);
            previous = top;
        }
        result
    }

    /// SAMI3's maximum search excludes the final node. The last tied node
    /// wins. Retain a discrete maximum when the local parabola is degenerate
    /// or points outside its three-node interval.
    pub fn sami3_peak(&self) -> Option<Peak> {
        if self.heights.len() < 2 || self.density.iter().any(Option::is_none) {
            return None;
        }
        let mut index = 0;
        let mut largest = 1e-6;
        for i in 0..self.heights.len() - 1 {
            let x = self.density[i]?;
            if x >= largest {
                index = i;
                largest = x;
            }
        }
        self.fit(index)
    }

    /// Find a resolved interior F2 maximum in the supplied altitude range.
    /// A peak on a search boundary or incomplete coverage is not resolved.
    pub fn f2_peak(&self, low_km: f64, high_km: f64) -> Option<Peak> {
        if !low_km.is_finite()
            || !high_km.is_finite()
            || low_km >= high_km
            || self.heights[0] > low_km
            || *self.heights.last()? < high_km
        {
            return None;
        }
        let start = self.heights.partition_point(|&h| h < low_km);
        let end = self.heights.partition_point(|&h| h <= high_km);
        if end - start < 3 || self.density[start..end].iter().any(Option::is_none) {
            return None;
        }
        let best = (start..end).max_by(|&a, &b| {
            self.density[a]
                .unwrap()
                .total_cmp(&self.density[b].unwrap())
        })?;
        if best == start || best + 1 == end {
            return None;
        }
        self.fit(best)
    }

    // Differenced slopes in coordinates centered on the grid maximum are
    // algebraically equivalent to the three determinants in SAMI3.
    fn fit(&self, i: usize) -> Option<Peak> {
        let z = self.heights[i];
        let n = self.density[i]?;
        if i == 0 || i + 1 == self.heights.len() {
            return Some(Peak {
                nmf2_cm3: n,
                hmf2_km: z,
                interpolated: false,
            });
        }
        Some(fitted_peak(
            [self.heights[i - 1], z, self.heights[i + 1]],
            [self.density[i - 1]?, n, self.density[i + 1]?],
        ))
    }
}

pub(super) fn fitted_peak([lo, z, hi]: [f64; 3], [left, n, right]: [f64; 3]) -> Peak {
    let grid = Peak {
        nmf2_cm3: n,
        hmf2_km: z,
        interpolated: false,
    };
    if n <= left || n <= right {
        return grid;
    }
    let l = z - lo;
    let r = hi - z;
    let a = (n - left) / l;
    let b = (right - n) / r;
    let quadratic = (b - a) / (l + r);
    let slope = a + quadratic * l;
    let dx = -slope / (2. * quadratic);
    let peak = n + 0.5 * slope * dx;
    if quadratic < 0. && (-l..=r).contains(&dx) && peak.is_finite() && peak >= n {
        Peak {
            nmf2_cm3: peak,
            hmf2_km: z + dx,
            interpolated: true,
        }
    } else {
        grid
    }
}

/// Identity of a geographic mapping, independent of the current plasma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MappingKey {
    config: Configuration,
    magnetic_epoch: f64,
    rotation: f64,
}
impl MappingKey {
    pub(super) fn new(model: &Sami3) -> Self {
        let config = model.configuration();
        Self {
            config,
            magnetic_epoch: model.magnetic_epoch(),
            rotation: if config.corotation {
                model.epoch.utc_seconds
            } else {
                0.
            },
        }
    }
}

/// Private to one immutable snapshot. Keeping this out of the geometric
/// plans prevents a plan from reusing densities after a step or restart.
#[derive(Default)]
pub(super) struct Densities(Option<Vec<f64>>);

// Each geographic stencil can read eight cells. The dense reference map
// (1.65M samples for 3.62M cells) benefits from preparing the whole plane,
// while the regular 134k-sample map on the same grid does not.
pub(super) fn dense_geographic(samples: usize, cells: usize) -> bool {
    samples.saturating_mul(5) >= cells.saturating_mul(2)
}

impl Densities {
    pub(super) fn plane(&self) -> Option<&[f64]> {
        self.0.as_deref()
    }

    pub(super) fn for_gather(
        &mut self,
        cells: &[Plasma],
        pool: &ThreadPool,
        dense: bool,
    ) -> Option<&[f64]> {
        if dense && self.0.is_none() {
            // A sparse gather or a failed allocation can always read the
            // seven ions directly. Sum them in the same order in either case.
            let mut n = Vec::new();
            n.try_reserve_exact(cells.len()).ok()?;
            pool.install(|| {
                cells
                    .par_iter()
                    .map(|c| c.ions_cm3.iter().sum())
                    .collect_into_vec(&mut n)
            });
            self.0 = Some(n);
        }
        self.plane()
    }
}

/// Immutable meridian cuts for a map or a batch of station profiles. Reuse
/// across snapshots with the same grid, magnetic epoch and rotation.
#[derive(Debug)]
pub struct GeographicPlan {
    key: MappingKey,
    pub(super) heights: Arc<[f64]>,
    pub(super) samples: Vec<Option<sample::Stencil>>,
    #[cfg(feature = "wgpu")]
    pub(super) packed: std::sync::OnceLock<Option<Arc<acceleration::Tables>>>,
}
impl GeographicPlan {
    /// Plan profiles in the given (latitude, longitude) order, in degrees.
    pub fn at_sites(
        model: &Sami3,
        sites: &[(f64, f64)],
        altitudes_km: &[f64],
        interpolation: Interpolation,
        pool: &ThreadPool,
    ) -> Result<Self> {
        check_heights(altitudes_km)?;
        if sites.is_empty() {
            return Err(InvalidState("expected at least one profile"));
        }
        let nz = altitudes_km.len();
        let count = sites
            .len()
            .checked_mul(nz)
            .ok_or(InvalidState("geographic plan too large"))?;
        let mut samples = Vec::new();
        samples
            .try_reserve_exact(count)
            .map_err(|_| InvalidState("geographic plan too large"))?;
        samples.resize(count, None);
        // Preserve profile-major order in memory while visiting each
        // altitude across a tile, reusing the Apex altitude expansion.
        let tile = sites
            .len()
            .div_ceil(pool.current_num_threads() * 4)
            .clamp(1, 128);
        pool.install(|| {
            samples
                .par_chunks_mut(tile * nz)
                .zip(sites.par_chunks(tile))
                .try_for_each_init(
                    || model.sampler().map(|s| s.with_interpolation(interpolation)),
                    |sampler, (out, coords)| {
                        let sampler = sampler.as_mut().map_err(|e| e.clone())?;
                        for (z, &altitude_km) in altitudes_km.iter().enumerate() {
                            for (i, &(latitude_deg, longitude_deg)) in coords.iter().enumerate() {
                                out[i * nz + z] = sampler.stencil(Position {
                                    latitude_deg,
                                    longitude_deg,
                                    altitude_km,
                                })?;
                            }
                        }
                        Ok(())
                    },
                )
        })?;
        Ok(Self {
            key: MappingKey::new(model),
            heights: altitudes_km.into(),
            samples,
            #[cfg(feature = "wgpu")]
            packed: Default::default(),
        })
    }
    /// True if the plan can still be used with this snapshot.
    pub fn matches(&self, model: &Sami3) -> bool {
        self.key == MappingKey::new(model)
    }

    pub fn profiles(&self, model: &Sami3, pool: &ThreadPool) -> Result<Vec<Profile>> {
        self.map_profiles(
            model,
            pool,
            &mut Densities::default(),
            std::convert::identity,
        )
    }

    // Consume each temporary profile on its worker, avoiding a second
    // serial pass and a full map of intermediate densities for TEC/F2.
    pub(super) fn map_profiles<T: Send>(
        &self,
        model: &Sami3,
        pool: &ThreadPool,
        cache: &mut Densities,
        finish: impl Fn(Profile) -> T + Sync,
    ) -> Result<Vec<T>> {
        if !self.matches(model) {
            return Err(InvalidState(
                "geographic plan does not match this grid or rotation",
            ));
        }
        let cells = model.plasma();
        let dense = dense_geographic(self.samples.len(), cells.len());
        if let Some(n) = cache.for_gather(cells, pool, dense) {
            self.gather(pool, |q| n[q], finish)
        } else {
            self.gather(pool, |q| cells[q].ions_cm3.iter().sum(), finish)
        }
    }

    fn gather<T: Send>(
        &self,
        pool: &ThreadPool,
        get: impl Fn(usize) -> f64 + Sync,
        finish: impl Fn(Profile) -> T + Sync,
    ) -> Result<Vec<T>> {
        pool.install(|| {
            self.samples
                .par_chunks_exact(self.heights.len())
                .map(|column| {
                    let density = column
                        .iter()
                        .map(|s| s.as_ref().map(|s| s.value_with(&get)))
                        .collect();
                    Profile::from_levels(self.heights.clone(), density).map(&finish)
                })
                .collect()
        })
    }
}

type PlanCache = Arc<Mutex<[Option<Arc<GeographicPlan>>; 2]>>;

/// Regular horizontal grid with configurable height levels. Profiles are
/// returned in latitude-major, longitude-minor order, including gaps.
#[derive(Clone, Debug)]
pub struct GeographicGrid {
    latitudes: Vec<f64>,
    longitudes: Vec<f64>,
    heights: Vec<f64>,
    plans: PlanCache,
}
impl GeographicGrid {
    /// Each horizontal axis is (first value, signed spacing, count), in degrees.
    pub fn new(lat: (f64, f64, usize), lon: (f64, f64, usize), heights: Vec<f64>) -> Result<Self> {
        check_heights(&heights)?;
        if heights[0] < 85. || *heights.last().unwrap() > 20000. {
            return Err(InvalidState(
                "geographic grid must lie within 85 through 20000 km",
            ));
        }
        fn axis((a, step, n): (f64, f64, usize), limit: f64) -> Result<Vec<f64>> {
            let last = a + step * (n.saturating_sub(1) as f64);
            if n == 0
                || !a.is_finite()
                || !step.is_finite()
                || !last.is_finite()
                || (n > 1 && step == 0.)
                || a.abs() > limit
                || last.abs() > limit
            {
                return Err(InvalidState("invalid geographic grid axis"));
            }
            let mut axis = Vec::new();
            axis.try_reserve_exact(n)
                .map_err(|_| InvalidState("geographic grid too large"))?;
            axis.extend((0..n).map(|i| a + step * i as f64));
            Ok(axis)
        }
        lat.2
            .checked_mul(lon.2)
            .and_then(|n| n.checked_mul(heights.len()))
            .ok_or(InvalidState("geographic grid too large"))?;
        Ok(Self {
            latitudes: axis(lat, 90.)?,
            longitudes: axis(lon, 360.)?,
            heights,
            plans: Default::default(),
        })
    }
    pub fn latitudes_deg(&self) -> &[f64] {
        &self.latitudes
    }
    pub fn longitudes_deg(&self) -> &[f64] {
        &self.longitudes
    }
    pub fn altitudes_km(&self) -> &[f64] {
        &self.heights
    }
    pub fn profiles(&self, model: &Sami3, pool: &ThreadPool) -> Result<Vec<Profile>> {
        self.profiles_with_interpolation(model, pool, Interpolation::default())
    }
    /// Specify the meridian interpolation for each vertical profile.
    pub fn profiles_with_interpolation(
        &self,
        model: &Sami3,
        pool: &ThreadPool,
        interpolation: Interpolation,
    ) -> Result<Vec<Profile>> {
        self.plan(model, pool, interpolation)?.profiles(model, pool)
    }

    /// Cache one plan per method on this immutable grid. Build outside the
    /// lock so concurrent reads on other snapshots are never serialized.
    pub fn plan(
        &self,
        model: &Sami3,
        pool: &ThreadPool,
        interpolation: Interpolation,
    ) -> Result<Arc<GeographicPlan>> {
        let index = match interpolation {
            Interpolation::AtAltitude => 0,
            Interpolation::AlongLatitude => 1,
        };
        let lock = || self.plans.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(plan) = &lock()[index] {
            if plan.matches(model) {
                return Ok(plan.clone());
            }
        }
        let sites: Vec<_> = self
            .latitudes
            .iter()
            .flat_map(|&lat| self.longitudes.iter().map(move |&lon| (lat, lon)))
            .collect();
        let plan = Arc::new(GeographicPlan::at_sites(
            model,
            &sites,
            &self.heights,
            interpolation,
            pool,
        )?);
        lock()[index] = Some(plan.clone());
        Ok(plan)
    }
}

impl Sampler<'_> {
    pub fn profile(
        &mut self,
        latitude_deg: f64,
        longitude_deg: f64,
        altitudes_km: &[f64],
    ) -> Result<Profile> {
        check_heights(altitudes_km)?;
        let density = altitudes_km
            .iter()
            .map(|&altitude_km| {
                self.sample_density(Position {
                    latitude_deg,
                    longitude_deg,
                    altitude_km,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Profile::new(altitudes_km.to_vec(), density)
    }
}
