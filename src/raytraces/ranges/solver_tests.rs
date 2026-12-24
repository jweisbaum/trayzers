use super::{Options, Settings, Sweep};
use crate::geo::LatLon;
use crate::raytraces::{solve, RunMode, Section};
use hf_raytracers::{Chapman, Control, Geo, Method, Station};

#[test]
fn all_methods_keep_the_verified_frequency_and_plot_at_the_power_limit() {
    // Near the 14 MHz skip edge, this endpoint also supports J's Airy pair.
    let section = Section {
        center: LatLon::new(0., 175.),
        az_deg: 90.,
        max_km: 1238.18115646,
    };
    let tx = Station::at(Geo::new(section.center.lat, section.center.lon));
    let rx = Station::at(tx.at.destination(section.az_deg, section.max_km));
    let field = Chapman::default();
    let control = Control::default();
    let mut options = Options {
        mode: RunMode::Homing,
        max_hops: 1,
        power_w: 10.,
        ranges: Settings {
            max_w: 10.,
            ..Settings::default()
        },
        ..Options::default()
    };
    for method in Method::ALL {
        options.method = method;
        let mut sweep = Sweep::default();
        for mhz in [14., 50.] {
            options.mhz = mhz;
            let result = solve::run(section, &options, &field, &tx, &rx, &control)
                .map(|output| (output, String::new()));
            sweep.push(&options, result, 30.);
        }
        let (output, _, report) = sweep.finish().unwrap_or_else(|e| panic!("{method:?}: {e}"));

        assert_eq!(report.samples.len(), 2);
        assert_eq!(report.samples[1].mhz, 50.);
        assert!(report.samples[1].link.is_err(), "{method:?}");
        assert_eq!(report.best().mhz, 14., "{method:?}");
        let link = report.best().link.as_ref().unwrap();
        let noise_dbm = -174. + 10. * options.bandwidth_hz.log10() + 30.;
        let mut strongest = f64::NEG_INFINITY;
        for ray in &output.rays {
            let signal = ray.metrics.signal_dbm.unwrap();
            let loss = ray.metrics.loss_db.unwrap();
            // The trial uses the 10 W (40 dBm) power limit.
            assert!((signal + loss - 40.).abs() < 1e-9, "{method:?}");
            strongest = strongest.max(signal);
        }
        assert!(
            (link.snr_db - (strongest - noise_dbm)).abs() < 1e-9,
            "{method:?}"
        );
    }
}
