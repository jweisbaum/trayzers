# 3D solver performance follow-up

The [baseline](sky-bench.md) describes the original sweep, the machine and the exact WAM-IPE input. The follow-up uses the same native WAM-IPE snapshot and WMM epoch for forward surveys. J also has a repeatable synthetic test with known folds. The driver measures solver calls. Screen rendering, map deposition, antenna scoring and background model preparation have separate costs.

## Forward results

The 14 forward methods took **24.23 seconds together and 28.61 seconds independently** on the warm 684-direction survey. Reuse saved 4.38 seconds, or 15.3% of the independent time. This is a 1.18× speedup on this workload. The 2× goal remains open. The comparison isolates ensemble reuse in the current build. It does not measure the combined speedup of all five changes over the original Radeon sweep.

| Configuration | Pass 1 | Pass 2 | Dispatches per pass | Reused legs | Readback per pass |
|---|---:|---:|---:|---:|---:|
| [Independent plots](sky-bench/follow-up/plotted.csv) | 28.88 s | 28.61 s | 392 | 0 | 67.32 MB |
| [Shared plots](sky-bench/follow-up/ensemble.csv) | 23.99 s | 24.23 s | 249 | 4,069 | 47.39 MB |
| [Shared compact map routes](sky-bench/follow-up/maps.csv) | 44.06 s | 40.36 s | 487 | 4,069 | 9.95 MB |

Each pass covered 9,576 launch directions across the methods, with 15,048 accepted legs counting both modes and reused legs. There were 3,228 landings and 11,820 escapes. G and I required no additional GPU submissions. H still checked the applicability of its approximation. E reused 684 centers and ran compact probes for returning centers. Its readback fell from 3.47 MB to 0.22 MB. O required its own magnetic integration in both runs.

**Keep single-pass projection as the default.** Compact mode cut readback by 79% relative to the shared plots, but the extra GPU work pushed the second pass to 40.36 seconds. Set `HF_MAP_COMPACT=1` to try compact projection in the app. The benchmark uses `MAP_ROUTES=1` for the same engine setting.

[Route comparisons](sky-bench/follow-up/routes.csv) matched every landing, mode, group distance, apex, arc and route classification in both passes. The maximum difference in absolute peak displacement was 0.34 metres or less. All six forward passes completed with zero CPU legs, backend failures, numerical stops or range limits.

## Receiver searches

The [J benchmark](sky-bench/follow-up/j.csv) uses ten receivers on a common bearing through a synthetic Chapman layer. One receiver yields no pair and the other nine yield one each. Times below are the mean of the second and third passes with three Rayon threads. The serial run uses the current single-receiver API once per target. The batched run makes one call for all ten.

| Backend | Serial | Batched | Speedup | GPU submissions per pass | GPU readback per pass |
|---|---:|---:|---:|---:|---:|
| Intel wgpu | 1,079 ms | 292 ms | 3.69× | 31 → 4 | 204,160 → 41,008 bytes |
| CPU | 614 ms | 203 ms | 3.03× | 0 | 0 |

[Both roots of each pair](sky-bench/follow-up/j-folds.csv), empty receivers and limit flags matched across all three passes within each backend. Serial and batched searches agreed within 10⁻⁶ degrees in launch angle, 10⁻⁶ km in fold offset and 10⁻⁶ dB in mean power. The two batched backends also found the same pairs. Between backends, the maximum differences were 1.04 × 10⁻⁶ degrees and 1.35 × 10⁻⁶ dB.

Batching reduced GPU work from 1,035 to 216 legs. The host still handled 968 legs per batch for discovery checks, high-precision fitting and pairing. The CPU-only run was faster on this small synthetic example. This experiment does not establish a 5× speedup for a WAM-IPE receiver map.

## Changes

