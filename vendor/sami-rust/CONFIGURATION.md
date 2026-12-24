# SAMI3 3.22 controls

Use `sami3::Configuration` directly or parse the distribution's numeric
`&go` namelist with `sami3::Namelist::parse`. The Rust defaults are the
reference physics and grid. Start with a preset and use struct update
syntax to change individual fields.

```rust
use sami_rust::sami3::{Configuration, Convection, WindModel};

let config = Configuration {
    wind: WindModel::Hwm14,
    convection: Convection::VollandStern,
    corotation: true,
    dynamo: true,
    segments: 4,
    extra_points: 2,
    ..Configuration::REDUCED
};
config.validate().unwrap();
assert_eq!(config.points_per_line(), 72);
```

## Magnetic field and dates

SAMI3 always uses IGRF-14. The start UTC (`IYEAR`, first `NDAY`, `HRINIT`)
sets the decimal year for the magnetic field and Apex map. The grid and
geographic sampler retain this epoch for the run, including across restarts.
Read it with `model.magnetic_epoch()`. The Weimer dipole axis follows
the UTC quarter hour used for that potential calculation.

The supported interval starts at 1900-01-01 00:00 UTC and ends at
2030-01-01 00:00 UTC. The solver rejects dates beyond either endpoint.
The 2025–2030 interval uses the published IGRF-14 secular variation.
Checkpoint version 3 stores the grid epoch. Start a new run for older
checkpoints because their plasma is tied to the previous magnetic grid.

## Run a namelist

    cargo run --release --example sami3_namelist -- examples/alternative.namelist --threads 8

This runnable example uses illustrative drivers, HWM14, corotation,
Volland–Stern, the Madala dynamo and eight extra points per line. It
writes CSV rows of UTC and peak electron density at the requested times.
The example stops at the earlier of HRMAX and MAXSTEP. It reports a
step-limit stop on stderr.

| Optional flag | File or setting |
| --- | --- |
| `--threads N` | Rayon worker count, default 8 |
| `--courant recompute` or `--courant next` | Re-solve if the new Courant bound is smaller (default) or apply it on the next step as in 3.22 |
| `--omni PATH` | Original CDAWeb one-minute text file with timestamps, spacecraft IDs, By, Bz, Vx and proton density |
| `--omni-gap-minutes strict` or `--omni-gap-minutes N` | Require 31 samples, or permit the Weimer rule with maximum interpolation span N minutes (default 60) |
| `--wind PATH` | One whitespace-separated row per quarter hour with year, day of year, UTC seconds, GSM By and Bz in nT, positive speed in km/s, proton density in cm⁻³ |
| `--fism-dir DIR` | One original `FISM_YYYY_DDD.inp` per UTC day with 105 photon fluxes |
| `--fism PATH` | One row per UTC day with year, day of year and 105 band-integrated photon fluxes in the original order |
| `--save PATH` | Create a new native checkpoint at the final accepted step |
| `--restart PATH` | Load a native checkpoint when RESTART is true. The start epoch and model configuration must match. |
| `--output DIR` | Create a directory for `--line`, `--potential`, `--grid` or `--sector` selections. See the [output guide](OUTPUTS.md). |
| `--accelerator cpu\|auto\|cubecl\|wgpu` | Choose the engine for `--grid` or `--sector` only. The default is double-precision CPU. Other settings allow single-precision products and log the actual engine. See the [acceleration guide](ACCELERATION.md). |

### Driving Weimer

    cargo run --release --example sami3_namelist -- examples/omni.namelist --omni reference/sami3-3.22/OMNI.txt --threads 4

The bundled OMNI file covers May 2019. The original December namelist
needs a corresponding December wind series. The short May example uses
the actual first daily and three-hour indices in [indices.csv](benchmarks/indices.csv).

Choose one of `--wind` and `--omni` when Weimer is active. The other
convection modes take an empty wind series. For pre-averaged `--wind`,
begin with the UTC quarter hour at or immediately before HRINIT. Include
every quarter hour through the last interval used. Speed is positive.
Pre-averaged wind and inline `--fism` files allow blank lines and
trailing `#` comments.

With `--omni`, supply an eight-field export like `OMNI.txt` with or
without the CDAWeb header. The timestamp format is `DD-MM-YYYY HH:MM:00.000`.
Use GSM By and Bz in nT, GSE Vx in km/s (negative for incoming flow) and
density in cm⁻³. `Omni::read` checks order, timestamps, signs and finite
values. `Namelist::omni_quarters` selects the needed UTC windows. Each
31-minute mean includes both endpoints, 15 minutes either side of the
UTC center. Supply the leading observations and the final right endpoint.
Each mean applies from its center until the next quarter.

* Treat absolute values at least 9999 nT, 99999 km/s and 999 cm⁻³ as
  missing. A missing IMF component removes the pair. Vx and density have
  independent counts. Missing minutes keep their timestamps as gaps.
* `strict` requires all 31 values for each quantity. Numeric limits
  permit means of four or more valid observations. With fewer, interpolate
  from the last valid minute at or before the center and the first valid
  minute after it, only if their separation is at most N minutes. Zero
  disables interpolation while allowing partial means. There is no
  extrapolation. The CLI reports the three sample counts per center.
