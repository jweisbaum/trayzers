use super::*;
use crate::{ionomodel, realtime::LatLonGrid};
use chrono::TimeZone;

fn test_date() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap()
}

pub(crate) fn fixture(source: Source) -> IonoConfig {
    let mut heights = vec![
        90., 110., 140., 180., 220., 250., 300., 350., 400., 500., 700., 1000.,
    ];
    if source == Source::Gis {
        heights.insert(0, 0.);
    }
    let levels = heights
        .iter()
        .map(|&h| LatLonGrid {
            nlat: 5,
            nlon: 8,
            lat0: -90.,
            dlat: 45.,
            lon0: -180.,
            dlon: 45.,
            values: (0..40)
                .map(|i| {
                    let dh: f64 = (h - 300.) / 110.;
                    (1e12 * (-dh * dh).exp() + 1e7 * (1 + i) as f64) as f32
                })
                .collect(),
        })
        .collect();
    let snapshot = Snapshot {
        source,
        origin: "test file".into(),
        bytes: 8,
        density: Density {
            valid: test_date(),
            heights,
            levels,
            label: source.label().into(),
        },
    };
    IonoConfig {
        id: "archive-test".into(),
        name: "Archived grid".into(),
        model: ModelType::Archive(source),
        values: Default::default(),
        saved_at: String::new(),
        sami3: None,
        capture: None,
        archive: Some(Arc::new(snapshot)),
    }
}

#[test]
fn archives_are_immutable_offline_and_fail_closed() {
    for source in [Source::Gis, Source::Wam, Source::Icon] {
        let tmp = tempfile::tempdir().unwrap();
        let open = || IonoConfigStore::open(Some(tmp.path().to_owned()));
        let mut store = open();
        let a = fixture(source).archive.unwrap();
        let dir = store.stage_archive().unwrap();
        fs::write(dir.path().join(source.raw_name()), b"original").unwrap();
        storage::write(dir.path(), &a).unwrap();
        store
            .commit_archive(
                "Test",
                Prepared {
                    dir,
                    snapshot: a.clone(),
                },
            )
            .unwrap();
        store.duplicate(0).unwrap();
        store.remove(0).unwrap();
        let store = open();
        let c = &store.items[0];
        assert!(ionomodel::supports_density(c));
        assert_eq!(c.snapshot_time(), Some(test_date()));
        assert_eq!(
            c.ray_drivers(ionomodel::Drivers::quiet(Utc::now())).time,
            test_date()
        );
        let saved = c.archive.as_ref().unwrap();
        assert_eq!(saved.density.heights, a.density.heights);
        for (l, r) in saved.density.levels.iter().zip(&a.density.levels) {
            assert_eq!(l.values, r.values);
        }
        let folder = store.archive_path(&c.id).unwrap();
        assert_eq!(
            fs::read(folder.join(source.raw_name())).unwrap(),
            b"original"
        );
        let grid = folder.join("grid.bin");
        let mut data = fs::read(&grid).unwrap();
        data[9] ^= 1;
        fs::write(&grid, data).unwrap();
        assert!(!ionomodel::supports_density(&open().items[0]));
    }
}

#[test]
#[ignore = "checks live GIS, ICON and NOAA file listings and downloads GIS and ipe10"]
fn archive_live_downloads() {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let tmp = tempfile::tempdir().unwrap();
    let mut store = IonoConfigStore::open(Some(tmp.path().to_owned()));
    for source in [Source::Wam, Source::Gis, Source::Icon] {
        let days = catalog::load(source).unwrap();
        eprintln!(
            "{source:?} {} dates from {:?} to {:?}",
            days.len(),
            days.keys().next(),
            days.keys().last()
        );
        if source == Source::Icon {
            assert_eq!(days.values().next().unwrap().len(), 24);
            continue;
        }
        let s = if source == Source::Gis {
            let day = test_date().date_naive();
            assert!(days.contains_key(&day));
            catalog::gis_slots(day).unwrap().remove(0)
        } else {
            days.values().last().unwrap().last().unwrap().clone()
        };
        store
            .start_archive(source.label(), s.clone(), None)
            .unwrap();
        while store.downloads.busy() {
            std::thread::sleep(std::time::Duration::from_millis(50));
            store.poll_archive();
        }
        let id = store.downloads.result.take().unwrap().unwrap();
        let c = &store.items[store.find_id(&id).unwrap()];
        let a = c.archive.as_ref().unwrap();
        assert_eq!(a.density.valid, s.valid);
        eprintln!("{} · {} bytes", a.description(), a.bytes);
        if source == Source::Gis {
            let max = a
                .density
                .levels
                .iter()
                .flat_map(|l| &l.values)
                .copied()
                .fold(0., f32::max);
            assert!((max as f64 / 3.24117013339038e12 - 1.).abs() < 1e-6);
        }
    }
}

