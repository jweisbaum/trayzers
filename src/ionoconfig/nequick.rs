//! NeQuick 2: what its reference package lets a user choose.
//!
//! Taken from the ITU-R P.531 software supplement (README.txt,
//! `NeQuick_2.for`, the `slQu_2.for` driver and its prompts), Report
//! ITU-R P.2297-1 section 2, and ICTP's web front end and training
//! material. The model itself takes one number besides place and time,
//! the solar flux; the F2 maps, the E, F1 and topside formulas and the
//! integration method are fixed in the code and are not options.

use super::{group, Opt};

pub const FULL_NAME: &str = "NeQuick 2 (ITU-R P.531)";

pub const ABOUT: &str = "A quick-run electron density model made for paths through the whole ionosphere to satellites, from ICTP Trieste and the University of Graz, and the model ITU-R Recommendation P.531 uses. It gives the monthly median density at any height from the CCIR foF2 and M(3000)F2 maps and a single solar activity number; it has no storm or magnetic activity input. The package readme states it is meant for scientific use only.";

pub const SOURCES: &str = "Options from the ITU-R P.531 software supplement (README.txt, NeQuick_2.for, slQu_2.for), Report ITU-R P.2297-1 and ICTP's NeQuick 2 web model. The F2 maps (ccir11.asc to ccir22.asc), the layer formulas and the Gauss integration are fixed in the code.";

pub fn options() -> Vec<Opt> {
    let mut v = Vec::new();
    group(&mut v, "Solar activity", None, vec![
        Opt::choice("solar_source", "Solar activity from", "R12.dat / user input",
            &[("table", "R12 table for the month"), ("daily", "Daily solar flux"), ("user", "User value")],
            "table",
            "The model's only driver. The table is the package's R12.dat, the 12-month smoothed sunspot number of past months, which is what a monthly median model is meant to run on. Daily solar flux is offered by ICTP's web model only. A user value is needed for forecasts and for months the table does not hold."),
        Opt::choice("solar_index", "Index you give", "S / F",
            &[("f107", "F10.7 solar flux"), ("r12", "Sunspot number R12")], "f107",
            "The driver asks which of the two you are typing. It is a convenience: R12 is turned into flux with the ITU-R formula F10.7 = 63.7 + 0.728 R12 + 0.00089 R12 squared, and the flux is what the model runs on.")
            .when("solar_source", &["user"]),
        Opt::number("f107_user", "F10.7", "flx", (40.0, 400.0, 1.0, 1), "sfu", 120.0,
            "The 10.7 cm solar radio flux to run on: the monthly mean or 12-month smoothed value for a median ionosphere.")
            .when("solar_index", &["f107"]).sub(),
        Opt::number("r12_user", "R12", "R12", (0.0, 300.0, 1.0, 1), "", 70.0,
            "The 12-month smoothed sunspot number to run on.")
            .when("solar_index", &["r12"]).sub(),
        Opt::toggle("itu_limits", "Keep the ITU-R limits on solar activity", "ITU-R compliant", true,
            "On, flux above 193 (R12 above 150) is held there and flux below 63 is refused, as Recommendation P.1239 requires. The readme tells how to remove the limits for assimilation work, where an effective flux outside the range is fitted to data, and warns that such use has not been validated by ITU-R."),
    ]);
    group(&mut v, "F2 peak", None, vec![
        Opt::choice("f2_anchor", "foF2 and M(3000)F2 from", "prepmdgr",
            &[("ccir", "CCIR maps"), ("measured", "Values you give")], "ccir",
            "The profile hangs on foF2 and M(3000)F2. They come from the CCIR maps unless measured values are put in their place, which the readme allows for but the package has no switch for: it means calling the model's internal routine with your own numbers."),
        Opt::number("fof2_user", "foF2", "foF2", (0.1, 30.0, 0.1, 2), "MHz", 7.0,
            "The F2 critical frequency to anchor the profile on.")
            .when("f2_anchor", &["measured"]).sub(),
        Opt::number("m3000_user", "M(3000)F2", "M3000", (1.5, 4.5, 0.01, 2), "", 3.0,
            "The propagation factor M(3000)F2; the model works the peak height out from it with the Dudeney formula.")
            .when("f2_anchor", &["measured"]).sub(),
    ]);
    group(&mut v, "Magnetic field", None, vec![
        Opt::choice("modip", "MODIP grid", "modip.asc",
            &[("bundled", "Bundled grid (field of 1970)"), ("custom", "Your own grid file")], "bundled",
            "The modified dip latitude the maps are laid out on is read from a grid file. The bundled one was made for the magnetic field of 1970. There is no epoch setting: to use a newer field you replace the file with one on the same 1 degree by 2 degree grid."),
        Opt::text("modip_file", "Grid file", "modip.asc", "path to a modip grid file",
            "The grid file to read in place of the bundled one.")
            .when("modip", &["custom"]).sub(),
    ]);
    group(&mut v, "Electron content along a path", None, vec![
        Opt::number("tec_top", "Top of the integration", "h2", (100.0, 40000.0, 100.0, 0), "km", 20000.0,
            "Height of the upper end of the ray the density is integrated along. The model has no ceiling of its own; the package's examples use 20,000 km, near GNSS orbits."),
        Opt::number("eps_low", "Tolerance below 1,000 km", "eps", (0.00001, 0.1, 0.0001, 5), "", 0.001,
            "The integration is refined until the result changes by less than this fraction. Smaller is more exact and slower. The drivers use 0.001 below 1,000 km."),
        Opt::number("eps_high", "Tolerance above 1,000 km", "eps", (0.00001, 0.1, 0.0001, 5), "", 0.01,
            "The same for the parts of the path above 1,000 km, where the drivers use 0.01 because the density changes slowly there."),
    ]);
    v
}