1. The GPU integrates short changes in altitude and brackets final contact with the sphere. Shallow launches get shorter steps on first entry into the E layer until the ray has risen above 106 km. For shallow rays in spatially varying volumes, the double-precision reference solver now caps the local error tolerance at 1e-8. A GPU trajectory is never sent to that solver for a numerical retry.
2. J searches up to 128 receivers per batch. Receivers on the same bearing share a launch fan and common high-precision checks. Each receiver uses its own corrected samples around folds. The two-dimensional Newton search combines probes across receivers on the GPU. The original seed remains eligible if a proposal fails the precision check. The final ray tubes, phase, fold isolation and Airy calculation still use double precision on the CPU.
3. The ensemble cache belongs to a single immutable medium. Keys use the exact launch point and direction, mode, frequency, geometry, step, tolerance, distance limit, backend and requested path information. Only unscored ground and escape legs are cached. No radio scores, terrain masks or polarization decisions are shared. Intermediate coordinates retain the original device bits. Scalar and magnetic caches have separate 128 MiB accounting limits. Cache misses run normally.
4. Single-hop modes share dispatches. The queue merges surviving checkpoints before the next wave. A separate queue collects launches that need to restart at a finer step. On Intel Metal, mixing the two could leave a ray at 300° azimuth and 70° elevation unresolved. Separating them recovered its escape on the GPU. Device uploads use the lifetime of the immutable scene as the cache key. Native WGSL dispatches reuse input, output and readback allocations with exact binding lengths. Separate engines can use the same magnetic table in a frozen ensemble. The optional map path uses the first landing to define the great-circle plane, then selects peak samples on the GPU. It keeps full ordered coordinates for winding, ambiguous thresholds and multi-hop projections.
5. E traces compact neighbors only for returning centers, including the normal bounce and narrowing rules. O differentiates its refractive index analytically on steep, smooth portions of the ray. It retains the centered stencil near turns, cutoffs, strong gradients and the thin lower layer.

### Automatic backend selection

The [16-direction cache test](sky-bench/follow-up/auto-cache.csv) requested automatic selection while restricting adapters to Intel. CubeCL selected the excluded Radeon, so C ran through direct wgpu. Before the fix, the next engine for G repeated all 12 dispatches and read back another 136,416 bytes. After the fix G reused all 16 C trajectories, including the 13 escapes, with no new dispatches. G retained its substitution flags. If the backend changes during an orbit, that flight remains ineligible for reuse.

## Accuracy checks

An [earlier Radeon comparison](sky-bench/follow-up/radeon-accuracy.csv) completed before the reset and before the change to restart scheduling. On the 684-direction grid, C, D and E matched the revised CPU return sets. Median landing differences were 0.20, 0.29 and 0.21 km respectively. The worst were 27.31, 49.68 and 26.56 km. The [original comparison](sky-bench/accuracy.csv) included errors over 1,000 km. Both the device integration and the CPU reference changed, so the reduction cannot be attributed to the GPU alone.

[Intel results against the CPU reference](sky-bench/follow-up/intel-accuracy.csv) also matched every returning launch and mode for C, D and E. A launch with two magnetic modes can produce two arrivals.

| Method | Matched returns | Median landing difference | 95th percentile | Largest landing difference | Largest group difference |
|---|---:|---:|---:|---:|---:|
| C | 146 | 0.20 km | 2.87 km | 28.64 km | 28.77 km |
| D | 292 | 0.29 km | 2.76 km | 49.61 km | 58.21 km |
| E | 146 | 0.20 km | 2.87 km | 27.89 km | 28.02 km |

Two sensitive scalar cases illustrate why the reference matters.

- At 280° azimuth and 0° elevation the original CPU default stopped at 7,100 km of group distance. A tighter integration gave 35,161.83 km. The revised CPU default gives 35,161.66 km and Intel gives 35,164.65 km.
- At 290° azimuth and 5° elevation the original GPU result was about 3,029 km against a tight reference of 1,853.24 km. The revised CPU default gives 1,852.46 km and Intel gives 1,881.23 km.

These are numerical comparisons with a particular model snapshot. Receiver predictions near the boundary between a return and an escape remain sensitive to small changes in angle or density.

## Test conditions

The follow-up used the Intel UHD Graphics 630 via direct wgpu on Metal. The earlier sweep used a Radeon Pro 5500M via CubeCL. A later hardware test coincided with [one Radeon stall and two recovery attempts](radeon-crash.md). WindowServer timed out and macOS restarted. The Intel timing comparisons here use the same adapter for both sides.

