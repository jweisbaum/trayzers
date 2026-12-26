# SAMI3 nowcast performance

24 December 2026 · Trayzers

**Median GPU nowcast time fell from 4.59 s to 2.61 s** on a MacBookPro16,1
with a Radeon Pro 5500M. Force CPU was fastest for this reduced grid at
1.40 s. The app's Auto setting continues to try CubeCL, direct wgpu and CPU
in that order.

## What changed

The [host](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/fields.rs) prepares
the field terms that depend only on the incoming state. These include
pressure, neutral collisions, nightglow and temperature-dependent reaction
rates. It splits the force into high and low parts to retain small residuals
when the ion momentum term nearly cancels it.

The [source kernel](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/kernels.rs)
adds ion-pair, chemical and daylight terms. It writes the velocity and
density equations in altitude-major order so adjacent lanes can sweep
adjacent ions and field lines. Both GPU backends run the ordered sweeps
directly from this buffer. The CPU reads seven velocities, seven densities
and five daylight rates per cell. Those rates let the CPU keep the
temperature equations in double precision.

The [worker](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/dispatch.rs)
submits the copy before reusing the solver buffers. A separate thread
waits for the readback. Up to three tiles of at most 16,384 cells each can
be in progress. The worker reuses constants while the inputs match and
refreshes them on changes such as a shorter timestep. Each tile still has
two control lines evaluated on the CPU. The accepted plasma and clock stay
unchanged until all checks and transport complete.

| Field transfers for eight solves | Before | After |
| --- | ---: | ---: |
| Readbacks | 112 | 56 |
| Upload per cell | 97 floats | 92 floats |
| Readback per cell | 61 floats | 19 floats |
| Total readback | 205.88 MiB | 64.13 MiB |
| Total upload and readback | 533.25 MiB | 374.63 MiB |

These are logical array sizes for 110,592 cells and seven tiles per solve.
They exclude small constants, driver overhead and geographic sampling.

The [app](../src/ionomodel/sami3.rs) can keep one healthy worker for
sampling and later runs under the same compute setting. It releases the
solver workspaces, plasma and sampling tables between runs. Sampling can
retry device selection independently after a failed field calculation.
The [Apex basis](https://github.com/jweisbaum/sami3_rust/blob/main/src/apex_basis.rs) now uses fixed
degree-eight loops for initialization and geographic planning on both paths.

## End-to-end timing

The test used the default 60-second IRI-initialized nowcast ending at
2026-12-21 16:00 UTC, the 64 × 24 × 72 solver grid, 16 CPU workers and
73 × 145 × 103 output samples. Every run accepted seven eight-second
steps and one four-second step. The timer covered `generate_on` through
the in-memory snapshot, excluding app launch, file saving and rendering.
The steps column includes device startup. Stage medians are independent.

| Path | IRI | Other initialization | Steps | Geographic plan | Profiles | Total |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Original CubeCL | 0.269 | 1.012 | 2.447 | 0.641 | 0.216 | 4.589 |
| Updated CubeCL | 0.259 | 0.551 | 1.401 | 0.167 | 0.223 | 2.607 |
| Original CPU | 0.272 | 1.022 | 0.462 | 0.615 | 0.014 | 2.389 |
| Updated CPU | 0.261 | 0.581 | 0.392 | 0.142 | 0.012 | 1.397 |

Medians are in seconds across three fresh processes per version. Each
process ran Force GPU first and Force CPU second. [Individual timings](sami3-nowcast-timings.csv)
include run order and the CPU speed limit at process start, which ranged
from 56% to 100%. The instrumented builds used optimization level 3 with
the project's cached development dependencies. These results are local
estimates. They include both the GPU pipeline and the Apex changes.

## Numerical checks

* The two CPU density volumes matched byte for byte. The fixed-size Apex
  basis and dot products matched the original routines bit for bit in
  23,170 cases, including derivative calculations.
* On the reduced grid, all 1,090,255 samples agreed on coverage, including 1,070,803 finite
  densities. CubeCL and direct wgpu produced identical output bytes. The
  largest relative difference against the CPU was 0.000079%. The relative
  L2 difference was 0.000014%. Repeating the same snapshot on the warm
  worker also reproduced that build's first GPU result.
* The complete 60-second IRI nowcast also ran on the full 304 × 124 × 96
  solver grid. CubeCL and CPU each took eight steps and agreed on coverage
  for all 1,090,255 geographic samples. Among 1,087,529 finite densities,
  the maximum relative difference was 0.0000693% and the relative L2
  difference was 0.0000128%. This comparison ran during a release build
  with changing CPU limits and is excluded from the timing table.
* A full 304 × 124 × 96 reference initialization completed one eight-second
  CubeCL step. A separate reduced-grid run at Kp 6 and Ap 55 with corotation
  enabled completed 12 steps across a potential update. CPU and GPU agreed
  on accepted step durations, field solve counts and potential updates.
  Both comparisons stayed within the solver hardware test's scaled error
  threshold of 0.001. These checks cover short trajectories only.
* The solver tests exercise a shortened timestep on both GPU backends,
  replay after device loss and finite corruption, and the dispatch sizes
  and constant refresh required by the new layout.

To repeat the checks, run the following commands at the project root.
The GPU test generates two nowcasts six hours apart, then compares the
second against a fresh CPU run. The second command forces the direct
wgpu path by disabling CubeCL startup.

```sh
cargo test --locked nowcast_uses_gpu -- --ignored --nocapture --test-threads=1
CUBECL_WGPU_MAX_TASKS=0 cargo test --locked nowcast_uses_gpu -- --ignored --nocapture --test-threads=1
cargo test --manifest-path ../sami3_rust/Cargo.toml --features gpu --lib
cargo test --manifest-path ../sami3_rust/Cargo.toml --features gpu --lib gpu_field_steps -- --ignored --nocapture
```
