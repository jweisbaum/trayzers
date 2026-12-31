#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const MIN_FONT_PT: f32 = 15.;
mod units;
mod antenna;
mod app;
mod borders;
mod cache;
mod ccir;
mod charts;
mod climatology;
mod clocks;
mod cloud3d;
mod compute;
mod contour;
mod dem;
mod dropdown;
mod ecmwf;
mod geo;
mod hdf5;
mod identity;
mod i18n;
mod job_log;
mod priority;
mod ionex;
mod iono;
mod layers;
mod library;
mod locations;
mod models2;
mod modelview;
mod ncload;
mod netcdf3;
mod noise;
mod osm;
mod p533;
mod places;
mod pointcloud;
mod predict;
mod raster;
mod raytraces;
mod realtime;
mod slice;
mod slice_density;
mod slippy;
mod soil;
mod spots;
mod geomag;
mod ionoconfig;
mod ionomodel;
mod swpcanom;
mod sun;
mod terrain;
mod voacap;
mod wamipe;
mod wmm;

/// Command-line options. All optional; the defaults give a world map centred on 0°, 0°.
///
/// ```text
/// Trayzers [--center LAT,LON | --locator GRID] [--radius DEG]
///                   [--layers a,b,c | --layers all | --layers none] [--clock utc|local|both]
///                   [--no-panel] [--screenshot FILE.png]
/// ```
/// Layer names: see [`app::Layers::NAMES`].
#[derive(Default)]
pub struct StartupOptions {
    pub center: Option<geo::LatLon>,
    pub radius_deg: Option<f64>,
    pub layers: Option<app::Layers>,
    pub clock: Option<app::ClockMode>,
    pub panel_open: Option<bool>,
    /// Highlight this place at launch (`--search TEXT`): a city or country
    /// name, `lat,lon`, a Maidenhead square or an H3 index.
    pub search: Option<String>,
    /// True azimuth drawn at the top of the map (`--top DEG`); north when absent.
    pub top_az: Option<f64>,
    /// Open the split view (`--interactive`); true for the globe
    /// (`--interactive-globe`).
    pub interactive: Option<bool>,
    /// Open the location view beside the maps (`--location-view`).
    pub location_view: bool,
    /// Open on the Settings page.
    pub settings: bool,
    pub live_verify: bool,
    pub graphs: bool,
    pub screenshot: Option<std::path::PathBuf>,
    /// Start a terrain analysis at launch with this antenna height (m above ground).
    pub terrain_height_m: Option<f64>,
    /// Initial window size in logical pixels.
    pub window: Option<(f32, f32)>,
    /// With `--screenshot`: capture this many consecutive frames (FILE_000.png, ...).
    pub burst: Option<usize>,
    /// Override the slice bearing (degrees) when launching with --slice-target.
    pub slice_az: Option<f64>,
    /// Slice view on a flat earth instead of curved.
    pub slice_flat: bool,
    /// Slice follows the long path.
    pub slice_long: bool,
    /// Mark the midpoints of the short and long paths (`--slice-midpoints`).
    pub slice_midpoints: bool,
    /// Layers switched on in the slice (names as for `--layers`, and `soil`).
    pub slice_layers: Vec<String>,
    /// Target point for the slice (`--slice-target LAT,LON`).
    pub slice_target: Option<geo::LatLon>,
    /// Propagation models rows to select and calculate at start-up (`--models2`).
    pub models2: Vec<models2::Kind>,
    /// Ground reflection loss source for those (`--models2-ground`).
    pub models2_ground: Option<models2::GroundSource>,
    /// F2 mirror height source for those (`--models2-height`).
    pub models2_height: Option<models2::HeightSource>,
    /// Tick every map layer and open the first prediction panel
    /// (`--models2-all`).
    pub models2_all: bool,
    /// The one map layer each Propagation models configuration produces.
    pub models2_map: Option<modelview::Overlay>,
    /// Show the H3 histogram layer of the first map quantity (`--models2-hist`).
    pub models2_hist: bool,
    /// Range, degrees, to calculate the model map layers for
    /// (`--models2-range`), when wider than the map.
    pub models2_range: Option<f64>,
    /// Spot layers on at launch (`--spots wspr,rbn`), their time window in
    /// minutes (`--spots-window`) and callsign filter (`--spots-call`).
    pub spots: Vec<String>,
    pub spots_window: Option<u32>,
    pub spots_call: Option<String>,
    /// Station A at launch: a saved location by name, optionally `NAME/PLACEMENT`.
    pub location: Option<String>,
    /// Station B at launch (`--second NAME[/PLACEMENT]`).
    pub second: Option<String>,
    /// Station A receives instead of transmitting (`--rx`).
    pub rx: bool,
    /// Antenna project files to import into the library at launch.
    pub import_antennas: Vec<std::path::PathBuf>,
    /// Open the dedicated raytracer benchmark page.
    pub benchmark: bool,
    /// Open the Library window on this tab (`--library locations|antennas|ionosphere|python`).
    pub library: Option<library::Tab>,
    /// Select this antenna (by name) in the Library at launch.
    pub antenna: Option<String>,
    /// Open this ionosphere model config (by name) in the Library at launch.
    pub iono_config: Option<String>,
    /// Open the Library's new ionosphere model config form, with this type picked.
    pub iono_new: Option<String>,
    /// Draw this map of a model config (`--model-layer "NAME/output"`).
    pub model_layer: Option<String>,
    /// Add these maps of model configs to the slice (`--slice-model "NAME/output"`).
    pub slice_models: Vec<String>,
    /// `--slice-layer LAYER=SOURCE`: a slice layer and the model it is drawn from.
    pub slice_layer_srcs: Vec<String>,
    /// Show the 3-D far-field view instead of the 2-D cuts.
    pub pattern_3d: bool,
    /// Open the noise-source map of `--location` at launch (`--noise-map`).
    pub noise_map: bool,
    /// Open the Library page of `--location` at launch (`--edit-location`).
    pub edit_location: bool,
    /// Import this scan into the open location form (`--point-cloud`).
    pub point_cloud: Option<std::path::PathBuf>,
    /// Show the form's point cloud in 3-D (`--point-cloud-3d`).
    pub point_cloud_3d: bool,
    /// Open the Library's map picker at launch (`--pick-map`).
    pub pick_map: bool,
    /// Which space-weather charts to show (`--charts`).
    pub charts: Option<app::ChartSet>,
    /// Time window of the space-weather panel (`--chart-window`).
    pub chart_window: Option<charts::Window>,
}

