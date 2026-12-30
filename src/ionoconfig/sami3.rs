//! Inputs to the coupled solver. Defaults follow sami3_global's constant drivers.
use super::{group, Opt, Val, Values};

pub const FULL_NAME: &str = "SAMI3 · Three-dimensional ionosphere model";
pub const ABOUT: &str = "Each run ends at the current UTC time when you click Generate or Regenerate. SAMI3 evolves the selected initial density using fixed solar and magnetic inputs.";
pub const SOURCES: &str = "NRL SAMI3 3.22 · Native Rust solver · EUVAC, MSIS and IGRF-14";

// Saved key, displayed label and simulated seconds before the requested run.
const DURATIONS: [(&str, &str, i64); 3] = [
    ("nowcast", "Nowcast", 60),
    ("1h", "1 Hour", 3600),
    ("12h", "12 Hours", 43200),
];

pub fn duration(values: &Values) -> Option<(&'static str, i64)> {
    let Val::Choice(key) = values.get("duration")? else {
        return None;
    };
    DURATIONS
        .into_iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, label, seconds)| (label, seconds))
}

pub(super) fn legacy_duration(seconds: f64) -> Option<Val> {
    DURATIONS
        .into_iter()
        .find(|(_, _, n)| *n as f64 == seconds.round())
        .map(|(key, _, _)| Val::Choice(key.to_owned()))
}

pub fn options() -> Vec<Opt> {
    let mut v = Vec::new();
    group(&mut v, "Simulation", None, vec![
        Opt::choice("duration", "Simulated duration", "spin-up",
            &DURATIONS.map(|(key, label, _)| (key, label)), "nowcast",
            "Nowcast simulates the last 60 seconds. Choose 1 Hour or 12 Hours for a longer spin-up ending now."),
        Opt::choice("initial", "Initial density", "Ne",
            &[("iri", "IRI-2026"), ("wamipe", "WAM-IPE"), ("reference", "SAMI3 reference")], "iri",
            "IRI-2026 uses the configured solar flux. WAM-IPE uses the 3D density at the start of the simulation. SAMI3 reference uses the same profile everywhere."),
        Opt::choice("grid", "Solver grid", "NZ × NF × NL", &[
            ("reduced", "Reduced · 64 × 24 × 72"), ("full", "Full · 304 × 124 × 96")], "reduced",
            "Points along the field, field lines and longitudes. The full grid requires several GB of memory and takes much longer."),
    ]);
    group(
        &mut v,
        "Solar and geomagnetic inputs",
        None,
        vec![
            Opt::number(
                "f107",
                "Previous day F10.7",
                "F10.7",
                (40., 500., 1., 1),
                "sfu",
                120.,
                "Previous day's solar radio flux at 10.7 cm. Defaults are illustrative inputs.",
            ),
            Opt::number(
                "f107_mean",
                "81-day mean F10.7",
                "F10.7A",
                (40., 500., 1., 1),
                "sfu",
                125.,
                "Mean solar radio flux used by the neutral atmosphere and EUV models.",
            ),
            Opt::number(
                "ap",
                "Daily Ap",
                "Ap",
                (0., 400., 1., 1),
                "",
                6.,
                "Daily planetary magnetic activity index for the neutral atmosphere.",
            ),
            Opt::number(
                "kp",
                "Planetary Kp",
                "Kp",
                (0., 9., 0.1, 2),
                "",
                2.,
                "Planetary magnetic activity index for high-latitude forcing.",
            ),
        ],
    );
    group(
        &mut v,
        "Winds and electrodynamics",
        None,
        vec![
            Opt::choice(
                "wind",
                "Horizontal winds",
                "wind",
                &[("hwm93", "HWM93"), ("hwm14", "HWM14"), ("calm", "Calm")],
                "hwm93",
                "Choose a neutral wind model or set horizontal winds to zero.",
            ),
            Opt::toggle(
                "dynamo",
                "Ionospheric dynamo",
                "dynamo",
                true,
                "Include the electric potential driven by the ionospheric dynamo.",
            ),
            Opt::toggle(
                "corotation",
                "Corotation",
                "corotation",
                false,
                "Include corotation in the plasma transport calculation.",
            ),
            Opt::choice(
                "convection",
                "External convection",
                "convection",
                &[
                    ("weimer", "Weimer"),
                    ("volland", "Volland–Stern"),
                    ("none", "None"),
                ],
                "weimer",
                "The Weimer electric potential uses the solar wind inputs below.",
            ),
        ],
    );
    group(
        &mut v,
        "Weimer solar wind",
        Some(("convection", &["weimer"])),
        vec![
            Opt::number(
                "by",
                "IMF By (GSM)",
                "By",
                (-100., 100., 0.1, 1),
                "nT",
                2.,
                "Dawn-to-dusk component of the interplanetary magnetic field.",
            ),
            Opt::number(
                "bz",
                "IMF Bz (GSM)",
                "Bz",
                (-100., 100., 0.1, 1),
                "nT",
                -4.,
                "Northward component of the interplanetary magnetic field.",
            ),
            Opt::number(
                "speed",
                "Solar wind speed",
                "V",
                (1., 3000., 1., 0),
                "km/s",
                400.,
                "Positive solar wind speed for the Weimer model.",
            ),
            Opt::number(
                "density",
                "Proton density",
                "Np",
                (0., 500., 0.1, 1),
                "cm⁻³",
                5.,
                "Solar wind proton number density for the Weimer model.",
            ),
        ],
    );
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ionoconfig::IonoConfig;
    use serde_json::json;

    #[test]
    fn migrates_duration_and_drops_fixed_time() {
        for (seconds, key) in [
            (60, "nowcast"),
            (3600, "1h"),
            (43200, "12h"),
            (90, "nowcast"),
        ] {
            let c = IonoConfig::from_json(&json!({
                "id": "test", "name": "Test", "model": "sami3",
                "values": {"utc":"2026-05-12 12:00:00", "seconds":seconds, "ap":10.}
            }))
            .unwrap();
            assert_eq!(c.values["duration"], Val::Choice(key.into()));
            assert_eq!(c.values["ap"], Val::Number(10.));
            assert!(!c.values.contains_key("utc") && !c.values.contains_key("seconds"));
            assert_eq!(IonoConfig::from_json(&c.to_json()).unwrap(), c);
        }
    }
}
