# 3D raytracing benchmark and speed plan

This is the original baseline. See the [follow-up measurements](sky-speedups.md)
for the changes to grazing rays, J, ensemble reuse, transfers, E and O.

On this Intel Mac, the 14 forward surveys took **120.5 seconds with paths and 58.4 seconds without paths** in the warm passes. O and E accounted for 41.4 seconds of the plotted time. **J needs separate attention** because a map repeats an expensive receiver search for every cell. For ensembles, G, H and most A launches repeated scalar C work on this WAM-IPE snapshot.

## What was measured

The [driver](../examples/sky_bench.rs) called the same raytracing engine as the app with a 3D volume, one hop, 14 MHz, a transmitter at 38° N, 92° W and default numerical settings. For each forward solver it launched 360 azimuths (0° through 359°) × 91 elevations (0° through 90°), including 360 vertical samples. This gives 32,760 directions per solver. D, I and K–P propagate both ordinary and extraordinary modes here. E adds four neighboring launches per central ray for spreading. F and J require receivers and have no forward-survey API.

The input was NOAA WAM-IPE IPE10, `wrs.t12z.ipe10.20261222_213000.nc` (2026-12-22 21:30 UTC, SHA-256 `316be6886ed0714e6a9763ada53ed871a2d44019d8c8c3c930eb690d60e67b15`). The driver summed the seven ion densities on their native 91 × 90 horizontal grid and 58 height knots, added the app's two vacuum knots, and used WMM2025. The reference uses direct WMM evaluation. GPU magnetic methods use the engine's 5° field table with 11 heights. This does not change the electron density grid.

The clock includes solver calls, lazy device and scene setup, dispatch, readback and path assembly. It excludes loading the NetCDF, preparing the shared volume, depositing or scoring map cells, and UI rendering. The machine had a Core i9-9980HK, Radeon Pro 5500M 8 GB and integrated Intel graphics. Runs used the Cargo development profile with optimized dependencies, an optimized benchmark driver and four Rayon threads unless noted. These are **exploratory wall times**. Compilation, tests and other benchmarks overlapped, CPU speed limits varied, and pipeline caches differed. Recheck on an idle machine before treating ratios as speedups.

## Forward results

The [first plotted sweep](sky-bench/full-sky.csv) and the [two repeated plotted sweeps](sky-bench/plotted-repeat.csv) each include 458,640 launch directions across the 14 methods, 720,718 accepted GPU legs, 48 range or work limits and two unresolved legs. Limits with a valid partial leg count as accepted. There were 4,467 CubeCL dispatches, zero recorded backend failures and zero CPU ray legs. The new A, B, H and L–P kernels use native WGSL on the device and queue acquired through CubeCL. Direct wgpu can run the same shaders when CubeCL is unavailable. CPU work includes preparing inputs, collecting results, antenna and ground calculations and mode management.

The table uses the second pass of each repeated run. The last three columns describe the plotted pass.

| Method | With paths (s) | Compact (s) | Ground hits | Substituted by C | GPU dispatches |
|---|---:|---:|---:|---:|---:|
| A · Quasi-parabolic | 3.40 | 1.29 | 7,041 | 29,536 | 152 |
| B · Piecewise linear | 3.53 | 1.34 | 7,034 | 1,022 | 187 |
| C · Scalar Hamiltonian | 3.10 | 1.32 | 7,025 | 0 | 171 |
| D · Appleton–Hartree | 7.30 | 3.08 | 14,022 | 0 | 294 |
| E · Ray tubes | 15.73 | 10.40 | 7,024 | 0 | 876 |
| G · Spherical Snell | 3.20 | 1.75 | 7,025 | 32,760 | 171 |
| H · Adiabatic | 3.32 | 2.02 | 7,025 | 32,760 | 179 |
| I · Polarized branches | 7.28 | 4.08 | 14,022 | 0 | 294 |
| K · PHaRLAP-like | 6.75 | 3.77 | 14,023 | 0 | 278 |
| L · AU-Ray | 11.07 | 5.40 | 14,042 | 0 | 365 |
| M · IONORT | 9.10 | 4.56 | 14,033 | 0 | 394 |
| N · IonoTrace | 10.30 | 4.42 | 14,027 | 0 | 404 |
| O · AutoNVIS | 25.64 | 10.43 | 14,088 | 0 | 444 |
| P · PyRayHF | 10.77 | 4.51 | 14,087 | 0 | 258 |

The substitution count matters. G uses C for a horizontally varying 3D field by design. A, B and H can reject their approximation and start the whole leg again with C on the GPU. H encountered a mixed-layer profile here. The H timing includes testing its applicability and then tracing C. It cannot establish the performance of H on a smooth single layer. Tests exercise native H separately.