fn parse_args() -> Result<StartupOptions, String> {
    let mut o = StartupOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--center" => {
                let v = value("--center")?;
                let (lat, lon) = v.split_once(',').ok_or("--center expects LAT,LON")?;
                let lat: f64 = lat.trim().parse().map_err(|_| "bad latitude")?;
                let lon: f64 = lon.trim().parse().map_err(|_| "bad longitude")?;
                o.center = Some(geo::LatLon::new(lat, lon));
            }
            "--locator" => {
                let v = value("--locator")?;
                o.center = Some(geo::maidenhead::decode(&v).ok_or("bad Maidenhead locator")?);
            }
            "--radius" => {
                o.radius_deg = Some(value("--radius")?.parse().map_err(|_| "bad radius")?);
            }
            "--layers" => {
                let v = value("--layers")?;
                let mut l = app::Layers::none();
                for name in v.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
                    match name {
                        "all" => l = app::Layers::all(),
                        "none" => l = app::Layers::none(),
                        other => {
                            if !l.set_by_name(other) {
                                return Err(format!(
                                    "unknown layer '{other}' (layers: {})",
                                    app::Layers::NAMES
                                ));
                            }
                        }
                    }
                }
                o.layers = Some(l);
            }
            "--clock" => {
                o.clock = Some(match value("--clock")?.to_ascii_lowercase().as_str() {
                    "utc" => app::ClockMode::Utc,
                    "local" => app::ClockMode::Local,
                    "both" => app::ClockMode::Both,
                    _ => return Err("--clock expects utc, local or both".into()),
                });
            }
            "--terrain" => {
                o.terrain_height_m = Some(
                    value("--terrain")?
                        .parse()
                        .map_err(|_| "bad terrain height")?,
                );
            }
            "--size" => {
                let v = value("--size")?;
                let (w, h) = v.split_once(',').ok_or("--size expects WIDTH,HEIGHT")?;
                o.window = Some((
                    w.trim().parse().map_err(|_| "bad width")?,
                    h.trim().parse().map_err(|_| "bad height")?,
                ));
            }
            "--no-panel" => o.panel_open = Some(false),
            "--models2-hist" => o.models2_hist = true,
            "--models2-range" => {
                o.models2_range =
                    Some(value("--models2-range")?.parse().map_err(|_| "bad range")?)
            }
            "--spots" => {
                o.spots = value("--spots")?
                    .split(',')
                    .map(|s| s.trim().to_ascii_lowercase())
                    .collect();
                if o.spots.iter().any(|s| s != "wspr" && s != "rbn" && s != "psk") {
                    return Err("--spots takes wspr, rbn, psk or several".into());
                }
            }
            "--spots-window" => {
                let m: u32 = value("--spots-window")?.parse().map_err(|_| "bad window")?;
                if !spots::WINDOWS_MIN.contains(&m) {
                    return Err("--spots-window takes 1, 5, 10 or 15".into());
                }
                o.spots_window = Some(m);
            }
            "--spots-call" => o.spots_call = Some(value("--spots-call")?),
            "--interactive" => o.interactive = Some(false),
            "--location-view" => o.location_view = true,
            "--settings" => o.settings = true,
            "--live-verify" => o.live_verify = true,
            "--graph-playground" => o.graphs = true,
            "--interactive-globe" => o.interactive = Some(true),
            "--search" => o.search = Some(value("--search")?),
            "--top" => {
                o.top_az = Some(
                    value("--top")?
                        .parse()
                        .map_err(|_| "--top expects an azimuth in degrees".to_string())?,
                )
            }
            "--screenshot" => o.screenshot = Some(value("--screenshot")?.into()),
            "--burst" => o.burst = Some(value("--burst")?.parse().map_err(|_| "bad burst count")?),
            "--slice" => {
                o.slice_az = Some(value("--slice")?.parse().map_err(|_| "bad slice azimuth")?)
            }
            "--slice-flat" => o.slice_flat = true,
            "--slice-long" => o.slice_long = true,
            "--slice-midpoints" => o.slice_midpoints = true,
            "--slice-layers" => {
                o.slice_layers = value("--slice-layers")?
                    .split(',')
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect()
            }
            "--models2" => {
                o.models2 = models2::State::from_list(&value("--models2")?)
                    .ok_or_else(|| {
                        format!(
                            "--models2 expects a comma-separated list of {}",
                            models2::Kind::NAMES
                        )
                    })?
                    .rows
                    .iter()
                    .map(|r| r.kind)
                    .collect();
            }
            "--models2-all" => o.models2_all = true,
            "--models2-map" => {
                o.models2_map = Some(
                    modelview::Overlay::parse(&value("--models2-map")?)
                        .filter(|m| *m != modelview::Overlay::None)
                        .ok_or_else(|| {
                            format!(
                                "--models2-map expects one of: {}",
                                modelview::Overlay::NAMES.trim_start_matches("none, ")
                            )
                        })?,
                );
            }
            "--models2-height" => {
                o.models2_height =
                    Some(match value("--models2-height")?.as_str() {
                        "secant" => models2::HeightSource::MapSecant,
                        "p533" => models2::HeightSource::MapP533,
                        "glotec" => models2::HeightSource::Glotec,
                        "wamipe" => models2::HeightSource::Wamipe,
                        "ionosondes" => models2::HeightSource::Ionosondes,
                        _ => return Err(
                            "--models2-height expects secant, p533, glotec, wamipe or ionosondes"
                                .into(),
                        ),
                    });
            }
            "--models2-ground" => {
                o.models2_ground = Some(match value("--models2-ground")?.as_str() {
                    "fixed" => models2::GroundSource::Fixed,
                    "landsea" => models2::GroundSource::LandSea,
                    "average" => models2::GroundSource::Average,
                    "soil" => models2::GroundSource::SoilGrids,
                    "soil+ecmwf" => models2::GroundSource::SoilGridsEcmwf,
                    _ => {
                        return Err(
                            "--models2-ground expects fixed, landsea, average, soil or soil+ecmwf".into()
                        )
                    }
                });
            }
            "--slice-target" => {
                let v = value("--slice-target")?;
                let (lat, lon) = v.split_once(',').ok_or("--slice-target expects LAT,LON")?;
                let lat: f64 = lat.trim().parse().map_err(|_| "bad latitude")?;
                let lon: f64 = lon.trim().parse().map_err(|_| "bad longitude")?;
                o.slice_target = Some(geo::LatLon::new(lat, lon));
            }
            "--location" => o.location = Some(value("--location")?),
            "--second" => o.second = Some(value("--second")?),
            "--rx" => o.rx = true,
            "--import-antenna" => o.import_antennas.push(value("--import-antenna")?.into()),
            "--benchmark" => o.benchmark = true,
            "--library" => {
                o.library = Some(match value("--library")?.to_ascii_lowercase().as_str() {
                    "locations" => library::Tab::Locations,
                    "antennas" => library::Tab::Antennas,
                    "ionosphere" => library::Tab::IonoModels,
                    "python" => library::Tab::Python,
                    // Keep older launch shortcuts working.
                    "benchmark" => {
                        o.benchmark = true;
                        continue;
                    }
                    _ => return Err("--library expects locations, antennas, ionosphere or python".into()),
                })
            }
            "--antenna" => o.antenna = Some(value("--antenna")?),
            "--iono-config" => o.iono_config = Some(value("--iono-config")?),
            "--iono-new" => o.iono_new = Some(value("--iono-new")?),
            "--model-layer" => o.model_layer = Some(value("--model-layer")?),
            "--slice-model" => o.slice_models.push(value("--slice-model")?),
            "--slice-layer" => o.slice_layer_srcs.push(value("--slice-layer")?),
            "--pattern-3d" => o.pattern_3d = true,
            "--pick-map" => o.pick_map = true,
            "--noise-map" => o.noise_map = true,
            "--edit-location" => o.edit_location = true,
            "--point-cloud-3d" => o.point_cloud_3d = true,
            "--point-cloud" => o.point_cloud = Some(value("--point-cloud")?.into()),
            "--chart-window" => {
                o.chart_window = Some(
                    charts::Window::parse(&value("--chart-window")?)
                        .ok_or("--chart-window expects 6h, 24h, 3d, 7d or 30d")?,
                )
            }
            "--charts" => {
                let v = value("--charts")?;
                let mut set = match v.as_str() {
                    "all" => app::ChartSet::default(),
                    _ => app::ChartSet::none(),
                };
                if v != "all" && v != "none" {
                    for name in v.split(',') {
                        if !set.set_by_name(name.trim(), true) {
                            return Err(format!(
                                "unknown chart '{name}' (choose from {})",
                                app::ChartSet::NAMES
                            ));
                        }
                    }
                }
                o.charts = Some(set);
            }
            "-h" | "--help" => {
                println!(
                    "usage: {} [--center LAT,LON | --locator GRID] [--radius DEG]\n\
                     \t[--layers all|none|a,b,c] [--clock utc|local|both] [--terrain HEIGHT_M]\n\
                     \t[--slice AZ_DEG] [--slice-flat] [--slice-long] [--slice-midpoints] [--slice-target LAT,LON] [--charts all|none|a,b,c]\n\
                     \t[--location NAME[/PLACEMENT]] [--second NAME[/PLACEMENT]] [--rx] [--import-antenna FILE]...\n\
                     \t[--library locations|antennas|ionosphere|python] [--benchmark] [--antenna NAME] [--iono-config NAME] [--iono-new iri-2026|nequick-2|e-chaim|nedm|sami3|wam-ipe-nowcast-capture] [--model-layer \"CONFIG/output\"] [--slice-model \"CONFIG/output\"]... [--slice-layer D|E|F=glotec|glotec-height|wamipe|wamipe-height|CONFIG|CONFIG@height]... [--slice-layer density=wamipe|CONFIG] [--pattern-3d] [--pick-map] [--noise-map] [--edit-location] [--point-cloud FILE] [--point-cloud-3d]\n\
                     \t[--chart-window 6h|24h|3d|7d|30d]\n\
                     \t[--models2 MODEL,MODEL,...] [--models2-all] [--models2-map QUANTITY] [--models2-ground fixed|landsea|average|soil|soil+ecmwf] [--models2-height secant|p533|glotec|wamipe|ionosondes]\n\
                     \t[--size W,H] [--no-panel] [--interactive | --interactive-globe] [--location-view] [--settings | --live-verify | --graph-playground] [--slice-layers a,b,..] [--top DEG] [--search TEXT] [--screenshot FILE.png]\n\
                     layers: {}\n\
                     charts: {}\n\
                     models2: {}\n\
                     TRAYZERS_CONFIG_DIR overrides where saved locations and antennas are kept.\n\
                     TRAYZERS_CACHE_DIR overrides where downloads are cached.\n\
                     Antenna imports: EZNEC .ez, AutoEZ .weq, MMANA-GAL .maa, NEC 1–5 wire decks, VE3KSM .json, FEKO .ffe, CST .ffs, HFSS .ffd, openEMS .h5, NEC .out and 3D gain tables.",
                    identity::NAME,
                    app::Layers::NAMES,
                    app::ChartSet::NAMES,
                    models2::Kind::NAMES
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument '{other}' (try --help)")),
        }
    }
    Ok(o)
}

fn main() -> eframe::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    // Pure-Rust TLS provider for the OSM tile fetcher.
    #[allow(deprecated)] // ring lacks post-quantum suites, which tile downloads do not need
    let _ = rustls::crypto::ring::default_provider().install_default();
    let startup = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
    };
    let (w, h) = startup.window.unwrap_or((1280.0, 900.0));
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../packaging/Trayzers-256.png"))
        .expect("bundled Trayzers icon");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(identity::NAME)
            .with_app_id(identity::NAME)
            .with_icon(icon.clone())
            .with_inner_size([w, h])
            .with_min_inner_size([640.0, 480.0]),
        // The point-cloud 3-D view needs a depth buffer.
        depth_buffer: 24,
        ..Default::default()
    };
    eframe::run_native(
        identity::NAME,
        options,
        Box::new(move |cc| Ok(Box::new(app::TrayzersApp::new(cc, startup, &icon)))),
    )
}
