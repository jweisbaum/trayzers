# Verifying saved ionosphere grids

The offline tests cover date selection, storage, missing or damaged
downloads and reopening. They also check that maps and slices preserve
the archive's label, valid time, heights and electron densities. GIS uses
`Provider::Gis`, WAM-IPE Archive uses `Provider::WamIpe` and ICON SAMI3 uses
`Provider::IconSami3`. Locally generated SAMI3 keeps `Provider::Sami3`.

Run both the app checks and the raytracer's synthetic grid tests from
the Trayzers checkout.

```sh
cargo test --locked --bin Trayzers archive
cargo test --locked --manifest-path ../trayzerses_raytracers/Cargo.toml --test archive_grids
```

The optional network test checks provider listings and downloads GIS
and WAM-IPE files.

```sh
cargo test --locked --bin Trayzers archive_live_downloads -- --ignored --nocapture
```

For UI and benchmark comparisons, set `TRAYZERS_ARCHIVE_FIXTURES` to a
directory containing the following unmodified files. Use **Copy folder
path** on an existing saved config to find the original file. Keep complete
ZIPs compressed.

| Local name | Example input |
|---|---|
| gis.nc | [TACC GIS, 1 January 2025 at 00:00 UTC](https://tacc.cwa.gov.tw/data-service/fs7rt_trops/level3/GIS/2025.001/GIS_Ne_IRI_RO_GPS_2025_001_00.nc) |
| ipe.nc | WRS ipe10, 24 December 2026 at 03:10 UTC. [NOMADS](https://nomads.ncep.noaa.gov/pub/data/nccf/com/wfs/prod/) rolls off older runs. If substituting a different epoch, verify that 3–4 MHz gives ground returns on the test path. |
| icon.zip | [NASA SPDF ICON SAMI3, 21 December 2019](https://spdf.gsfc.nasa.gov/pub/data/icon/l4/sami3/2019/) · v01r003, 14:00 UTC record of I-2 |

```sh
cargo test --locked --bin Trayzers archive_real_grids -- --ignored --nocapture
cargo test --locked --bin Trayzers archive_benchmark_matches_interactive -- --ignored --nocapture --test-threads=1
```

To test only one provider, append `::gis`, `::wam` or `::icon` to
the benchmark test name. Only that provider's file is needed. These tests
import the file into a temporary library, reopen it and compare the UI and
benchmark results for Method K. They exercise 3D single frequency, 3D
sweep, ray fan, homing and homing ranges. The fixed path runs from 40° N,
75° W to 40° N, 96° W. The tests use the grid's valid time and verify that
the selected model resolves to that time.