## Receivers

The [receiver measurements](sky-bench/receivers.csv) used short paths to points on a 2,000 km ring. The search chose the launch angles. Receiver counts, paths and accepted diffraction pairs are separate from forward launch counts. The initial search increment was 5° except in the 360-target F run, where it was 1°.

- **F, stationary paths.** The 360-receiver run took 44.01 s, found 103 paths and recorded 12,617 GPU legs. At 36 receivers the GPU-assisted search took 3.84 s with 11 paths, and the CPU search took 5.15 s with 9. Check the differing roots before drawing conclusions about speed.
- **J, Airy diffraction.** Four receivers at the cardinal bearings took 514.68 s using three Rayon threads. Individual times in north, east, south, west order were 22.68, 37.87, 254.79 and 199.34 seconds. No qualifying pairs were reported for these four receivers. J recorded 235 CubeCL dispatches, 4,141 GPU legs, 10,925 CPU legs and no backend failures. The 100 km diffraction width is the same for all four receivers. The host refines candidate paths with a miss threshold of at most 0.2 m. A three-second process sample during the larger run showed receiver fitting, native density interpolation and coordinate conversions on the CPU. The separate 36-target trials were stopped after 30 minutes with GPU assistance and over 15 minutes on CPU. These are lower bounds, so the CSV includes only completed runs.

## Accuracy and limitations

The smaller paired survey used 36 bearings at 10° spacing and 19 elevations at 5° spacing, inclusive of the horizon and zenith. [CPU measurements](sky-bench/coarse-cpu.csv), [three GPU passes](sky-bench/coarse-gpu.csv) and [matched ground hits](sky-bench/accuracy.csv) are available. The comparison pairs launch azimuth, elevation and mode from CPU pass 1 and GPU pass 2. It reports great-circle error and absolute group-path error in km. A lost or added hit is relative to that CPU run. Neither implementation is an observational reference.

- Median endpoint differences by method ranged from 0.002 to 0.512 km. The largest 95th percentile was 8.63 km. Worst cases were much larger. At 290° azimuth, 5° elevation, C and its substitutes differed by 1,075 km. At 280° azimuth, 0° elevation, D and I differed by 13,052 km for the ordinary mode. E differed by 12,981 km.
- The default CPU run itself was sensitive. At 280°/0°, tightening C's tolerance and step cap changed group range from 7,100 km to 35,162 km. At 290°/5°, the tighter CPU result stayed near 1,853 km, far from the GPU result near 3,029 km. Numerical work should start with these two cases. See the [CPU tolerance checks](sky-bench/sensitivity.csv) for applied tolerances and step caps.
- D, I, M, N and O each had one extra GPU arrival, L had two, and P had two missing and one extra. Both missing P returns became escapes with tighter CPU settings. K and L had 11 and two numerical stops on CPU respectively. Matching counts alone cannot establish trajectory or loss accuracy.
- Per-ray numerical retries stay on the device. An exhausted ray produces a numerical stop. The fallback order for unavailable or failed compute backends is CubeCL, direct wgpu, then CPU. Custom media outside the device contract, including explicit collision profiles, can still require CPU tracing. The benchmarks use Trayzers-compatible empirical absorption. A separate smoke test excluded all hardware adapters by name. Each new solver tried both routes and completed using the CPU.
- Restricting the adapter choice to Intel exercised direct wgpu after CubeCL was excluded. This exposed a radial H endpoint 214 m above the sphere. Normalizing the rotated direction before scaling by radius fixed it. The new horizon regression passed on both GPUs. A follow-up plotted WAM-IPE sweep of H matched all counts above and took 3.16 s on its second pass. In the synthetic Chapman smoke test, A at exactly 0° reached a work or range limit on both the CPU and the Intel GPU.

## Stored paths and repeated runs

The [initial compact trial](sky-bench/compact.csv) recorded 1,850 dispatches, compared with 4,467 for plotted paths. Its 223.59 s sum includes substantial startup and concurrent hardware test activity. [Repeated compact trials](sky-bench/compact-repeat.csv) took 58.36 s summed over the second pass. Aggregate ground, escape, limit and numerical counts matched the original plotted survey for every method. Both compact passes reported E at 49° azimuth and 3° elevation and L at 241° azimuth and 21° elevation as unresolved. Compact output discards exit legs, so the step and substitution columns cover retained returns only there.

The first plotted sweep totaled 159.0 s. The two repeated plotted sweeps totaled 120.39 and 120.49 s. The compact runs have a larger batch capacity and perform less readback. These totals combine both effects, and startup cost and machine load also varied between runs. The timings are sums of individual solver calls, so they do not measure concurrent ensemble latency.

