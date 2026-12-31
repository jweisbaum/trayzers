use super::*;
use crate::raytraces::{run::tests::solve_run, Progress, Sites};
use egui::{Context, Event, PointerButton, RawInput, Shape};
use std::time::{Duration, Instant};

const A: LatLon = LatLon::new(44.64876373638365, -63.57523819986702);

#[test]
fn old_slice_options_keep_one_bearing_and_new_options_round_trip() {
    let mut options = crate::raytraces::Options::default();
    options.fan_azimuths.half_deg = 7.5;
    options.fan_azimuths.step_deg = 2.;
    let mut value = serde_json::to_value(&options).unwrap();
    let read = |v| serde_json::from_value::<crate::raytraces::Options>(v).unwrap();
    assert_eq!(read(value.clone()).fan_azimuths, options.fan_azimuths);
    value.as_object_mut().unwrap().remove("fan_azimuths");
    assert_eq!(read(value).fan_azimuths.half_deg, 0.);
}

#[test]
fn real_slice_ensembles_keep_rays_visibility_and_range_reports() {
    let dir = tempfile::tempdir().unwrap();
    let mut maps = map::State::default();
    let mut slices = State::default();
    for mode in [RunMode::Fan, RunMode::Homing, RunMode::Ranges] {
        let mut run = solve_run(mode, Sites::default(), &Progress::default()).unwrap();
        run.elapsed = Some(Duration::from_millis(1234));
        run.layers[0].enabled = false;
        let path = ResultData::Slice(run.clone())
            .write(dir.path(), "ensemble")
            .unwrap();
        assert_eq!(path.extension().unwrap(), "trz");
        let key = ResultData::read(&path)
            .unwrap()
            .install(&mut slices, &mut maps);
        let saved = slices.runs.last().unwrap();
        assert_eq!(saved.elapsed, run.elapsed);
        assert_eq!(saved.options.mode(), mode);
        assert_eq!(saved.layers.len(), run.layers.len());
        for (layer, original) in saved.layers.iter().zip(&run.layers) {
            assert_eq!(layer.id.run, saved.id);
            assert_eq!(layer.id.method, original.id.method);
            assert_eq!(layer.enabled, original.enabled);
            assert_eq!(layer.color, original.color);
            assert_eq!(layer.details, original.details);
            assert_eq!(layer.rays.len(), original.rays.len());
            assert_eq!(layer.rays[0].points.len(), original.rays[0].points.len());
            assert!(layer.name.ends_with(&format!("  #{}", saved.id)));
            if mode == RunMode::Ranges {
                assert_eq!(layer.report.as_ref().unwrap().best().mhz, 14.);
            }
        }
        assert!(
            matches!(key.show(&mut slices,&maps),Some(View::Slice(s,false)) if s.same_path(run.section))
        );
    }
    assert_eq!(slices.open_report, Some(3));
    let choices = rows(&slices, &maps);
    assert_eq!(choices.len(), 3);
    assert!(choices[0].title.starts_with("Raytrace #1   ·   "));
    assert_eq!(dir.path().read_dir().unwrap().count(), 3);
}

