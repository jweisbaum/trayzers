# SAMI3 diagnostics and ionospheric products

## Export a run

Run these commands from the crate root. The example reads a short interval
of the bundled May 2019 OMNI data. Each invocation creates its own output
directory. Choose unused names to keep earlier results intact.

```sh
cargo run --release --example sami3_namelist -- examples/omni.namelist \
  --omni reference/sami3-3.22/OMNI.txt --threads 4 \
  --output target/sami3-live --save target/sami3-end.bin \
  --line 0,0 --line 13,63 --potential --sector 13,11,2 \
  --grid '-20,20,3:-180,90,4:100,180,220,260,300,340,400,500,600,700,1000'

cargo run --release --example sami3_output -- target/sami3-end.bin \
  --output target/sami3-restored --line 13,63 --potential \
  --grid '-20,20,3:-180,90,4:100,180,220,260,300,340,400,500,600,700,1000'
```

The first program prints peak electron density to stdout at HRPR and every
DTHR after that. It also writes the selected data at those epochs. The second
program extracts a single saved state. Use any combination of the selections
below with `--output DIR`. All files start with year, day of year and UTC
seconds. Indices start at zero. Empty numeric fields indicate unavailable
values. The exporter checks finite values and propagates write errors.

| Selection | File | Record |
| --- | --- | --- |
| `--line J,K` | `cells.csv` | One point on magnetic field line J at longitude index K |
| Same | `lines.csv` | One set of field-line conductance and dynamo integrals |
| `--potential` | `potential.csv` | Potential in statvolts and age in seconds at every potential node |
| `--grid LAT,DY,NY:LON,DX,NX:H1,H2,...` | `profiles.csv` | Electron density in cm⁻³ on fixed geographic verticals |
| Same | `products.csv` | Two vertical TEC integrals and two peak estimates for each vertical |
| `--sector NX,NY,PASSES` | `sectors.csv` | Geographic coordinates, coverage and density on each magnetic sector |
| Same | `sector_products.csv` | Filled profile products with count of covered levels |
| `--accelerator auto\|cubecl\|wgpu` | `acceleration.csv` | Requested and actual backend, precision and adapter per map and epoch |

Use `--features gpu` before the Cargo argument separator and add
`--accelerator cubecl` after it to request GPU outputs. The default
`--accelerator cpu` writes the original files in double precision. Any
other selection permits single-precision densities for `--grid` and
`--sector`, including the products derived from them. The CPU still
computes geometry, diagnostics, potential and the entire timestep.
See [acceleration](ACCELERATION.md) for automatic selection, fallback,
the direct wgpu build, reusable plans and numerical checks.

Use repeated `--line` flags for distinct lines, or `--line all` for every
line. The latter emits 3,618,816 rows of 234 columns **per output epoch** on
the reference grid. Allow many gigabytes per epoch. Prefer selected lines
for routine work. An initial cold state has no electric solution. The current
and potential age are blank and there are no potential rows at that epoch.

## Diagnostics in Rust

`let mut d = model.diagnostics(source)?;` creates a reusable work buffer.
`d.line(shell, longitude)?` returns a `LineDiagnostics` containing the
`Conductance` integrals, epoch, potential age and a `Vec<CellDiagnostics>`
ordered like `plasma()`. Use one reader per worker for independent lines.
No diagnostic call advances the plasma. The solver recomputes rates at the
snapshot epoch using the interpolated atmosphere and current plasma, holding
the last applied drivers, precipitation, drift and potential. Output at a
forcing change therefore describes the preceding step.

The namelist callback `run_with_output` supplies the spectrum for that
step, including at midnight. At the initial epoch it supplies the starting
spectrum. The native checkpoint does not embed the EUV spectrum. For
diagnostics from a FISM checkpoint, pass `--fism-file FISM_YYYY_DDD.inp`
to `sami3_output` for the last accepted step. Its default is EUVAC.
Geographic profiles and TEC use only the saved state.

`model.courant_limiter(&pool)` does an extra reduction over the current
velocities. The returned `CourantLimiter` gives a flat cell index into
`positions()` and `plasma()`, a `Motion`, mesh length in cm, signed velocity
in cm/s and the bound in seconds. The index is zero-based. For
`Motion::Parallel(j)`, `j` is the ion index in the density and velocity
arrays. The other variants identify VEXBS, VEXBP and VEXBH. The bound
is 1.5 times length divided by the larger of 1 cm/s and the speed. If
no cell is tighter than the reference search sentinel the result is
`None`. After a successful step this diagnostic uses the velocities
that determined `StepInfo::courant_seconds`. Density and temperature
read from the same cell are the **end-of-step** values. The benchmark
can write a per-step `limiter.csv` with the final flag `--trace-limits`.

