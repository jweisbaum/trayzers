# Port status

The native Rust SAMI3 3.22 solver couples all longitudes on the reference
grid or smaller grids. The crate also provides reduced-grid SAMI2 1.00.
Use [README.md](README.md) for commands, inputs and data layout.

## SAMI3 coverage

| Function | Rust under `src/` | Original components |
| --- | --- | --- |
| Magnetic grid and finite volumes | `sami3/{mesh,grid,magnetic}.rs`, `apex.rs`, `igrf14.rs` | GRID3, DA_GRID, APXQ2G, APXG2Q, COFRM, FELDG |
| Atmosphere and winds | `sami3/{msis,hwm14}.rs`, `hwm93.rs` | NRLMSIS 2.1, GTD8D, SAMI NO closure, GWS5, HWM14 and DWM07 |
| Plasma, photoionization and conductance | `sami3/{field,column,physics,sweeps}.rs`, `sami3_photo.rs` | ZENITH, TRANSPRT, UPDATE, chemistry, heating, solvers, SMOOTHZ, EUVAC/FISM, Chapman and nightglow |
| Auroral ionization | `sami3/hardy.rs` | HARDY_SAMI3, EAVEKP, ELEKP |
| Global dynamo | `sami3/potential.rs`, `elliptic.rs` | POTPPHI, Hall iteration, Madala SEVP |
| High-latitude electric field | `sami3/{weimer,history,omni,potential}.rs` | WEIMER_OMNI, radial GEOPACK-08 tilt, W05sc, Volland–Stern and corotation potential |
| Cross-field transport | `sami3/transport.rs` | VEXB_PHI, EXB, COURANT, periodic longitude and polar boundary |
| Stepping and state | `sami3/{mod,history,restart,sample}.rs`, `fism.rs` | Coupled update, initialization, daily spectra, restart and electron-density output |
| Diagnostics | `sami3/diagnostics.rs` | CURRENT_JP_JPHI, conductivities and line integrals, collisions, chemistry, loss, winds, drift, forces |
| Profiles and mapping | `sami3/{sample,products,sector}.rs`, `sami3/sector/search.rs` | INTERP-3D-MAPG, INTERP-3D-DENE_NG, TEC_NMF2_HMF2-3DG and fixed geographic verticals |
| Optional output acceleration | `sami3/acceleration/` | Rust extension for geographic gathers, vertical products and sector smoothing |

[CPU and GPU implementation notes](ACCELERATION.md) describe factor and
retry reuse, measured performance, hardware checks and precision. GPU
products are opt-in. IGRF-14, the coupled equations, adaptive decisions
and the v3 checkpoint remain on the native double-precision path.

The [configuration guide](CONFIGURATION.md) maps the numeric namelist
to the Rust controls in `sami3/config.rs` and `sami3/namelist.rs`. HWM93
and HWM14, Weimer and Volland–Stern, corotation, independent Madala and
Hall switches, optional precipitation, arbitrary active-ion subsets,
grid refinement and model scaling are available. The [output guide](OUTPUTS.md)
describes diagnostics and postprocessing from the live state or a native
restart. Distributed MPI execution and legacy binary file compatibility
are outside this implementation.

## Independent comparisons

The reference harnesses compile original Fortran routines independently
with promoted real arithmetic except for the original HWM14 interface.
Tests use checked-in fixtures. The
[reference differences](REFERENCE_DEVIATIONS.md) explain the changes.

