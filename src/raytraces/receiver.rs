//! Receiving station noise at the time of the frozen ionosphere.

use crate::geo::LatLon;
use crate::iono::{noise_figure_db, solar_zenith_deg, NoiseEnv};
use crate::noise::Profile;
use crate::voacap::Voacap;
use chrono::{DateTime, Datelike, Timelike, Utc};
use hf_raytracers::Geo;
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct ReceiverNoise {
    pub profile: Option<Profile>,
    pub voa: Option<Arc<Voacap>>,
}

impl ReceiverNoise {
    /// External noise figure in dB above kT₀. Service::reading applies the
    /// receive bandwidth to this figure once for each link budget.
    pub(super) fn figure_db(&self, at: Geo, time: DateTime<Utc>, mhz: f64) -> f64 {
        let rx = LatLon::new(at.lat, at.lon);
        let atmospheric = self.voa.as_ref().map(|voa| {
            let local_hours = time.num_seconds_from_midnight() as f64 / 3600.0 + rx.lon / 15.0;
            voa.atmospheric_noise(time.month(), rx.lat, rx.lon, local_hours, mhz)
                .fa_db
        });
        noise_figure_db(
            NoiseEnv::Rural,
            self.profile.as_ref(),
            mhz,
            rx,
            solar_zenith_deg(rx, crate::sun::subsolar_point(time)),
            atmospheric,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use hf_raytracers::Service;

    #[test]
    fn measured_total_includes_sky_noise_and_scales_with_receive_bandwidth() {
        let time = Utc.with_ymd_and_hms(2026, 7, 1, 2, 0, 0).unwrap();
        let measured = crate::noise::dbm_to_fa(-110.0, 3000.0);
        let noise = ReceiverNoise {
            profile: Some(Profile::from_fn(true, |_| measured)),
            voa: Some(Arc::new(Voacap::embedded())),
        };
        let fa = noise.figure_db(Geo::new(5.0, 20.0), time, 3.5);
        let mut service = Service {
            bandwidth_hz: 3000.0,
            required_snr_db: -10.0,
            ..Service::default()
        };
        let required = |s: &Service| s.reading(-120.0, 3.5, Some(fa)).required_w;
        assert!((required(&service) - 1.0).abs() < 1e-9);
        service.bandwidth_hz *= 2.0;
        assert!((required(&service) - 2.0).abs() < 1e-9);
    }

    #[test]
    fn missing_profile_uses_rural_noise_and_local_atmospheric_map() {
        let time = Utc.with_ymd_and_hms(2026, 7, 1, 5, 30, 0).unwrap();
        let voa = Arc::new(Voacap::embedded());
        let noise = ReceiverNoise {
            profile: None,
            voa: Some(Arc::clone(&voa)),
        };
        let at = Geo::new(10.0, -60.0);
        for mhz in [3.5, 14.0] {
            let map = voa.atmospheric_noise(7, at.lat, at.lon, 1.5, mhz);
            let expected = noise_figure_db(
                NoiseEnv::Rural,
                None,
                mhz,
                LatLon::new(at.lat, at.lon),
                0.0,
                Some(map.fa_db),
            );
            assert_eq!(noise.figure_db(at, time, mhz), expected);
        }
    }

    #[test]
    fn missing_map_uses_solar_conditions_at_the_model_time() {
        let day = Utc.with_ymd_and_hms(2026, 3, 20, 12, 0, 0).unwrap();
        let night = day + chrono::Duration::hours(12);
        let noise = ReceiverNoise::default();
        let at = Geo::new(0.0, 0.0);
        assert!(noise.figure_db(at, night, 3.5) > noise.figure_db(at, day, 3.5));
    }
}