#[test]
fn batch_appends_maps_around_a_bad_file_and_preserves_current_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut maps = map::State::test_ensemble(A);
    let mut slices = State::default();
    assert!(rows(&slices, &maps)[0].title.starts_with("Raytrace #7 · 360°"));
    let current = maps.outputs(A, true).next().unwrap();
    maps.select(Some(current));
    let mut page = Transfers::default();
    let ctx = Context::default();
    let mut process = |page: &mut Transfers, maps: &mut map::State| {
        let start = Instant::now();
        while page.busy() {
            assert!(start.elapsed() < Duration::from_secs(15));
            page.poll(&ctx, &mut slices, maps);
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    page.exporting = true;
    page.selected.insert(Key::Map(7));
    // Cancelling the native folder chooser keeps selections in the dialog.
    page.picker = Some(Box::pin(std::future::ready(vec![])));
    process(&mut page, &mut maps);
    assert!(page.exporting && page.selected.contains(&Key::Map(7)));
    assert!(page.results.is_empty());
    let exports = (0..2)
        .map(|_| Task::Export(Key::Map(7), dir.path().to_owned(), false))
        .collect();
    page.picker = Some(Box::pin(std::future::ready(exports)));
    process(&mut page, &mut maps);
    assert!(!page.exporting && !page.importing);
    assert_eq!(page.results.len(), 2);
    assert!(page.results.iter().all(Result::is_ok), "{:?}", page.results);
    let first = dir.path().join("Trayzers-raytrace-360deg-7.trz");
    let second = dir.path().join("Trayzers-raytrace-360deg-7-2.trz");
    assert_eq!(
        std::fs::read(&first).unwrap(),
        std::fs::read(&second).unwrap()
    );
    let bad = dir.path().join("bad.trz");
    std::fs::write(&bad, b"unknown version").unwrap();
    let imports = [first.clone(), bad.clone(), second]
        .map(Task::Import)
        .into();
    page.picker = Some(Box::pin(std::future::ready(imports)));
    process(&mut page, &mut maps);
    assert!(page.importing && !page.exporting);
    assert!(matches!(page.results.as_slice(), [Ok(_), Err(_), Ok(_)]));
    assert_eq!(
        page.results[0].as_ref().unwrap().imported,
        Some(Key::Map(8))
    );
    assert_eq!(
        page.results[2].as_ref().unwrap().imported,
        Some(Key::Map(9))
    );
    assert_eq!(maps.current_output(A, true), Some(current));
    assert_eq!(maps.outputs(A, true).count(), 12);
    for output in maps.outputs(A, true) {
        assert_eq!(maps.valid(output), Some(chrono::DateTime::UNIX_EPOCH));
        assert_eq!(maps.grid(output).unwrap().values(), &[1.; 8]);
    }
    let mut bytes = std::fs::read(first).unwrap();
    bytes.pop();
    std::fs::write(&bad, bytes).unwrap();
    assert!(ResultData::read(&bad).is_err());
}

#[test]
fn export_dialog_selects_all_clears_and_cancels() {
    let ctx = Context::default();
    let mut page = Transfers {
        exporting: true,
        ..Default::default()
    };
    let maps = map::State::test_ensemble(A);
    let mut slices = State::default();
    let click = |page: &mut Transfers, label: &str| {
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    page.export_ui(ui, &slices, &maps);
                },
            );
            output.textures_delta.clear();
            output.shapes
        };
        let pos = frame(vec![])
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == label => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"));
        for pressed in [true, false] {
            let _ = frame(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
    };
    click(&mut page, "Select all");
    assert_eq!(page.selected, HashSet::from([Key::Map(7)]));
    click(&mut page, "Rays only");
    assert!(page.rays_only && page.selected.is_empty());
    click(&mut page, "Select all");
    assert!(
        page.selected.is_empty(),
        "raster-only results should be disabled"
    );
    click(&mut page, "Rays only");
    click(&mut page, "Select all");
    assert_eq!(page.selected, HashSet::from([Key::Map(7)]));
    click(&mut page, "Select none");
    assert!(page.selected.is_empty());
    click(&mut page, "Cancel");
    assert!(!page.exporting && !page.busy());
    page.reveal = Some(Key::Map(7));
    assert!(matches!(page.dialog(&ctx,&mut slices,&maps),Some(View::Map(p,10.,_)) if p == A));
}

