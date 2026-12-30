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
        run.layers[0].enabled = false;
        let path = ResultData::Slice(run.clone())
            .write(dir.path(), "ensemble")
            .unwrap();
        assert_eq!(path.extension().unwrap(), "trz");
        let key = ResultData::read(&path)
            .unwrap()
            .install(&mut slices, &mut maps);
        let saved = slices.runs.last().unwrap();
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
    assert_eq!(rows(&slices, &maps).len(), 3);
    assert_eq!(dir.path().read_dir().unwrap().count(), 3);
}

#[test]
fn batch_appends_maps_around_a_bad_file_and_preserves_current_output() {
    let dir = tempfile::tempdir().unwrap();
    let mut maps = map::State::test_ensemble(A);
    let mut slices = State::default();
    let current = maps.current_output(A, true);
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
        .map(|_| Task::Export(Key::Map(7), dir.path().to_owned()))
        .collect();
    page.picker = Some(Box::pin(std::future::ready(exports)));
    process(&mut page, &mut maps);
    assert!(!page.exporting && !page.importing);
    assert_eq!(page.results.len(), 2);
    assert!(page.results.iter().all(Result::is_ok), "{:?}", page.results);
    let first = dir.path().join("Trayzers-map-7.trz");
    let second = dir.path().join("Trayzers-map-7-2.trz");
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
    assert_eq!(maps.current_output(A, true), current);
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
    let data = Key::Map(1).snapshot(&State::default(), &original).unwrap();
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
        .snapshot(&State::default(), &imported)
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
        .snapshot(&State::default(), &original)
        .unwrap()
        .write(dir.path(), "sweep")
        .unwrap();
    let mut imported = map::State::default();
    ResultData::read(&file)
        .unwrap()
        .install(&mut State::default(), &mut imported);
    assert_eq!(imported.graph_paths().count(), 2);
    for (a, b) in original.graph_paths().zip(imported.graph_paths()) {
        assert!(!b.volume);
        assert_eq!(a.identity(), b.identity());
        assert!(b.archive.legs().iter().any(|l| l.count > 2));
    }
}
