# SAMI3 GPU audit

22 December 2026 · Trayzers

> This audit and its timings describe the app before the
> [field-line GPU implementation](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/fields.rs).
> The measurements below are a baseline for comparison. See the
> [follow-up validation](sami3-field-validation.md) and
> [current nowcast timings](sami3-field-pipeline.md).

## Execution at the time of the audit

The app uses the one SAMI3 GPU operation that produces the complete density
volume it saves. GPU setup and profile production accounted for 1.36–4.53% of
three default Nowcasts and 0.31% of a one-hour simulation. For faster Nowcasts,
start with coordinate calculations. For longer simulations, prioritize the
field-line solver. Both need development in SAMI3.

I compared the app's [SAMI3 solver](https://github.com/jweisbaum/sami3_rust/tree/main/src/sami3/)
with the local standalone `sami-rust` project. Their Cargo manifests and
acceleration sources match. The only source difference in the solver tree
was the app's [initial-density callback](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/mod.rs#L230).
It scales the seven reference ion populations to the chosen initial electron
density. This comparison covers the local copies available on the audit date.

| Stage | Execution and implications |
| --- | --- |
| [Start a run](../src/ionoconfig/sami3_runs.rs#L46) | A single background worker freezes the settings and UTC end time. The [default](../src/ionoconfig/sami3.rs#L35) is 60 simulated seconds, IRI-2026 initialization, the reduced grid and four CPU workers. The other durations are one and twelve hours. |
| [Initialize](../src/ionomodel/sami3.rs#L361) | Rayon evaluates the optional IRI grid. SAMI3 builds its [magnetic mesh and coordinates](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/grid.rs#L111), computes neutral states at two times and seeds the plasma on the CPU. Reference initialization skips IRI. |
| [Advance](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/mod.rs#L415) | The coupled solver uses double precision on the CPU. Field lines, potential updates, timestep limits, retries and transport all run here. The two physical grids have 110,592 and 3,618,816 cells. There is no accelerator argument or GPU implementation of this loop in either source tree. |
| [Build the geographic plan](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/products.rs#L276) | Once at the end, the CPU constructs 73 × 145 × 103 = **1,090,255** geographic stencils, including missing points. [Apex transforms, shell searches, cell intersections](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/sample.rs#L49) and coverage decisions precede the GPU gather. Both solver sizes use this output shape. |
| [Generate profiles](../src/ionomodel/sami3.rs#L390) | Both GPU engines are [compiled in](../Cargo.toml#L12). The app requests `CubeCl` because this [selector](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/mod.rs#L80) attempts CubeCL immediately, then direct wgpu, then CPU. SAMI3's [Auto](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/automatic.rs#L95) starts eligible requests on CPU. Each generation makes only one request. |
| [Pack, gather and validate](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/packing.rs#L120) | CPU sums ions in double precision, converts densities and weights to single precision and packs indices. The GPU interpolates. CPU checks coverage and values, constructs profiles, checks for at least one complete TEC column and transposes to altitude-major single-precision grids. Gaps are NaN. |
| [Persist](../src/ionoconfig/sami3_runs.rs#L68) | The UI polls the worker and writes a snapshot on success. Saved data includes the actual profile backend, settings, timestamps and grids. The live solver, interpolation plan and accelerator are discarded. A restored snapshot cannot be passed directly to a SAMI3 GPU batch. |
| [Make maps](../src/app.rs#L4765) and [slices](../src/ionomodel/sami3.rs#L452) | The first map request computes all nine layers in a parallel CPU pass over the saved grids. The app caches the result. E and F1 detection, solar filtering, F2, TEC, 300 km density and slice bands share the saved data. [Raytracer preparation](../src/raytraces/medium.rs#L181) can fill gaps with NeQuick. Raytracer GPU dispatch is separate from SAMI3. |

## Existing GPU operations

The [public batch API](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/mod.rs#L210)
has three operations. [CubeCL kernels](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/kernels.rs)
and [direct wgpu shaders](https://github.com/jweisbaum/sami3_rust/tree/main/src/sami3/acceleration/wgsl/)
implement the same work.

| Operation | Trayzers use | Recommendation |
| --- | --- | --- |
| `profiles` | Active for every generation, with CPU recovery | Keep. This produces all the heights used by the maps, arbitrary sections and ray media. |
| `products` | Available for TEC and F2. The app derives TEC, NmF2 and hmF2 on CPU and derives foF2 from NmF2. | Useful for a future summary-only export. It cannot return the full profiles, E, F1 or 300 km density. A second call in the same batch shares tables and plasma uploads but [executes the geographic gather again](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/dispatch.rs#L240). |
| `sector` | No corresponding app product | Keep for a future magnetic-sector export. Sector interpolation and directional smoothing use different coordinates and would change the scientific meaning of the saved geographic profiles. A geographic section or azimuth slice is a different calculation. |

The app uses trapezoidal TEC through index 102 at 2,000 km and a resolved
interior F2 maximum between 180 and 700 km. Both are eligible for
[`products`](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/packing.rs#L230).
The 103 heights fit its 256-level limit. Its GPU computes a TEC prefix and
a peak candidate. The host checks ambiguous candidates and fits the peak
from the original double-precision inputs. The app fits the rounded
saved samples. Switching algorithms only for newly generated maps could
make a map disagree with the same model after reopening it.

## Where a capable GPU can still be skipped

These are possible limitations in the shared library, distinct from the
app's selection order.

* [Device discovery](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/device.rs#L16)
  filters hardware type, backend, adapter name and limits. It opens the first
  qualifying device. If a later shader check fails, the next backend starts
  discovery again and can pick the same card. A second working adapter or
  graphics API can go untried.
* [Startup checks](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/dispatch.rs#L394)
  exercise both vertical reduction and smoothed sectors. The
  [direct backend](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/direct.rs#L27)
  also builds all its pipelines up front. A sector-only failure can block a
  usable profile kernel. A profile-specific probe should still verify a known
  answer, a gap and a partial workgroup before accepting the device.
* The library requires 128 MiB storage-buffer support and five storage
  bindings. At this output shape the two main geographic tables are about
  29.11 MiB of indices and 16.64 MiB of weights. The largest input density
  plane is 13.80 MiB and readback is 4.16 MiB. Neither solver grid hits the
  current size cutoff. Supporting smaller devices would require deriving
  limits from the actual job, checking backend overhead and testing tiling.
* [Recovery](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/mod.rs#L167) retries
  a failed backend from immutable input. [Worker waits](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/dispatch.rs#L311)
  are bounded to 30 seconds per reply. Unsafe density ranges or failed
  staging can go straight to CPU because both GPU backends need the same
  representation. A worker timeout cannot terminate a hung native driver.
  The snapshot records who finished. Detailed failure reasons go to the
  application log.

## What the measurements show

I timed the app's generation function, snapshot save and nine-grid
calculation in a separate instrumented copy. The [timing data](sami3-gpu-timings.csv)
includes substeps. All runs used the reduced grid, four solver threads and
a fixed end time of 2026-12-21 16:00 UTC. The host was a Mac with an Intel
Core i9-9980HK, Radeon Pro 5500M and Intel UHD Graphics 630. Both GPUs
used Metal. This was the optimized Cargo test profile, with the application
at optimization level 1 and dependencies at level 3. macOS reported CPU
speed limits of 20–30% at process launches. Use the **within-run breakdown**
for priorities. Thermal variation, caches and fixed test order make comparing
total times across processes unreliable.

### Three consecutive default Nowcasts

Each run used IRI initialization, a fresh model and a fresh accelerator in the
same process. All three used CubeCL on the Radeon. Each took eight accepted
steps, including one potential update. Times are seconds.

| Run | Initialize | Simulate | Build geographic plan | GPU setup | Produce profiles | Total generation | Setup + profiles as share of total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| First | 25.44 | 8.80 | 10.58 | 1.56 | 0.58 | 47.06 | 4.53% |
| Second | 17.16 | 5.13 | 6.59 | 0.023 | 0.38 | 29.36 | 1.36% |
| Third | 14.39 | 4.82 | 7.17 | 0.021 | 0.40 | 26.91 | 1.56% |

Setup includes device discovery and known-answer checks. Profiles include
packing, submission, transfer, readback and host validation. All timings
measure elapsed wall time. Even eliminating both stages would have saved
less than 5% of generation in each of these runs. The first nine-grid
calculation took 51–84 ms and saving took 28–31 ms, separately from
generation. They exclude color scaling, rendering and UI latency.

Within initialization, magnetic grid preparation took 6.31–10.44 s, the
two neutral states took 4.42–8.83 s combined, and IRI took 3.60–5.96 s.
The nominal progress percentage in the UI measures simulated time through
the stepping loop. It cannot predict the wall time left at 95% when the
geographic plan starts.

### One simulated hour

The app completed 480 steps and 60 potential updates in 151.35 s of
generation time. The 480 field solves needed no timestep retries in this case.
CubeCL on the Radeon produced the profiles. The app still sampled only once.

| Work | Seconds | Share of generation |
| --- | ---: | ---: |
| Initialization including IRI | 8.43 | 5.6% |
| [Field-line passes](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/field.rs#L155) | 123.55 | **81.6%** |
| Potential and drift updates | 7.71 | 5.1% |
| Cross-field advection | 4.42 | 2.9% |
| Other step work including atmospheric refreshes | 3.52 | 2.3% |
| Geographic plan | 3.20 | 2.1% |
| GPU setup and profiles | 0.47 | 0.31% |

The [step loop](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/mod.rs#L470) took 139.20 s
in total. The four stepping rows above are components of that time.
The table omits minor overhead and rounds each row independently.

I sampled the process for 14 seconds early in the stepping loop at a
requested interval of 7 ms. Of 4,171 sampled stacks inside
[`Column::transprt`](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/column.rs#L1375),
1,128 included `Column::update`, including 503 in ion-pair calculations.
Another 539 included the forward equation sweep. These are inclusive stack
counts. Inlining and sampling overhead limit attribution. They help choose
prototypes but cannot predict a kernel speedup.

The full grid, twelve-hour option, other platforms and forced native driver
failures were outside these timing runs. For context, the standalone project's
archived full-grid storm case in `benchmarks/acceleration/cpu-full.csv` took
149 steps and 212 field solves over 900 simulated seconds. Its 63 retries
illustrate why a fast path must preserve timestep decisions even though this
app run had no retries.

### Would the unused vertical reduction help?

On a fresh model I requested profiles first and then called
`batch.products(&plan, [102], Quadrature::Trapezoidal, (180., 700.))`
five times in the **same batch**, checking the actual backend. I also
ran `plan.profiles` on the CPU against the same model and plan. I repeated
this experiment with CubeCL initialization forced to fail via
`CUBECL_WGPU_MAX_TASKS=0`, then separately on Intel with reference
initialization. A no-match adapter filter also completed via CPU.

| Actual backend and initialization | First GPU profiles | CPU profiles on same plan | Median additional GPU products | Max TEC difference | Max hmF2 difference |
| --- | ---: | ---: | ---: | ---: | ---: |
| Radeon CubeCL, IRI | 983 ms | 206 ms | 85 ms | 0.0000258 TECU | 5.63 m |
| Radeon direct wgpu, IRI | 364 ms | 37 ms | 12 ms | 0.0000258 TECU | 5.63 m |
| Intel CubeCL, reference | 418 ms | 21 ms | 11 ms | 0.0000073 TECU | 2.56 m |

The GPU profile call includes first-use table preparation and upload.
CPU profiles ran later and device opening is excluded. CPU sampling was
faster in these one-shot comparisons. Other devices and repeated requests
may have different costs. The app's GPU-first policy is unchanged.

Each comparison had 1,070,803 covered samples and 19,452 gaps. The GPU
and CPU profile masks agreed everywhere. The largest relative density
difference was 3.02 × 10⁻⁷. TEC and F2 comparisons above use the GPU
reduction versus CPU calculations from the GPU-returned profile values
that go into the snapshot. Presence agreed for all 10,585 columns,
with 10,361 TEC values and 10,391 resolved peaks. The largest relative
NmF2 difference was 2.43 × 10⁻⁷. These measurements apply only to the
tested states. Coupled physics needs independent validation.

In the CSV, IRI, grid, neutral states and population seeding are parts
of initialization. Field passes, retry checks, potential and drift, and
advection are parts of stepping. Packing, worker time and host validation
are parts of profile production. The worker interval includes any shader
compilation and synchronization. Total generation also includes cleanup
and conversion. Rows marked “products test” include additional comparisons
in their totals and are excluded from the default timing table.

## Development priorities

1. **Nowcasts — reduce repeated coordinate work.** The current geographic
   plan groups queries by height, but the [Apex kernel](https://github.com/jweisbaum/sami3_rust/blob/main/src/apex_kernel.rs#L126)
   still evaluates an angular basis for each position and height. Test
   computing the 81 angular terms once per site and the altitude coefficients
   once per height. Keep a double-precision CPU baseline. A GPU experiment
   could batch the three dot products or propose candidate cells. Recheck
   near-edge cases on the CPU and require identical coverage, including the
   ±180° seam, poles, rim, exact vertices and corotating coordinates. Time
   the complete plan, including any CPU verification. Separately profile
   [initial grid transforms](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/grid.rs#L111)
   and neutral atmosphere evaluation. They influence the subsequent physics,
   so they need stronger validation than output-only interpolation.
2. **Longer runs — prototype a field-line kernel in SAMI3.** Start with
   read-only comparisons of [ion-pair collision sums](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/physics.rs#L184)
   and [photoionization](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/physics.rs#L79)
   on independent cells. Benchmark a batch of complete field lines. Keep
   intermediate data on the device across related calculations. The
   [equation sweeps](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/sweeps.rs#L27) have ordered
   forward and backward dependencies along a line, so parallelize across
   lines and independent species. A standalone advection port could save
   at most 2.9% in the measured hour even with zero transfer cost.
3. **GPU availability — probe features individually.** Validate geographic
   gathering independently of sector smoothing and vertical reduction.
   Try remaining eligible adapters on a backend-specific failure, with a
   bounded total wait. Keep the CubeCL → direct wgpu → CPU order. Report
   the adapter and fallback reason alongside the actual backend. Test a
   broken sector shader, a failed first adapter and a missing device.
4. **Small, lower-risk improvements.** Overlap device setup with CPU work
   when a run is likely to reach output. Benchmark across repeated runs
   because [CubeCL already reuses healthy registrations](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/cube.rs#L27).
   For a future multi-product API, gather once and return both profiles and
   reductions from the same values. Consider writing validated data directly
   into altitude-major buffers to avoid rebuilding and transposing profiles.
   Retain an interpolation plan only if its [mapping key](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/products.rs#L209),
   sites, heights and method still match. The [magnetic epoch](https://github.com/jweisbaum/sami3_rust/blob/main/src/igrf14.rs#L50)
   normally changes with every regeneration.

**Acceptance criteria for coupled physics.** Preserve the current double-precision
CPU solution as the reference. The output kernels' single precision has only
been evaluated here for read-only sampling. Compare all seven ion populations,
temperatures, velocities, conductances, potential, accepted timesteps, retry
counts, density floors, coverage and derived observables on quiet and storm
cases. Include both grids, both initializations and hour-scale runs. Define
scientific tolerances before enabling a new path. Preserve the last committed
host state so a failed or rejected GPU step can be replayed on the CPU without
partially advancing time. Count transfers, synchronization, validation and
replays in end-to-end benchmarks.