pub(crate) fn sample(source: Source) -> IonoConfig {
    let inputs = PathBuf::from(
        std::env::var_os("TRAYZERS_ARCHIVE_FIXTURES").expect("Set the archive sample directory"),
    );
    let (file, valid) = match source {
        Source::Gis => ("gis.nc", test_date()),
        Source::Wam => ("ipe.nc", DateTime::UNIX_EPOCH),
        Source::Icon => (
            "icon.zip",
            Utc.with_ymd_and_hms(2019, 12, 21, 14, 0, 0).unwrap(),
        ),
    };
    let tmp = tempfile::tempdir().unwrap();
    let mut store = IonoConfigStore::open(Some(tmp.path().to_owned()));
    let s = Selection {
        source,
        valid,
        label: source.label().into(),
        url: file.into(),
    };
    let ready = decode::prepare(
        store.stage_archive().unwrap(),
        s,
        Some(inputs.join(file)),
        &Progress::default(),
    )
    .unwrap();
    store.commit_archive("Archive test", ready).unwrap();
    let c = IonoConfigStore::open(Some(tmp.path().to_owned()))
        .items
        .remove(0);
    assert!(c.ready());
    eprintln!("{}", c.archive.as_ref().unwrap().description());
    c
}

#[test]
#[ignore = "reads original files from TRAYZERS_ARCHIVE_FIXTURES"]
fn archive_real_grids() {
    for source in [Source::Gis, Source::Wam, Source::Icon] {
        let c = sample(source);
        let d = &c.archive.as_ref().unwrap().density;
        let epoch = c.snapshot_time().unwrap();
        let (drivers, env) = (
            ionomodel::Drivers::quiet(epoch),
            ionomodel::Env::embedded(epoch),
        );
        let (maps, _) = ionomodel::grids(&c, &drivers, &env).unwrap();
        assert_eq!(maps[0].values.len(), d.levels[0].values.len());
        assert!(maps[0].values.iter().any(|n| n.is_finite()));
        assert!(maps[3].values.iter().any(|n| *n > 0.));
        if source == Source::Icon {
            assert!((d.levels[42].values[40 * 144] / 9.7606556e11 - 1.).abs() < 1e-6);
        }
    }
}

#[test]
fn failed_import_leaves_no_config_or_partial_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("incomplete.nc");
    fs::write(&path, b"CDF\x01").unwrap();
    let mut store = IonoConfigStore::open(Some(tmp.path().to_owned()));
    store
        .start_archive(
            "Incomplete",
            catalog::local_ipe10(&path).unwrap(),
            Some(path),
        )
        .unwrap();
    while store.downloads.busy() {
        std::thread::sleep(std::time::Duration::from_millis(2));
        store.poll_archive();
    }
    assert!(store.downloads.result.unwrap().is_err());
    assert_eq!(
        crate::job_log::recorded_statuses("Import · WAM-IPE Archive · Incomplete · incomplete.nc"),
        ["Failed"]
    );
    assert!(store.items.is_empty());
    assert_eq!(
        fs::read_dir(tmp.path().join("ionosphere_archives"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn invalid_grid_is_never_published() {
    let mut a = fixture(Source::Gis).archive.unwrap();
    let d = &mut Arc::get_mut(&mut a).unwrap().density;
    assert!(decode::validate(d).is_ok());
    d.levels[0].values[0] = f32::NAN;
    assert!(decode::validate(d).is_err());
    d.levels[0].values[0] = 1.;
    d.heights[1] = d.heights[0];
    assert!(decode::validate(d).is_err());
}