| Fields | Interpretation |
| --- | --- |
| `ion_cm3_*`, `neutral_cm3_*`, `ne_cm3`, `ti_k_*`, `tn_k`, `te_k` | Densities in cm⁻³ and temperatures in K |
| `vsi_*`, `wind_*`, `vnq`, `vnp`, `vnphi`, `vexb*` | Parallel ion speeds, geographic wind, wind in the local magnetic basis and applied drift in cm/s |
| `b_gauss`, `gs`, `gp`, `gphi`, `cos_zenith` | Magnetic field magnitude, projected gravity in cm/s² and solar-zenith cosine |
| `sigma0`, `sigmap`, `sigmah`, `sigmapic`, `sigmahic` | Parallel, Pedersen and Hall conductivities, plus the two inverse-gyrofrequency-weighted terms, in native cgs units |
| `ep`, `ephi`, `jp`, `jphi` | Staggered-grid electric field in statvolt/cm and the two CURRENT_JP_JPHI components in statampere/cm². These use the unscaled potential gradients. |
| `nuen`, `nuei`, `nuin`, `nuij` and totals | Collision rates in s⁻¹. In the 7 × 7 tables the incident ion comes first, followed by its neutral or ion partner. |
| `sumvsi`, `vsid` | Collision contribution and right-hand side of the parallel momentum equation in cm/s² |
| Photoionization and Hardy | Band-summed ionization rates in s⁻¹ and imposed auroral production in cm⁻³ s⁻¹ |
| Chemistry and transport | Chemical production and loss in cm⁻³ s⁻¹, recombination-only LOSS_TOT in s⁻¹, production in cm⁻³ s⁻¹ and effective first-order loss in s⁻¹ passed to DENSOLV2 |

Suffixes follow the SAMI3 species order H, O, NO, O₂, He, N₂, N. The ten
line integrals use the source names and normalization. A zero rate for an
inactive ion is distinct from a blank current before the first solve.

## Vertical profiles

`GeographicGrid::new((lat, dy, ny), (lon, dx, nx), heights_km)` uses signed
spacing in degrees and strictly increasing heights from 85 through 20,000 km.
`grid.profiles(&model, &pool)?` returns latitude-major, longitude-minor
profiles. For one site use `model.sampler()?.profile(lat, lon, &heights)?`.
Longitude wraps. Missing mesh coverage remains `None`. Use `Profile::new`
for independently sampled vertical densities.

The default `Interpolation::AtAltitude` locates the enclosing cell in
quasi-dipole latitude and height. It cuts the cell edges at the requested
height, interpolates density along those edges, then interpolates the
two values in latitude. Each density is linear in magnetic longitude
between periodic sectors. This keeps high-altitude queries local even
where one magnetic shell is nearly vertical and the next shell lies
thousands of kilometres above it at the same latitude.

For comparison with earlier geographic maps, select
`model.sampler()?.with_interpolation(Interpolation::AlongLatitude)` or
`grid.profiles_with_interpolation(&model, &pool, Interpolation::AlongLatitude)?`.
That method interpolates on each shell at fixed quasi-dipole latitude
before interpolating vertically across the shells. It can spread the
F-region peak across a very large height interval near the poles. Neither
choice changes the model, the original sector mapping or a checkpoint.
The benchmark runner preserves its original protocol and can save
[both maps](benchmarks/README.md#paired-geographic-interpolation).

* `tec(Quadrature::Trapezoidal)` integrates adjacent endpoint averages.
  `Quadrature::Sami3` uses the lower rectangle of each interval, following
  `tec_nmf2_hmf2-3dG.f`. `tec_to(top_index, method)` selects the last
  included level. Integration starts at the first level. A gap anywhere
  in that column, including either endpoint, yields no integral. One TECU
  is 10¹⁶ electrons per square metre. Neither method extrapolates.
* `sami3_peak()` reproduces the 3.22 search over all but the final node,
  taking the last tie. A reliable concave three-point fit refines the
  maximum. A boundary or degenerate fit keeps the grid value.
* `f2_peak(low_km, high_km)` requires coverage spanning the search interval,
  at least three valid nodes and an interior maximum. The CLI uses
  180–700 km. It suppresses the result when a required level is missing
  or the maximum occurs at a search edge. `Peak` reports NmF2 in cm⁻³,
  hmF2 in km and whether the parabolic refinement succeeded.

## Original sector mapping

`model.sector_grid(nx, ny, passes, &pool)?` ports the two 3.22 mapping
programs. Select at least three latitudes, two levels and 0–100 smoothing
passes. Two passes follow the original convention. Heights span the
innermost shell ceiling up to 2,000 km. Latitude varies fastest, then
height, then sector. Longitude can vary with height. The source fills
uncovered density with 1 cm⁻³ before smoothing. `SectorPoint::covered`
describes coverage before this operation. `filled_profile` and the sector
CSV products include those filled levels. For point comparisons and
fixed geographic verticals use `GeographicGrid`.

## Checks

`cargo test --release` uses the independently generated diagnostic, sector
and profile fixtures. To exercise both command-line programs, first build
the examples with `cargo build --release --examples` and then run
`python3 tools/check_outputs.py`. This checks every CSV after restart
using real OMNI and a synthetic 105-band input, including missing values
and error paths.
