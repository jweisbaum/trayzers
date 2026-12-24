# Reference defects and deliberate differences

All differences must be explicit; undefined behavior is not a parity target.

## SAMI3 3.22: uninitialized electron mass in the sigma0 diagnostic

The update routine in sami3-3.22.f90 divides by emass at line 3630, but emass
is neither assigned nor imported. With static zero-initialized locals this
produces infinity below 1000 km. sigma0 is diagnostic-only in this release;
the potential/transport coupling uses the separately calculated conductivities.

The Rust routine defines emass = 9.1093837139e-28 grams. The independent
Fortran test inserts that same parameter declaration and records the change
in its generator. No other update equations are altered. Tests compare the
remaining outputs to the reference and check this diagnostic is finite.

Constant source:
https://physics.nist.gov/cgi-bin/cuu/Value?me%7Csearch_for=mass+of+electron
(2022 CODATA electron mass 9.1093837139e-31 kilograms, converted to grams).

## SAMI3 magnetic geometry and time

The original INITIAL routine calls COFRM and LOADAPXSH at 2010.0 and
GEOPACK-08 limits its calendar to 1965–2010. Rust uses IGRF-14 throughout
SAMI3. The UTC year fraction includes time of day and the year's actual
length. The mesh uses the initial epoch so the field, coordinate mapping
and plasma indices stay aligned. Weimer uses degree-one coefficients at
the current driver quarter hour. The solver rejects epochs outside
1900.0–2030.0.

The Rust reader interpolates the five-year IAGA main fields and uses the
published secular variation after 2025.0. FELDG retains SAMI3's Schmidt
normalization, WGS84 conversion and reference radius. The Apex expansion
was refitted at all 27 epochs with ApexPy 2.1.1 at the original SAMI3
degrees (8, 8, 4). Epochs and expansion coefficients are f64. The HWM14
disturbance wind fit retains its own internal GD2QD basis.

The Fortran comparisons use the same Apex file, the ApexPy COFRM reader,
the archived SAMI3 FELDG, and GEOPACK-08 with an IGRF-14 dipole. A separate
test compares north, east, down and total field with the IAGA IGRF14SYN
routine. Its spheroid and degree conversion constants have different
rounding from SAMI3's.

The 105-band FISM paths use original cross sections and preserve reference
daytime photoelectron enhancement and nightglow.

The global grid follows the internal APXQ2G and APXG2Q paths at all model
altitudes. It retains finite inverse solutions when APXQ2G misses its
requested tolerance, as in GRID3. The public inverse first wraps the
quasi-dipole longitude into [−180°, 180°) and rejects a missed tolerance.
This keeps APXQ2G's longitude correction within one turn of its atan2
result, including for positive longitudes just over 180°. GRID3 retains
its original longitude convention in both solvers for comparability.
Face geometry is calculated for one dipole sector and
reused around the ring. Geographic positions, field strength and base
vectors are evaluated separately at each longitude. Sector reuse and
reduction order change floating-point rounding.

## Trayzers initial density

The app's IRI-2026 option uses `from_reference_with_density` to
scale the seven reference ion densities together at each magnetic mesh
point, before the normal species floors are applied. The initial
temperatures still come from the neutral atmosphere. The app
samples IRI at the run's start on a 2.5° grid, estimates R12 from the
configured mean F10.7 and uses R12 as the IG12 proxy. The density
blends linearly back to the reference from 1,000 to 2,000 km and uses
the reference where IRI is unavailable. This is a climatological
initial state. The original `from_reference` entry point and the
app's SAMI3 reference option retain the original density profile.

## Time evolution and input policy

- The timestep uses the original parallel and three perpendicular Courant
  ratios, 1.5 multiplier, 0.01 s raw lower limit and 20% growth limit.
  It also ends at requested outputs, input changes, UTC midnight, the next
  Weimer quarter-hour, the configured potential boundary (default 60 s)
  and the 900 s atmosphere boundary.
  With `Courant::Recompute` (default), Rust repeats the implicit field
  solve if the new Courant limit shortens the current step. With
  `Courant::NextStep` it applies the limit on the following step, as in
  the 3.22 MPI loop. In this mode a measured increase of at most 20%
  retains the previous proposal. Larger increases are capped at 20%.
  The newly measured limit can be exceeded on the current step.
  Both modes advance UTC by the duration actually integrated and
  preserve the nominal proposal when clipping solely for an event.
  Events coincident to 10⁻⁹ s share a boundary, preventing an extra
  implicit solve from floating-point roundoff. Output cadence and
  the selected policy can change the trajectory.