The 684-direction grid covers all 36 bearings at 10° intervals and all 19 elevations at 5° intervals, including the horizon and zenith. The transmitter, frequency, time, WMM field, one-hop limit and WAM-IPE density match the original survey. The benchmark timer excludes diagnostic formatting, route measurements and output. The first pass can include device or shader setup. macOS reported a CPU speed limit of 68% at the start of the independent run, 40% at its end, 38% after the shared run and 40% after compact projection. The tests ran sequentially. Compare dispatches, readback bytes and accepted legs alongside these exploratory timings. The earlier 32,760-direction Radeon survey has no same-device repeat after the reset.

## Reproduction

Use the same build profile and adapter across comparisons. The benchmark executable is built with the app's GPU dependencies. Run the following commands from the repository root after setting `WAM` to the baseline snapshot.

```sh
export EPOCH=2026-12-22T21:30:00Z RAYON_NUM_THREADS=4
export WGPU_ADAPTER_NAME=Intel BACKEND=wgpu
cargo build --locked --example sky_bench
bench=target/debug/examples/sky_bench
export METHODS=ABCDEGHIKLMNOP
export PASSES=2 DETAIL=1
"$bench" > plotted.csv 2> plotted.log
ENSEMBLE=1 "$bench" > ensemble.csv 2> ensemble.log
ENSEMBLE=1 MAP_ROUTES=1 "$bench" > maps.csv 2> maps.log
for pass in 1 2
do
    python3 tools/check_sky_regression.py plotted.log --maps ensemble.log --run "$pass"
    python3 tools/check_sky_regression.py plotted.log --maps maps.log --run "$pass"
done
METHODS=CDE PASSES=1 BACKEND=cpu RAYON_NUM_THREADS=3 "$bench" > cpu.csv 2> cpu.log
grep -E '^[CDE],' plotted.log > cde.log
python3 tools/compare_sky.py cpu.log cde.log --trial-pass 2 > accuracy.csv
BACKEND=auto METHODS=CG AZ=90 EL=30 ENSEMBLE=1 PASSES=1 "$bench" > auto.csv
```

For the fold test, omit the WAM file to use the analytic Chapman layer. Use the same receiver list and thread count in both runs.

```sh
unset WAM
export METHODS=J RX_AZ=360 EL=1 PASSES=3 RAYON_NUM_THREADS=3
export RANGES_KM=200,1190,1200,1210,1220,1230,1238.18115646,1250,1260,1270
DETAIL=1 HF_GPU_PROFILE=1 "$bench" > batched.csv 2> batched.log
SERIAL_J=1 DETAIL=1 HF_GPU_PROFILE=1 "$bench" > serial.csv 2> serial.log
python3 tools/check_sky_folds.py serial.log batched.log
```

The adapter selection is local to the benchmark shell. Check the CSV for failed backends or unexpected CPU work before interpreting the numbers. To measure CPU-only J, repeat both fold commands with `BACKEND=cpu`. The fold checker compares both launch directions, the offset from the fold and mean received power. It also checks receiver order, pair counts and search limits. The map checker compares matched landings, group distance, apex, arc, route class and absolute peak deviation. Its grazing check uses the four tightest C reference cases from [sensitivity.csv](sky-bench/sensitivity.csv). A 50 km group-distance threshold catches a switch to a different turn or an extra circuit. It does not guarantee positional accuracy for a receiver.

Each ensemble pass starts with an empty flight cache. The `reused` column counts legs served from that cache, including substituted legs. The `cubecl` and `wgpu` columns count actual submissions. The `readback_bytes` column counts returned device rows, including intermediate checkpoints. `HOPS`, `STEP_KM` and `TOL` control the integration settings. The comparison scripts use one-hop logs.

`DETAIL=1` adds launch, arrival, history, apex, sample count and route diagnostics. Enable `HF_GPU_PROFILE=1` separately for adapter metadata and host stage durations in nanoseconds. Scene packing includes magnetic field generation. Discovery and correction timings include their GPU work. The blocking device read includes execution and synchronization. These nested times cannot be added to obtain a total. Metal on this Mac supplied the adapter name and an empty driver version.
