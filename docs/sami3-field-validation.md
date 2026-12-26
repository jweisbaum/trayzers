# SAMI3 field-line GPU validation

22 December 2026 · Trayzers

> This report covers the original two-stage field solver. See the
> [24 December measurements](sami3-field-pipeline.md) for the updated
> pipeline with one readback per batch.

[Trayzers](../src/ionomodel/sami3.rs) now uses
[`Accelerator::step`](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/mod.rs)
throughout the simulation. The [kernels](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/kernels.rs)
evaluate ion-pair collision and momentum sums, daytime ionization spectra,
chemical production and loss, and the ordered parallel velocity and density
equations. The [host](https://github.com/jweisbaum/sami3_rust/blob/main/src/sami3/acceleration/fields.rs)
keeps up to three batches of complete field lines in progress. Each holds at
most 16,384 cells. The CPU prepares temperature-dependent rates, advances
temperatures, computes potential and transport and enforces timestep limits.

## What the checks cover

The host checks the inputs and returned physical values for invalid numbers.
For the first and last line of each batch, it also recomputes the field
solution in double precision from the same incoming state. The per-value
allowance is 0.02% of the CPU magnitude plus 1e-8 cm⁻³ for ion density,
0.25 cm/s for velocity or 0.002 K for temperature. These controls detect
faults on an individual step. Differences from a separate all-CPU trajectory
can accumulate.

The model commits only after all batches, Courant retries and transport
succeed. A failed step starts over from the accepted host state. Tests
injected a device loss and a finite but incorrect all-zero result. Both
replays matched the CPU plasma, potential and clock exactly. A separate
hardware test forced a shorter step, compared all seven species against
the CPU result and verified that both GPU backends performed the retry.

## Paired measurements

I compared independent runs starting from identical SAMI3 reference profiles
on the native magnetic mesh with four CPU workers, EUVAC and an AMD Radeon
Pro 5500M using Metal. The reduced grid has 110,592 cells. The full grid has
3,618,816 cells. Each run advanced to the same simulated time. The error
column divides the L2 norm of the final electron density difference by the
L2 norm of the CPU reference density.

| Case | Backend | Accepted GPU steps | CPU stepping | Mixed stepping | Relative L2 error |
| --- | --- | ---: | ---: | ---: | ---: |
| Reduced, quiet hour | CubeCL | 480 | 248.44 s | 392.88 s | 2.48e-6 |
| Reduced, disturbed minute | Direct wgpu | 8 | 5.81 s | 11.54 s | 1.86e-7 |
| Full, first 8 seconds | CubeCL | 1 | 14.96 s | 23.33 s | 7.14e-8 |

These timings include packing, transfers, validation, retries and the
remaining CPU timestep work. Initialization, device setup and geographic
sampling are excluded. The Mac was CPU-throttled and running other builds
and tests. **The mixed path was slower in all three comparisons.** Run the
standalone comparison on the intended machine before estimating runtime.

The hour used identical step durations and solve counts. Across the first
step and each simulated minute, the largest pointwise relative difference
in total electron density was 0.0312%. For an individual ion the largest
difference was 0.442%, normalized by the larger of its CPU density and
1e-4 cm⁻³. The tests compare two numerical solutions. They do not establish
agreement with measured ionospheric conditions or an error bound for
twelve-hour runs.

## Repeat the checks

The app's hardware test uses the default IRI initial density. On
this Mac the first command used CubeCL for all eight steps and sampling.
The second forced direct wgpu for both. The third exercised CPU generation,
persistence and reopening with no matching adapter.

```sh
cargo test --locked --no-default-features nowcast_uses_gpu -- --ignored --nocapture
CUBECL_WGPU_MAX_TASKS=0 cargo test --locked nowcast_uses_gpu -- --ignored --nocapture
WGPU_ADAPTER_NAME=Az_No_Device_0023 cargo test --locked run_restore_refresh_and_remove -- --nocapture
```

From the standalone `sami-rust` checkout, run the numerical tests and
repeat the comparisons with the following commands. The last command
keeps two full model states in memory and needs several GiB of RAM.

```sh
cargo test --locked --features gpu --lib field_replay_on_device_failure
cargo test --locked --features gpu --lib gpu_field_steps -- --ignored --nocapture
cargo run --release --locked --features gpu --example sami3_fields -- cubecl 3600 quiet
cargo run --release --locked --features gpu --example sami3_fields -- wgpu 60 storm
cargo run --release --locked --features gpu --example sami3_fields -- cubecl 8 quiet full
```