#[test]
fn geographic_trajectories_survive_export_import_and_reexport() {
    let folder = tempfile::tempdir().unwrap();
    let original = map::State::test_geographic_paths();
    let data = Key::Map(1)
        .snapshot(&State::default(), &original, false)
        .unwrap();
    let file = data.write(folder.path(), "geographic").unwrap();
    drop(data);
    let mut imported = map::State::test_ensemble(A);
    let key = ResultData::read(&file)
        .unwrap()
        .install(&mut State::default(), &mut imported);
    assert_ne!(key, Key::Map(1));
    assert_eq!(imported.graph_paths().count(), 2);
    let mut layers = map::slices::Slices::default();
    layers.sync(
        &imported,
        crate::raytraces::Section {
            center: original.graph_paths().next().unwrap().center,
            az_deg: 90.,
            max_km: 2500.,
        },
    );
    assert_eq!(layers.entries().len(), 2);
    for (a, b) in original.graph_paths().zip(imported.graph_paths()) {
        assert_eq!(a.identity(), b.identity());
        assert_eq!(a.archive.legs().len(), b.archive.legs().len());
        let mut left = a.archive.reader().unwrap();
        let mut right = b.archive.reader().unwrap();
        for (l, r) in a.archive.legs().iter().zip(b.archive.legs()) {
            assert_eq!(
                (l.launch, l.parent, l.mode, l.stop),
                (r.launch, r.parent, r.mode, r.stop)
            );
            let mut points = vec![];
            left.points(l, |_, p| points.push(p)).unwrap();
            assert_eq!(points.len(), r.count);
            right.points(r, |i, p| assert_eq!(p, points[i])).unwrap();
        }
    }
    drop(original);
    let again = key
        .snapshot(&State::default(), &imported, false)
        .unwrap()
        .write(folder.path(), "again")
        .unwrap();
    drop(imported);
    assert!(ResultData::read(&again).is_ok());
    let mut damaged = std::fs::read(again).unwrap();
    *damaged.last_mut().unwrap() ^= 1;
    std::fs::write(&file, &damaged).unwrap();
    assert!(ResultData::read(&file).is_err());
    std::fs::write(&file, &damaged[..damaged.len() - 100]).unwrap();
    assert!(ResultData::read(&file).is_err());
}

#[test]
fn sweep_export_keeps_each_carrier_and_ground_track() {
    let dir = tempfile::tempdir().unwrap();
    let original = map::State::test_map_paths(hf_raytracers::Geometry::Sweep);
    let file = Key::Map(1)
        .snapshot(&State::default(), &original, false)
        .unwrap()
        .write(dir.path(), "sweep")
        .unwrap();
    let mut imported = map::State::default();
    ResultData::read(&file)
        .unwrap()
        .install(&mut State::default(), &mut imported);
    assert_eq!(imported.graph_paths().count(), 2);
    let center = imported.graph_paths().next().unwrap().center;
    let outputs: Vec<_> = imported.outputs(center, true).collect();
    assert_eq!(outputs.len(), 30 + 2 * 22);
    assert_eq!(
        outputs
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        outputs.len()
    );
    for e in outputs {
        imported.select(Some(e));
        assert_eq!(imported.current_output(center, true), Some(e));
        assert!(imported.grid(e).is_some());
    }
    for (a, b) in original.graph_paths().zip(imported.graph_paths()) {
        assert!(!b.volume);
        assert_eq!(a.identity(), b.identity());
        assert!(b.archive.legs().iter().any(|l| l.count > 2));
    }
}

#[test]
fn directed_frequency_sweeps_round_trip_with_independent_ray_layers() {
    use crate::raytraces::{run::tests::ensemble, FrequencyPlan};
    let folder = tempfile::tempdir().unwrap();
    for mode in [RunMode::Fan, RunMode::Ranges] {
        let mut run = ensemble(mode);
        run.options.ensemble = false;
        run.options.method = hf_raytracers::Method::C;
        run.options.name = "Atlantic test".into();
        run.options.plan = FrequencyPlan::List(vec![12_000_000, 14_000_000]);
        let run = run
            .solve(
                &hf_raytracers::Chapman::default(),
                chrono::DateTime::UNIX_EPOCH,
                Sites::default(),
                &Progress::default(),
            )
            .unwrap();
        let section = run.section;
        let file = ResultData::Slice(run)
            .write(folder.path(), "directed")
            .unwrap();
        let mut slices = State::default();
        let mut maps = map::State::default();
        ResultData::read(&file)
            .unwrap()
            .install(&mut slices, &mut maps);
        assert_eq!(maps.outputs(section.center, true).count(), 0);
        let layers = slices.visible(section);
        assert_eq!(layers.len(), 2);
        assert!(layers.iter().all(|l| l.name.starts_with("Atlantic test · ")));
        assert_eq!(slices.settings(layers[0].id).name, "Atlantic test");
        let first = layers[0].id;
        slices.set_enabled(first, false);
        assert_eq!(slices.visible(section).len(), 1);
        assert_ne!(slices.visible(section)[0].id, first);
        assert_eq!(slices.graph_layers().count(), 2);
    }
}

