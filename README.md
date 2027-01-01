<img src="packaging/Trayzers-256.png" width="84" align="right" alt="">

# Trayzers

A cross-platform desktop azimuthal-equidistant ("great circle") map for ham
radio, written entirely in Rust. The binary includes the Natural Earth
basemap, country data for search and slices, WMM2025 geomagnetic coefficients
and the GUI toolkit. Live feeds, terrain and OpenStreetMap tiles use
network downloads.

## Download Trayzers

Each download includes the raytracers and SAMI3. You only need Rust if you
build from source.

| System | Download | How to run |
|---|---|---|
| macOS, Apple silicon | [DMG](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-macos-arm64.dmg) | Open the disk image and drag Trayzers to Applications. |
| macOS, Intel | [DMG](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-macos-x86_64.dmg) | Open the disk image and drag Trayzers to Applications. |
| Windows, x86-64 | [EXE](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-windows-x86_64.exe) | Run the downloaded file. |
| Windows, ARM64 | [EXE](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-windows-arm64.exe) | Run the downloaded file. |
| Linux, x86-64 | [Executable](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-linux-x86_64) | `chmod +x Trayzers-linux-x86_64 && ./Trayzers-linux-x86_64` |
| Linux, 64-bit ARM | [Executable](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-linux-arm64) | `chmod +x Trayzers-linux-arm64 && ./Trayzers-linux-arm64` |

