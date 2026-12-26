# AU-Ray demo decompilation and comparison with L

[Search the pseudocode offline](AU-Ray-pseudocode.html) · [Download the archive](AU-Ray-pseudocode.zip) · [Run the Rust comparisons](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/AURAY.md)

The three Linux x86-64 executables in the [AU-Ray demo](https://doi.org/10.5281/zenodo.15301110)
contain the ray solver, photon map generator and profile generator. The Python
interface launches the compiled C++ solver. The archive includes no MATLAB
solver. This analysis used Ghidra 12.2 to recover C-like pseudocode and checked
key decisions against the machine instructions and archived numerical results.
Trayzers uses the Rust implementation. None of the executables was run,
modified or bundled with the application.

## Where to start

Open the HTML in a browser. Each link below selects the specified entry in
the viewer. Search also accepts names, offsets and text inside a function.
Offsets are relative to each ELF image. In Ghidra's absolute labels, the image
base is 0x100000. An entry starting with 001367e0 therefore corresponds to
raytracer +0x367e0.

| Recovered routine | What to look for | Rust location |
| --- | --- | --- |
| [readConfigFile +0x9970](AU-Ray-pseudocode.html#raytracer-00009970) | Parsing and validation of profile and integration settings | Shared engine settings, archived test inputs |
| [interpolate3D +0x2e1a0](AU-Ray-pseudocode.html#raytracer-0002e1a0), [calc_grad_X +0x309a0](AU-Ray-pseudocode.html#raytracer-000309a0) | Cell interpolation and derivatives | Shared medium, test profile and solver stencil |
| [rindex_WFWC +0x27270](AU-Ray-pseudocode.html#raytracer-00027270), [AH_WFWC +0x277b0](AU-Ray-pseudocode.html#raytracer-000277b0) | Complex Appleton–Hartree index and derivatives with field and collisions | [appleton, initial, rhs](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/auray.rs) |
| [BQ_WFWC +0x2b400](AU-Ray-pseudocode.html#raytracer-0002b400), [BQ_WFNC +0x2cbc0](AU-Ray-pseudocode.html#raytracer-0002cbc0) | Booker polynomial with or without collisions | booker |
| [calc_critical_Z +0x2f8f0](AU-Ray-pseudocode.html#raytracer-0002f8f0) | Condition for a change of magnetoionic sign | crossing_mode |
| [integrate_ck45 +0x367e0](AU-Ray-pseudocode.html#raytracer-000367e0), [step_controller +0x364c0](AU-Ray-pseudocode.html#raytracer-000364c0) | Stage selection, six-component error, retries, time accumulation | step, scaled_error, step_factor, run |
| [calc_mode_polarization +0x330f0](AU-Ray-pseudocode.html#raytracer-000330f0), [reflectHop +0x35950](AU-Ray-pseudocode.html#raytracer-00035950) | Polarization at the lower ionosphere and specular reflection | [polarization](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/auray/polarization.rs), [Flight::accept](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/engine.rs) |
| [calc_field_reflection +0x35e90](AU-Ray-pseudocode.html#raytracer-00035e90), [calc_splitting_selectbranch +0x35bb0](AU-Ray-pseudocode.html#raytracer-00035bb0) | Fresnel amplitudes, projection and stronger-mode selection | Soil::fresnel, conversion, dominant |
| [printStrike_bin +0x3e250](AU-Ray-pseudocode.html#raytracer-0003e250), [photonmap integrator +0x37000](AU-Ray-pseudocode.html#photonmap-00037000) | Arrival mode, position, direction, signed power and elapsed time | [Figure 5 comparisons](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/src/auray/photons.rs) |
| [generateProfile +0x115c0](AU-Ray-pseudocode.html#generate-000115c0) | Separate generation of ionosphere inputs | Trayzers supplies its selected medium |

## What changed in L

- **Integration.** At a step boundary, the magnetized solver chooses the
  Booker equations for X > 0.1, where X is the squared plasma-to-radio
  frequency ratio. It keeps that choice through the Cash–Karp stages and
  retries. The initial step is 0.1 µs, subject to the configured cap.
  The error is an RMS over position in metres and wave vector in rad/m.
  L converts those scales to kilometres and normalized wave vector. Step
  growth uses a safety factor of 0.9, exponent −1/5, limits 0.2 and 10, and
  no growth on the first successful retry.
- **Wave identity.** L evaluates the complex square root before factoring
  out the term containing 1 − X. The reverse order can swap the two branches
  above X = 1. Launch momentum uses the real part of the complex index.
  On a strict crossing of X = 1, the wave changes sign only when the
  collision ratio Z exceeds the squared transverse gyro ratio divided by
  twice the magnitude of its parallel component. At zero parallel component,
  L retains the sign. Rejected trial steps cannot commit a sign change.
- **Ground reflections.** L evaluates the characteristic polarizations
  along the incoming and outgoing rays at the example's 1 km boundary.
  It projects the reflected field onto both outgoing modes and keeps the
  larger power. An exact tie preserves the incoming mode. Each leg records
  its arrival sign separately so homing can still replay its launch sign.

## Differences that remain

**Time.** In both integrators the step controller writes the proposed
next interval before the program increments elapsed time. The corresponding
instructions occur near raytracer +0x38176 and +0x3a700, and photonmap
+0x38996. The accepted position already corresponds to the previous
interval. L counts the interval actually traversed, including any fractional
step at a boundary. The archived one-leg sample reports a median of about
28 µs more elapsed time. The discrepancy grows with the number of legs.

**Propagation.** The demo interpolates its own grids and uses cell gradients.
Trayzers accepts many different media and evaluates spatial derivatives
with a 20 m half-width stencil or the analytical dipole derivative.
It uses cubic interpolation at intersections, configurable step limits,
cancellation and the shared terrain, antenna and ground models. The example's
dipole and transmitter settings apply only to the regression tests. The
2D and 2.5D launch-plane constraints are Trayzers features.

**Scope of verification.** All 833,260 next-mode decisions in complete paired
records matched when replayed from the recorded arrival directions. In full
propagation, all 192 systematically sampled histories matched. In the separate
set of 51 rare mode-changing histories, 39 matched and some endpoint errors
exceeded 1,000 km. Replaying a reflection isolates the local calculation.
It cannot establish that the incoming path is accurate. The [comparison
tables](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/AURAY.md) report both magnetic presets
and distinguish the two tests.

## Recovery and attribution

| Executable | Recovered bodies | Nonzero-size defined code addresses represented | Skipped forwarding stubs |
| --- | ---: | ---: | ---: |
| raytracer | 555 | 345 / 345 | 227 |
| photonmap | 555 | 345 / 345 | 233 |
| generate | 310 | 191 / 191 | 196 |
| **Total** | **1,420** | **881 / 881** | **656** |

The [Zenodo tarball](https://zenodo.org/api/records/15301110/files/au-ray-demo.tar/content)
matched its recorded MD5, `eec80c8dbd97ec77c3a5961d4794b89c`.
The ZIP includes per-image SHA-256 hashes, demangled symbol listings, direct
call tables, Ghidra scripts, an index, per-function output and a reproducible
viewer build. Normal analysis yielded 1,271 bodies. A separate symbol pass
covered 147 compiler-generated cold fragments. For both configuration
readers, overlapping stack reads blocked decompilation. An analysis-only
prefix modeled the unknown eight bytes at stack offsets −168 through −161
as a single input. Those two results are marked in the viewer.

Coverage counts image and entry address, collapsing aliases among defined
nonzero-size T, t and W symbols. Body counts include additional Ghidra
discoveries. Executables share code, some bodies overlap and compiler helpers
are included. Types, control flow, vector operations, indirect calls and
complex return values may be misidentified. The pseudocode is a reconstruction.
The original source, comments and exact build information were unavailable.

Elias Hirvonen, Kirsti Kauristie and Esa Kallio (2025),
[Supporting material for AU-Ray](https://doi.org/10.5281/zenodo.15301110),
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The demo README
credits Mathias Fontell for v0 and Elias Hirvonen for v1. The executables
were adapted into pseudocode, annotations and an offline viewer. No endorsement
is implied. The [paper](https://doi.org/10.1029/2024RS008209) describes
the numerical model.