The [3D map](../src/raytraces/map/engine.rs) uses intermediate coordinates to classify bowed paths before discarding coordinates during receiver refinement. A faster compact map would have to compute and preserve those deviations during integration. Merely disabling paths changes the information available to the map.

## Plan in priority order

1. **Make comparisons repeatable and protect grazing paths.** Re-run warm and cold trials in isolation, log the selected adapter and driver, split out shader setup, upload, compute, readback, and path assembly. Save regression cases around 0°–5°, shallow turns near 100 km and the return/escape boundary. Compare against progressively tighter double-precision references. Test local step refinement and radial event bracketing on the GPU. Track missing and extra returns, mode history, endpoint and group errors, numerical stops, and full trajectories separately. Keep CPU replay out of production tracing.
2. **Batch J receiver searches.** The [map loop](../src/raytraces/map/engine.rs) builds chunks of 128 targets but invokes `diffraction_arc` for each J target. Add a batch entry point in [search.rs](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/search.rs), share the pilot fan and root brackets along a bearing, and batch neighboring rays across receivers. Keep high-precision verification of both roots and Airy pairing. Measure discovery, correction and fold refinement separately. Test empty cells, fold boundaries and multiple ranges per bearing against the single-target API.
3. **Share identical scalar flights across an ensemble.** This case requested 96,078 C substitutions in addition to the explicit C survey. Reuse results by immutable scene, station, exact launch state, geometry, mode, step and tolerance, limits and requested path detail. Preserve each method's substitution flag, losses and history. Reuse D and I first legs only where their equations and initial states match. Keep polarization and later branching separate.
4. **Reduce transfers and tail dispatches.** In [device.rs](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/engine/device.rs), queue both modes together where independent, compact long-flight checkpoints across chunks and keep buffers allocated between waves. In the [runtime](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/gpu/direct.rs), retain immutable scene handles and an upload cache with exact invalidation. Avoid repeated full-scene comparisons and synchronous readbacks. Pipeline creation and the first magnetic table build need separate cold-start measurements. Preserve ordering, cancellation and memory bounds.
5. **Focus kernel work on E and O.** For E, store plotted points only for the center. Run the four neighbors compactly, and evaluate skipping unnecessary neighbors for escaping centers. Preserve the shrinking probe and spreading logic. For O, test analytic index derivatives against the existing 1 km stencil, retaining the stencil near cutoff and nonsmooth cells. Compare step counts and timing for L–P with a shared cached WMM table. Measure final results with plotting both enabled and disabled.
6. **Verify end-to-end improvements.** Target a 2× reduction in median warm ensemble wall time and at least 5× for a multi-range J map as engineering goals. Require repeated passes and report p95 latency, peak memory and accuracy deltas. Repeat for WAM-IPE, IRI and SAMI3, multiple hop counts, both GPU routes and a CPU-only setup. Include complete map and slice runs before making an application-level speed claim.

## Reproduction

Set `WAM` to a local IPE10 file and `EPOCH` to its UTC validity time. Omitting both selects a synthetic Chapman layer for a smoke test. The exact snapshot is external to this repository.

```sh
export WAM=/path/to/wrs.t12z.ipe10.20261222_213000.nc
export EPOCH=2026-12-22T21:30:00Z
export RAYON_NUM_THREADS=4
cargo build --release --locked --example sky_bench
bench=target/release/examples/sky_bench
export METHODS=ABCDEGHIKLMNOP
AZ=1 EL=1 PASSES=2 "$bench" > full-sky.csv
AZ=1 EL=1 PASSES=2 PATHS=0 "$bench" > compact.csv
BACKEND=cpu DETAIL=1 PASSES=1 "$bench" > coarse-cpu.csv 2> cpu.log
BACKEND=auto DETAIL=1 PASSES=3 "$bench" > coarse-gpu.csv 2> gpu.log
python3 tools/compare_sky.py cpu.log gpu.log --trial-pass 2 > accuracy.csv
METHODS=F RX_AZ=1 EL=1 PASSES=1 "$bench" > f.csv
RAYON_NUM_THREADS=3 METHODS=J RX_AZ=90 EL=5 DETAIL=1 PASSES=1 "$bench" > j.csv 2> j.log
```

This recipe uses release mode for follow-up comparisons. Keep the build profile fixed across variants. `AZ`, `EL` and `RX_AZ` are increments in degrees, and `BACKEND` accepts `auto`, `cubecl`, `wgpu` and `cpu`. A pass is one complete survey or receiver ring per method. The clock starts after the engine is constructed. The first pass may include shader compilation. Use `PASSES=4` for one initialization pass and three warm observations. J can take several minutes per receiver.