The macOS apps use ad hoc signatures and have no Apple notarization.
[GitHub Releases](https://github.com/jweisbaum/trayzers/releases/latest)
also provides ZIP and tar.gz archives, [license notices](https://github.com/jweisbaum/trayzers/releases/latest/download/Trayzers-NOTICES.txt)
and [SHA-256 checksums](https://github.com/jweisbaum/trayzers/releases/latest/download/SHA256SUMS).

![World view centred on 0°, 0°](docs/world.jpg)

## Features

- Large azimuthal-equidistant map, centred on 0° N 0° E at start.
  Every straight line from the centre is a true great-circle bearing, and
  every ring is a true distance.
- Collapsible left panel with:
  - UTC and/or local time clock
  - the two stations (a saved location, or a latitude / longitude or
    Maidenhead locator typed in)
  - view and layer toggles, grouped as Grids, Views, Map, Sun, Geomagnetic
    and Propagation (see the table below)
- Zoom with the scroll wheel or a trackpad pinch. The map
  never pans: the centre is always your station.
- Natural Earth I basemap, reprojected per pixel in parallel on the CPU, so
  it is correct right out to the antipode.
- Cursor readout of latitude, longitude, locator, bearing and distance.

## Keyboard shortcuts

Open **Settings → Shortcuts** to change a binding. Click a key and press
the new key or combination. Escape cancels, × clears a binding, and
**Reset all to defaults** restores the table below. Shortcuts work in the
map workspace and pause while you type or use a menu or dialog.

| Default key | Action |
|---|---|
| I | Toggle the interactive view |
| L | Toggle the location view |
| S | Toggle the slice panel |
| C | Toggle the timeseries charts |
| T | Toggle the time panel |
| Shift+A | Expand or restore the azimuth view |
| Shift+L | Expand or restore the location view |
| Shift+I | Expand or restore the interactive view |
| Shift+S | Expand or restore the slice panel |
| Shift+C | Expand or restore the timeseries panel |
| P | Switch between short and long paths |
| F | Switch between curved and flat Earth in the slice |
| N | Open the new raytrace editor. Use **Run raytrace** to start the calculation |
| X | Clear the map raster |
| R | Toggle rays across enabled layers |
| G | Toggle ground returns across enabled layers |
| A | Set station A to the location selected under **Settings → Station A at startup** |

Full-screen shortcuts also work on hidden views and panels. Press the
same shortcut again or Escape to restore the previous layout, including
which views were hidden. Use another full-screen shortcut to switch
directly to that view. Dragging an expanded view into its own window
keeps it enabled when it returns to the main window.

Slice controls require station B. Ray and ground return shortcuts are
independent. If any enabled layer shows the selected feature, the shortcut
hides it on all enabled layers. Press again to show it on all of them.

## Layers

Use the search bar at the top of the sidebar or press **⌘F** or **⌘K**
on macOS, **Ctrl+F** or **Ctrl+K** on Windows and Linux. Search for a layer
or setting by name, or try a filter like `dataset:WAM-IPE`, `units:MHz` or
`parameter:foF2`. Tab completes a field suggestion. Click a result or use
the arrow keys and Enter to reveal and highlight it. This leaves the current
raster and all layer switches unchanged. Escape closes search.

| Layer | Source | Notes |
|---|---|---|
| Basemap | Natural Earth I, 1:50m, shaded relief with water (public domain), downsampled to 4096×2048 | embedded |
| Radials, distance rings, lat/lon, Maidenhead | computed | radials are true great-circle bearings; rings are true distances |
| Location search | Natural Earth 1:50m admin-0 country polygons (public domain) | Highlights the selected country, including its islands |
| Land / sea mask | Natural Earth 1:50m land polygons rasterised to 2048×1024 | tints land dark and sea blue so salt-water hop points stand out. ITU-R P.832 conductivity data is not redistributable and is not included |
| OSM tiles | tile.openstreetmap.org, fetched on demand | cached under the OS cache directory; the basemap shows through where tiles are missing or offline |
| Day / night | Sub-solar point from a low-precision solar ephemeris, system UTC clock | shading follows civil to nautical twilight; updates every 30 s |
| Solar zenith angle contours | computed | χ = 15°…75° with cos χ, an absorption proxy; sub-solar point marked |
| Terminators at D / E / F height | computed | sunset lines at 70, 110 and 300 km; the band between the ground and F lines is the grey line |
| Geomagnetic lat / lon | WMM2025 degree-1 (dipole) terms with secular variation for today's date | centred-dipole frame; 0° geomagnetic longitude is the meridian through the geographic south pole |
| Magnetic local time grid | dipole frame + sub-solar point | MLT 12 is the geomagnetic meridian through the sub-solar point |
| Dip equator and inclination | full degree-12 WMM2025 field at sea level | 10° contours, dip equator bold; verified against NOAA's 100 published test values |
| Electron gyrofrequency | full WMM2025 field at 100 km | f_H = 27.99 Hz per nT, 0.1 MHz contours |
| Magnetic conjugate point | dipole frame | mirror of the centre's geomagnetic latitude; dashed path drawn to it |
| Hop rings, antipode, long path | computed | E hops at 2000 km, F2 hop bands at 3000–4000 km per hop; long-path bearings inside the rim; the cursor readout shows long-path bearing and distance |
| Take-off / arrival angles | terrain analysis result | with a terrain result, hop rings turn transparent where the elevation angle needed for that distance and hop count (mirror geometry, E at 110 km, F2 at 350 km) is below the terrain horizon at that azimuth |

| Terrain horizon | Mapzen / AWS Open Data terrain tiles (terrarium PNG), fetched on demand and cached | see below |

| Aurora probability | NOAA SWPC OVATION Prime, 1° grid | fetched every 5 min while enabled |
| D-region absorption | NOAA SWPC D-RAP highest affected frequency, 2°×4° grid | every 5 min |
| Total electron content, foF2 | NOAA SWPC GloTEC, 2.5°×5° grid; foF2 = 8.98·√NmF2 | every 10 min |
| WAM-IPE TEC, foF2 | NCEP NOMADS `wfs/prod` ipe05 files (real-time run while current, else the forecast run; CCMC iSWA mirror as fallback), 2°×4° grid every 5 min; foF2 from NmF2 | every 10 min, plus one grid per hour of today for the HF model |
| Ionosonde MUF(3000) / foF2 | prop.kc2g.com station summary (GIRO, NOAA/NCEI, BoM, INGV) | every 15 min; soundings older than 3 h hidden |
| Space-weather indices | NOAA SWPC: planetary Kp, Kyoto Dst, GOES X-ray and ≥10 MeV protons, L1 solar wind summary | status readout, every 5 min |

A live layer that is on but still without data says so in the map's top-right
corner ("WAM-IPE: fetching…", or the error); a feed that failed retries within
a minute, and turning a layer on fetches at once.

The WMM2025 model covers 2025.0 to 2030.0. Inclination and gyrofrequency
fields are recomputed about once a week from the secular variation.

OSM tiles are subject to the [OpenStreetMap tile usage policy](https://operations.osmfoundation.org/policies/tiles/).
The app identifies itself with a User-Agent, caps requests per view and caches tiles on disk.

## Views

Use the centered arrow on the inner edge of either menu to close or reopen
it. Sections start collapsed. Trayzers remembers your menu preferences,
station selections and raytrace setup between launches. A default station A
in Settings takes priority over the previous station A. Export completed
runs to keep their results.

Open **Time Panel** at the bottom of the left menu to choose UTC and the clocks
for each station. The time panel shows UTC at the top center, station A
on the left and station B on the right. Use the arrows between them to
swap the columns without changing station assignments. Each column scrolls
when you select more than three clocks. Turn off **Show time panel** to hide it and keep your clock choices.
If no selected clock can be displayed, pressing **T** or checking **Show time panel** turns on UTC.

The bottom bar flags visible map or slice layers whose valid times differ
from the current time by more than 30 minutes. A negative offset indicates
older data and a positive offset indicates a forecast. The offset shows up
to two units, from calendar years and months down to days, hours and
minutes. Hover to see all affected layers and their UTC times.

Enable **Map Panel → Map → Country outlines** for low-detail vector borders
and coastlines on the azimuthal map, Mercator map and globe. The data comes
from the bundled Natural Earth polygons and works offline.

Open **Map Panel → Views** in the side panel to toggle *Interactive view*
and *Location view* independently.

*Interactive view* puts a second map beside the azimuthal map with the same
layers. Use the two buttons above it to select a Web-Mercator map or a globe.
Both projections use the full panel. The globe opens to fill the frame.
Zoom out to see the whole Earth. *Go to A*, *Go to B* and
*Midpoint* (the last two when there is a station B) centre it on a station or
on the middle of the short path.

When a ray layer has visible lines, select **Globe** and turn on **3D rays**
at the bottom of the view. The globe draws each path at its recorded
altitudes, at the same scale as Earth. Soft shading darkens the rim and
makes high arcs stand out. The light stays above and to the left as you
rotate the globe, independently of the day/night layer. Bring the path
near the horizon for a side view. Earth hides sections behind it, while
high arcs can remain visible above the rim. Ground returns and heat maps
stay on the surface. Turn **3D rays** off to see surface tracks again.

Hover over a ray or an individual ground return to highlight its path and
see the launch angles, hop, modes, peak altitude and available link measurements.
The highlighted path includes earlier visible hops when the route can be
identified. At crossings, the nearest ray wins, with the topmost ray breaking
ties. This works on the azimuthal map, Mercator map, globe and both location
views. A heat map combines many returns, so only its visible ray lines can
be inspected individually.

*Location view* shows the surroundings of station A or B in 2D or 3D, as on
a location's page in the Library. You can toggle the map, elevation (DEM),
LiDAR scan, terrain horizon, noise sources, azimuth ring and each antenna
placement's pattern. The visible views share the window equally. Drag the
tab at the bottom of a view onto another view to reorder them.

- **Moving it.** Drag pans the Mercator map and turns the globe; scroll or
  pinch zooms (on the Mercator map about the pointer). The Mercator map never
  zooms out past the whole world or scrolls past its top and bottom
  (±85.05°); the globe keeps north up.
- **Layers.** Everything ticked in the side panel is drawn on both maps and
  both follow every change: the base map and its raster layers, the grids,
  the model output layer, saved locations, the search highlight, the
  slice path and stations A and B. Bearings, distance rings, hop distances
  and the edge of the azimuthal map are drawn around station A as the great
  circles and small circles they are.
- **Looking only.** Clicks on the right map do nothing: no station changes
  and no right-click menu. The pointer readout works as on the left.
- **Not drawn on the right:** the terrain horizon and take-off rings (they
  belong to the rim of the azimuthal disc), the terrain gating of the hop
  rings, and the model layer's legend (it is on the left).

`--interactive` and `--interactive-globe` open *Interactive view* at launch.
`--location-view` opens *Location view*.

## Geomagnetic maps

Three raster layers in the "Realtime geomagnetic" category, in the map's
raster picker and the slice's raster list. Each is downloaded in the
background every 5 minutes whether or not it is shown.

| Layer | `--layers` name | Source | Coverage |
|---|---|---|---|
| Magnetic disturbance ΔB (nT) | `geospace-db` | SWPC Geospace model (SWMF), `services.swpc.noaa.gov/products/animations/geospace/global.json` | Globe |
| Geoelectric field (mV/km), 1-D | `secs-efield-1d` | SWPC SECS geoelectric maps, `json/lists/rgeojson/US-Canada-1D/` | US and Canada |
| Geoelectric field (mV/km), 3-D | `secs-efield-3d` | The same with EarthScope 3-D impedances, `json/lists/rgeojson/InterMagEarthScope/` | Contiguous US |

- Geospace ΔB is published only as a picture; the app reads the values back
  from its colour scale, so they come in 20 nT steps and stop at 400 nT.
- SWPC published the SECS ΔB maps themselves (netCDF) only until June 2024;
  the geoelectric field worked out from them every minute is the live
  product, and it follows how fast the magnetic field is changing.
- Neither moves a ray: a few hundred nT is under 1 % of the main field.
  They mark where the electrojets and storm currents are disturbing the
  ionosphere (absorption, sporadic E, a disturbed F2 layer).
- Colours: clear under 4 % of the scale (16 nT, 4 mV/km), yellow to red at
  400 nT and 100 mV/km.

## Archived 3D electron density

In **Library → Ionosphere models → Add new**, enter a name and choose the
archive. Pick a **Date** or click **Latest date**, then choose a **Valid time**
in UTC. Changing the date clears the time. **Download** and **Use downloaded
day** require an explicit time. A successful download saves a fixed model config. The same volume is available in the map and
slice pickers, ray fans, homing, 2.5D and 3D maps, and every benchmark type.
Use **Copy folder path** on the saved config to find the original files.

| Model type | Availability and file contents |
|---|---|
| [GIS](https://tacc.cwa.gov.tw/data-service/fs7rt_trops/level3/GIS/) | Published hourly TROPS Level 3 files. The [TACC format description](https://tacc.cwa.gov.tw/v2/fileFormats_trops/GIS.xml) specifies the implicit geographic axes and density units. Trayzers preserves the original 51 × 73 × 72 array and uses a factor of 10¹¹ to convert its values to electrons/m³. |
| [WAM-IPE Archive](https://nomads.ncep.noaa.gov/pub/data/nccf/com/wfs/prod/) | Rolling WRS coverage. Only past valid times present in the listed ipe10 files are offered. The most recent cycle wins if two runs cover the same instant. The entire NetCDF is saved including temperatures and drifts. The seven ion densities sum to the electron density. **Import ipe10** accepts older local files. |
| [ICON SAMI3](https://spdf.gsfc.nasa.gov/pub/data/icon/l4/sami3/) | The full daily Level 4.4 ZIP is about 4.4 GB. All epochs and I-0, I-1 and I-2 fields stay in the original ZIP. The selected nominal UTC hour uses the I-2 geographic electron density at all 100 heights. The simulation clock can be a few seconds short of the nominal hour. Select the same day in another config to reuse the ZIP. |

The Library keeps the original files and a checksummed density cache in
`ionosphere_archives/<config-id>/` next to `ionosphere_models.json`.
The cache uses one float32 value per geographic node in electrons/m³.
The solver uses all levels, adding a vacuum boundary where the lowest
level is above ground. Archived density and solar geometry use the saved
UTC epoch. Other driver inputs use the app's quiet defaults. This is a
density replay, so it does not reconstruct historical absorption indices.

See the [archive verification guide](tests/ARCHIVE_GRIDS.md) for sample files and benchmark checks.

## Python raytracers

Register a local Python file or installed solver with its own interpreter in
**Library → Python Raytracers → Add Python raytracer**. Enable it there to
use it in **Raytracing**, **Live Verify** and **Benchmark**. Completed map and
slice runs are available in the layer pickers and **Graph Playground**. The built-in methods require no Python installation. See
[Python raytracers in Trayzers](docs/python-raytracers.md) for installation,
capabilities and examples.

SDK 0.1.1 adds optional multi-hop batches, shared density and magnetic
grids, and profiling. The original single-leg interface remains available.
For compiled CPU examples choose `entry:hamiltonian-numba` or
`entry:ionotrace-numba` after installing the optional example packages.
The latter interpolates a sampled magnetic field. Check results against
the original solver, particularly for small changes in arrival position.

## Raytracer benchmarks

Open **Benchmark** at the bottom right or start with `--benchmark`.
**Back** returns to the map. The older `--library benchmark` shortcut still
opens this page.

**Benchmark Configs** lists saved setups. **Results** below it lists individual
runs. The two lists scroll independently, newest first. **New benchmark**
opens a single-column editor with the
same settings and defaults as **Raytracing → New raytrace** and copies
the current saved stations and antenna placements. Choose a saved station A
for a **360 Degrees** fan. A distinct station B enables **Restrict to Station B
Azimuth** and **Homing**.

Choose one or more methods under **Raytracer**. For directed fans and
homing, **Both** runs the short and long paths separately. **360 Degrees** launches one fan per solver
and frequency. **Frequency Mode** accepts one frequency, a list or a range. The preview shows the ray count, 2D or 3D method, number
of passes and estimated time. Map resolution follows the fan.

**Save benchmark** returns to the list and fixes the UTC time for a model
that uses the clock. Choose **Edit** and **Use current time** to update it. Saved
snapshots and archives use their own timestamps. Live WAM-IPE uses the
latest available density at the start of each run. For a repeatable
density field, choose a saved WAM-IPE capture. A fixed time alone cannot
freeze observations a provider might later revise or remove.

Choose **Run** on the right of a saved setup to run each solver and path
separately with the same inputs. Finish or cancel any active raytrace or
Live Verify run first. Trayzers pauses background work before timing starts.
Only **Cancel benchmark** is available during the run. Cancelling stops the
queue and keeps the completed steps. A missing path is recorded and the
queue continues. After completion or cancellation, background work resumes
and the run appears in **Results**. The map, stations and ordinary raytrace
results stay unchanged.

Click a run in **Results** to see its results grouped by mode and path.
The back arrow returns to both lists. To remove a run and its plots, open
that run, choose **Delete result** and confirm. To remove a setup, open it
and confirm **Delete benchmark**. Its previous results remain available.

Each method row shows its slowest
compute phase and duration alongside raytrace and wall times. Raytrace
and wall times show seconds, adding minutes and hours for longer runs.
Other phases use milliseconds. The slowest phase excludes UI drawing,
scheduling and output storage. Overlapping solver calls count once.
Only **360 Degrees** tables include raster creation, which covers all layers
after signal scoring. Completed totals exclude failures and cancellations. Earlier timings include
projection in Raytrace and final map assembly in Raster creation.

Click a row for phase timings, warnings and the saved result. Change the
map layer and hover over a cell to inspect its values. Drag a spatial slice
to rotate it. For a multi-frequency run, select a frequency in the slice
or a frequency-specific or combined layer in the map. **Copy setup** uses
the recorded settings and current versions of the referenced stations and
model.

The app stores setups and summaries in `benchmarks.json` and compressed
outputs in `benchmark_results/` in the same configuration folder. Keep
both together when moving history. Opening a row loads the recorded output
without rerunning the solver. Earlier recordings have no saved plots.

## Expanding a panel

Use the corner button at the upper left of a panel or map to fill the
app window. Click it again or press Escape to restore the layout. You can
also expand an individual graph in Graph Playground or the Live Verify
results map.

To open a workspace view in a separate window, drag its corner button
outside the main window and release. You can detach the azimuth, location,
interactive, slice, timeseries and prediction views at the same time.
Each view appears once and keeps its settings. Close its window or click
the restore button to put it back in the main layout. If all maps are
detached, **Return all views to this window** brings everything back.

## Raytracer maps

Open **Raytracing → New raytrace** in the right panel. Choose the mode,
coverage and great-circle restrictions. Check one or more methods in
**Raytracer** or use **All methods**. Choose the density and ground conductivity
sources, review the launch count, 2D or 3D method and time estimate, then
click **Run raytrace**.

The count includes the selected methods, frequencies and arcs. For adaptive
fans and homing, the preview counts the initial grid. Refinement can add
launches. F searches for stationary paths without a fixed grid. The time
estimate starts with rough rates and uses recent timings for the same method,
model, geometry and compute setting during this session.

- Set **Mode** to **Ray Fan** to choose an **Azimuth Range**. **360 Degrees**
  launches rays in all directions from station A and creates both rasters
  and ray paths. Station A must be the transmitter.
- **Restrict to Station B Azimuth** launches along the selected
  bearing to B. **Homing** searches for paths reaching the receiver.
  Both options stay visible and disabled until station B is set to a different
  location from A. Both produce ray paths only.
- Directed fans and homing have **Path Options**. **Short Path** is the
  default. **Long Path** follows the other arc.
  **Both** creates separate results for each arc. Switch **Slice Panel → Path**
  to see the corresponding directed result.
- Under **Frequency Mode**, **Single Frequency** uses one carrier. **List** accepts MHz values
  separated by commas, spaces, semicolons or line breaks. **Range** takes
  a start, end and step in MHz and includes both endpoints. The app tests
  each distinct frequency once per method and arc, at 1 Hz resolution.
  Select individual results in **Map Panel → Rays** or **Slice layers**.

**360 Degrees** calculates rasters from station A to its antipode (180°)
at every zoom level. Zooming changes only the visible area. Atmospheric
inputs are fixed when the run starts.
WAM-IPE shares the app's downloaded density snapshot. Saved profiles
can use IRI-2026, NeQuick 2, E-CHAIM, a generated SAMI3 model, a
WAM-IPE Nowcast Capture or an archived grid.

- **Great-Circle or Non-GC** is the default. It uses 3D tracing and selects the strongest
  eligible arrival. **Non-great-circle only** uses 3D tracing and requires
  the path to reach the cross-track threshold. **Great-circle only** sweeps
  independent 2D planes around A.
- Most long paths require a higher **Max hops** setting. The receiver stays
  at its geographic position on both arcs.
- Each fan projects arrivals between neighboring launches. **Azimuth
  Increment** sets their horizontal spacing. The app uses the nearest
  whole number of equally spaced bearings and shows the resulting interval.
- A list or range keeps the full raster set at each frequency and adds
  a combined sweep. The sweep uses the highest-SNR frequency at each cell
  for signal and path metrics. Individual sets and the sweep share the
  same traced paths. Large sweeps require more memory and disk space.
- New maps default to **6 maximum hops** and **360 launch bearings** spaced
  1° apart. Elevations run from 1° through 90° in 1° steps, giving 32,400
  launches per fan. Trayzers sizes the raster from those launch counts.
  Each bearing adds a column and each elevation adds a range bin. The
  default raster has 360 columns and 90 range bins. **Density grid** controls
  the sampling of IRI-2026, NeQuick 2 and E-CHAIM. WAM-IPE and SAMI3
  keep their own geographic grids and altitude levels.
- **Adaptive launch sampling** adds rays near changes in
  arrival type, landing distance or gain. It uses up to three rounds and
  adds at most 1,024 launches per fan, capped at the size of the original
  fan. It keeps the receiver grid fixed. The editor shows the launch budget.
  This option is off by default because extra samples can change coverage
  and bounce counts.
- **Refine coverage gaps** adds one round of endpoint
  searches in empty cells next to returns or containing a sampled landing.
  It preserves existing arrivals and fan bounce counts. The extra searches
  can be slow. Refinement is off by default.
- The editor shows the planned pass count per arc. **Cancel** preserves prior maps.

Single-frequency runs offer 22 layers, plus a route comparison for **Great-Circle or Non-GC**.
The combined sweep adds eight more
for up to 31 layers. These include MUF, FOT, Best band by location, Usable
window width, SPROB and the three failure percentages.

Completing a new raytrace leaves the current raster selection unchanged.
To display **Reliability** or another result, open **Map Panel → Raster layers**
and search for `raytrace` to see all completed outputs for the current
station A. Each entry includes its run
number, method, direction and carrier or sweep label. For example, `parameter:snr dataset:raytrace #2`
finds SNR for each method in run 2. Empty outputs are marked in the list.

The selected layer's valid time appears below the picker. Adjust transparency
and thresholds in **Layer options**. Hover over the map for the cell value,
frequency and link details. Choose **None** or a different layer to hide it.

In **Raytracing**, expand **Details** to review a run or use **×** to remove its
outputs. Moving A or switching A to receive hides the affected maps. Runs
last for this session.

### Ray paths on the maps

Open **Map Panel → Rays** below **Raster layers**. The section becomes
available when a completed or imported run contains paths. The optional **Raytrace name** in the new raytrace form applies to all
solvers and frequencies in that run. Search by name, run number, dimension,
solver or frequency. Combine fields such as
`raytracer:K frequency:14 model:WAM-IPE path:short`. Type a field name
to see suggestions. Other fields include `mode:`, `scope:`, `restriction:`,
`power:`, `hops:`, `elevation:`, `terrain:`, `soil:`, `name:` and `run:`.
The slice layer search offers the same ray fields. Use `frequency:` for a
ray's carrier. Parameter and unit suggestions apply to scientific layers.
Check multiple results to compare their ground tracks on the azimuthal
map, Mercator map, globe or Location view. Each
result stays at its original coordinates, independent of the selected
raster and slice. Use **×** to hide an overlay.

Choose **Points** or **Heat map** above the enabled layers. **Points** lets
each layer color its ground returns independently. **Heat map** combines
all visible returns from all enabled layers, counting coincident points
separately. Warmer colors indicate more returns in the same area. The
scale adjusts to the busiest visible area as you pan or zoom.

Expand **Ray options** under a layer to change its line width, transparency
and colors. **Show rays** and **Show ground returns** work independently.
For example, turn off **Show rays** and turn on **Show ground returns**
to see just the reflection points. **Color rays by** and **Color ground
returns by** offer the layer color, signal strength, path loss, absorption,
group delay, launch angle, hop number, polarization and propagation mode.
Numeric scales use the visible data in each layer. **Propagation mode**
uses the same colors for each mode across maps, ground returns and slices,
even when filters hide other modes. Gray marks missing values.

Use **Filters** for the paths and **Ground return filters** for the points
that appear on the map or contribute to the heat map. Each set has its own
**Reset filters** button. These settings only affect the display.

- Check a measurement to set an inclusive range for signal strength (dBm),
  path loss or absorption (dB), group delay (ms), or launch azimuth or
  elevation (degrees). Enter 350° to 10° to include bearings across north.
  **Takeoff gain** and **Arrival gain** appear when the corresponding
  antenna gain was recorded. A range excludes rays with no reading.
- Set **Minimum hop number** and **Max visible hops** to the same value
  to isolate one hop. **Remove escapees** hides legs reported as escaping
  the ionosphere. Select great-circle or non-great-circle paths by their
  cross-track deviation.
- Filter polarization (O, X, scalar or unreported) separately from
  propagation mode. A mode such as 2F2 describes the hop count and
  estimated reflecting region. **Mixed** paths visit both E and F2.

The **Rays** checkbox in Location view hides or shows the selected overlays
there. In 3D, the view uses the stored ray heights near the station. Use
**3D rays** on the globe, a slice or Graph Playground to see the full paths.

### GPU acceleration

Use **Settings → Compute Backend** to choose how Trayzers runs raytracing,
map link scoring, benchmarks and SAMI3 field steps and profile sampling.
The choice is saved and takes effect when the next job starts. A benchmark
keeps the same choice for all its steps.

- **Auto** is the default. It tries CubeCL, direct wgpu and then the CPU.
  Small signal calculations can use the CPU directly.
- **Force GPU** requires hardware acceleration. If neither GPU implementation
  can run a calculation, the step reports an error. CPU-only stages such as
  exact verification still run.
- **Force CPU** skips GPU acceleration for these calculations.

The compute setting is independent of map rendering. With OpenGL 3.3
or OpenGL ES 3.0 and later, the globe keeps ray paths on the GPU as you
rotate and zoom. All three maps reuse the rendered ray overlay while the
view and ray settings stay the same. If GPU drawing is unavailable,
Trayzers projects the paths on a CPU worker.

Existing SAMI3 snapshots keep their original data.
Benchmark history records the requested setting and the devices used for
each method. Expand a row to see raytracing and link scoring separately.
Older runs without hardware measurements show **Unknown**.

Every build includes both GPU backends, even with `--no-default-features`.
CubeCL uses its own wgpu runtime. Direct wgpu submits shaders independently
of CubeCL. Both use Metal, Vulkan or DirectX 12 on compatible hardware.
If an adapter is missing or a dispatch fails, the next backend can finish
the work. Even a single ray can use the GPU. The selected method and
density source must have a matching device implementation.

In Auto mode, set `TRAYZERS_RAY_BACKEND=cpu` to run the raytracers and link scoring on
the CPU. Use `wgpu` or `cubecl` to select one compute backend with CPU
fallback. These settings leave map rendering and ionosphere generation alone.

**Frequency sweeps** use the same frozen ionosphere across carriers.
The app sizes each window from the logical processor count, available
memory and estimated storage for patterns, trajectories and map cells.
Within each window, the shared pool schedules searches
as workers become available. Compatible rays share GPU submissions across
frequencies. The app combines results in frequency order and keeps
antenna patterns, noise and operating frequency selection separate.
A fixed carrier still takes one pass per method. See the
[frequency scheduler](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/ACCELERATION.md#multiple-frequencies)
for forward sweeps and adaptive searches.

**CPU tracing** uses one Rayon thread pool across all 16 methods in 2D,
2.5D and 3D. Independent frequencies, launches, receiver searches and
homing seeds can run concurrently. The same CPU routines handle fallback
from the GPU. The default uses all available logical processors. Four-lane
SIMD accelerates launch directions, section and geographic interpolation,
and plasma calculations where samples are independent. Each ray still
advances in order. See the [per-method CPU details](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/ACCELERATION.md#cpu-work-sharing).

A slice reports its GPU backend in the layer details. A run can use both
GPU backends if only some kernels work through CubeCL.

- **Fan tracing** supports plotted and compact A–E, G–I and K–P rays in
  2D, 2.5D and 3D. Launch grids include the horizon and zenith when selected.
  E estimates spreading from four neighboring rays and narrows their
  launch angles near the penetration boundary. G uses C in a horizontally
  varying 3D field and spherical Snell quadrature elsewhere. When A, B, G or H
  encounters a profile outside its approximation, both implementations
  restart that whole leg with C and mark the substitution.
- **Homing** uses GPU rays for launch discovery, corrections and final
  trajectories for the same forward solvers. F can use GPU angular
  integrals and verifies stationary paths with the scalar GPU solver.
  J uses device estimates and high-precision CPU integration for diffraction.
  The host checks endpoint distance, mode history, terrain and route
  classification. J batches receivers on a common bearing and verifies
  the two arrivals separately before computing the diffraction result.
- **Single-frequency ensembles** reuse matching GPU trajectories within one frozen model
  and frequency. The scalar C ray can also supply the center of E, G in
  a varying volume and the C substitutions of A, B and H. D and I can
  share matching mode histories. Each method scores its own results.
- **3D maps** read and store full trajectories for graphing and export.
  The former `HF_MAP_COMPACT` override no longer applies to these runs.
  See the [GPU measurements](docs/sky-speedups.md) and the
  [original full-sky survey](docs/sky-bench.md).
- **Numerical limits** apply to individual rays. The device uses single
  precision, refines steps and resumes long paths from checkpoints.
  Difficult legs get up to two GPU restarts. Unresolved legs, including
  search probes, produce no arrival and never trigger a CPU replay.
  Near penetration, small differences in launch angle can move a landing
  by many kilometres.
- **Signal calculations** can use the GPU for every method, including
  the reverse link and delayed paths at the operating frequency.
  Each receiver keeps its local noise figure.
- **SAMI3 generation** can use the GPU for seven-ion field-line physics
  and for the final geographic profiles. Saved runs report both choices.
  GPU transfers and validation can make smaller simulations slower.

All five electron density sources can supply both GPU backends in 2D
and 3D. D, I, 3D K and L–P can sample WMM2025 on the GPU.
L–P use cubic interpolation of Earth-fixed field vectors. All frequencies
and methods in a run share the same electron density snapshot.
See the [library's numerical limits](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/ACCELERATION.md).

### Reading the rasters

- **Operating frequency** shows only cells with an unblocked return. A fixed
  carrier gives one color. Select **Use best frequency per cell** to see
  the frequency that maximizes SNR at each receiver. Weak returns remain visible.
  Check **Reliability** to see how likely a return is to meet the SNR target.
- **Signal** uses A's selected antenna and orientation, or 0 dBi if unassigned.
  Each receiver is isotropic with rural, galactic and atmospheric noise.
  The strongest path supplies transmit gain (TGAIN), net loss including
  antenna gain, dBW, S-units (capped at S9), SNR and both elevation angles.
  When collision loss is unavailable, slices and maps use the app's
  quiet D-region estimate at both crossings of each hop. It depends on
  solar zenith, solar activity, obliquity and the local magnetic field.
  It excludes extra flare and auroral absorption.
  **Best TX antenna** ranks saved placements at the operating frequency
  using the horizon at each height. The 0 dBi fallback only appears
  when no real placement is available.
- **Blocked by TX terrain** marks cells with modeled arrivals that all fail
  A's launch horizon. Enable terrain and download A's profile first.
  **Mode** uses the hop count and apex heights. Apexes below 150 km count
  as E, higher ones as F2, with mixed paths labelled separately.
  **Number of bounces** counts ionospheric turns. The two bounce-point
  rasters count projected turns and intermediate ground reflections at
  their actual locations. They count all sampled carriers when **Use best
  frequency per cell** is enabled, and the operating carrier otherwise.
- **Reliability** estimates the chance that a modeled path meets the required
  SNR with 8 dB Gaussian variability. A missing return scores zero.
  Percentage maps keep a fixed 0–100 scale across runs.
  **RPWRG** gives the power change in dB needed to meet the target.
  A negative value means excess power. **Minimum TX power** expresses the
  same target in watts and can exceed the transmit limit.
- **SPROB** multiplies reliability by the app's log-normal MUF
  availability estimate. **MPROB** estimates the reliability of a second
  arrival at least 0.3 ms apart and within 10 dB of the strongest. These
  estimates depend on frequency and ray sampling. At the
  sampled MUF the availability term is 0.5, even if the strongest signal
  easily meets the SNR target. A missing primary path leaves both layers blank.
  The terminology follows the
  [VOACAP User's Guide, table 6.1](https://www.greg-hand.com/manuals/VOACAP%20Users%20Guide.pdf#page=91).
  The [VOACAP FAQ](https://www.voacap.com/2023/itshfbc-help/voacap-faq.html)
  discusses limitations of the original service-probability output.
- **MUF** is the highest tested frequency returning before terrain screening.
  **FOT** is 85% of that value. **Best band** ranks sampled amateur bands by
  SNR and gives a frequency where only off-band samples return.
  **Usable window width** spans the widest consecutive group meeting the
  reliability goal. Zero means no adjacent pair met the target. A blank
  cell had no unblocked return in the scan. The HF preset adds ten frequencies
  from 1.9 to 28.5 MHz. Use **Custom** for closer spacing.
  All four quantities depend on
  sample spacing and scan limits.
- **Asymmetry** is reverse minus forward reliability in percentage points.
  It assumes reciprocal propagation, using A's receive noise and the
  configured remote power. Positive means A is more likely to hear the
  remote station.
- **Great-circle vs non-great-circle** shows the strongest unblocked
  arrival on the selected arc in **3D** with **Either** selected. Teal
  indicates great-circle and purple indicates non-great-circle. At a given
  receiver and frequency, the stronger signal has the higher SNR. Gray
  marks tied routes or an undefined great-circle plane. For J the stronger
  ray in the winning pair supplies the route, as it does for the angles.
- **Long vs short path** compares the modeled chance of meeting the required
  SNR on the two arcs at the same frequency. Blue favors short path and
  orange favors long path. Deeper colors indicate larger differences.
  Hover for the lead in percentage points. For example, 80% short and 55%
  long gives a 25-point short-path lead. A missing arc scores 0%, and
  the tooltip identifies a lone return. Cells with no returns are blank.
  **Long minus short path** shows the separate power difference in dB when
  both arcs return. Both comparisons reuse the current pass. A best-frequency
  sweep uses the carrier chosen on the selected arc and leaves cells blank
  where no carrier was selected.
- **Reason for lack of connection** colors cells below the reliability target.
  **Failure counts by reason** lists the totals. Hover over any map layer
  at a failed receiver to see its reason and a suggested check. Cells that
  met the target are blank on the failure layer.
  - **Returns fell short** and **Returns overshot** compare the cell with
    the sampled landings in its bearing sector, including those beyond the
    map edge. **Coverage gap** means the sampled range overlaps the cell but
    no path was verified at its center. Finer sampling can change these results.
  - **Other arc only** means a path reached that receiver on the opposite arc.
    **Route filtered out** means the same 3D fan covers that cell when both
    great-circle and non-great-circle paths are allowed.
  - The map also identifies terrain blockage, insufficient SNR, empty
    sectors, missing ground returns, incomplete searches, elevation exclusions
    and missing stationary paths or ray pairs. These are observations from
    the model. They cannot establish a physical cause for a real-world outage.
  - With **Use best frequency per cell** enabled, **Varies by frequency**
    means all carriers failed to supply a path and the reasons differed.
    Turn the sweep off to inspect a specific carrier. The three sweep
    percentages still group failures by terrain, no path and inadequate SNR.
    Terrain percentage requires a terrain profile.

See the [raster verification report](docs/raytracer-map-audit.md) for
individual checks, measured differences between runs and limitations.

## Slice view

Set station B on the map or in the station picker to open the vertical
profile from A to B and enable the **Slice Panel** menu. Clearing B hides the
panel, disables the menu and clears the map path. If the stations
coincide, choose a different endpoint before tracing.
The horizontal axis measures great-circle distance from A. Heights use
station A’s ground as the reference. Choose *Curved* or *Flat* under *Earth*
and use *Height range* to switch between automatic and fixed scaling.

Under **Slice Panel → Slice layers**, open **Select layers…**.
Type a name or combine fields, for example `dataset:WAM-IPE units:km` or
`parameter:foF2 dataset:GloTEC`. Click a suggestion or press Tab to complete it.
The dropdown stays open while you check layers. Press Escape or click outside
to close it. Use × in **Enabled** to hide a layer. Slice selections are
independent of the map layers.

- *Terrain at A* and *Terrain at B* each show the local ground profile and
  horizon ray along the selected path. Where profiles overlap, the nearer
  endpoint takes precedence. The tooltip identifies the sea level reference
  outside profile coverage. Use *Download data* for an unsaved point.
- *Path soil conductivity* offers **SoilGrids 250 m + ECMWF** (the default)
  and **Average land / sea**. The combined option takes conductivity from
  the nearest valid SoilGrids sample within 30 km. At those sites, ECMWF
  moisture can update relative permittivity. Unsampled land uses 5 mS/m
  and seawater uses 5 S/m. Hover over the strip to see both properties and
  their source. The picker controls the display only.
- Choose a model for each D, E and F band. Search for *height only* to
  overlay multiple models’ peak heights. Hover over a band or line to
  compare heights and frequencies at the same distance. Hovering over
  mirror hops, crossings, strips and other features shows their values too.
- `--slice-layers a,b,…` enables layers at launch using the names from
  `--layers` plus `soil` and `borders`. The latter marks crossings of country
  borders using Natural Earth 1:50m land boundaries.

Every layer that is on appears in the slice in the form that fits a profile:

- ground strips just above the surface for land/sea, day/night and the
  climatology noise maps
- lines at the height a map layer belongs to, coloured by its value: foF2
  (GloTEC, WAM-IPE, CCIR, URSI-88) at the F2 peak height, median foEs at
  110 km, aurora probability at 120 km, D-RAP absorption at 75 km, and one
  line per TEC layer stacked above the F layer from 520 km (TEC is a total
  through the whole ionosphere, so its height is a drawing convention)
- ticks on the ground where the path crosses latitude and longitude lines,
  Maidenhead fields, country borders, geomagnetic latitudes, magnetic local
  time meridians, dip-angle contours, solar zenith angle contours, distance
  rings and E-hop ranges; the antipode at the far end
- F2 hop bands as shaded distance ranges, and E and F2 hop paths as arcs via
  110 km and 350 km (dimmed where the terrain rules out the take-off angle)
- the D, E and F layer heights, bright where sunlit and dim where dark
- the GloTEC and WAM-IPE hmF2 heights coloured by foF2, and nearby ionosonde stations at
  their hmF2 with MUF and foF2
- the electron gyrofrequency along 100 km, the conjugate point if the path
  passes it
- from the terrain analysis: the terrain itself, the horizon ray for this
  azimuth and the take-off angle ray

A cyan ring marks station B on the map, and a tick marks it in the
slice. Under **Slice Panel → Path**, choose the short path to B or the long
path through the antipode. The map shows the long path as a solid line
out to the edge and a dashed return leg. In the curved slice a path
keeps its true angle, so a long path wraps round the earth as a ring
with the gap between its two ends at the bottom. The height
exaggeration is reduced for such paths so the ring stays recognisable.

*Path midpoints* marks the selected path’s midpoint on the map and in the
slice. Hover over the tick to see its position and locator.
`--slice-midpoints` turns it on at launch.

Scroll or pinch over the slice to zoom about the pointer. Drag to pan in
2D. When a visible raytrace uses **Either** or **Non-great-circle only**,
the slice opens at an angle. Drag horizontally to turn all the way around
the path and vertically to tilt up or down to 90°. Shift-drag or right-drag
to pan. **Side** restores the original profile, **End** looks from A toward
B, **Top** looks down on the tracks, and **3D** restores the oblique angle.
These buttons preserve zoom and pan. Double-click or use **Reset** to fit
the plot again. Hide the last 3D trace to return to ordinary 2D controls.

The two views track each other: hovering the slice puts a cyan dot on the path
on the map at that distance, and hovering the map marks the corresponding
distance along the path in the slice. The slice readout gives distance, height,
ground height and the latitude, longitude and locator of that point.
Use *Show slice panel* to hide or reopen the panel while keeping station B.
To open it at launch, set B with `--slice-target LAT,LON` or
`--second NAME`. With `--slice-target`, use `--slice AZ` to override
the bearing. Use `--slice-flat` for a flat earth and `--slice-long` for
the long path.

### Electron density in the slice

In **Slice layers**, search for **Electron density** and check a source.
The picker offers the shared WAM-IPE nowcast, WAM-IPE captures, saved
IRI-2026 configurations with electron density enabled, NeQuick 2, E-CHAIM
and generated SAMI3 snapshots. Selecting a source opens the slice. One density background
is visible at a time, behind any enabled rays, bands and height lines.

The colours use the same logarithmic scale for all sources. Hover to read
electrons per cubic metre and plasma frequency in MHz. Blank areas indicate
missing coverage. **Auto** shows at least 500 km while density is visible.
Choose **1,000 km** to see the full sampled height range. The density
updates with the path, model settings or source data. Existing raytraces
keep their original run time, so run them again to compare with a new profile.

At launch, use `--slice-layer density=wamipe` or
`--slice-layer "density=My saved model"`.

### Slice raytraces

To display a completed or imported map run, use its original
station A, set station B and open **Slice Panel → Slice layers**. Under
**Raytraces**, check any combination of runs, solvers and frequencies.
Open **Layer options** below the enabled list and expand the layer to
change its display settings. Each job has the same ray **Filters** as the map
and keeps its own settings. Ground reflections are part of the plotted rays,
so the slice has no separate point controls. Great-circle sweeps use the
nearest recorded plane. For 3D map runs, use **Azimuth range** to include recorded rays launched on either side of
the A–B bearing. The default is **±5°**. Each layer lists the actual launch
bearing or the range and number of bearings found. Set the range to **0°**
to use only the nearest recorded bearing within half the sampling interval.
If no launch falls in the selected window, widen it in **Layer options**.
For directed 3D runs, the slider filters the recorded launch bearings.
The **Azimuth** filter further limits those bearings by absolute compass angle.

Moving B or switching between **Short** and **Long** updates the selection
without running the solver again. The plot clips rays at B and preserves
their sideways displacement in the rotated view. A ray that crosses the
edge of the plot may land beyond B.

Enable **Only show arrivals** and set **Radius** around station B
in kilometres (initially 50 km) to filter by ground return. A matching
arrival keeps the earlier hops that lead to it. This affects only the
slice display. New fans and homing searches default to 1° increments
in elevation and azimuth.

Under **Raytracing → New raytrace**, choose **Homing** or **Ray Fan →
Restrict to Station B Azimuth**. Set the great-circle restrictions and direction, choose
the solver and electron density source, then click **Run raytrace**.
A directed run opens the slice and adds a checked layer for each successful
method and frequency. Repeat to compare methods, frequencies or profiles.
New slices, raytrace rasters and Live Verify start with **K · PHaRLAP-like** selected.

Selected methods share one density snapshot for the same path. Each method
appears separately in the results and uses the same GPU selection as a single run. Hover over a method's layer to see whether it
used CPU tracing, CubeCL or direct wgpu. A–E, H, I and K–P can plot GPU
trajectories in either geometry. F and J perform endpoint searches.

For per-method timings, start the app with
`RUST_LOG=Trayzers::raytraces::solve=debug`. The log shows the
frequency, elapsed solver time, successful dispatch counts for each GPU
backend, accepted GPU legs and CPU work. F can use GPU angular integrals
without any GPU legs. In a range scan the log covers every frequency,
while the layer describes the winning path.

The following Rust solvers are available in both the slice and map pickers.
Each uses the current density, field and ground sources. They run without
a Python installation or upstream executables. The linked notes give the
reference versions, tests and differences from upstream.

| Method | How it traces the ray |
|---|---|
| [L · AU-Ray](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/AURAY.md) | Switches between two propagation equations and follows the stronger reflected mode at each ground bounce. |
| [M · IONORT](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/IONORT.md) | Predicts and corrects each step in group range, starting with Runge–Kutta steps. |
| [N · IonoTrace](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/IONOTRACE.md) | Uses the OT 75-76 equations. Can integrate collisional loss if given a collision profile. |
| [O · AutoNVIS](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/AUTONVIS.md) | Traces index gradients with a changing field angle. Corrects upstream units, wave labels and bending direction. |
| [P · PyRayHF](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/PYRAYHF.md) | Uses the spherical 2D gradient solver with distinct phase and group indices. The app adds 3D propagation. |

See [GPU acceleration](#gpu-acceleration) for eligible searches and fans.
The layer details report whether the GPU helped. For a range scan the
summary describes the winning frequency.

**Great-Circle Restrictions** applies to all checked methods.

| Great-Circle Restrictions | Solver | Paths shown |
|---|---|---|
| Great-circle only | 2D | Rays constrained to the slice plane |
| Non-great-circle only | 3D | Paths reaching the cross-track threshold on either side of the plane |
| Great-Circle or Non-GC (default) | 3D | All qualifying paths, including ones that stay in the plane |

A directed fan launches along the selected bearing even when a 3D path
subsequently bends away from the great circle. Use **Homing** to search
specifically for arrivals at the receiver.

The **Cross-track threshold** defaults to 5 km. The solver measures the
largest sideways displacement along the path, including intermediate hops.
For a fan the reference is the slice bearing. For homing it is the great
circle through the transmitter and receiver. An earlier hop remains visible
when it leads to a later qualifying hop. A strict search without a qualifying
path reports no result.

The rotated view stays centered on the selected short or long arc from
A to B. The ground surface shows the embedded Natural Earth basemap along
this arc. By default it spans the visible rays’ sideways offsets. The
cross-track scale adjusts independently of distance and height so even
small deviations can be seen. **Wider map** shows more geography around a
narrow route. **Fit rays** restores the original width.
A faint dashed line shows each off-plane
ray’s ground track. With more than eight rays, hover to see the individual
track. The tooltip gives the local offset looking from the transmitter,
launch bearing, path class and peak cross-track distance. Hovering a ray
also marks its position along the reference path on the map.
Terrain and electron density remain profiles in the A–B plane. When that
plane turns edge-on, its overlays and labels hide to keep the rays visible.
Turning the view uses the stored ray coordinates and requires no new trace.
**3D bearing search** adjusts the search span for receiver paths. Wide searches
and dense frequency scans can take longer, especially with multiple methods.

- F and J require **Homing**. G is available only for **Great-circle only**
  because a geographic 3D field would cause G to fall back to C.
- Each method and arc has its own row. Open **Details** to inspect its
  settings, method, duration, retained rays, segments and raster counts.
  **Sample data** measures the uncompressed trajectory, ionosphere and
  raster samples. File compression and metadata change the export size.
  Earlier imports may lack timing. Use **New raytrace** for another run.
- Tracing interrupts background calculations and refreshes. Interrupted
  jobs restart after the batch finishes, fails or is cancelled. A cancelled
  batch leaves previous results intact. If a solver fails, the other
  successful results remain available.
- **Ray fan** launches rays from A across a range of elevations. Reduce
  the launch interval for more rays or set both elevations equal for one.
  A–E, G–I and K–P support this mode.
- **Homing** traces from the selected transmitter to the receiver.
  If B transmits, the plot still measures distance from A and counts
  hops from B. Choose a point short of the exact antipode for an
  unambiguous bearing. **Elevation start** and **Elevation stop** limit
  the takeoff angle at the transmitter (1° to 90° by default). Set them
  equal to try a single elevation. **Elevation increment** sets the initial
  spacing (default 1°, adjustable from 0.05° to 90°). Both endpoints are
  included even if the last interval is shorter. The solver can refine
  between these angles inside the selected range. The bounds apply only to
  the initial launch, so later hops can reflect at other angles.
  The solver samples more finely near grazing angles,
  changes between returning and escaping rays, and turns in the landing
  distance. Narrow paths can still be missed. Reduce the increment to
  check for them. The target tolerance sets the acceptable miss distance.
  F and J always require an endpoint. F searches for stationary paths.
  J needs a pair of rays near a skip edge to evaluate the Airy field.
  If homing finds no path, check the message for terrain blockage,
  no sampled ground returns, or returns falling short of or beyond B.
  If the rays overshoot B at night, try a lower frequency.
- **Homing → List** or **Range** runs the selected method at multiple frequencies
  on one snapshot. Each frequency uses the selected elevation start, stop
  and increment. The default scan covers 3–30 MHz in 1 MHz steps,
  including both endpoints. Narrow the interval and reduce the step to
  check a promising band. Only the sampled frequencies have been tested.
  Gaps in the verified or qualifying samples split the reported ranges.

  Each row shows the estimated chance of reaching the required SNR at
  the power limit, and the power range that meets your target. Defaults
  are 90%, 100 W and −10 dB SNR in 3,000 Hz. Adjust the SNR and bandwidth
  for your signal. The estimate uses the strongest verified path (the
  strongest pair mean for J), both antennas and the receiving station's
  noise profile, with rural noise as the fallback. It assumes 8 dB
  standard deviation in signal level and is conditional on the modeled
  path. It does not predict how often that path will exist.

  The report highlights the frequency with the highest SNR at the power limit.
  Each successful frequency remains available in **Slice layers**.
  **Below target** means the model found a path but the limit was too low.
  Hover over **Unavailable** for the reason a sample could not be scored.
  **Use best** or **Use** opens a new single-frequency Homing solver draft
  at the lowest listed power, or at the limit if the target was missed.
  Reopen the table with **View ranges** on the layer. Cancelling a scan
  or finding no usable paths leaves the previous layer intact.
- **Transmit power** in Ray fan and Homing solver defaults to 100 W and
  accepts 0–1,500 W. Hover over a ray to see estimated received power
  in dBm at its landing or homing
  endpoint. J reports the averaged field
  power for the pair. At 0 W, paths are drawn and marked silent.
- **Antenna patterns** follow the station placements selected at Run.
  Homing uses both the launch and arrival directions to calculate gain.
  A fan uses A's antenna with an isotropic receiver at each landing.
  A station without a placement has 0 dBi gain. The worker solves the
  antenna model at the trace frequency and with the station's ground
  when the saved pattern does not match. Free-space models remain in
  free space. Hover over a layer to check placements and over a ray
  to see the corresponding gains. The patterns affect signal levels,
  while the terrain horizons determine which arrivals are blocked.
- **Color rays by** changes the selected slice raytrace immediately. Choose
  **Raytrace** for the original colors, or compare signal strength (dBm),
  path loss (dB), ionospheric absorption (dB), group delay (ms), launch
  angle (°), hop number or **Propagation mode**. The mode legend shows
  the estimated region and hop count, such as **1E** or **2F2**. **Mixed**
  means the path visits both regions. Hover over a ray to see its mode.
  Numeric legends scale to visible rays in the layer and stay fixed as
  you pan and zoom. Yellow means stronger signal, lower
  loss or absorption, or a higher value for the other measurements.
  Gray marks unavailable values. Hover over a ray for its reading.
  Fan colors use each landing. Homed paths use the end-to-end values
  on every leg, except that hop number changes at each reflection.
  Path loss is the net loss including antenna gains, spreading, absorption
  and ground reflections. It remains available at zero transmit power.
- **Ground conductivity source** controls loss at intermediate ground
  reflections. **SoilGrids 250 m + ECMWF** (the default) uses the closest
  saved station or cached SoilGrids reflection sample within 30 km on land.
  Conductivity stays at the SoilGrids estimate. The solver uses ECMWF
  moisture for relative permittivity when available and keeps the sample's
  permittivity otherwise. Land without a sample uses average ground.
  **Average land / sea** uses fixed values. Both use seawater over the ocean.
  Each run takes its own snapshot of the ground data used by the slice strip.
- **Use terrain horizons** checks available launch and endpoint profiles.
  The solver reflects rays on a sphere. D, I, 3D K and L–P launch both
  ordinary and extraordinary waves. The latter use dashed lines. The
  scheduler advances both first hops before their descendants, so a
  branch budget cannot be consumed by the ordinary wave alone.
  Section homing samples WMM2025 every 1° along the great circle and
  every 10 km in height. GPU magnetic tables and the app's WMM
  dip and modified dip grids use 1° latitude and longitude spacing.
  Direct CPU evaluations follow the actual trajectory. Magnetic searches can
  still take over a minute. Increasing the elevation increment tests fewer
  angles and may miss some paths.
- Hover over a curve for path details or over a layer for its model,
  time and run summary. The × beside **Details** deletes the run.
  The × in **Enabled** only hides the layer.

Switching between flat and curved views or panning the slice keeps the results.
Changing the path hides traces for the previous path. Return to that
path or run the layer again. Traces are kept for the current session.

**WAM-IPE** uses the app's current NOMADS `ipe10` density profile.
The picker shows its valid time in UTC. Starting a trace makes no download.
The trace keeps the profile it started with even if a refresh arrives
during the run. Run the layer again to use a newer profile. The solver
tapers density to zero below the lowest level. If only the iSWA peak
maps are available, wait for NOMADS or choose a saved config.

**Library sources** include saved NeQuick 2, IRI-2026 with electron
density enabled, E-CHAIM, generated SAMI3 configs, WAM-IPE captures
and archived grids.
NeQuick 2 is a menu option only when saved. It also supplies the background for missing
E-CHAIM or SAMI3 samples. The layer reports how many samples needed it.
The run stops if the selected model has no coverage on the sampled grid.

**Raytracer inputs** are independent of the displayed density image.
The CPU and GPU use the same source samples for single and ensemble runs.

- WAM-IPE uses every latitude, longitude and altitude in the downloaded
  file. Its electron density is the sum of seven ion densities.
- SAMI3 uses the generated geographic snapshot at its original heights.
  The repeated longitude at the seam counts once. The solver converts
  cm⁻³ to m⁻³ and uses NeQuick 2 below the snapshot and at missing samples.
- IRI-2026, NeQuick 2 and E-CHAIM produce profiles on request. The 2D
  solver samples 1,152 positions around the great circle at 1 km height
  intervals. A 3D slice uses the default 5° geographic sampling with finer
  height spacing near the E layer.

All traces use WMM2025 and stop at 1,000 km. Higher source levels stay
available for interpolation near the ceiling.
See the [method guide](https://github.com/jweisbaum/trayzerses_raytracers/blob/main/README.md#choose-a-method).

## Realtime space weather

Open the drop-down in **Raster layers** to choose a map or a calculation.
Each raster lists the parameter, the model or dataset in parentheses, and
the units, as in **foF2 (GloTEC) MHz**. A saved model also includes the
configuration name inside the parentheses.
Type any words to search layer names, descriptions and categories, or choose a field
such as `dataset:`, `units:` or `parameter:`. Click a suggestion or press
Tab to complete it. You can combine filters and text, for example
`dataset:GloTEC units:MHz parameter:foF2` or `units:km "slab thickness"`.
Use the arrow keys and Enter to choose a result, or Escape to cancel.
Choose **None** to remove the raster.

When the grid has a valid time, it appears in UTC directly below the
drop-down. Hover over the selected layer for details such as fetch age
and colour scale. The ionosonde markers have a separate checkbox in
**Realtime propagation**.

Hover over either map to read the raster value and units at the pointer.
The readout uses the same sampling and threshold limits as the map.
For H3 histograms it shows each bin's range and count. For categorical
raytrace results it shows the category name. Calculations combining
different units are labelled **Mixed units**.

In **Layer options**, use **Display** to choose how to draw the field.

| Mode | What the map shows |
| --- | --- |
| Value | The original raster or calculation. |
| Contours | Lines of equal value, spaced evenly across the colour range. |
| Gradient vector | Arrows pointing toward the steepest increase. Longer arrows indicate steeper changes. Hover for magnitude and compass bearing. |
| Gradient magnitude | The rate of horizontal change in the layer's units per kilometre. |
| Vertical derivative | The signed change in electron density per kilometre of altitude. This mode is available for 3D density fields. |

In **Contours** mode, **Contour density** offers **Sparse** (5 levels),
**Default** (11), **Dense** (23) and **Very dense** (47). Choose **Custom**
to set 1–64 levels. Each denser preset adds a level halfway between the
previous ones. With **Auto scale** on, the levels follow the visible range.

The horizontal gradients use distances on the Earth. For H3 histograms,
the field modes use the mean of the samples in each cell, mapped back to
the finest input grid. For a categorical raytrace, choose a category to
trace its boundary or gradient. Its presence is 100% and other categories
are 0%. Missing data stays blank.

Enable **Auto scale** to stretch the colour range over visible values
inside the threshold. Each map updates independently as you zoom or pan.
For H3 charts, the visible bins determine the colours and the counts stay
the same. Category names have no numeric scale in **Value** mode.

Under **Layer options**, open **Gradient** to preview 30 colour scales,
including Viridis, Cividis, Turbo, Coolwarm and Grayscale. Choose **Default**
to restore the layer's original colours. The presets interpolate between
colour stops and leave the underlying values and thresholds unchanged.

**Transparency** controls how much of the underlying map shows through.
At 0% the layer keeps its usual shading. At 100% it disappears from both
maps. Each raster and algebra operation remembers its display settings
during the session.

For an individual raster or **X-Y**, enable **Threshold** to select a
range. Drag either handle or edit the numbers underneath. Drag the blue
section between the handles to move both limits together while keeping
the same interval. Values at either limit stay in range. Values outside it are completely transparent.
The limits use the displayed units and apply after interpolation. Changing
a layer's display settings leaves its values available for raster algebra.
Switching to a different unit resets the threshold. Statistics and H3
histograms have no threshold filter.

### Electron density by height

In **Raster layers**, search `wamipe` and choose **Electron density (WAM-IPE live) el/m³ / TECU**
under **Realtime ionosphere**. Search `parameter:"Electron density"` for
all sources, including the built-in IRI-2026, NeQuick 2 and E-CHAIM models and
saved configurations with a usable 3D density field. This includes ready
SAMI3 runs, WAM-IPE captures and archived density grids.

**Vertical derivative** has a separate single-height slider. It starts at
the midpoint of the selected band. Positive values mean electron density
increases with altitude. The calculation uses the available altitude levels
for stored profiles and 1 km steps for analytic models. Switching back
restores the original height band.

Under **Layer options**, drag either end of **Height (km)** or edit the
numbers beside the slider. Drag between the handles to move both heights
together while keeping the same interval in kilometres. The initial range
is 100–500 km, limited to the available heights. With the handles apart, each map cell shows vertical
electron content integrated between those heights in TECU. Set the two
ends to the same height to see electron density in electrons per cubic
metre (m⁻³).

The integral uses trapezoids on the source's altitude levels, interpolating
at the two selected heights. For analytic models the app samples the
profile more closely at lower altitudes. Gaps in the selected interval
stay transparent. In **Raster Algebra**, X and Y can use different heights
from the same source.

### Raster Algebra

The **Raster Algebra** group follows **None** in the picker. Choose **X-Y**
and pick X and Y to subtract Y from X. For the other operations, open
**Select layers…** and check one or more rasters. The list stays open while
you choose. Uncheck a layer or use the × beside its name to remove it.
Changing the operation updates both map views.

**Sum**, **Arithmetic Mean**, **Geometric Mean**, **Max**, **Min** and
**Median** combine the values at each position. **Spread** is maximum
minus minimum. **Std Dev** is the population standard deviation. For an
even number of values, **Median** averages the two middle values.

For latitude and longitude grids, these calculations use the finest
selected spacing along each axis. With a raytrace input, they use receiver
positions on the polar grid of station A. They sample the other grids at
those coordinates before applying the operation. For categorical raytrace
layers the values are category indices, which can vary between runs. Gaps in any input stay transparent. The geometric mean also
leaves gaps for negative inputs. Each layer keeps its own valid time.
Choose comparable units and times for a meaningful comparison. Trayzers
does no unit conversion or time alignment.

**H3 Index Histogram** groups samples from all checked rasters by H3 cell.
Set **H3 level** in **Layer options** from 0 (coarsest) to 6 (finest).
Each finite value on a layer's original grid counts once, so finer rasters
contribute more samples over the same area. The sidebar chart combines all
cells.

Each map circle shows one cell's distribution across eight equal ranges
from the overall minimum to the maximum. Values increase clockwise from
the top. The area of each sector shows its count relative to that cell's
largest count. Constant data fills a single circle. Hover for the H3 index,
value ranges and exact counts. When a chart is too small, a dot shows its
most frequent range. Dense views show a subset of these dots. Zoom in for
more detail.

### Job log

Open **Log** to the right of **Library** for this session’s background work.
Running jobs appear first with live elapsed times. Each entry shows its status,
UTC start and completion times, and duration. Search by job name or error, filter
by status, or click a job name to read the full details. Downloads, refreshes,
retries, raytraces and benchmark runs each have their own entries. The log
opens as a full page like Library and Settings. Choose **Back** to return
to the map. The history stays available until you quit the app.

During a raytrace the bottom bar shows **Downloads paused**. Hover over it
to see waiting tasks. Trayzers closes active background transfers and waits
until the last raytrace finishes or is cancelled before retrying. The log
marks interrupted attempts as **Cancelled**. A retry may download the file
again from the beginning.

### Import and export raytraces

Use **Import** and **Export** at the bottom of the **Raytracing** panel.

- **Import** opens the file picker directly. Select one or more `.trz`
  files. Each valid run gets a new ID in this session. Open the summary in
  the bottom bar to see the status of each file. Choose **Show** next to
  an imported result to view it at its original station coordinates.
- **Export** opens a checklist of completed slice and map runs, including
  hidden layers and runs at other locations. Check the runs you want, choose
  **Export selected…**, and pick a destination folder. Each run gets one
  `.trz` file with its settings and results. Earlier imported ensembles
  keep their methods together. If a filename already exists, Trayzers
  adds a number to the new filename.
- Check **Rays only** to omit raster grids from map exports. By default,
  exports include all available results. Runs without stored rays are
  disabled in this mode. Slice files already contain no rasters.

Trayzers can import ray-only `.trz` files from Pytrazers. Choose **Show**
to display a ray-only map in **Rays**. Its paths are also available in
matching slices and Graph Playground. No raster layers are created. Re-exporting
preserves any electron density and magnetic field samples stored along the rays.

Trayzers keeps the full frequency list in one file. For use with the current
Pytrazers reader, choose a single frequency for slices. For maps, that reader
supports a single frequency, a regular sweep with an optional extra carrier,
or its built-in HF bands. More complex lists still reopen in Trayzers.

Keep the files to reopen results after you quit. Files contain the computed
results, including location information, and can be viewed without rerunning
the solver. They do not include the original model configurations, data
downloads, or custom solvers. The compressed settings and results section
has a 512 MiB limit after decompression. New 2.5D and 3D maps store the full-precision
ray coordinates in separate binary streams within the same file. Large fans
and frequency sweeps can use substantial temporary disk space while open
and require additional space for export. Older raster-only files still
open. Rerun those maps to collect individual rays.

### Graph Playground

Choose **Graph Playground** beside **Log** or launch with
`--graph-playground`. Pick a graph type, search for sources by name, model
or units, and choose **Add graph**. Hover over a disabled type to see what
it needs. Add as many graphs as you like. Each graph has **Edit**, **Delete**
and **Refresh** controls. **Back** returns to the map.

Hover over a curve, point, bar or image cell for a readout. Scroll or pinch
over the plot to zoom around the pointer. Drag to pan a flat plot or rotate
a 3D scene. Shift-drag pans a 3D scene. Double-click to reset. Linked panels
share a view. Scroll outside the plot to move between graphs.
Dense 3D views and their orthogonal projections reuse line geometry on
the GPU when available. Hover reads the graph samples at full precision.

The app stores graph definitions in `graphs.json` in the settings folder.
Live sources follow the latest available data. If a source is missing, the
graph identifies it so you can restore it or choose a replacement. Export
runs as `.trz` before quitting and import them again to reopen graphs that
use those runs. Graphs use the underlying physical values, independent of
the active raster, opacity, clipping and colour settings.

- **3D rays** are available directly from a completed or imported 3D map.
  Select a **3D rays** source by run, solver and frequency. Each tested
  frequency has its own source. You can plot these rays without a slice
  or station B. Filter by launch bearing and elevation, or hover over a
  ray and enter its number under **Single launch** to follow its hops
  and branches. Flat and curved sections use the nearest recorded bearing.
  Large plots thin the displayed points while keeping each selected leg,
  its endpoints and its sampled peak. Exports keep every recorded point.
- **Ray paths** can share a density or plasma-frequency section, or appear
  in separate panels. The first trace is purple unless you colour by mode.
  Geographic views use the original 3D coordinates for map runs and
  along-track and cross-track distances for slices. Slice range sweeps
  retain paths at the winning frequency.
  The four projections follow [AU-Ray, Fig. 4](https://doi.org/10.1029/2024RS008209).
  Isoionic meshes use the first upward crossing of each plasma frequency.
  The table reports sampled turning points and gives virtual heights only
  for vertical, single-hop returns.
- **Maps and distributions** use native rasters or a horizontal cut through
  a density model. Polar coverage keeps the raster's original units and
  shows missing cells in white. Azimuth wedges use the lowest first-hop
  escape in each 45° sector. Older runs without recorded escapes cannot
  supply those sectors.
- **Validation** compares the first selected layer with matching quantities
  and units. The map and histogram layout follows
  [PyRayHF, Fig. 10](https://doi.org/10.1029/2026RS008702). Map errors use the nearest reference cell at each comparison
  position. Percent errors omit zero references. The ±40% colour scale
  leaves the histogram range unrestricted. MUF differences are test minus
  reference in 0.5 MHz bins. For dual-axis delay plots like
  [IONORT, Fig. 7](https://arxiv.org/pdf/1202.2079), select the reference
  first at each frequency, followed by the test solvers in the same order.
- **Soundings** use recorded returns or a vertical profile at the chosen
  coordinates. A model-only sounding uses a collisionless, unmagnetized
  vertical approximation with linear density interpolation. The real-height
  curve is the plasma frequency at each altitude. Vertical virtual height
  is half the two-way group path. Only delay axes accept oblique timing.
- **Time and frequency** includes timestamped absorption and MUF by range.
  **Ray measurements** offers only axis pairs recorded together on a ray.
  Native inputs do not include measured ionogram images, h′F2 observations,
  Doppler spectra, power flux density or reversibility trials. The six
  graph types requiring those inputs stay disabled.

### Live Verify

Open **Live Verify** just left of **Settings** or start with `--live-verify`.
Check one or more ionosphere models, raytracers and WSPR bands. Only
models that can supply 3D electron density appear. Live WAM-IPE appears
once its density grid is available. Saved simulations and archives need
a matching density grid.

Set **WSPR slots** to 1–5 for the most recent 2–10 minutes of completed
transmissions. The default is five slots. **Verify** fetches the selected
history once from [WSPR Live](https://wspr.live/). Every model and
raytracer combination uses those same observations.

**New verification** appears above **Verification history**. While a run
is active, returning to Live Verify shows its progress and **Cancel**.
After completion or cancellation, use the back arrow to return to the
configuration and history list. Cancelled runs retain any finished
model and raytracer results.

Click a history entry to open its map, rankings and comparisons without
downloading reports or tracing again. Runs are saved locally across
restarts under `live_verify/v1` in the app's configuration directory.
Each file includes the WSPR station callsigns and grids for that run.

Set **Transmitter** and **Receiver** independently. **Anywhere** has no
geographic limit. **Maidenhead square** accepts a 2-, 4-, 6- or 8-character
locator. For example, `FM19` includes all its smaller squares. **Radius**
uses a distance in kilometers from Station A or B, a saved location, a
city, a country center, coordinates or a grid center. Choose the center
from the search results or enter latitude and longitude directly.

**Path length** defaults to **Off**. Choose **≤**, **Between** or **≥**
to limit the great-circle distance between the transmitter and receiver
in kilometers. Click a value to type it or drag to adjust it. Both limits
are inclusive. For example, **Between** 1,000 and 3,000 km includes links
at exactly 1,000 km and 3,000 km.

Both stations must have valid 6- or 8-character Maidenhead locators.
Reports with a coarser grid at either end are excluded, even when searching
a broad area. Live Verify uses precise reports outside the chosen areas to
confirm activity, then traces only pairs that pass all filters. After a run,
**Filter results by location and path length** narrows the rankings, map, counts and
comparison table without rerunning the tracers. **Clear** restores the
original run. Widen the setup filters and run again to cover more territory.

Each reported transmission gets one comparison per eligible listener.
The listener must have decoded WSPR in that same slot and band, within
500 Hz of the transmission's median reported frequency. This separates
different WSPR channels on a band. Duplicate reports count once. Ambiguous
locations, self-reports and paths with no distinct bearing are excluded.
Station totals count distinct callsigns, including stations that took
both roles. Only transmissions heard by at least one reporter are visible.

Live Verify aims ray fans only at eligible listeners for each transmission.
It traces isolated bearings directly and uses the outer listener bearings
of a group to estimate coverage between them. The maximum group width
narrows as path length increases. Bearings just east and west of north
can share a group. Each listener is scored at its own distance.

Each model snapshot is reused for all selected tracers. The fan tests
short-path coverage for up to three hops, with 10 km of range tolerance.
It refines near skip boundaries and interpolates between neighboring
returns with matching hop and mode histories. Stationary paths (F) and
Airy diffraction (J) require receiver endpoints and can take longer.
Any qualifying return predicts reception. Reported outcomes are never
used to select the path.

Filter the **Results map** and accuracy ranking by band, model and
raytracer. Each receiver's pie shows its mix of true positives, true
negatives, false positives and false negatives. Each completed combination
contributes one prediction per matching observation. Each callsign appears
once, at its latest included location. Hover over a receiver for counts,
double-click to zoom and drag to pan.

The ranking shows the percentage of correct comparisons for each pair.
Click its model or tracer to inspect individual paths, filter by result or
search for either callsign. A **false negative** is a reported
decode inside a predicted skip zone. A **false positive** is predicted
coverage without a matching report. An asterisk flags a solver limit.
Missing reports are inferred misses. Noise, antenna direction, local
conditions and delayed uploads can all affect reporting. Treat the scores
as agreement with the reports, especially on bands with few decodes.

### Live feeds

Every live feed is downloaded when the app starts and refreshed in the
background whether or not its layer is shown, so a layer appears as soon as
it is picked. Each is asked about as often as its source changes: OVATION,
D-RAP and the indices every 5 minutes, GloTEC, WAM-IPE and SWPC's anomaly
picture every 10, the ionosondes every 15, the IONEX GIM every 3 hours, and
ECMWF soil moisture every 6 hours. A feed that
fails is tried again after 1, 2, 4… minutes, up to its own interval. The
climatology layers need no download at all: their coefficient tables are
compiled into the program.

The groups below are the picker's categories.

### Further GloTEC maps

The GloTEC file carries TEC, NmF2, hmF2 and a TEC anomaly (TEC less its
30-day median). Besides TEC and foF2 the picker offers, from the same file:

| Layer | How it is made | `--layers` name |
|---|---|---|
| NmF2 | as given, ×10¹¹ el/m³ | `glotec-nmf2` |
| hmF2 | as given, km | `glotec-hmf2` |
| fxF2 | fH/2 + √(foF2² + fH²/4), fH from the World Magnetic Model at hmF2 | `glotec-fxf2` |
| M(3000)F2 | 1490 ÷ (hmF2 + 176) (Shimazaki, without the E-layer term) | `glotec-m3000` |
| MUF(3000) | foF2 × M(3000)F2 | `glotec-muf3000` |
| FOT(3000) | 0.85 × MUF(3000) | `glotec-fot3000` |
| Slab thickness | TEC ÷ NmF2, km | `glotec-slab` |
| hmF2 gradient magnitude | central differences, km per 100 km | `glotec-hmf2-gradient` |
| TEC anomaly vs 30-day median | as given, TECU | `glotec-tec-anomaly` |
| TEC deviation, percent | 100 × anomaly ÷ (TEC − anomaly) | `glotec-tec-percent` |
| TEC, foF2, hmF2, MUF(3000), slab thickness and TEC anomaly rates | the newest map less the one of an hour before, per hour | `glotec-tec-rate`, `glotec-fof2-rate`, `glotec-hmf2-rate`, `glotec-muf3000-rate`, `glotec-slab-rate`, `glotec-tec-anomaly-rate` |

The same maps except the three anomaly ones are offered from WAM-IPE's
`ipe05` nowcast (`--layers wamipe-nmf2`, `wamipe-hmf2`, `wamipe-fxf2`,
`wamipe-m3000`, `wamipe-muf3000`, `wamipe-fot3000`, `wamipe-slab`,
`wamipe-hmf2-gradient` and the five `wamipe-…-rate` names); their rates are
the nowcast less the hourly grid of at least an hour before it, per hour, so
they need no further download. Four more come from the WAM-IPE density
profiles the app already reduces: foE, hmE, foF1, hmF1 and the F2 bottomside
semi-thickness (`wamipe-foe`, `wamipe-hme`, `wamipe-fof1`, `wamipe-hmf1`,
`wamipe-ymf2`).

For the rates the feed fetches one more file, the map of an hour earlier,
once per hour-old map. Where GloTEC has few measurements, mostly over the
oceans, all of these show its background model.

The *Realtime (space weather)* group holds open, login-free products. The *Climatology* group below it holds long-term median maps computed in the
app from embedded coefficients, foF2 from the CCIR (Oslo)
coefficients and from URSI-88, the median sporadic-E foEs from VOACAP's maps,
CCIR Report 322 atmospheric noise, and the total external noise (CCIR 322 plus
the ITU-R P.372 man-made and galactic formulas, which are the same everywhere
and so are listed as numbers instead of drawn as their own maps). They are
for this month at the current UT and the live R12 (the foF2 and
foEs layers turn the space weather indices feed on to get it); the noise maps
use the frequency and noise environment set beside them. Layer names for
`--layers`: `ccir`, `ursi`, `foes`, `noise322`, `noise`.

The *Anomaly* group shows how far a live foF2 map is from the monthly median,
as a percent of the median: 100 × (live − median) ÷ median, the usual measure
of ionospheric storm effects. There are four layers: GloTEC or WAM-IPE foF2
against the CCIR or URSI-88 coefficients. The median is evaluated at each
point of the live grid for the time the live map is valid, at the same R12 as
the climatology layers. Blue is depleted, red enhanced, full colour at ±50 %,
clear within ±2 %. In the slice each is a broad line at the live F2 peak
height. Layer names: `anom-glotec-ccir`, `anom-glotec-ursi`,
`anom-wamipe-ccir`, `anom-wamipe-ursi`.

Two more layers show SWPC's own WAM-IPE anomaly maps: **TEC anomaly** (TECU)
and **MUF anomaly** (MHz), `anom-wamipe-tec` and `anom-wamipe-muf`. The
WAM-IPE data files carry TEC, NmF2 and hmF2 but no anomaly; SWPC publishes
its anomaly maps only as a four-panel picture, every ten minutes of model
time. The app takes the picture valid nearest to now (real-time run first,
then the forecast runs) and turns the two anomaly panels back into numbers
by their blue-white-red colour scale, on a 2° grid. Limits of that: the
picture has 19 colour steps, so values come in steps of about 3.2 TECU or
2.6 MHz; a value beyond the end of the scale reads as the end (±30 TECU,
±25 MHz); the scale ends and panel positions are taken as SWPC draws them
today, and a picture of a different size or layout is refused with an
error, not guessed at; and the picture does not say what the anomaly is
measured against. These two are map layers only (no slice strip). The panel
shows the product time, the fetch age and any error.

- **Aurora probability** (SWPC OVATION): painted green to red where the
  probability exceeds a few percent.
- **D-region absorption** (SWPC D-RAP): highest affected frequency, yellow to
  red; transparent where there is no absorption. This is the live counterpart
  of the solar zenith angle contours.
- **Total electron content** and **foF2** (SWPC GloTEC): global grids every
  10 minutes. foF2 is derived from the GloTEC NmF2 field, which gives a
  finished worldwide foF2 map without station gaps.
- **Ionosonde MUF(3000) / foF2** (KC2G): the latest autoscaled sounding from
  each station in the GIRO, NOAA/NCEI, Australian BoM and INGV networks, as
  markers coloured by MUF(3000) with the station code and values. Hollow
  markers mark low autoscaling confidence; stations more than 3 hours old are
  hidden. prop.kc2g.com asks that the API not be hammered: the app fetches the
  42 KB summary once per 15 minutes.
- **Indices**: planetary Kp, Kyoto Dst, GOES X-ray flux with its flare class,
  GOES ≥10 MeV proton flux with a proton-event flag, and the L1 solar wind
  speed, Bt and Bz, shown as a readout while its checkbox is on.

Sources that were considered and left out: GIRO DIDBase and IRTAM/GAMBIT
(per-station or form-driven queries, already aggregated by KC2G), the
Australian BoM maps (images, or an API that needs a key), IGS/JPL IONEX TEC
(Earthdata login, and daily rather than real time), riometers, ground
magnetometers and SuperDARN (regional or point data that does not map well
onto a global azimuthal view).

## Prediction engine

The six propagation presets use a shared HF prediction engine. The slice
can display the predicted hop geometry alongside the selected ionospheric
layer bands.

* **Layer bands** use the selected model’s own peak and extent, shaded by
  critical frequency. IRI supplies nighttime D and E values too. Its E
  band spans the top of D to the end of the E valley, so a wider band can
  occur alongside a lower peak frequency.
* **Mirror hops** show schematic reflections at the predicted layer heights.
  Enable *Mirror hops in the slice view* in Propagation models and
  *Propagation model hops* in the slice layers. Green indicates at least
  10 dB of SNR margin, yellow meets the requirement and red falls short.
  Dashed grey lines indicate screened or closed modes. The strongest
  mode is marked. At each ground reflection between hops, a triangle
  marks the spot. Its label gives conductivity σ, relative permittivity εr
  and the source of those values (sea water, average
  land, or SoilGrids when a configuration looked the point up).
  Hover over a triangle for the ground values and any fixed or land/sea
  reflection-loss rules.
  Configurations that disagree about a point each get their own label.
  Labels that would overlap others are left out, so a path with many hops
  shows a triangle at every point but a label only at some.

The former *HF prediction (model)* section, with its own map overlay,
prediction panel, cursor line and the `--model`, `--overlay` and `--freq`
flags, has been removed: the propagation models produce the same outputs.

How it is modelled (`src/iono.rs`, `src/predict.rs`):

* F2 layer from the CCIR (Oslo 1966) and URSI-88 monthly-median coefficient
  maps distributed with IRI (`assets/ccir_ursi.bin`, evaluated as in IRI's
  `GAMMA1` in modified dip latitude, with R12 interpolation and month
  blending); hmF2 from M(3000)F2 with Bilitza's 1979 correction. R12 is
  SWPC's predicted smoothed sunspot number for the current month (or the last
  observed smoothed value), overridable. The median is then corrected point by
  point by GloTEC's and WAM-IPE's live foF2 and hmF2 and by fresh ionosonde reports (KC2G's
  GIRO, NCEI and BoM stations within 2500 km, weighted by distance, confidence
  and age), with the correction relaxing towards the median for hours far from
  the measurements. E layer by Davies' foE formula; F1 by
  `(4.3 + 0.01 R12) cos^0.2 χ` in daylight.
* Modes: mirror reflection on E (hops ≤ 2200 km), F1 (≤ 3200 km) and F2
  (≤ 4200 km); for F2 the mirror sits at the equivalent height that makes the
  secant law reproduce `foF2 × M(3000)F2` for a 3000 km hop, so MUFs and
  take-off angles are consistent with the CCIR M-factor (the true hmF2 is
  what the slice draws); MUF by the secant law at the hop reflection points;
  E-layer screening of F modes at the hop ends. With terrain enabled, the
  transmitter's launch and receiver's arrival must each clear the local
  horizon along the path. An angle exactly on the horizon passes.
  A missing site profile or unknown direction leaves that end unrestricted.
  Terrain follows A and B when their roles swap, independently of the
  visibility of either terrain layer in the slice.
* Losses: free space over the slant path, George–Bradley D-region absorption
  per hop with the D-RAP flare term `(HAF/f)^1.5` and a Kp- and
  OVATION-scaled auroral term, ground reflection loss at intermediate hops
  (sea 0.5 dB, land 2 dB from the land mask), 9.9 dB excess system loss and a
  steep penalty above the mode MUF.
* Noise: CCIR Report 322 atmospheric noise from VOACAP's coefficient maps
  (`src/voacap.rs`, `assets/voacap_coeff.bin`: Fourier maps per four-hour
  local-time block and month, frequency law and deciles), P.372 man-made
  (quiet rural to city) and galactic noise combined; SNR in the chosen
  bandwidth. The atmospheric upper decile widens the day-to-day SNR spread
  used for reliability.
* Sporadic E: CCIR foEs median and decile maps (same coefficient files) give
  one- and two-hop Es modes at 110 km with VOACAP's reflection loss
  `8.9136 · P^-0.7` dB per hop, P being the chance the day's Es MUF exceeds the
  frequency; F modes lose up to 3 dB per hop to an Es layer that would reflect
  them. The slice shows an Es band shaded by foEs.
* Reliability: probability that the day's MUF exceeds the frequency
  (log-normal, upper decile 1.15 × median) times the probability that the SNR
  clears the requirement (8 dB day-to-day spread). LUF is the lowest frequency
  whose median SNR meets the requirement below the MUF.
* Echo risk: open modes within 10 dB of the strongest; high when two or more
  are spread by 0.85 ms or more, moderate from 0.3 ms.

This climatological model includes live calibration. Treat absolute signal
levels as indicative.

Hovering a line names its two stations with the band, frequency, SNR,
distance and age. On the azimuthal map, right-clicking a line adds two
entries to the map menu that load its stations as A and B, either way
round: the map centres on the one and the other becomes an unsaved station
B. (The second map in *Interactive view* has the hover but no menu.)

## Soil moisture (ECMWF)

**Soil moisture content (ECMWF)**, with the realtime layers, shows the water
content of the top 7 cm of soil (m³ of water per m³ of soil) from ECMWF's
deterministic forecast on its 0.25° grid (IFS open data, CC BY 4.0). The app
takes the latest run published that reaches the current time and, of it,
the 3-hourly step valid now or just before; the status line names the run
and step. Only that one field is downloaded (about 0.3 MB), checked every
half hour. Brown is dry, yellow 0.15, green 0.3, blue 0.5 and above; the sea
is left clear. The model also gives values on ice sheets, which are drawn
as they come.

**SoilGrids 250 m + ECMWF** uses Topp's equation to estimate relative
permittivity from ECMWF water content only where a valid SoilGrids
sample supplies the conductivity estimate. ECMWF moisture alone has no
effect on ground properties. Use `--models2-ground soil+ecmwf` for this
combination in propagation models. Use `--layers soilmoisture` to display
the moisture raster independently.

## WSPR, Reverse Beacon Network and PSK Reporter spots

Filters: band, callsign, time window (last 1 minute by default), nearness
to station A or B (within 20 miles by default once switched on), transmit
power (at most so many watts; only WSPR reports carry a power, so this hides
RBN and PSK Reporter spots), SNR (at least so many dB) and path length.
Right-clicking a path opens its menu without dropping a marker.

Choose either **Load** action to put the endpoints at A and B. The
reported transmitter keeps its TX role in either order. A selected
antenna placement stays with its location if it matches an endpoint.
Other endpoints are unsaved points with isotropic antennas.

Under **Raytracing**, **New raytrace** opens in homing mode for the
loaded link. The frequency and reported transmit power are editable.
WSPR uses the latest report's frequency and power, converted from dBm
to watts. RBN and PSK Reporter supply SNR but no transmit power.
For those reports, check the power field before running. It starts
at 100 W in a new trace. Switching to a fan keeps its settings separate.
Frequencies outside 0.01–70 MHz require an edit before a single-frequency
run. A homing sweep keeps the link's direction and uses its own scan
bounds and power limit. Switching back restores the fixed-frequency draft.

The **Realtime propagation** section of the side panel, below
**Propagation**, has filters at the top and three checkboxes that draw paths that were actually heard on the air, on the azimuthal
map and on the second map in *Interactive view*. Each line is a station heard
by another, along the great circle, in the colour of its band (the band
colours are listed under the settings). A dot marks the station heard, a
ring the one that heard it; hover a station for its paths (band, frequency,
SNR, distance, age).

- **WSPR** comes from the public [wspr.live](https://wspr.live) database,
  asked every two minutes: one line per pair of stations and band, with no limit: a long
  window without a callsign can be tens of thousands of lines and slow to
  draw. WSPR sends in two-minute slots and reports take a
  while to arrive, so the 1-minute window is often empty.
- **Reverse Beacon Network** comes from the feed behind the RBN website's
  own spot list, asked every 15 seconds. It is not a documented interface
  and may change. It gives the newest 100 spots per request, so the window
  fills while the app runs (nothing older than the start, beyond those
  first 100) and busy periods are not complete. Spots of stations whose
  position RBN does not know are left out.
- **PSK Reporter** is every reception report sent to pskreporter.info
  (FT8, FT4, CW, WSPR and the rest), live over its MQTT feed at
  mqtt.pskreporter.info. The whole feed is taken, a few hundred spots a
  second; one line is kept per pair of stations and band, and anything
  older than the time window is thrown away, so the window fills from the
  moment the box is ticked. Without a callsign that is a great many lines
  and slow to draw. The connection is plain MQTT (not encrypted) and names
  only the program, with a random suffix. Data from PSK Reporter by Philip
  Gladstone; live spots from mqtt.pskreporter.info by Tom Fanning M0LTE. It
  is a volunteer service whose terms ask clients to take only what they
  use.
- **Band**: all bands or one.
- **Time window**: the last 1, 5, 10 or 15 minutes, rolling.
- **Near a station**: only paths with an end within a distance in miles of
  station A, station B, or either; the end can be the transmitter, the
  receiver, or either. Applied in the app; positions are not sent anywhere.
- **Callsign**: only spots with that callsign at either end (also with a
  prefix or suffix, as in K1ABC/P). Everything for the window is fetched
  and the filter is applied in the app: the callsign is not sent to either
  service, and nothing about you or your stations is.

The settings are not saved between runs. `--spots wspr,rbn,psk`,
`--spots-window MIN` and `--spots-call CALL` set them at launch.

## Propagation models

The *Propagation models* section of the side panel sets up several named HF
prediction models side by side and runs them together.

- **Add a model** offers IONCAP, VOACAP, ICEPAC, ASAPS, REC533 and
  ITURHFProp. You can add multiple configurations of each model to compare
  settings. Each has a Remove button and an editable name used in the
  results, map legend and hop diagram.
- **Settings** per configuration: frequency, transmit power and modulation
  (bandwidth and required SNR).
- **Antennas and noise are the stations'.** The transmit and receive antenna
  gains come from the antenna placements of stations A and B, read off their
  patterns at each mode's take-off angle; the noise at the receiver comes from
  the receiving station's noise mode. A station without a placement is
  isotropic (0 dBi); one without a noise mode gets rural man-made noise. On
  the map, station B's antenna and noise apply only at B: every other point is
  an isotropic station with rural noise.
- **Short or long path** is not a model setting: every configuration follows
  the *Path: Short / Long* choice under Slice, for the slice path and for
  every point of the map layers.
- **Method** per configuration, preset by the model and changeable: the layers
  that may carry a mode (E, F1, F2) and how hop counts are chosen (IONCAP or
  P.533), with the lengths the rule depends on: the longest E hop and F2 hop
  (2200 and 4200 km for IONCAP, 2000 and 4000 km for P.533) and, for P.533,
  the path length up to which E modes are considered (4000 km); the F2 MUF (secant law or the P.533 formula); E screening
  (off, at every hop end, or P.533's rule, with the path length it applies up
  to, 4000 km); above-the-MUF loss (none, no signal
  above the MUF, 1 dB per percent, or P.533's); strongest mode or summed mode powers; excess loss
  (Lz); minimum take-off angle; and how distant circuits are worked out (hops
  at every distance, or the P.533 § 5.3 formula from a set length, 7000 km,
  alone beyond a second length, 9000 km, with its Ly).
- **Data sources** per configuration: one drop-down for each input, choosing
  where it comes from.

  | Input | Choices |
  |---|---|
  | Sunspot number | R12 (12-month smoothed), or R5 (mean of the last five daily numbers) |
  | foF2 monthly median | CCIR maps, URSI-88 maps |
  | foF2 now | the monthly median, GloTEC, WAM-IPE nowcast, ionosondes, or all three |
  | F2 mirror height | M(3000)F2 map with the secant law, M(3000)F2 map with the P.533 formula, or live hmF2 from GloTEC, WAM-IPE or ionosondes |
  | E and F1 layers | formulas, or WAM-IPE profiles |
  | Sporadic E | none, CCIR foEs maps |
  | Flare absorption | none, D-RAP |
  | Auroral loss | none, latitude term, P.533 table Lh, OVATION oval by Kp (live or manual Kp) |
  | Atmospheric noise | CCIR 322 maps, none |
  | Ground reflection loss | fixed value, sea 0.5 / land 2 dB, conductivity with average land, SoilGrids 250 m, or SoilGrids 250 m + ECMWF |
  | Operational MUF ratio | none (basic MUF), P.1240 Table 1 |
  | Terrain horizon | none, available TX and RX profiles |

  M(3000)F2 always comes from the CCIR maps. The live sources report the
  height of the F2 peak, not the mirror height, so a live height choice moves
  the secant-law height by the live peak height minus the median peak height. The live sources are not inputs
  of the original models and are never the default.
- **Outputs** include optional mirror hops in the slice view, a prediction
  panel (reliability, SNR or signal for the slice path at every hour of the
  UTC day and 30 frequencies, with the MUF, FOT and LUF curves); and any of
  the map layers MUF, FOT, LUF, signal, SNR, reliability, hops, receive
  angle and echo risk. When station A receives, one more map layer is
  offered: the power a station at each point would need to reach the
  required SNR at A.
- **Receive angle** (map layer): the elevation above the horizon at which
  the strongest mode comes down at the receiving end, 0° to 40° on the
  colour scale. With A transmitting it is the angle at each point of the
  map; with A receiving it is the angle at A for a transmitter at each
  point, to compare with A's antenna pattern. It is the strongest mode's
  angle wherever a mode is open, whether or not that mode meets the
  required SNR. In this engine a mode leaves and arrives at the same angle.
- **Reachable in N hops** (map layer): the fewest hops of any mode that is
  open at the configuration's frequency and meets its required SNR on its
  own, from A to each point when A transmits, from each point to A when A
  receives. Shaded 1, 2, 3 and 4 or more. A fifth shade, "no count", marks
  points that meet the SNR only through the P.533 § 5.3 distant-circuit
  formula, which has no hops to count. Unshaded points are not reached.
  Only sky-wave hops count: the engine has no ground wave and no ducted or
  chordal modes, so a nearby point that ground wave would serve, or a far
  one a duct would, shows as unreached (or under "no count" where the
  formula applies) and not as a hop number.
- **Prediction panel** has its own top-level section in the side panel,
  above *Propagation models*: a *Show the panel* checkbox and one drop-down
  that picks the hour × frequency table shown along the bottom of the
  window. The drop-down lists reliability, SNR and signal for every
  configuration and, when two or more configurations are run, the min, max,
  mean, median, standard deviation and spread (highest minus lowest) of each
  of the three across them. Standard deviation and spread tables are
  coloured from zero to half the quantity's range and carry no MUF, FOT or
  LUF curves. A statistic is taken
  cell by cell (each hour and frequency) over the configurations that have a
  value there, and the MUF, FOT and LUF curves on such a table are the same
  statistic of each hour's values. Hovering a cell of a statistic table
  lists the statistic and every configuration's own value. The panel's header names the table and quantity on show. The tables
  are from the latest calculation; the section says what is missing when
  there is none to show.
- Command-line propagation maps remain available with `--models2-map`
  and `--models2-all`. A visible raytrace map takes precedence. The grid
  and zoom behaviour below apply to the command-line propagation maps.
- **Resolution.** Every map layer is calculated on a polar grid around
  station A: 360 bearings (1°) by 200 range steps over the calculated range
  (`N_AZ` and `N_R` in `src/modelview.rs`), 72,000 predictions per
  configuration: about 100 km per step for the whole world.
- **Staying responsive.** The configurations are calculated on their own
  thread pool using all available logical processors. SAMI3 shares this
  pool. The layer on show is turned into a picture once, one texel
  per cell, and drawn stretched over the map, so its cost per frame does not
  grow with the grid.
- **Zooming keeps the layers.** The map layers belong to the range they
  were calculated for, not to the zoom. Zooming in on either map
  recalculates nothing: the azimuthal map shows the inner part of the layer,
  cut at its rim, with the cells as they were calculated (200 range steps
  over the calculated range). Zooming out past the calculated range does
  recalculate, once the zoom has settled, so that the layer reaches the rim.
  Without a station B the slice path of the configurations runs to the edge
  of the calculated range. `--models2-range DEG` sets the range at start-up.
- **H3 histogram layers.** With `--models2-hist` the map is divided
  into H3 cells. Each cell is
  outlined, and inside it a small histogram shows how the values of all the
  configurations are spread there (one configuration is enough; with several
  their values are pooled). Six equal value bins span the quantity's range;
  hop counts and echo risk get a bin per value. The bars are coloured as the
  quantity's own scale and scaled to the cell's fullest bin, and the legend
  lists the bins. What is counted is cells of the model map grid (360 bearings
  by 200 ranges around station A) whose middle lies in the H3 cell, so cells
  near station A hold more of them. Hovering an H3 cell lists every bin with
  its value range, unit and count, and the map cells without a value. The H3
  resolution follows the map's range (0 for the whole world, finer as the
  range shrinks) so that the cells stay large enough to read; a histogram is
  left out where its cell is too small on screen. `--models2-hist` starts
  with the first of these layers on show.
- The prediction panel calculates the selected table on demand.
  Command-line map options request the corresponding grid at launch.
  Single-configuration outputs run the chosen model. Comparisons and H3
  histograms use every configuration.
- **The configurations run by themselves**; there is no Calculate button.
  Every configuration is run again, for the current time, map centre and
  slice path, about half a second after the last change to any
  configuration, the stations, the map centre (not its zoom, see below), or the
  slice path; whenever a live dataset one of them uses is updated (GloTEC,
  WAM-IPE, ionosondes, D-RAP, OVATION, or a changed R12, R5 or Kp); and
  every ten minutes. One calculation runs at a time: a change made while
  one is running starts another when it finishes. A status line says
  whether the results are up to date. Each configuration reports its
  slice-path prediction, the strongest mode’s antenna gain and losses,
  and the inputs used.

**Ground reflection loss from conductivity.** Each intermediate ground
reflection is charged the Fresnel reflection loss for the ground's relative
permittivity and conductivity at the mode's angle and the operating
frequency, averaged over the two polarisations. Sea is salt water (εr 80,
σ 5 S/m). With the SoilGrids source, each land reflection point of
the slice path's modes is looked up in SoilGrids: the soil's water content
gives the permittivity (Topp) and that gives the conductivity (ITU-R P.368),
exactly as the Library's soil mode does for a location. The lookups run during
a calculation, one request per new point, and are kept for the session. The map
layers cover thousands of reflection points. They use a cached point where
one lies within 30 km. Both SoilGrids options use average ground
(εr 13, σ 0.005 S/m) wherever no valid land sample is available.

**Distant circuits.** With the P.533 § 5.3 formula chosen, circuits longer
than the start length get it: an empirical field strength for the whole signal from
the path's operational MUF (fM, from the basic MUF at two control points and
its noon and daily-minimum values) and its LUF (fL, from the sun's height at
every D-region crossing over the last 24 hours). Between the two lengths the
hop result and the formula's result are blended (§ 5.4); beyond the upper
length the formula alone determines the signal estimate. The slice still
shows the mirror hop diagram and labels the formula's contribution.

The app implements the following approximations in `src/predict.rs`
and `src/p533.rs`. It runs each preset locally.

| Model | What the row does | Not reproduced |
|---|---|---|
| IONCAP | Mirror hops through E, F1, F2 and sporadic E, secant-law MUF, IONCAP absorption formula, CCIR maps only | IONCAP's own noise handling: with the same inputs the row equals VOACAP on CCIR maps |
| VOACAP | The same method with CCIR or URSI-88 maps | |
| ICEPAC | VOACAP's method plus auroral absorption inside the OVATION oval scaled by Kp | The ICED polar ionosphere and the Q index |
| ASAPS | The IONCAP-style engine with a T index in place of the sunspot number | ASAPS's method and maps (closed software) |
| REC533 | ITU-R P.533 with the constants of P.533-7 (Lz 9.9 dB, Ly -3.7 dB): E modes to 4000 km and F2 modes, P.533 F2 basic MUF and mirror height, E screening, above-the-MUF loss, 2 dB per ground reflection, auroral table Lh, P.1240 operational-MUF ratio, summed mode powers, the § 5.3 formula for distant circuits | The P.533 absorption charts (IONCAP's formula is used) and the P.1239 decile tables (FOT and HPF are 0.85 and 1.15 of the MUF) |
| ITURHFProp | The same with the constants of P.533-14 (Lz 8.72 dB, Ly -0.14 dB) | The same |

The map quantities for a configuration share the same per-cell hop geometry.
LUF evaluates twelve frequencies at every map point.

`--models2 voacap,voacap,rec533` adds configurations at start-up (a model
may be repeated) and calculates once the feeds have loaded;
`--models2-map QUANTITY` puts that map layer of the first configuration on
show (MUF without it); `--models2-all` instead shows the spread across the
configurations and opens the prediction panel on their mean SNR (with one
configuration: its own layer and its reliability table). Quantities:
(muf, fot, luf, signal, snr, reliability, hops, echo, reach, power, arrival);
`--models2-ground fixed|landsea|average|soil|soil+ecmwf` sets their ground reflection
loss source and `--models2-height secant|p533|glotec|wamipe|ionosondes` their
F2 mirror height source.

## WAM-IPE and IONEX maps

Two more ionospheric sources join the live feeds, downloaded in the
background like the others:

* **WAM-IPE** (NOAA's Whole Atmosphere Model – Ionosphere Plasmasphere
  Electrodynamics forecast system): `src/wamipe.rs` lists NCEP's NOMADS
  production directory (`wfs/prod/`), where the real-time run (`wrs.*`, started
  three hours after each 00/06/12/18 UTC cycle, eight hours of output) and the
  forecast run (`wfs.*`, from three hours before the cycle to 48 hours after)
  publish `ipe05` files: classic NetCDF with TEC, NmF2 and hmF2 on a 2°×4° grid
  every five minutes, about 100 KB each. Every ten minutes the app lists the
  cycles that can cover today, picks the file nearest to now (the later
  initialisation wins, so the real-time run takes precedence while it is
  current) and one file per hour of the current UTC day, downloads only what
  it does not have yet (four connections at a time) and decodes it with the
  pure-Rust NetCDF reader. NASA CCMC's iSWA data tree, which mirrors hourly
  real-time files an hour to half a day behind, is the fallback. The *TEC (WAM-IPE) TECU*
  and *foF2 (WAM-IPE) MHz* layers show the nowcast on the map and in the slice
  (TEC as a line above the F layer, foF2 as the hmF2 curve coloured by foF2); the nowcast's foF2 and hmF2 join
  GloTEC and the ionosondes in the propagation models' F2 correction, and the hourly
  grids give the day table a correction built for each
  hour of today instead of the "now" field relaxed over time. A nowcast more
  than 45 minutes from now is still drawn but not used by the model.
* **WAM-IPE density profiles** come from the same ten-minute poll. The
  app selects the `ipe10` file from the same run and cycle as the
  `ipe05` map, rounding the valid time down to ten minutes. It reads the
  seven ion densities on all 58 levels once per new nowcast (about 13 MB)
  and sums them on the native grid. The E, F1 and F2 thickness rasters use
  the lower 500 km of that same profile. Raytraces use the full profile.
  For other hours in the propagation table the app fetches only
  the lower 34 levels of O⁺, NO⁺, O₂⁺ and N⁺ (about 4.4 MB per hour).
  If a forecast later becomes the nowcast, the poller requests only the
  remaining byte ranges. From each profile it takes the
  E-region peak (foE and hmE, parabolic fit between 95 and 150 km) and an F1
  ledge (a local maximum or a near-level stretch between 140 and 240 km) for
  the nowcast and for each hour of today. In the propagation models foE is scaled by the
  profile's ratio to Davies' model at the profile's own time, relaxed towards
  the model as the modelled hour moves away; the profile decides whether an F1
  ledge exists within an hour of its valid time; hmE and hmF1 replace the fixed
  110 and 200 km in the mode geometry and in the slice bands. The receiver
  readout says "E/F1 from WAM-IPE profile" when this is in effect. Sporadic E,
  D-region absorption and noise are unchanged (the profiles stop at 90 km and
  the model has no metallic-ion layers).
* **IONEX global ionosphere maps**: the *GIM TEC (UPC rapid IONEX)* layer
  downloads UPC-IonSAT's rapid 15-minute GIM (`uqrg.latest.Z`), decodes the
  Unix-compress archive with a built-in LZW decoder (gzip is handled too) and
  parses the IONEX 1.x maps (`src/ionex.rs`). The file trails real time by one
  to two days, so the map for the same UT of its day is shown and used as a
  slice line.
* **Readers**: the files above are decoded by pure-Rust readers for classic
  NetCDF (`src/netcdf3.rs`, CDF-1/2/5) and NetCDF-4/HDF5 (`src/hdf5.rs`:
  superblocks 0–3, object headers v1/v2, symbol-table and dense groups,
  contiguous and chunked layouts with v1 B-tree and fixed-array indexes,
  shuffle/deflate/fletcher32, fixed and variable-length strings, compact and
  dense attributes). `src/ncload.rs` finds the latitude and longitude
  coordinates and TEC, NmF2 (converted to foF2), foF2, hmF2 or a 3-D electron
  density, takes the last time step and reads the valid time from WAM-IPE's
  `fcst_date` attribute or a `time` coordinate. Everything is fetched in the
  background; there is no manual file loading.

NOAA's public WAM-IPE bucket (`noaa-nws-wam-ipe-pds`) publishes only the
neutral-density `wam_fixed_height` files, which is why the app reads NOMADS;
the NetCDF reader is checked against a real `ipe05` file
(`tests/data/wrs.t12z.ipe05.20261214_151500.nc`).

## Space weather time series

Selecting *Show timeseries panel* under *Timeseries Panel* (with a checkbox per chart) opens a panel
below the map with charts rather than numbers: GOES 0.1–0.8 nm and 0.05–0.4 nm
X-ray flux on a log axis with the A–X flare-class bands, GOES ≥10 and ≥100 MeV
proton flux with the S1–S3 thresholds, Kp as 3-hour bars coloured by G-scale
level with the GFZ Hp30 half-hourly nowcast and SWPC's 1-minute estimated Kp
drawn as lines over them, Kyoto Dst with the −50 nT storm line, L1 solar wind
speed with density on a right-hand axis, IMF Bt and Bz (southward shaded red),
the daily Ottawa 10.7 cm flux (F10.7, measured at Penticton) and the daily
sunspot number (SWPC's 30-day count and SILSO's estimated international number
for the current month) with R5, the 5-day running mean of SWPC's daily number,
and R12, the 12-month smoothed number (SWPC's predicted smoothed monthly
values, drawn day by day between the months). The window is 6 h, 24 h, 3 d, 7 d or 30 d; each source
covers what it publishes (Kp and Dst about a week, GOES three days, solar wind
one day, F10.7 six weeks). Hovering gives a crosshair with the values at that
time; the title row shows each series' latest value and flags it stale when it
is older than its cadence allows. Individual charts can be hidden in the
*Space weather time series* section. Time labels are UTC unless the clock is set to Local only.

Sources (refreshed every 5 minutes): NOAA SWPC planetary K index, 1-minute
estimated Kp, Kyoto Dst, GOES primary X-ray and integral proton 3-day files,
real-time solar wind (`rtsw_mag_1m`, `rtsw_wind_1m`, active spacecraft only),
the F10.7 series and `daily-solar-indices.txt`; GFZ Potsdam's Hp30 via
`kp.gfz.de/app/json`; SILSO's `EISN_current.csv`.

## Terrain analysis

Terrain belongs to antenna placements. Saving a placement at a location
downloads and saves the terrain around that location on a background thread
(progress shows in the bar at the bottom of the window), and the horizon is
analysed for the placement's height. Changing the height re-analyses the
saved terrain at once, without a new download. Moving the location discards
it and downloads the terrain again. The *Terrain analysis* section of the
panel shows the result for station A. Selecting a station with an older
profile based on whole-metre elevations starts a background refresh.
The saved profile remains available until the refresh succeeds.

1. Elevation tiles covering a 400 km disc around the map centre are fetched
   from `s3.amazonaws.com/elevation-tiles-prod/terrarium` and cached under the
   OS cache directory. The zoom follows the ray geometry: zoom 15 (Mapzen's
   highest, about 4 m per pixel) within a few km of the station, stepping
   down one level each time the distance doubles, to zoom 9 at the far edge.
   A run is about 650 tiles, 45 MB, cached after the first time. Trayzers
   preserves the fractional elevations encoded in each tile (1/256 m steps)
   so rounding does not introduce artificial slopes close to the antenna.
2. 1440 rays, one every 0.25° of azimuth, are traced out to 400 km with a
   range step of 10 m near the station growing to 0.4 % of the distance and
   capped at 500 m (about 1800 samples per ray). Each sample takes the bilinear
   terrain elevation, removes the curvature drop for a 4/3 effective earth
   radius, and records whether the point is in line of sight from the antenna.
3. Per azimuth the result holds the full terrain profile, the dominant horizon
   (highest obstruction angle and its distance), and where a horizontal ray
   first meets land together with the terrain height there.

The horizon is drawn around the outside of the map disc, in a fixed band that
does not change with map zoom: the 0° horizon is a circle, the obstruction
angle of the terrain rises outward from it with rings at round angular steps,
and the terrain silhouette is coloured per azimuth by absolute elevation,
angular elevation or distance (selectable, with a legend in the panel).
*Show terrain* hides and shows the silhouette and *Show horizon lines* the
grey angular rings. Hovering the ring shows the angular elevation, terrain
height and distance of the horizon at that azimuth.

A *take-off angle* slider (0° to 90°) with *Show on map* draws a small ring
around the station, fixed in size relative to the map: green at azimuths where
no terrain reaches that angle, red where it does.

`--terrain HEIGHT_M` starts an analysis at launch.

## Stations, locations and antennas

The side panel starts with the two *stations*. Station A is always the map
centre; station B is the far end of the slice and of the point-to-point
prediction. Each is picked from the saved locations with a search field:
type part of a name, a Maidenhead locator or an H3 index and choose from the
drop-down (Enter takes the first match, the triangle opens the whole list).
Below each picker a *Placement* box selects one of the location's antenna
placements, or *none* with the location's default antenna height. A radio
button makes station A the transmitter or the receiver; B gets the other role.
*Swap stations* works whenever A and B are set, including typed coordinates,
locators and points selected on the map. The map recentres on the old B
and each site keeps its TX/RX role. *Swap TX/RX* exchanges only the roles.
Use × to remove a station. Picking B sets the slice target and azimuth. A station that is
not set has boxes for a latitude and longitude, or a Maidenhead locator;
the map's right-click menu and the location search set one at a point too.
A station set that way is not saved: it has tick boxes and a *Download data*
button for the terrain (analysed for an antenna 10 m above ground), the
SoilGrids 250 m soil and the US Census noise estimate, which are used while
it is the station, and *Create new location…* opens the Library's
new-location page there. When A receives, the propagation models are run
from B towards A so the noise is evaluated at the centre, and their map
layers are worded for A receiving.

Choosing a station downloads its terrain in the background when the location
has no profile yet (one location at a time; the side panel and the Library
show *downloading*, *queued* or *saved*), and the horizon used for the map ring,
the slice and the model is re-traced at the selected placement's height
without another download. *Terrain analysis*, between **Map** and **Sun**
in the side panel, always uses station A's terrain and antenna height.
*Show blocked azimuths for angle threshold* and *Above the angle threshold*
use the *Take-off/RX angle threshold* slider. Green means the selected angle
clears the terrain at that azimuth. Red means the terrain reaches or exceeds it.

When station A has a placement with a non-isotropic antenna pattern,
*Colour by* also offers three gain measurements in dBi for each azimuth.

- *Antenna gain (dBi)* uses the angle set by the slider.
- *Gain at the terrain threshold* uses the local terrain horizon angle.
- *Highest gain above the terrain threshold* uses the strongest gain from
  that horizon up to the zenith (90°).

A thin utility bar along the bottom of the window shows a progress bar for
every background download (map tiles, terrain, space-weather feeds) and
antenna solve, and holds the *Library* button at its right-hand end.

*Library* replaces the map with a full-screen view (*Back*, top left, returns
to the map) with three tabs for Locations, Antennas and
[Ionosphere models](#ionosphere-model-configs). [Benchmark](#raytracer-benchmarks)
has its own button in the utility bar.

- **Locations** — *Add new* opens a form with a name and separate boxes for
  latitude, longitude, grid square (Maidenhead) and H3 index. Typing in any
  position box fills in the others, and a click on the OpenStreetMap view
  under the form (drag to pan, scroll or pinch to zoom) sets the position;
  *Save* adds the location. *Edit* on a saved location opens the same form to
  change its name or position. You can also
  delete it. Stations are chosen on the main page, not here: station A and
  station B each pick a location and one of its placements. Each location holds any
  number of *antenna placements*: an antenna from the library, a height above
  ground, and the true bearing of the antenna model's +x axis. Open a
  placement to edit the height, type the bearing, or drag the north-up
  azimuth pattern to rotate it; saving a placement downloads and saves the
  location's terrain if it is not there yet. The rotation plot is drawn over
  an OpenStreetMap street map of the location (*Map − +* zooms it) with the
  terrain horizon at the placement's height as a band around its rim. Beside
  it a 3-D view shows the pattern turned to the same bearing over that
  terrain: the part of the surface below the terrain horizon is grey and the
  terrain itself is a brown rim on the outer sphere.
  Each location also has a *soil conductivity mode*, which sets the ground
  its placed antennas are solved over: *Ignore* (the antenna models keep
  their own ground), *Defaults* (salt water, fresh water, very good, good,
  average, poor or very poor), *Specified* (σ and εr typed in) or *Dataset*.
  The datasets are ITU-R P.832, which exists only as printed maps, so the
  conductivity read off the atlas is picked from its standard values and
  paired with the ITU-R P.368 permittivity; and SoilGrids 250 m, fetched
  from ISRIC for the location (its coordinates rounded to 0.001° are sent).
  SoilGrids has no conductivity layer: εr is estimated from the soil water
  content of the top metre with Topp's equation and σ is the value ITU-R
  P.368 pairs with that εr, so treat it as an estimate. The ground applies
  to the placement plots and to the antenna gains quoted for the stations;
  antennas modelled in free space are left alone.
  A location's page in the Library ends with a *Location view*: the street map in 2D or 3D, centred on the location, with tick boxes for the azimuth ring, the terrain horizon from the saved terrain profile, the noise sources, the LiDAR scan and each antenna placement (its azimuth pattern, and in 3D a mast to its height), and in 3D the map as the ground, the elevation around the position (*DEM*: Mapzen terrain tiles at zoom 14, downloaded when a location is added and kept in `dem/` in the config directory for every location near there) and *LiDAR flat on the map*, which ignores the scan's heights; a scan that lies out of sight is pointed to by an arrow with its distance. Everything changed on the page (name, position, default height, soil and noise settings, antenna placements, point cloud) is kept only by **Save**. The terrain profile is downloaded when a location is saved and again when it is moved (a *Fetch* button appears only if that fails); moving a location also asks SoilGrids and the Census again when those datasets are chosen, and the answers are kept by Save. *Delete* asks first, and *Copy location* at the foot of the page makes a second location like the saved one. A location's page in the Library, and the form that adds a new location, have a *Point cloud* section (on the page its changes are kept by **Save**): one LiDAR
  scan per location, imported from a `.laz` (or `.las`) file by typing its
  path or dropping it on the window. The scan is reduced to a height grid
  (highest point and ground per cell, at most 2048 cells a side) and drawn,
  shaded, over the form's map. A file with a transverse Mercator coordinate
  system (any UTM zone) is placed from it; otherwise it is put at the
  position. *Move the point cloud* makes a drag move the scan and a
  Shift-drag turn it, and there are boxes for the turn and the scale. The
  grid and its place on the map are saved with the location when the form
  is saved (`point_clouds/` in the config directory); *Delete point cloud*
  removes it, again on Save. The scan file itself is copied in beside the
  grid. Both are stored once under a name made from the scan's contents
  and shared by every location that uses the same scan (each with its own
  place on the map); they are deleted with the last location using them. *View: 3D* shows the scan's points (up to three
  million of them, coloured by height and shaded by return intensity) in
  place of the map: drag to orbit, Shift-drag or right-drag to slide,
  scroll to zoom, double-click to reset. A saved cloud's points are read
  from the kept copy of the scan.
  Each location also has a *noise mode*, which gives the propagation models a
  noise profile for the bands from 160 m to 6 m when that location is the
  receiving station: *Ignore* (rural man-made noise is assumed),
  *Defaults* (Wilderness, Rural, Suburban or Urban: the ITU-R P.372
  man-made categories quiet rural, rural, residential and city), *Specify*
  (the noise floor measured on each band, in dBm in a stated bandwidth;
  taken as the total noise, so no atmospheric or galactic noise is added),
  *Dataset* (a P.372 level from how built-up the place is: US Census 2020
  housing units per hectare of the tract, the coordinates rounded to 0.001°
  being sent to the service; or VOACAP's own man-made noise table,
  industrial, residential, rural or remote, −140.4, −144.7, −150.0 or
  −163.6 dBW in 1 Hz at 3 MHz, for which nothing is fetched)
  or *Annotate*. Annotate opens a street map centred on the location on
  which noise sources are placed and removed: houses, rooftop solar, solar
  farms, transformers, substations, above-ground, high-voltage and buried
  power lines, street lights, grow lights, broadband cabinets and phone
  lines, chargers, motor drives, industrial sites, electric fences,
  electrified railways, roads, wind turbines, cell sites and data centres.
  A source being placed follows the pointer with its distance from the
  antenna and the level it would add; lines are drawn point by point in
  blue with the length shown, finished by a double-click or Enter
  (Backspace takes back a point, Esc drops the line). A placed source is
  selected by a click, moved by dragging its points and removed with
  Delete. The location's LiDAR scan can be laid over the map. *Import from OpenStreetMap* brings in the
  power infrastructure mapped within 1.5 km and buildings within 150 m.
  Each source adds noise by its kind and its distance (a typical level at
  10 m and 10 MHz, a slope with frequency, a fall-off with distance) on top
  of a background class; the levels are typical values, not measurements.
  The sources add up to one spectrum, continuous from 0.1 to 60 MHz, which
  is plotted beside the map and on the location's page: hover to read a
  frequency, click to list the sources by their level at it.
- **Antennas** — select **Choose files…**, type a path, drop files on the window,
  or pass one or more `--import-antenna FILE` options at launch. **File formats
  and settings…** lists the supported inputs and optional values. Select a
  saved antenna to see elevation and azimuth cuts or a rotatable 3D pattern.
  Under **Locations**, add it as a placement and set the bearing of its +x axis.

### Antenna import formats

See [example files and expected results](tests/data/antennas/IMPORTS.md) for sample projects and patterns.

| Program | What to open in Trayzers |
|---|---|
| EZNEC | Binary `.ez` models, including versions 4–7 and earlier layouts. |
| [AutoEZ](https://ac6la.com/autoez.html) | MultiNEC `.weq` files with the SLT30 layout, numeric wire designs, supported variables and formulas, direct feeds and simple RLC loads. For complex workbooks, virtual feeds and transmission lines, use **Save Model As → EZNEC (.ez)** in AutoEZ first. |
| MMANA-GAL | Native `.maa` wire models. |
| 4nec2 | `.nec` models with numeric cards or `SY` variables. Supports arithmetic, powers, common math functions, trigonometry in degrees, wire gauges and common length units. |
| [xnec2c](https://github.com/KJ7LNW/xnec2c/tree/master/examples) | `.nec` wire decks. |
| [AN-SOF](https://antennasimulator.com/index.php/knowledge-base/exporting-wires/) | Export linear wires to NEC and include the source and frequency. For solved fields export a [Far-Field Angular Table](https://antennasimulator.com/index.php/knowledge-base/exporting-the-far-field/) with total gain in dBi. |
| NEC 1–5 | The common wire-card subset in `.nec`, `.nec1` through `.nec5`, `.inp`, `.in` or `.deck`. Standard NEC `.out` radiation tables need frequency and vertical, horizontal and total gain. |
| [Altair FEKO](https://2025.help.altair.com/2025/feko/topics/feko/user_guide/appendix/files_native_ffe_format_feko_r.htm) | Spherical `.ffe` exports with a Gain or Directivity result block and theta, phi and total powers. |
| CST Studio Suite | Far-field source `.ffs` with accepted power, frequency and complex fields, or an ASCII table with Abs(Gain) or Abs(Dir.) in dBi. |
| [Ansys HFSS](https://github.com/ansys/pyaedt/blob/main/src/ansys/aedt/core/visualization/advanced/farfield_visualization.py) | A single excitation's complex `.ffd` or gain report CSV. For FFD set **HFSS accepted W** to the accepted power for peak phasors. With that field blank, supply a full sphere for directivity normalization. |
| COMSOL RF | Export a CSV or text table of theta, phi and total gain in dBi, including frequency and its unit when available. |
| [openEMS](https://docs.openems.de/en/stable/concepts/nf2ff.html) | The `.h5` output of CalcNF2FF with `/Mesh`, frequency, linear `Dmax` and both field components. Supports complex arrays and legacy separate real and imaginary arrays. |
| VE3KSM Antenna Studio | `.json` wire models. |

**Wire models** are saved with the geometry, sources, loads, transmission lines
and ground. Trayzers uses its own thin-wire method-of-moments solver. The
normalized project and import notes describe how the model was interpreted.
Common supported cards include GW, GC, GS, GM, GX, GR, GA, GH, GE, EX, LD,
TL, GN and FR. The first FR frequency becomes the design frequency. Inspect
the notes for approximations, especially ground, networks and loads. Surface
patches, proprietary project databases and version-specific NEC solver
behavior require an export of the solved pattern for an accurate comparison.
Spreadsheet expressions are parsed locally. Macros are never run.

**External patterns** use rectangular samples covering all azimuths and
theta from 0° at the zenith to 90° at the horizon or 180° at the nadir.
Elevation and azimuth columns are also supported. A single 2D cut is
insufficient. For example, a CSV header can be
`Frequency [MHz],Theta [deg],Phi [deg],Gain [dBi]`. If the export omits
frequency, include a value such as `14.2MHz` in the file name or set
**Missing MHz** in the import settings. A sweep creates one entry per
frequency. Trayzers interpolates linear powers onto its 1° grid and uses
the supplied polarization components when available. Directivity assumes
100% radiation efficiency and the Library shows a warning. Export absolute
gain to include losses.

A fixed external pattern stays unchanged at all operating frequencies and
soil settings. Select the appropriate frequency entry for each placement.
The pattern works in the station plots, raytracing and benchmarks. Feed
impedance, currents and geometry cannot be recovered from a gain table.

Model axes follow the modelling programs: metres, z up, model azimuth φ from
+x towards +y. A placement's bearing says where +x points, so a direction at
model azimuth φ lies at true bearing `bearing − φ`. With placements on both
stations the prediction panel adds the gain of each antenna towards the path
at the strongest mode's take-off angle.

Trayzers reuses existing `azimuth_dashboard` configuration and cache folders
in place. Your saved Library, captures and benchmark history stay available.
Environment variables with the `TRAYZERS_` prefix take precedence over their
`AZIMUTH_` equivalents, which still work for existing launch scripts.

Storage is `locations.json` (locations and placements), `terrain_profiles/*.terrain`
(about 13 MB each, a compact binary of the full ray set), `antennas.json` and
`antennas/<id>/{model.json,pattern.bin}` (only `pattern.bin` for a fixed pattern) in the per-user config directory
(`~/Library/Application Support/Trayzers` on macOS,
`~/.config/Trayzers` on Linux, `%APPDATA%\Trayzers` on
Windows); `TRAYZERS_CONFIG_DIR` overrides it. `--location NAME[/PLACEMENT]`
and `--second NAME[/PLACEMENT]` pick the stations at launch (a placement is
named by the start of its label, e.g. `Home/Yagi`), `--rx` makes A the
receiver, `--import-antenna FILE` imports a project or an exported pattern, `--library antennas`
opens the Library on a tab, `--antenna NAME` selects an antenna in it,
`--pattern-3d` shows the 3-D view, `--noise-map` opens the noise-source map of `--location`, `--edit-location` opens its page in the Library, `--point-cloud FILE` imports a scan into the open form, `--point-cloud-3d` shows it in 3D, `--pick-map` opens the new-location form
and `--top DEG` starts with that azimuth at the top of the map.

On the main map:

- **Click** a saved-location marker to make that location station B. A
  click anywhere else changes nothing.
- **Right-click** a point to add it to the library under a name, open it in
  the Library's form, or set it as station A or station B without saving it.
- **Click an azimuth number** around the rim to turn that bearing to the top;
  click 0° to return to north up.
- The *Saved locations* layer (`locations`) marks every library location.
- *Location search* in the side panel highlights a place on the map (layer
  `search`, with its own on/off checkbox). Search by city or country name
  (a built-in list of every country and about 140 major cities; a country
  is drawn as its boundary, islands included, with its name at its centre,
  a city as a placemark), by
  latitude and longitude, by Maidenhead square (2 to 8 characters, drawn as
  the square's outline) or by H3 index (drawn as the cell's outline). It only
  highlights: it does not move the map or change the stations.
  `--search TEXT` does the same at launch.

The Antennas tab lists **standard antennas** for each amateur band from 160 m
to 10 m: half-wave dipole, inverted V, quarter-wave vertical, ground plane
with four radials, full-wave loop, and 2- and 3-element Yagis. Each is built
over average ground and tuned to resonance with the solver when added.

The propagation models follow station A's role. When A transmits, the map
layers show A's signal at each point (noise and receive antenna at
the far end); when A receives, they show each point's signal at A (noise and
receive antenna at A).

## Ionosphere model configs

The Library's third tab, *Ionosphere models*, keeps named model
configurations, WAM-IPE captures and [archived grids](#archived-3d-electron-density).

### Real-time model inputs

Open **Library → Ionosphere models** and create or edit a config. For each
eligible input, **Now** shows the available value or grid time in UTC.
**Capture now** copies that value, history or grid into the config when you
save. For IRI-2026, NeQuick 2, E-CHAIM and NEDM, **Update at run time**
reads the available feed for the model time each time a calculation starts.
SAMI3 offers **Manual** and **Capture now** for its numeric inputs.
A capture fixes the input while the model clock continues to advance.

| Model | Available inputs |
|---|---|
| IRI-2026 | Smoothed sunspot number R12, IG12, daily F10.7, its 81-day and 365-day means, and three-hourly ap history. Select **Real-time inputs** for both members of each pair to use them independently. A single manual R12 or IG12 determines its partner. A single manual daily or 81-day flux sets both values and the yearly mean. |
| NeQuick 2 | **Live R12** or **Daily solar flux**. The bundled R12 table uses the live index outside its date range. Capturing R12 takes precedence over the table. |
| E-CHAIM | Daily, 27-day and 81-day F10.7, IG12, three-hourly ap and, with storm perturbations enabled, integrated Dst. |
| NEDM | Daily F10.7 when the solar flux source is **Looked up for the date**. |
| SAMI3 | Previous day's F10.7, 81-day mean F10.7, previous UTC day's Ap and current Kp. Weimer convection also accepts GSM By and Bz, solar wind speed and proton density. |

For spatial inputs, select **GloTEC** or **WAM-IPE** in the F2 peak
controls. IRI uses foF2 and hmF2, E-CHAIM uses NmF2 and hmF2, and NeQuick
uses foF2 with its own M(3000)F2 map. IRI also accepts foE, hmE and foF1
from WAM-IPE profiles. A capture stores the selected grid in
`ionosphere_models.json`. Maps, slices and raytraces interpolate the grid
at each location. Automatic selection uses the closest available grid
within 45 minutes of the requested time. Missing grids and missing peaks
at individual locations leave the model estimate in place.

The app combines [SWPC observations](https://services.swpc.noaa.gov/),
[GFZ time series](https://kp.gfz.de/en/data) and the [IRI index files](https://irimodel.org/indices/).
The monthly indices may include predictions. Solar flux means use full
trailing windows. The IRI daily series fills gaps in the other sources.
The app estimates ap from planetary Kp where necessary and stops at the
first missing three-hour interval. E-CHAIM weights hourly Dst with the
[model's persistence factor](https://agupubs.onlinelibrary.wiley.com/doi/10.1002/2017JA024398).

If a live value is unavailable, the editor disables capture. Automatic
empirical models retain their fallback estimates when data is missing.
These include R12 of 70, flux and IG12 estimated from R12, and quiet
magnetic conditions. SAMI3 starts with manual inputs. To refresh a captured
value, click **Capture now** again before generating the model. Older SAMI3
configs with automatic inputs open in **Manual** mode using the last
successful run’s numbers when available, or the saved numeric settings
otherwise. Reopening a result keeps its original conditions. Archived
densities and saved WAM-IPE grids also keep their original data.

### Captures and simulations

**WAM-IPE Nowcast Capture.** Choose *Add new → WAM-IPE Nowcast Capture*,
enter a name and click **Save**. There are no model settings. The editor
shows the latest downloaded run's initialization and valid times in UTC.
**Init time** follows the run cycle (00Z, 06Z, 12Z or 18Z). For example,
a `wrs 12z` capture shows 12:00 UTC even when the file's `init_date` is 15:00.
The ipe05 maps update on a five-minute cadence. When the matching ipe10
density is five minutes earlier, the editor also shows its valid time.
Save becomes available once the app has both parts from the same
run. A maps-only download cannot supply a complete capture.

The saved config supplies TEC, foF2, hmF2, foE, hmE, foF1, hmF1 and ymF2
rasters, E and F slice layers and the full electron density profile. Select
it by name in the map, slice, raytrace or benchmark controls. Raytraces
and benchmarks use the captured density grid and epoch with the app's
solar indices for that epoch. Live refreshes never replace the capture.
Renaming and duplicating preserve the original data. Add a new config to
capture another time. Keep the `wam_ipe/` folder with `ionosphere_models.json`
when moving or backing up the Library.

**Running SAMI3.** Open *Library → Ionosphere models → Add new*, enter a
name, select *SAMI3* and click **Generate model**. The button saves the
current settings and starts a background run. You can leave the Library
and keep working. One simulation runs at a time. Use **Cancel run** to
stop after the current step. The config shows the UTC completion time of
the last successful run and the UTC time the result represents.

With **Auto**, SAMI3 tries CubeCL, direct wgpu and then CPU for field-line
physics. **Force GPU** requires GPU field steps and profile sampling.
**Force CPU** uses the double-precision solver for both stages.
GPU work includes ion-pair collisions, daytime photoionization, chemical
production and loss, and the parallel velocity and density equations for
the seven ions. It uses single precision. The CPU retains the model state,
temperature equations, potential, cross-field transport and timestep
control in double precision. Each batch keeps the intermediate equations
on the GPU and returns the ion velocities, densities and five daylight
rates needed for heating. Small differences from an all-CPU run can
accumulate over time.

SAMI3 checks each batch of field lines against double-precision control
lines. A device failure or failed check discards the candidate step and
retries from the last accepted state when the compute setting allows it.
The final geographic sampling can reuse a healthy device. After a field
failure, sampling tries the allowed backends independently. The app can
reuse a successful GPU worker for the next run with the same compute
setting. It rebuilds the model and sampling plan for each run.
The configuration and model notes show the accepted field-step count by
backend and the profile backend. Older snapshots show a CPU simulation
without step counts. See the [nowcast timings and accuracy checks](docs/sami3-field-pipeline.md).

Each SAMI3 run ends at the current UTC time when you click **Generate
model** or **Regenerate model**. *Simulated duration* determines how far
back the simulation starts.
**Nowcast** (the default) simulates the last 60 seconds. **1 Hour** and
**12 Hours** allow a longer spin-up. Solar, magnetic and solar wind
inputs stay fixed throughout the run.

Choose the starting electron density under **Initial density**.

- **IRI-2026** (default) calculates a geographic profile at the start time
  using the configured solar flux.
- **WAM-IPE** uses the full NOAA ipe10 density grid for the ten-minute
  interval containing the simulation start. For example, a 12-hour run
  ending at 09:37 UTC starts with the previous day’s 21:30 UTC grid.
  Trayzers reuses matching live data or downloads that grid in the background.
  The run records the WAM-IPE cycle and valid time. If the grid is
  unavailable, generation stops and the previous successful result is kept.
- **SAMI3 reference** starts with the same profile everywhere, which can
  make short runs look nearly uniform.

SAMI3 keeps its reference ion fractions and initial temperatures, then
evolves the plasma for the selected duration. Where the WAM-IPE volume
has no usable density, the solver retains the local reference density.

The full grid uses several GB of RAM. See the bundled solver's
[scientific limitations](https://github.com/jweisbaum/sami3_rust/blob/main/REFERENCE_DEVIATIONS.md).

**Regenerate model** starts a fresh solve. The last successful snapshot
stays in `sami3/<config-id>.bin` beside the config index until replaced
or deleted. Cancelled and failed runs leave it intact. Changing the saved
options hides layers from an older run until the settings match again or
you regenerate. Renaming preserves results. A duplicate needs its own run.

The saved profiles supply foF2, NmF2, hmF2, vertical TEC from 90 to
2,000 km, foE, hmE, foF1, hmF1 and electron density at 300 km. The slice
also offers E and F bands and height comparisons. F1 requires a daytime
ledge or peak below F2. The E peak search stops below the F1 window
at 140 km and uses 110 km when no local E peak is resolved. Missing
coverage leaves gaps. The map and slice share a color scale fitted to
each output of each run. The legend gives its limits. Typically the
lowest and highest 2% of valid samples saturate at the end colors.
The saved values and slice readouts retain their physical units.
For example, after
generating a config named `My run`, try the following command.

```sh
Trayzers --model-layer "My run/fof2" --slice-target 51,-1 --slice-model "My run/tec" --slice-layer "F=My run"
```

**Maps from a saved config.** Find the generated SAMI3 maps and other
saved configs in the raster picker and the slice under *Ionosphere model*.
The label includes the config name, type and output, for example
`Jons model (NeQuick 2): foF2`. WAM-IPE captures retain their native
grids and timestamps. The other models use a 2.5° geographic grid.
SAMI3 remains at the generated time. Computed maps otherwise follow the current
five-minute interval and the inputs selected in the config.
Deleting a config removes its layers. `--model-layer "CONFIG/output"` draws
one at launch and `--slice-model "CONFIG/output"` adds one to the slice
(outputs by key: `fof2`, `nmf2`, `hmf2`, `m3000`, `foe`, `fof1`, `hmf1`,
`b2bot`, `h0`, `k`, `modip`, `tec`, `hme`, `ne300`, `ymf2`).

**Slice layers.** Choose one source for each D, E and F band. Each source’s
*height only* entry is independently selectable in the same dropdown.
A daytime F1 appears below F2 when the source resolves it. Its peak is
outlined to distinguish touching bands. A single F band means the model
did not resolve a separate daytime F1 there.

From the model configs: IRI-2026 gives D, E and F (with F1 when an F1 option
is on), NeQuick 2, E-CHAIM, SAMI3 and WAM-IPE captures give E and F (with F1), NEDM gives E. The
hover text on each choice says how that model's band is taken. The live
feeds: GloTEC for F only (hmF2, with the slab thickness TEC ÷ NmF2 drawn
hmF2 ± slab/2; the slab is an equivalent thickness of the whole column, so
the band is wide; GloTEC has no F1, so its F layer is never split), and
WAM-IPE for E and F (E and F1 heights and edges from its density profiles,
the edges where the profile falls to half the layer's density, meets a
valley floor, or, above F1, reaches twice it; F2 as hmF2 ± ymF2). Neither
feed has a D region.
A WAM-IPE F1 is only taken where the sun is up (zenith angle under 90°) and
at least 30 km below the F2 peak of the same profile, so the night-time F2
peak or a gently rising bottomside is not mistaken for an F1 ledge; this
applies to the WAM-IPE foF1 and hmF1 everywhere they are used. The layer
source selection is independent of the mirror heights used in propagation
predictions. `--slice-layer F=glotec`, `F=glotec-height`, `E=wamipe`,
`E=wamipe-height`, `--slice-layer "F=My config"` or `"F=My config@height"`
(repeatable) set a row at start-up.

**NeQuick 2** is computed (`src/ionomodel/nequick.rs`): a Rust
rewrite of `NeQuick_2.for` and of the vertical integration of `slQu_2.for`
from the ITU-R P.531 supplement, checked against the original built with
gfortran at 240 places, months, hours and flux levels (anchor heights,
layer amplitudes and thicknesses, electron content to 20,000 km and the
density at eight heights agree to better than 3 parts in 10,000). All its
options are honoured except a MODIP grid file of your own, which is not
read.

**NEDM** is computed in part (`src/ionomodel/nedm.rs`), from the papers,
since no code is public: the peak height hmF2 (NPHM, Hoque and Jakowski
2012) and the E layer (foE and NmE, as printed in the NEDM2020 paper). The
peak heights agree with DLR's own IMPC service to 5 millionths of a km at
14 profiles. The rest of NEDM cannot be written from what is openly
readable: the plasmasphere paper prints no coefficients, and the peak
density (NPDM) and electron content (NTCM-GL) papers could not be read.
So an NEDM config gives no foF2, NmF2 or TEC map, and its three TEC options
do nothing. The E layer follows the paper; DLR's service computes its
sunlight factor differently, giving about 27 % less at the equator at noon.

**IRI-2026** is computed (`src/ionomodel/iri/`): a Rust rewrite of
`IRI_SUB` and the routines it calls (irifun, iritec, igrf, rocdrift) with
its coefficient tables in `assets/iri2026.bin` (0.9 MB), checked against
the original built with gfortran at 372 cases: 120 with the standard
options over random places, months, hours and years 2001 to 2024, six for
each of 36 other option choices, 20 at night near the equator and 16 with
a plasmapause. Densities and TEC agree to within 2 parts in 10,000, heights
to 0.005 km, probabilities to 0.00006. It gives the full electron density
profile with every choice of foF2 map, hmF2, bottomside, F1, topside and
plasmasphere model, user values, the storm models, and the maps of F1,
spread-F, sporadic-E and bubble probability, equatorial drift, the auroral
boundary and TEC between the configured heights. Not computed: electron
and ion temperatures and ion composition (they need NRLMSIS), the FT-2001
D region (IRI-1990 is used), the LAY profile, FIELDG and CGM coordinates.
The foF2 storm model uses the last 13 three-hourly ap values and stays
quiet if the history is too short. The IRI licence notice and the acknowledgement IRI
asks for are in the module's header.

**E-CHAIM** is computed (`src/ionomodel/echaim/`): a Rust rewrite of the
E-CHAIM 3.2.4 C code with its coefficient databases converted to
`assets/echaim_*.bin` (1.9 MB): the F2 peak, the storm perturbation, the
F1, E and thickness parameters, the profile, the FIRI-2018 D region, the
auroral precipitation (with NRLMSISE-00) and the AACGM-v2 coordinates. It
matches the C, built against its own databases, at 256 places and times
from 2000 to 2024 to within the rounding of the stored reference (densities
to 5 parts in 10 million). Maps cover 45° AACGM latitude and north only,
as the model does. The app uses synthetic integrated AE with the polar cap
index set to zero and the model's default AE for precipitation. If Dst or
ap is missing, the model uses its standard substitutes. AACGM coefficients end at 2025; the 2020 to 2025
change is carried on to 2030, after which the model refuses to run.
**Licence:** E-CHAIM is GPL-3.0-or-later (AACGM-v2 GPL-2.0-or-later), and
the rewrite is a derivative work, so building the app with it puts the app
under the GPL version 3 or later.
The prediction engine does not use any config.

| Type | Model | Taken from |
|---|---|---|
| IRI-2026 | International Reference Ionosphere 2026 | the table of the 50 `JF` switches in `irisub.for` (version 2026.04), the prompts of `iritest.for` and `00_readme.txt` at irimodel.org/IRI-2026 |
| NeQuick 2 | NeQuick 2 (ITU-R P.531) | the ITU-R P.531 software supplement (`README.txt`, `NeQuick_2.for`, `slQu_2.for`), Report ITU-R P.2297-1, ICTP's web model |
| E-CHAIM | Empirical Canadian High Arctic Ionospheric Model | the E-CHAIM Primer (version 3.0) and the C package (version 3.2.4) |
| SAMI3 | NRL SAMI3 3.22 | [Native Rust solver](https://github.com/jweisbaum/sami3_rust/blob/main/README.md), [configuration](https://github.com/jweisbaum/sami3_rust/blob/main/CONFIGURATION.md) and [profiles](https://github.com/jweisbaum/sami3_rust/blob/main/OUTPUTS.md) |
| WAM-IPE Nowcast Capture | NOAA WAM-IPE | Trayzers download of ipe05 maps and matching ipe10 density |
| NEDM | Neustrelitz Electron Density Model (NEDM2020) | Hoque, Jakowski and Prol (2022), DLR's model page, the IMPC models service interface, the CCMC run forms |

*Add new* opens a form with a name and a type. Picking the type brings up
that model's options, in groups, each with:

- its control: a tick box, a choice, or a number with its unit and range;
- a hint underneath saying what the option does and when to change it;
- on the right, what the model's documentation calls it (`JF(26)`,
  `OARR(1)`, `flx`, `precip`), so a setting can be traced to the source;
- *changed* and a *default* button once it differs from the model's default
  (the default is also marked in each choice list).

An option that asks for a value (*foF2: User value*) shows the value field
only while that choice is made. An option that another setting makes
irrelevant stays in the list, greyed, with the reason: *Not used now: it
applies only while hmF2 model is BSE-1979*. *search options* narrows the
list by any word of a label, a hint or a documentation name, and *Reset all
to defaults* puts every option back.

For IRI-2026 a line above the options gives the switches the settings stand
for, in the form the IRI code documents them (`JF(4, 5, 6, 23, 30, 33, 35,
39, 40, 47)` false and all others true is the IRI-2026 standard), and names
the switches that differ from the standard. Where IRI pairs two switches
into one choice of several (the topside, the F1 layer, hmF2, the bottomside
thickness, sporadic E), the pair is one option. The two message switches,
`JF(12)` and `JF(34)`, have no option.

*Save* needs a name and a type. A saved config opens in the same form with
*Save* (once something has changed), *Revert*, *Duplicate* and *Delete*
(with a confirmation). Its name and options can be changed at any time; its
**type is fixed** and shown as text. To get the same settings under another
type, add a new config. Names are unique without regard to case.

Configs are kept in `ionosphere_models.json` in the same directory as the
saved locations. A value the file holds that the model no longer has, or
that is out of range, is dropped in favour of the default when the file is
read; the other configs and values are kept.

`--library ionosphere` opens the tab, `--iono-config NAME` opens a saved
config and `--iono-new TYPE` (`iri-2026`, `nequick-2`, `e-chaim`, `nedm`, `sami3`, `wam-ipe-nowcast-capture`) opens the form for a new one with the type picked.

See the SAMI [source notices](https://github.com/jweisbaum/sami3_rust/blob/main/NOTICE). The NeQuick 2 package says it is
meant for scientific use only, E-CHAIM is under the GNU GPL version 3, IRI
asks for an acknowledgement, and no source code is published for NEDM.

## Download cache and Settings

Everything downloaded for a place goes into one cache directory (the OS
cache directory's `Trayzers`, or `$TRAYZERS_CACHE_DIR`): map tiles,
terrain tiles, the high-resolution elevation tiles of the location view, and,
by H3 cell (resolution 9, about 0.1 km²), the terrain profile, SoilGrids
estimate and Census housing density of each point looked up. Stations in
the same cell share soil and housing estimates. Terrain profiles require
matching station coordinates because the first sample is only 10 m away.
*Fetch again* on a location's page asks the server anew. The cache holds
up to 1 GB. Trayzers counts its contents at startup, every
few minutes and after each terrain download, and the files changed longest
ago are deleted until it fits. Saved locations (with their own terrain
profile and scans) and antennas are not in the cache.

Open **Settings** at the bottom right. The header shows the app version.
Choose a saved location under **Station A at startup** to load it and
center the map there on future launches. Select **None** to start at
0°, 0° with Station A unset. The default follows a renamed location.
`--location`, `--center` and `--locator` override it for a single launch.

Use **Language** to switch immediately between English (the default),
French, Italian, German, Spanish, Simplified Chinese, Japanese, Korean,
Portuguese, Arabic, Ukrainian, Russian and Hebrew. Each language appears
under its own name.
The translations work offline. Some technical descriptions and diagnostics
remain in English. Layer searches accept both English and translated names.

Settings also lets you choose the [Compute Backend](#gpu-acceleration),
check cache usage, set the cache limit (50 to 1024 MB) or delete the cache.
Trayzers keeps the default station, language, backend and cache limit
in `settings.json`.

The views of the main window (location, azimuth, interactive) are put in
another order by dragging the tab at the foot of a view onto another view.

## Building

### Updating translations

The [UI catalogs](assets/i18n) use the English text as the key and fallback.
Keep numbered placeholders such as `{0}` intact when editing a translation.
The initial translations were made with assistance from
[Argos Translate models](https://github.com/argosopentech/argospm-index).
Run `cargo test --bin Trayzers i18n::` to check the catalogs and font coverage.
If a new character needs a glyph, install Python's `fonttools` and run
`python3 tools/subset-ui-fonts.py /path/to/google/fonts/ofl` with a local
copy of [Google Fonts](https://github.com/google/fonts/tree/main/ofl)
containing Noto Sans SC, JP, KR, Arabic and Hebrew. The [font subsets and
license](assets/fonts) are included in the repository for regular builds.

### Building the desktop app

Requires a stable Rust toolchain (1.89 or newer). Windows MSVC builds
use the Windows SDK resource compiler to embed the app icon. The
[desktop icons](packaging/icon.md) are included in the repository.

Clone Trayzers and run the setup script from the app checkout. The script
downloads the two Rust libraries next to `trayzers` using the same revisions
as the automated builds. On Windows, run these commands in Git Bash.

```sh
git clone https://github.com/jweisbaum/trayzers.git
cd trayzers
bash tools/checkout-libraries.sh
cargo build --release --locked
./target/release/Trayzers
```

Cargo uses [SAMI3](https://github.com/jweisbaum/sami3_rust) at
`../sami3_rust` and the [HF raytracers](https://github.com/jweisbaum/trayzerses_raytracers)
at `../trayzerses_raytracers`. Changes in either checkout apply on the next
build. The setup script leaves existing checkouts and local edits intact.
The packaged app runs without the source directories.

On macOS, package the local build with its Finder and Dock icon.

```sh
packaging/macos-app.sh target/release/Trayzers.app target/release/Trayzers
open target/release/Trayzers.app
```

On Linux the usual windowing development headers are needed at build time
(`libxkbcommon-dev`, `libwayland-dev`, `libgl1-mesa-dev` on Debian/Ubuntu);
these are standard system libraries that are linked dynamically, like on every
other Linux GUI program. For the Linux launcher, put `Trayzers` on
your PATH, install `Trayzers.desktop` in `~/.local/share/applications/`
and install `Trayzers.png` from the release archive in
`~/.local/share/icons/hicolor/256x256/apps/`.

### Supported targets

| OS | x86-64 | ARM64 |
|---|---|---|
| macOS | `x86_64-apple-darwin` | `aarch64-apple-darwin` (Apple silicon) |
| Windows | `x86_64-pc-windows-msvc` | `aarch64-pc-windows-msvc` |
| Linux | `x86_64-unknown-linux-gnu` | `aarch64-unknown-linux-gnu` |

Cross-compile with `cargo build --release --target <triple>` after
`rustup target add <triple>`. The GitHub Actions workflow in
`.github/workflows/build.yml` checks all six targets on branches and pull
requests and assembles a universal macOS `.app` from the two Mac builds.

### Publishing a release

Keep the version in `Cargo.toml`, `Cargo.lock`, `packaging/Info.plist` and
`packaging/Trayzers.rc` in sync. Check the two library revisions pinned in
`tools/checkout-libraries.sh` before tagging the release commit.
Push an annotated version tag such as `v0.1.2` with the release notes in
the tag message. GitHub Actions checks out both libraries on each runner,
runs the tests and builds all six targets. Once all checks pass, it publishes
the Mac disk images, Windows and Linux executables, archives, license notices
and SHA-256 checksums in one GitHub Release. Branch builds and manual workflow
runs only upload artifacts.

## Command line

All options are optional.

```
Trayzers [--center LAT,LON | --locator GRID] [--radius DEG]
                  [--layers all|none|a,b,c] [--clock utc|local|both]
                  [--terrain HEIGHT_M] [--slice AZ_DEG] [--slice-flat] [--slice-long]
                  [--slice-target LAT,LON] [--charts all|none|a,b,c] [--chart-window 6h|24h|3d|7d|30d]
                  [--location NAME[/PLACEMENT]] [--second NAME[/PLACEMENT]] [--rx]
                  [--import-antenna FILE]... [--library locations|antennas|ionosphere|python] [--benchmark] [--antenna NAME] [--pattern-3d]
                  [--iono-config NAME] [--iono-new iri-2026|nequick-2|e-chaim|nedm|sami3|wam-ipe-nowcast-capture]
                  [--model-layer "CONFIG/output"] [--slice-model "CONFIG/output"]... [--pick-map] [--top DEG] [--search TEXT]
                  [--size W,H] [--no-panel] [--interactive | --interactive-globe]
                  [--screenshot FILE.png]
layers: radials, rings, latitude, longitude, maidenhead, landsea, osm, locations, search,
        daynight, sza, altterm, geomag, mlt, dip, gyro, conjugate, hops,
        hopsterrain, indices, aurora, drap, tec, fof2, ionosondes,
        horizon, terrain, takeoff
charts: xray, protons, kp, dst, wind, imf, f107, ssn
```

Examples:

```sh
Trayzers --locator FN42li --radius 40
Trayzers --center 51.5,-0.1 --layers radials,rings,daynight,altterm,dip --clock utc
Trayzers --location Home --radius 6
Trayzers --location "Home/Yagi" --second "Field day" --models2 voacap
Trayzers --import-antenna ~/Antennas/40m-dipole.ez --library antennas --pattern-3d
```

`--screenshot` renders a few frames, writes the window to a PNG and exits.

## Testing

```sh
cargo test
```

The tests cover the projection round trip, great-circle maths, Maidenhead
encoding, the solar ephemeris against known equinox and solstice values,
the full WMM2025 field against all 100 NOAA test values (to 0.05 nT and
0.01°), the dipole pole, contour extraction, Web Mercator tile indexing, and
the embedded data files.

## Layout

```
src/main.rs     entry point and command-line parsing
src/app.rs      eframe application: panel, zoom handling, raster/texture caching
src/geo.rs      spherical geometry, azimuthal equidistant projection, Maidenhead
src/raster.rs   per-pixel basemap/OSM reprojection and night shading (rayon)
src/layers.rs   vector overlays drawn with the egui painter
src/locations.rs saved locations index (JSON), antenna placements, terrain profile files
src/library.rs  full-screen Library (locations, placements, antennas, ionosphere model configs) and the searchable picker
src/ionoconfig.rs  ionosphere model configs: model types, option lists with hints, the saved index (JSON)
src/ionomodel.rs  the rewritten ionosphere models: shared interface, the maps of each saved config
src/ionomodel/echaim/  E-CHAIM 3.2.4, rewritten from the reference C (GPL-3.0-or-later)
src/ionomodel/iri/  IRI-2026, rewritten from the reference Fortran
src/ionomodel/wam.rs  WAM-IPE capture maps, slice bands and density sampling
src/ionoconfig/wam.rs  persistent WAM-IPE capture files
src/ionomodel/sami3.rs  SAMI3 integration, profile sampling, maps and slice bands
src/ionoconfig/sami3_runs.rs  background simulation jobs and saved snapshots
src/ionomodel/nequick.rs  NeQuick 2 (ITU-R P.531), rewritten from the reference Fortran
src/ionoconfig/  options for IRI, NeQuick, E-CHAIM, NEDM and SAMI3
../sami3_rust/  native SAMI solver, reference data and source notices
src/antenna/catalog.rs standard HF antennas per band, tuned to resonance
src/slippy.rs   Web Mercator OpenStreetMap view for picking a location's position
src/noise.rs    noise modes for locations, noise-source model, Census and OpenStreetMap lookups
src/cloud3d.rs  orbit camera and GPU point drawing for the point-cloud 3-D view
src/climatology.rs  global grids of the CCIR/URSI foF2, foEs and noise climatology layers
src/pointcloud.rs  LAZ/LAS import to a height grid, transverse Mercator placement, saved grid format
src/swpcanom.rs SWPC's WAM-IPE TEC and MUF anomaly maps, read from its picture
src/soil.rs     soil conductivity modes for locations, default ground classes, SoilGrids lookup
src/antenna/    antenna library: model.rs (normalised wire model), formats/ (wire projects and far-field imports),
                mom.rs (method-of-moments solver), pattern.rs (gain grid file), store.rs (index, solve queue), view.rs (2-D/3-D plots)
src/osm.rs      tile store, background fetch threads, disk cache
src/realtime.rs space-weather feeds: polling threads, parsers, grids, series, colour maps
src/charts.rs   time-series charts (axes, bands, bars, areas, hover) for the panel below the map
src/slice.rs    vertical profile along an azimuth: data assembly and drawing
src/raytraces.rs and src/raytraces/  2D and 3D slice traces, geographic raytrace maps, density profiles and solver adapters
../trayzerses_raytracers/  standalone A–P library used by the slice
src/ccir.rs     CCIR/URSI monthly-median foF2 and M(3000)F2 maps, modip grid, hmF2
src/voacap.rs   VOACAP coefficient maps: CCIR 322 atmospheric noise and foEs
src/ionex.rs    gzip and Unix-compress decoders, IONEX parser, GIM feed
src/netcdf3.rs  pure-Rust classic NetCDF reader
src/hdf5.rs     pure-Rust HDF5 / NetCDF-4 reader (read-only subset)
src/ncload.rs   model output file loader (TEC, NmF2/foF2, hmF2, 3-D density)
src/wamipe.rs   automatic WAM-IPE download (NOMADS, iSWA mirror as fallback) and ipe10 profile reduction
src/wamipe/density.rs  shared WAM-IPE nowcast density for rasters, slices and raytracing
src/app/density.rs     slice density source picker and background sampling
src/slice_density.rs   distance and height sampling of electron density
src/slice/density.rs   density colours, legend and hover values
src/iono.rs     ionospheric layer model, absorption and noise for the HF predictor
src/predict.rs  HF circuit prediction: modes, MUF/FOT/LUF, losses, SNR, reliability, multipath
src/models2.rs  Propagation models: named models, their settings, data sources and outputs
src/p533.rs     ITU-R P.533 auroral loss table, operational-MUF ratio and distant-circuit formula
src/modelview.rs prediction settings, map coverage grid, slice bands and mirror hops, day table
src/sun.rs      sub-solar point
src/terrain.rs  terrain tiles, radial ray tracing, viewshed and horizon
src/wmm.rs      WMM2025 spherical-harmonic field, centred-dipole frame
src/contour.rs  lat/lon scalar grids and marching-squares iso-lines
src/borders.rs  land boundaries for slice crossings and country polygons for search
assets/         ne1_4096.jpg, landmask_2048.png, borders_50m.bin, countries_50m.bin, WMM2025.COF, ccir_ursi.bin, voacap_coeff.bin
```

## Data credits

- Natural Earth, naturalearthdata.com, public domain.
- World Magnetic Model 2025, NOAA National Centers for Environmental Information.
- © OpenStreetMap contributors, ODbL, for map tiles.
- Terrain tiles: Mapzen and the AWS Open Data program, derived from SRTM,
  GMTED2010, ETOPO1 and other public sources.
- Space weather: NOAA Space Weather Prediction Center (OVATION, D-RAP,
  GloTEC, GOES, Kp, Dst, solar wind); ionosonde summary by KC2G at
  prop.kc2g.com, built on GIRO, NOAA/NCEI, Australian BoM and INGV data.
- WAM-IPE output: NOAA/NCEP Central Operations (NOMADS); NASA CCMC iSWA for
  the WAM-IPE mirror.
- EZNEC `.ez` and MMANA-GAL `.maa` readers were written from the MIT-licensed
  decoders in github.com/stevenmburns/antennaknobs (© 2024 Steven Burns); the
  `.ez` test fixtures come from the same repository. VE3KSM Antenna Studio
  (Apache-2.0) documents its JSON save format. H3 indexing by the `h3o` crate.