* The Rust API exposes `sami3::omni::{Omni, GapPolicy, QuarterHour}`.
  `History::from_omni_minutes` remains available for a complete contiguous
  sequence of typed, positive-speed samples.

### Spectra and callbacks

LFISM requires either `--fism-dir` or `--fism` with a spectrum for every
date touched by the run. An exclusive end at midnight needs no file for
the following date. `Spectrum::read_sami3` expects one nonnegative
band-integrated photon flux per record in the order of the original FISM
cross sections. Units are photons cm⁻² s⁻¹. Fortran `D` exponents,
blank lines and `!` or `#` comments are accepted. Negative, nonfinite,
very large sentinel values (at least 10³⁰), missing and extra bands are
errors. `DailyHistory::from_sami3_dir` reads the date-named files. The
archive includes the cross sections but requires externally supplied
daily FISM fluxes.

For the [LASP FISM2 daily high-resolution product](https://lasp.colorado.edu/lisird/data/fism_daily_hr/),
use the complete LaTiS CSV with the four columns for time (`yyyyDDD`),
wavelength (nm), irradiance (W m⁻² nm⁻¹) and relative uncertainty.
`DailyHistory::read_lisird_fism2` checks the units, order and all 1,900
samples of every day. Gaps, duplicates, invalid dates, invalid numbers
and unexpected wavelengths are errors. Uncertainty does not weight flux.
The [23-band product](https://lasp.colorado.edu/eve/data_access/eve_data/fism/FISM2_ReadMe.pdf)
has a different spectral grid and cannot be passed to this reader.

The [SAMI3 tables](reference/sami3-3.22/phiondt_fism.inp) have centers at
5, 15, …, 1,045 Å. Sum ten 0.1 nm bins for each of the 105 one-nm bands.
Each irradiance sample contributes `I × 0.1 × 10⁻⁴ × λ / (h c)` photons
cm⁻² s⁻¹, using the center wavelength λ in meters and the
[SI constants](https://physics.nist.gov/cuu/pdf/wallet_2022.pdf).
This is midpoint quadrature. The first nominal bin is centered on 0.05 nm.
SAMI3 assigns zero ionization and absorption to the first one-nm band.
The input above 105 nm is validated and omitted from the calculation.

```sh
curl -fsSL 'https://lasp.colorado.edu/lisird/latis/dap/fism_daily_hr.csv?time%3E=2019-05-14&time%3C2019-05-15' -o target/fism2.csv
cargo run --release --example sami3_fism -- target/fism2.csv target/fism
sed 's/lfism=.false./lfism=.true./' examples/omni.namelist >target/fism.namelist
cargo run --release --example sami3_namelist -- target/fism.namelist --omni reference/sami3-3.22/OMNI.txt --fism-dir target/fism
```

The converter creates one `FISM_YYYY_DDD.inp` per UTC date and refuses
to overwrite an existing daily file. Existing SAMI3 files in photon
units should go straight to `--fism-dir`.

`Namelist::history` combines supplied observations with the daily drivers.
`Namelist::run` accepts an optional initialized or restored model, a wind
series, optional FISM history, a thread pool, and an output callback.
`Namelist::run_with_output` also passes the spectrum of the most recent
accepted step and propagates callback errors. Without an initial model
the runner uses the distributed density profile, unless RESTART is set.
For custom plasma use `Sami3::new` or `Sami3::from_iri`.

### Time control

`Sami3::step` and `run_until` use `Courant::Recompute`. For control over
the policy and access to `StepInfo`, call `step_with_courant` or select
`Namelist::courant`. `NextStep` can temporarily exceed a new limit. It
is the convention used for the long Fortran comparison. Supply the same
policy when continuing from a checkpoint. Both modes integrate the
actual accepted time, clip to scheduled events and retain the nominal
step for the next growth calculation. See [time evolution](REFERENCE_DEVIATIONS.md#time-evolution-and-input-policy).

For comparisons, record `DT0`, the Courant policy and the exact times of
outputs and driver changes. A small change in the state can affect the
choice of the next step. The [field-line replay](benchmarks/README.md#field-line-replay-and-sensitivity)
found strong H⁺ velocity sensitivity on one full-resolution line with
the eight-second cap. Check the sensitivity of the quantity of interest
to a smaller `DT0` before interpreting fine structure.

## Branches

| Reference switch | Rust field | Behavior |
| --- | --- | --- |
| LHWM93, LHWM14 | `wind` | `Hwm93` by default, `Hwm14` includes quiet and DWM07 disturbance winds, `Calm` for zero horizontal wind |
| LWEIMER, LVS | `convection` | `Weimer` W05sc by default, `VollandStern` with the 3.22 storm ramp, or `None` |
| LMADALA | `dynamo` | Solve for the dynamo contribution or set that contribution to zero |
| LCR | `corotation` | Apply the corotation potential and the source's fixed local solar time and shifted neutral longitudes |
| HALL | `hall` | Include or suppress Hall conductivity |
| LFISM | `Namelist::fism` or `SolarEuv` | Daily 105-band FISM or EUVAC |
| XHARDY | `hardy_scale` | Scale Hardy precipitation. Zero skips the precipitation calculation. |

The two horizontal wind switches are mutually exclusive, as are the
two external convection switches. Setting both members of a pair false
selects calm winds or no external convection. Selecting HWM14 or
Volland–Stern alone also turns off its default counterpart. With LMADALA
off, imposed fields still drive transport. With LMADALA on and both
external models off, the dynamo can run without solar-wind data. With
all potential terms off, the potential and drift are zero.

## Grid and species

| Reference names | Rust fields | Meaning |
| --- | --- | --- |
| NZ0, NF, NLT | `along_field`, `field_lines`, `longitudes` | Base points, field lines, and physical longitudes excluding halos |
| NSEG, NEXTRA | `segments`, `extra_points` | Split each of NSEG central intervals into NEXTRA + 1 intervals |
| ALTMIN, BLAT_MIN, BLAT_MAX | `minimum_altitude_km`, `minimum_latitude_deg`, `maximum_latitude_deg` | Mesh lower boundary and latitude limits |
| RMIN, GAMS, GAMP | `rmin`, `gams`, `gamp` | Reference field-line spacing parameters |
| ALT_CRIT_AVG | `polar_average_limit_km` | Height cutoff for the updated polar mean |
| NION1, NION2 | `set_ion_range(first,last)` | Inclusive one-based ion range |
| DENMIN | `density_floor_cm3` | Minimum density of an active ion |

Grid dimensions from the Fortran parameter module are also accepted in
the Rust namelist. NZ0 must be even and between 32 and 304. NF is 16–124
and NLT is 64–96. NSEG is even and between 2 and NZ0. The total number
of points per line is NZ0 + NSEG × NEXTRA, up to 1,024. Use
`points_per_line()` for array offsets. Large refinements increase memory
consumption. The innermost shell must extend above ALTMIN.

`active_ions` also accepts any nonempty seven-element Boolean mask in H⁺,
O⁺, NO⁺, O₂⁺, He⁺, N₂⁺, N⁺ order. The output layout always has seven slots.
Inactive ions have zero density and parallel velocity. Their temperature
slots are placeholders. Electron density sums active species. See
[reference differences](REFERENCE_DEVIATIONS.md) for energy closures.

## Scaling and numerical options

| Reference names | Rust fields | Units or use |
| --- | --- | --- |
| TVN0, VW | `wind_scale`, `vertical_wind_cm_s` | Multiply all wind components, including VW supplied in cm/s |
| TVEXB0, VEXB_MAX | `drift_scale`, `maximum_drift_cm_s` | Drift factor and absolute speed limit in cm/s |
| SNN | `neutral_density_scale` | Seven factors for H, O, NO, O₂, He, N₂, N |
| STN | `neutral_temperature_scale` | Temperature multiplier before NO closure |
| ALT_CRIT | `drift_cutoff_km` | Low-altitude drift attenuation threshold |
| PCRIT, DECAY_TIME | `critical_radius_re`, `decay_seconds` | Upper attenuation threshold in Earth radii and high-altitude H⁺/He⁺ loss timescale |
| STORM_TI, STORM_TF | `storm_start_hour`, `storm_end_hour` | Continuous hours from midnight on the start date |
| TPHI, DT0 | `potential_interval_seconds`, `maximum_step_seconds` | Potential update interval and timestep upper bound |
| CQE, ANU_DRAG0 | `electron_heating`, `ion_drag` | Energy and drag coefficients in the reference equations |
| PSMOOTH | `velocity_smoothing_passes` | Number of parallel-velocity smoothing passes, default 1 |
| EUV_FAC | `euvac_scale` | EUVAC multiplier. FISM uses the supplied spectra. |
| TMAX | `maximum_temperature_k` | Plasma temperature cap in the field solve |

## Dates and run limits

IYEAR and NDAY define the UTC dates. FBAR, F10P7, AP and KP are required
for each date. Provide one to eight consecutive entries per array.
HRINIT is UTC hours of day. HRMAX is elapsed hours, HRPR the first output
delay and DTHR the output spacing in hours. MAXSTEP caps accepted steps.
The Rust API exposes the time controls in seconds. For raw `--omni`, optionally
specify IMONTH_1, IDAY_1, IMONTH_2 and IDAY_2 together. The run must
fit between the first UTC midnight in IYEAR and the exclusive end
midnight. An earlier end month/day denotes the following year. Centered
averages may use measurements outside the run bounds. Pre-averaged
`--wind` coverage is checked directly against the UTC timestamps.

The parser handles case-insensitive names, comma or whitespace separators,
logical values, `D` exponents, repeated array values such as `7*1.`,
`!` comments and `&end` or `/` termination. It handles the numeric group
in this archive. Arbitrary Fortran code, indexed array assignments, and
other namelist groups are outside its syntax. Unknown keys and conflicting
switches fail. VER and VEH are unused by the source equations and MMASS
is ignored by GTD8D. The parser retains those three values as metadata.