| Comparison | Coverage |
| --- | ---: |
| HWM93 | 1,440 cases |
| HWM14 including DWM07 | 1,664 wind pairs |
| Refined grid, Volland–Stern, corotation, zenith and drift | 12,736 scalars |
| Shared field equations | 11,918 scalars |
| SAMI2 geometry | 39,606 scalars |
| Chapman | 2,137 cases |
| SAMI2 photoionization | 5,656 scalars |
| Three SAMI2 timesteps | 106,659 scalars |
| SAMI3 field and conductance | 106,260 scalars |
| SAMI3 Chapman, EUVAC and all 105 FISM bands | 87,580 scalars |
| SEVP potential | 13,200 scalars |
| Apex forward, inverse and base vectors | 17,360 scalars |
| IAGA IGRF14SYN geodetic field, 1900.0 to 2030.0 | 180 scalars |
| NRLMSIS 2.1 neutral temperature and six species | 2,240 scalars |
| GEOPACK-08 tilt with IGRF-14 | 265 scalars |
| SAMI3 periodic ring, 40 × 24 × 64, three passes | 18,379 scalars |
| Full-resolution TRANSPRT, [400 consecutive inputs](benchmarks/probe/probe.json) on one field line | 2,675,200 scalars, 33,440 retained in five regression frames |
| Instantaneous cell diagnostics and field-line integrals | 7,332 scalars |
| Original one-minute OMNI averages and sparse interpolation | 193 quarters × 4 quantities |
| [Historical FISM2 conversion and 3.22 file reader](benchmarks/fism.csv) | 2 dates × 105 bands |
| Area-weighted geographic sector mapping and smoothing | 572 nodes |
| TEC, NmF2 and hmF2 on nonuniform heights | 12 profiles |

The ring fixture uses a prescribed neutral background. Separate tests cover
the native atmosphere and full step driver, serial and parallel execution,
checkpoint continuation, cyclic flux conservation, rejected inputs, UTC
rollover, spectral changes, and geographic sampling.

Rebuild the IGRF-14 Apex fit with `python3 tools/build_igrf14_apex.py`.
Run `python3 tools/port_apex.py` and `python3 tools/apex_reference.py`
to generate the mapping kernel and coordinate fixtures.
`python3 tools/igrf14_reference.py` retrieves the pinned IAGA Fortran
program on first use and generates independent field checks.

Regenerate the Rust kernels with `python3 tools/port_global.py` and
the wind interface with `python3 tools/port_fixed.py`. Regenerate the new
Fortran comparisons with `python3 tools/global_reference.py`,
`python3 tools/global_reference.py --branches`, `python3 tools/hwm14_reference.py`,
`python3 tools/msis_reference.py` and `python3 tools/tilt_reference.py`.
The global generator includes diagnostics. Use `python3 tools/omni_reference.py`,
`python3 tools/sector_reference.py` and `python3 tools/products_reference.py`
for the additional driver and product fixtures.
Original files are retained in `reference/`. The input hashes are listed
in `SOURCE_HASHES.json`.

## Branch validation

The optimized CPU build passed 76 Rust library and integration tests.
Two additional manual timing checks ran separately. The benchmark
example passed three tests and the offline Python suite passed 26.
See [acceleration measurements](benchmarks/acceleration/README.md)
for the hardware tests and benchmark checks. The 180 field comparisons
were within 0.05 nT of IGRF14SYN. With illustrative drivers for day 81
of 2026 the reduced grid completed 60 simulated seconds in eight steps
using Weimer and HWM93.

The alternate example ran with 40 × 16 × 64 cells, HWM14, corotation,
Volland–Stern and the Madala dynamo. A 72 s four-thread run produced
the same checkpoint bytes as two 36 s runs with a disk restart from four
to two threads. Tests also exercise every ion individually, a noncontiguous
mask, changes in Kp, missing wind data, midnight output scheduling,
version 3 restart across New Year and rejection of pre-IGRF-14 files.

## Measured input and timing experiments

The [results](benchmarks/RESULTS.md) discuss differences between solvers
and sensitivity to the selected timestep. The [acceleration measurements](benchmarks/acceleration/README.md)
include a 900-second paired CPU timing, a one-hour numerical check and
GPU output timings on the full grid. The 12-hour full-grid benchmark
and combined interactive report remain incomplete.
The [comparison and timing protocol](benchmarks/README.md) describes
the May 2019 runs, measured driver selection, observation matching,
paired performance checks and the independent Fortran adaptation.
The four-pair reduced-grid experiment measured a 4.64× ratio of median
stepping and peak-scan times. It does not predict the full-grid rate.
See [acceptance ledger](PARITY_PLAN.md) for scope and limitations.