- Signed Hall gradients are permitted in the internal dynamo operator.
  The general elliptic interface keeps its original sign checks. The
  initial dynamo iterate is explicitly zero. The ring stores one copy of
  each longitude face. Polar means use ascending longitude order, with
  the reference 6370 km threshold after the initial state.
- Neutrals are linearly interpolated between 15-minute samples, using
  the current window's drivers at both ends. Changes in Ap or solar
  indices start a new pair. Hardy starts at the first background refresh
  or change in Kp. Fractional Kp rounds to the nearest bin and values
  above six use bin six, the final Hardy table entry.
- The typed OMNI history helper requires positive speed and complete
  minutes. The text reader accepts archive-format records with negative
  Vx and applies the Weimer 31-minute centered average with a selectable
  missing-data policy. Windows with fewer than four valid observations
  need bounded interpolation endpoints. The original unbounded search
  can overrun the array or use an undefined last good observation.
  The CLI defaults to a maximum span of 60 minutes, an explicit Rust
  input choice. It also accepts a zero span or strict completeness.
  The reader selects actual UTC centers for the requested run, including
  midnight when needed, instead of relying on the original file offset
  or skipping a partial day. Supply the 15-minute lead-in. The optional
  calendar bounds constrain the run. See [input rules](CONFIGURATION.md#driving-weimer).
  Weimer uses quarter-hour tilt and current UT rotation at each potential
  update. Driver changes can request an earlier solve.
- Daily FISM files use four-digit year and three-digit ordinal day,
  including at year rollover. The archive supplies cross sections.
  Missing, malformed or incomplete external spectra are errors.
- The Rust restart stream is versioned, little-endian and independent of
  MPI worker count. The geographic sampler is an additional Rust output
  interface. The default `AtAltitude` method intersects the local cell
  with the requested height and interpolates the pair of crossings in
  quasi-dipole latitude. The previous `AlongLatitude` method interpolates
  along each field line and then in height between shells. Both interpolate
  between adjacent magnetic longitudes and handle the sloping lower edge
  of the mesh. The [sampling experiment](benchmarks/README.md#paired-geographic-interpolation)
  quantifies the effect of large vertical gaps near the poles.

## How the global fixtures are built

The independent serial Fortran harness compiles the archive with promoted
real arithmetic and array bounds checks. It substitutes local assembly and
two cyclic halos for MPI messaging, sets the reduced solver block count
to five, and removes a print outside the reduced dimensions. The synthetic
neutral profiles let the ring test isolate the coupling operators. A
separate test compiles GTD8D and MSIS with promoted coefficients and
a variable node-array extent to cover the shorter oxygen spline. The
GEOPACK comparison uses radial solar wind as in the original adapter.
The generators work under `target/` and leave the archive intact.

For the cold-start profile, Rust selects a fresh interpolation interval
for every altitude. Below the first tabulated height it extends the first
slope, avoiding dependence on the preceding cell's interval. Every species
receives the model density floor after initialization, including He⁺ after
scaling it to one tenth of H⁺. The first field update therefore starts
from strictly positive densities.

## Long-duration reference driver

`tools/long_reference.py` builds a second harness for the fully driven
comparison described in the [benchmark protocol](benchmarks/README.md).
It is a standalone Fortran driver around the distributed numerical
routines. It does not run the legacy MPI executable. Changes are applied
to temporary sources under the specified work directory.

* One periodic ring replaces slab exchange. The original two halo
  positions wrap on both ends of this ring. The full SEVP solve uses
  25 blocks. Reduced comparisons choose block count by grid size.
* Defaults are promoted to binary64, with real-valued Apex temporaries
  IER, MLAT and MLON explicitly declared at the GRID3 call sites. The
  implicit integer declarations there otherwise let the promoted callee
  overwrite adjacent storage. The same fix applies to the short ring.
  The field and Apex fit use the same IGRF-14 epoch and data as Rust.
* Large static arrays move to the heap. The read-only nightglow table
  has a single longitude copy. Hardy clears its requested line only.
  Neutrals are evaluated by GTD8D and GWS5 serially at the ends of
  each quarter. The HWM93 source is the bundled SAMI2 copy paired with
  the matching COMMON block layout for its switch routines. Its equations
  and coefficient tables match those of the SAMI3 copy. MSIS real kinds
  are promoted. TSELEC and TRETRV use assumed-size arrays for the
  original 25 argument elements.
* The initialization applies the same fixed electron mass and helium
  floor as above. The driver computes W05sc potentials from the supplied
  quarter averages using radial GEOPACK-08 with IGRF-14. It computes
  rates, the dynamo, transport and plasma independently. Field lines
  and independent flux loops use OpenMP. Drift is held between updates.
* The shared-schedule harness replays only the accepted durations and snapshot markers
  from the Rust log in addition to the forcing. It evaluates the original
  COURANT routine over every physical sector, records its limit after
  the 1.5 multiplier and restores the accepted duration. Ghost parallel
  speeds have no independently evolved values. The comparator verifies
  the schedule and forcing and reports the measured limits separately.
  This avoids turning a clock difference into a comparison at different
  epochs. It does not test autonomous step choice, MPI communication or
  the legacy binary data layout.
* The independent-clock option takes only the driver table, the time
  horizon and the maximum step. It uses the original COURANT limit
  and growth thresholds with the same UTC event clipping as the Rust
  benchmark. It updates the clock by the duration actually integrated.
  Each code chooses its next step. The comparison uses common saved
  UTC epochs and records both step counts. The limiter trace uses the
  location saved by the original minimum search. Equal minima can give
  different locations because Fortran replaces ties and Rust uses the
  lowest flat index.
* A [field-line probe](benchmarks/README.md#field-line-replay-and-sensitivity)
  saves the inputs and outputs of the original TRANSPRT call at each
  step. The Rust unit test replays five of these calls at full resolution.
  The optional perturbed Fortran lines take incoming fluxes from the
  unperturbed calculation and cannot change its global solution.

## Diagnostics and postprocessing

The diagnostic API evaluates the state at a requested epoch. The archive
writes working arrays from different phases of a step. Rust reconstructs
instantaneous rates and conductivities with the current plasma and neutral
interpolation and holds the last applied electric potential, precipitation
and drivers. CURRENT_JP_JPHI uses unscaled electric fields. Initial currents
are unavailable before the first potential solve. Requesting diagnostics
has no effect on advancement.

The optional sector map retains the original 1 cm⁻³ fill, longitude
conventions and smoothing and labels uncovered cells separately. The
fixed geographic product keeps gaps and supports two TEC quadratures.
The original maximum search excludes the last level. A degenerate fit,
edge peak or extrapolated vertex retains the discrete maximum. The
separate bounded F2 search requires an interior peak. See
[output definitions](OUTPUTS.md).

## Alternative branch behavior

- HWM14 uses the original binary coefficients and both quiet-time and
  disturbance winds. Rust evaluates the harmonics in f64, including the
  calculations performed in single precision by the original DWM07
  interface. The independent HWM14 comparison uses unmodified Fortran.
  The largest observed difference over 1,664 pairs was 0.000214 m/s or
  less. Choosing neither wind model explicitly sets horizontal winds to
  zero. The source leaves its wind temporary undefined in that case.
- The Fortran NION1 and NION2 loops omit selected species, but their
  energy equations and some low-altitude loss terms still access fixed
  indices. Rust masks the loops, sets absent densities and velocities to
  zero, and skips the corresponding H⁺, He⁺ and O⁺ energy solves. If O⁺
  is absent, the ions that inherit its temperature use the neutral
  temperature with the field solver's limits. The special low-altitude
  O₂⁺ loss substitution applies only when O₂⁺ is active. A reduced set
  still loses particles through reactions whose product is excluded.
  These are explicit closures for subset experiments. Independent
  seven-ion agreement does not validate the physics of a reduced network.
- The reference reads PSMOOTH and always performs one pass. Rust uses
  the requested number, defaulting to one. SNN entries scale the six
  MSIS species first. SAMI3 derives NO from scaled O, O₂ and temperature.
  Rust applies SNN's NO factor to that result. The archive ignores this
  factor. VER, VEH and MMASS have no effect in the distributed equations.
- The reference multiplies the two transverse face velocities by TVEXB0,
  and multiplies their projection by TVEXB0 again. Rust preserves these
  factors, including the extra one on the polar extrapolation. The
  truncated PO180 conversion also leaves a small rotation when DA_GRID
  wraps a negative longitude. The two cached sets of drift projections
  account for that offset on either side of the wrap.
- The Volland–Stern amplitude uses the POTPPHI constant FKP = 6 and ramps
  from 11.25 to 45 over STORM_TI through STORM_TF. The storm clock runs
  continuously across midnight. The corotating calculation holds solar
  local time fixed, shifts the geographic longitudes used for the neutral
  model and sampling, and includes PHICOROT. The mesh retains the IGRF-14
  epoch of the initial UTC.
- The namelist runner treats MAXSTEP as an exact count of accepted steps
  and ends steps on output boundaries. HRMAX is the requested elapsed
  duration. Rust validates coverage by UTC date and uses the native
  checkpoint format. Version 3 adds the IGRF-14 grid epoch to the
  physical options, elapsed days and solar-wind flag. The reader
  rejects v1 and v2 to avoid assigning plasma to a different grid.
