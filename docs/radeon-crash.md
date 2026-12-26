# Radeon Pro 5500M freeze on December 22, 2026

The Radeon stopped completing memory and display work while a raytracer test was waiting for a Metal result. macOS tried to recover the GPU twice. WindowServer stopped responding and the watchdog panicked the Mac after 120 seconds. **The two GPU reset reports describe one continuous freeze.**

The machine was a MacBookPro16,1 running macOS 15.6.1 build 24G90. A seven-day search of retained kernel logs found matching GPU progress and restart events only during this incident. Log retention limits that comparison. The evidence identifies how the Mac went down, but it does not establish which operation first put the GPU into that state.

## What happened

All times are Eastern Standard Time on December 22. The kernel and WindowServer entries come from the macOS unified log.

| Time | Evidence |
| --- | --- |
| 23:34:14.458 | WindowServer began reporting Core Animation synchronization timeouts. |
| 23:34:17.679 | IOAccelerator reported timeouts on channels 8, 12, 18, 30 and 34 and the display pipe. |
| 23:34:19.951 | After checking compute channel 8, the AMD driver logged `channel 8 is not hung, keep running`. It skipped that channel's restart. |
| 23:34:24.556 | The AMD driver flagged `SDMA0_PAGE` (channel 12) as hung. Its first pending command belonged to WindowServer. The first reset report was recorded at 23:34:34. |
| 23:35:08–23:35:10 | The first recovery attempt ended after another submission timeout. The driver then flagged `VMPT` (channel 18) as hung. The second reset report followed at 23:35:36. |
| 23:36:43 | The panic report recorded a WindowServer watchdog timeout after 120 seconds without a successful check-in. The report uses UTC, December 23 at 04:36:43. |

Both `.gpuRestart` files show the same Metal compute submission from `finaltests` (PID 39782, kernel `kernel_7d25f01e`). Channel 8 stayed at completed stamp `0xd2cb` with `0xd2cc` pending. Channel 18 stayed at `0x572ebe` with `0x572ebf` pending. In the first report, copy channel 30 waited for both, and graphics channel 34 waited for channel 18. That dependency explains how a memory stall could block graphics independently of the compute queue.

## What the test was doing

I rebuilt the pre-crash test executable offline. Its Mach-O UUID matched both WindowServer stack samples (`81125290-D24D-36F4-86EC-B9D8A4BC8367`). I did not run the rebuilt test. The samples at 23:34:47 and 23:35:27 show the same wait in [the route comparison test](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/gpu/verify.rs).

The return address in that test was `0x1001cdcf4` after removing the load slide. This is the first of the paired survey calls, `full.survey`, which uses the ordinary path for 24 launch directions. The thread reached `Engine::integrate`, [CubeCL dispatch](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/gpu/cube.rs) and `Client::read_one`. It was waiting for the result. The test also exercises a reduced map path and direct wgpu, but the samples point to neither of those calls. The samples don't identify the exact method, hop or ray.

## What the reports can tell us

- Several engines failed to accept command queue pointer updates, even when the driver retried. The driver also reported failures controlling GFXOFF, a [GPU power-saving feature](https://docs.kernel.org/gpu/amdgpu/thermal.html). The second report shows a failed power-limit request. These errors were observed during the stall and recovery. Their timing cannot establish that a power transition triggered it.
- Both reports show idle compute and shader units at capture time and zero recorded VM protection faults. The [trace kernel](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/gpu/trace.rs) limits each dispatch to 4,096 attempts and 2,048 accepted steps per ray. There is no direct evidence of an infinite shader loop or an illegal memory access. A workload that triggers a driver or firmware fault remains possible.
- At 23:34:08, `pmset` reported a CPU speed limit of 20%. This tells us little about GPU temperature. The records cannot distinguish a thermal or hardware problem from a driver or firmware bug.

## Running on Intel

From the project root, use this for a single launch of the existing debug build.

```sh
WGPU_ADAPTER_NAME=Intel HF_GPU_PROFILE=1 ./target/debug/Trayzers
```

Look for `Intel UHD Graphics 630` on the raytracer's adapter line when computation starts. This is the filter used for the [Intel follow-up](sky-speedups.md#automatic-backend-selection). CubeCL may initially open its default adapter, then reject it before dispatch. To request Intel at CubeCL setup as well, add `CUBECL_WGPU_DEFAULT_DEVICE='IntegratedGpu(0)'` to that command. These settings govern compute selection in this project. macOS still chooses the display GPU.

Switching from CubeCL to direct wgpu alone can still use Radeon through Metal. Automatic fallback needs control to return from the backend, which did not happen during this incident. If similar freezes occur in unrelated applications, [Apple's restart troubleshooting](https://support.apple.com/en-us/102382) and [Apple Diagnostics](https://support.apple.com/en-us/102550) are useful next checks.