#[test]
fn rays_only_exports_have_no_raster_payload_and_reopen_in_every_trajectory_catalogue() {
    for geometry in [
        hf_raytracers::Geometry::Sweep,
        hf_raytracers::Geometry::Volume,
    ] {
        let original = map::State::test_map_paths(geometry);
        let mut slices = State::default();
        let center = original.graph_paths().next().unwrap().center;
        let count = original.outputs(center, true).count();
        let dir = tempfile::tempdir().unwrap();
        let ray_data = Key::Map(1).snapshot(&slices, &original, true).unwrap();
        let file = ray_data.write(dir.path(), "paths").unwrap();
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(&bytes[..8], b"TRAYRAY\x02");
        let json: serde_json::Value =
            serde_json::from_reader(flate2::read::GzDecoder::new(&bytes[8..])).unwrap();
        let map = &json["Map"][0];
        assert_eq!(map["method_ids"], serde_json::json!(["C"]));
        let sweep = &map["settings"]["options"]["ranges"];
        assert_eq!(sweep["start_mhz"], 7.);
        assert_eq!(sweep["stop_mhz"], 14.);
        assert_eq!(sweep["step_mhz"], 7.);
        assert!(map.get("methods").is_none());
        for key in ["columns", "ranges", "spacing_deg", "auto_grid"] {
            assert!(map["settings"].get(key).is_none());
        }
        assert_eq!(original.outputs(center, true).count(), count);
        assert!(count > 0);
        let mut imported = map::State::default();
        let key = ResultData::read(&file)
            .unwrap()
            .install(&mut slices, &mut imported);
        assert_eq!(imported.outputs(center, true).count(), 0);
        assert_eq!(imported.graph_outputs().count(), 0);
        assert!(
            matches!(key.show(&mut slices,&imported), Some(View::Rays(p, _, ids)) if p == center && ids.len() == 2)
        );
        let mut layers = map::slices::Slices::default();
        layers.sync(
            &imported,
            Section {
                center,
                az_deg: 90.,
                max_km: 2500.,
            },
        );
        assert_eq!(layers.entries().len(), 2);
        let after = key
            .snapshot(&slices, &imported, false)
            .unwrap()
            .write(dir.path(), "again")
            .unwrap();
        let mut second = map::State::default();
        ResultData::read(&after)
            .unwrap()
            .install(&mut slices, &mut second);
        assert_eq!(second.graph_paths().count(), 2);
        for (a, b) in original.graph_paths().zip(second.graph_paths()) {
            assert_eq!(a.identity(), b.identity());
            assert_eq!(a.utc, b.utc);
        }
        let mut corrupt = bytes;
        *corrupt.last_mut().unwrap() ^= 8;
        std::fs::write(&file, corrupt).unwrap();
        assert!(ResultData::read(&file).is_err());
    }
}

#[test]
fn reject_ray_headers_without_matching_streams_and_samples() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let data = Key::Map(1)
        .snapshot(
            &State::default(),
            &map::State::test_geographic_paths(),
            true,
        )
        .unwrap();
    let original = data.write(dir.path(), "original").unwrap();
    let bytes = std::fs::read(original).unwrap();
    let mut decoder = flate2::bufread::GzDecoder::new(&bytes[8..]);
    let json: serde_json::Value = serde_json::from_reader(&mut decoder).unwrap();
    let streams = decoder.into_inner();
    let bad = dir.path().join("bad.trz");
    let check = |json: serde_json::Value, suffix: &[u8]| {
        let mut out =
            flate2::write::GzEncoder::new(bytes[..8].to_vec(), flate2::Compression::fast());
        out.write_all(&serde_json::to_vec(&json).unwrap()).unwrap();
        let mut out = out.finish().unwrap();
        out.extend_from_slice(suffix);
        std::fs::write(&bad, out).unwrap();
        assert!(ResultData::read(&bad).is_err());
    };
    check(json.clone(), &[]);
    for (k, v) in [
        ("method_ids", serde_json::json!(["C", "C"])),
        ("method_ids", serde_json::json!(["G"])),
        ("path_samples", serde_json::json!([[], []])),
    ] {
        let mut modified = json.clone();
        modified["Map"][0][k] = v;
        check(modified, streams);
    }
}

