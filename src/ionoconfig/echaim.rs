//! E-CHAIM: what its packages let a user choose.
//!
//! Taken from the model's Primer (version 3.0) and the C package
//! (version 3.2.4: `ECHAIM.h`, the `ECHAIMInputs.dat` front end,
//! `updateLocalDB`, `configECHAIM.dat`), with the papers that describe
//! each part. The version 4 Primer could not be reached while this was
//! written, so what version 4 added (solar proton precipitation, a
//! sporadic-E probability) is not listed: no documented switch for either
//! was found. The model reads its solar and magnetic indices from its own
//! database and has no way to give them by hand.

use super::{group, Opt};

pub const FULL_NAME: &str = "Empirical Canadian High Arctic Ionospheric Model (E-CHAIM)";

pub const ABOUT: &str = "The University of New Brunswick's model of the high-latitude ionosphere, built to replace IRI where IRI is weakest. It covers the northern hemisphere above 50° geomagnetic latitude only: it still answers between 45° and 50° as a transition zone, and gives nothing below 45°. It was fitted from 80 to 3,500 km. Its optional parts, all off by default, add storm changes to the F2 peak, the auroral E layer and a D region. Licensed under the GNU GPL version 3.";

pub const SOURCES: &str = "Options from the E-CHAIM Primer (version 3.0) and the C package (version 3.2.4). Version 4 added solar proton precipitation and a sporadic-E probability; their switches are not in the documentation that could be read, so they are not listed. Solar and magnetic indices come only from the model's database.";

pub fn options() -> Vec<Opt> {
    let mut v = Vec::new();
    group(&mut v, "Optional parts of the model", None, vec![
        Opt::toggle("storm", "NmF2 storm model", "storm", false,
            "Scales the quiet F2 peak density up or down for geomagnetic storms, from the AE, Dst and ap indices of the hours before. The peak height is not changed. Off by default; the Primer recommends it whenever indices exist for the date. Where AE is missing, which is every date after February 2018 in the 2022 database, it is estimated from the polar cap index."),
        Opt::toggle("precip", "Auroral precipitation", "precip", false,
            "Adds the ionisation made by auroral electrons, which builds a dense E layer under the oval at night. Driven by the hourly AE index (the polar cap index when AE is missing) and magnetic local time. It changes the profile mostly below 200 km and leaves NmF2 alone. Turn it on for paths through the auroral zone."),
        Opt::toggle("dregion", "D region", "dregion", false,
            "Adds a D region from the FIRI-2018 model, by solar flux, season, solar zenith angle and latitude. It is a quiet-time average, with no flare or polar cap absorption. Turn it on when densities below about 100 km matter, as they do for HF absorption."),
    ]);
    group(&mut v, "F2 peak", None, vec![
        Opt::choice("nmf2_source", "NmF2", "user NmF2 (IDL)",
            &[("model", "Model"), ("user", "User value")], "model",
            "The F2 peak density: from the model, or a value you give so that a measurement anchors the profile, as in IRI. Only the IDL package takes a value; the C and MATLAB packages have no such input."),
        Opt::number("nmf2_user", "NmF2 value", "NmF2", (0.01, 100.0, 0.1, 2), "x 10^11 per m3", 3.0,
            "The peak density to use, in units of 10^11 electrons per cubic metre.")
            .when("nmf2_source", &["user"]).sub(),
        Opt::choice("hmf2_source", "hmF2", "user hmF2 (IDL)",
            &[("model", "Model"), ("user", "User value")], "model",
            "The height of the F2 peak: from the model, or a value you give. Only the IDL package takes a value."),
        Opt::number("hmf2_user", "hmF2 value", "hmF2", (150.0, 600.0, 1.0, 1), "km", 300.0,
            "The peak height to use.")
            .when("hmf2_source", &["user"]).sub(),
    ]);
    group(&mut v, "Warnings", None, vec![
        Opt::toggle("flags", "Return warning codes", "err", false,
            "Returns a code for each point saying which index was missing and what stood in for it, and whether the point is in the 45° to 50° transition zone or below it. It is not an error estimate. The supplied front end leaves it off."),
    ]);
    group(&mut v, "Indices database", None, vec![
        Opt::choice("db_update", "Update the indices database", "updateLocalDB",
            &[("never", "Do not update"), ("stale", "Update when out of date"), ("force", "Always download")],
            "never",
            "The model reads F10.7, IG, ap, Dst, AE and the polar cap index from its own database file, CHAIM_DB.db. The project renews the file every day at about 11:30 UT. Without an update, dates after the file was made run on forecast or stand-in values, which matters most for the storm and precipitation parts."),
        Opt::text("data_dir", "Data folder", "configECHAIM.dat", "folder holding the E-CHAIM database files",
            "The folder with the model's database and coefficient files: CHAIM_DB.db, COEFS_DB.db, PRECIP_DB.db, ECHAIM_FIRI.db and the AACGM and IGRF coefficients. The file names are fixed; only the folder is a setting."),
    ]);
    v
}
