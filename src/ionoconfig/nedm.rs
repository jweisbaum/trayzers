//! NEDM2020: what can be set when the model is run.
//!
//! Taken from the defining paper (Hoque, Jakowski and Prol 2022, J. Space
//! Weather Space Clim. 12, 1), DLR's model page, the interface description
//! of DLR's IMPC models service and the run forms of NASA's CCMC, which
//! are the documented ways to run it: no reference source code is public.
//! The model has one driver, the solar flux. Its parts (NTCM for the
//! electron content, NPDM for the peak density, NPHM for the peak height,
//! NPSM for the plasmasphere), the dipole latitude and the plasmapause at
//! L = 5 are fixed and are not options.

use super::{group, Opt};

pub const FULL_NAME: &str = "Neustrelitz Electron Density Model (NEDM2020)";

pub const ABOUT: &str = "DLR's fast climatological model of electron density from 80 km to GNSS heights near 20,000 km: an E layer, one Chapman F layer and a plasmasphere, tied together by the Neustrelitz models of electron content, peak density and peak height, fewer than 100 coefficients in all. It describes quiet conditions and takes no magnetic activity input; the paper warns that it is weak at high latitudes. It is run through DLR's IMPC service or NASA's CCMC; no reference source code is published.";

pub const SOURCES: &str = "Options from Hoque, Jakowski and Prol (2022), DLR's NEDM page, the IMPC models service interface and the CCMC run forms for NEDM2020. The sub-models, the dipole latitude and the plasmapause at L = 5 are fixed parts of the model.";

pub fn options() -> Vec<Opt> {
    let mut v = Vec::new();
    group(&mut v, "Solar activity", None, vec![
        Opt::choice("f107_source", "F10.7 from", "f10p7_sfu",
            &[("auto", "Looked up for the date"), ("user", "User value")], "auto",
            "Solar flux is the model's only driver: it raises or lowers the electron content, the peak density, the peak height, the E layer and the plasmasphere together. DLR's service looks the value up for the date when none is given; give one for forecasts and what-if runs."),
        Opt::number("f107_user", "F10.7", "F10.7", (67.0, 300.0, 1.0, 1), "sfu", 100.0,
            "The 10.7 cm solar flux. The model is tuned for values up to 200 and still answers above that with less accuracy; CCMC gives the range as 67 to 250. The papers do not settle whether the daily or an averaged value is meant, and the plasmasphere part recommends a monthly average.")
            .when("f107_source", &["user"]).sub(),
    ]);
    group(&mut v, "Electron content", None, vec![
        Opt::number("tec_top", "Upper height", "TEC Upper Boundary", (80.0, 20000.0, 100.0, 0), "km", 20000.0,
            "Top of the vertical electron content integral. The default reaches GNSS height; lower it to get the content up to a satellite's height."),
        Opt::number("tec_bottom", "Lower height", "TEC Lower Boundary", (0.0, 20000.0, 5.0, 0), "km", 65.0,
            "Bottom of the integral. Raise it to count only the topside or the plasmasphere. The CCMC forms start at 65 km (50 km on the instant-run form)."),
        Opt::number("tec_step", "Integration step", "Step for TEC Integration", (5.0, 5000.0, 5.0, 0), "km", 10.0,
            "Height step of the numerical integration. Smaller is more exact and slower; the hosted runs use 10 km."),
    ]);
    v
}