#[test]
fn ionosphere_samples_round_trip_including_missing_values_and_reject_misalignment() {
    let mut run = solve_run(RunMode::Fan, Sites::default(), &Progress::default()).unwrap();
    let ray = &mut run.layers[0].rays[0];
    let n = ray.points.len();
    let mut ne = vec![None; n];
    ne[0] = Some(4.325476921357697e11);
    let mut field = vec![None; n];
    field[1] = Some([-2.4310447129592765e-5, 0., 1.04e-5]);
    ray.ionosphere = Some(std::sync::Arc::new(Samples {
        ne_m3: Some(ne.clone()),
        field_t: Some(field.clone()),
    }));
    let dir = tempfile::tempdir().unwrap();
    let file = ResultData::Slice(run).write(dir.path(), "sampled").unwrap();
    let ResultData::Slice(mut saved) = ResultData::read(&file).unwrap() else {
        panic!()
    };
    let ray = &mut saved.layers[0].rays[0];
    let samples = ray.ionosphere.as_ref().unwrap();
    assert_eq!(samples.ne_m3.as_ref(), Some(&ne));
    assert_eq!(samples.field_t.as_ref(), Some(&field));
    ray.points.pop();
    assert!(ResultData::Slice(saved).write(dir.path(), "bad").is_err());
}

// Run with PYTRAZERS_DIR pointing to a Pytrazers checkout with its venv.
#[test]
#[ignore = "requires the Pytrazers SDK and its example solver"]
fn pytrazers_sdk_interop() {
    let dir = tempfile::tempdir().unwrap();
    let root = PathBuf::from(std::env::var_os("PYTRAZERS_DIR").unwrap())
        .canonicalize()
        .unwrap();
    let python = |args: &[&str]| {
        let mut command = std::process::Command::new(root.join(".venv/bin/python"));
        let output = command
            .current_dir(&root)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("EXCHANGE", dir.path())
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    for kind in ["slice", "sweep", "volume"] {
        let path = dir.path().join(format!("{kind}.trz"));
        let path = path.to_str().unwrap();
        if kind == "slice" {
            python(&["examples/fan.py", "toy", "--trz", path]);
        } else {
            python(&[
                "examples/fan.py",
                "toy",
                "--geometry",
                kind,
                "--map-trz",
                path,
            ]);
        }
        let mut slices = State::default();
        let mut maps = map::State::default();
        let key = ResultData::read(std::path::Path::new(path))
            .unwrap()
            .install(&mut slices, &mut maps);
        assert!(key.show(&mut slices, &maps).is_some());
        assert_eq!(maps.graph_outputs().count(), 0);
        key.snapshot(&slices, &maps, true)
            .unwrap()
            .write(dir.path(), &format!("{kind}-out"))
            .unwrap();
    }
    Key::Map(1)
        .snapshot(
            &State::default(),
            &map::State::test_geographic_paths(),
            true,
        )
        .unwrap()
        .write(dir.path(), "desktop")
        .unwrap();
    python(&[
        "-c",
        r#"
from pathlib import Path
import os
from pytrazers import read_trz, write_trz
d = Path(os.environ['EXCHANGE'])
for kind in ('slice', 'sweep', 'volume'):
    a = read_trz(d / (kind + '.trz'))
    b = read_trz(d / (kind + '-out.trz'))
    if kind == 'slice':
        x, y = [r['Slice']['layers'][0]['rays'] for r in (a,b)]
    else:
        assert a['Map'][1] == b['Map'][1]
        assert a['Map'][0]['paths'] == b['Map'][0]['paths']
        x, y = [r['Map'][0]['paths'][0]['legs'] for r in (a,b)]
    assert len(x) == len(y) > 0
    for l, r in zip(x,y):
        assert l['points'] == r['points'], (kind, 'coordinates')
        assert l.get('ionosphere') == r.get('ionosphere'), (kind, 'ionosphere')
    original = read_trz(Path("tests/data") / (kind + ".trz"))
    write_trz(d / (kind + '-sdk.trz'), original)
desktop = read_trz(d / 'desktop.trz', lazy=True)
assert len(desktop['Map'][0]['paths']) == 2
write_trz(d / 'return.trz', desktop)
"#,
    ]);
    for name in ["return", "slice-sdk", "sweep-sdk", "volume-sdk"] {
        let data = ResultData::read(&dir.path().join(format!("{name}.trz")))
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        let mut slices = State::default();
        let mut maps = map::State::default();
        let key = data.install(&mut slices, &mut maps);
        assert!(key.show(&mut slices, &maps).is_some());
        assert_eq!(maps.graph_outputs().count(), 0);
    }
}
