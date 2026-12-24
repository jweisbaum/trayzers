//! IRI-2026: the options of the reference Fortran code.
//!
//! Taken from the comment block of `irisub.for` (version 2026.04, the
//! table of the 50 `JF` switches and the inputs they call for), the
//! prompts of `iritest.for`, and `00_readme.txt`, all at
//! irimodel.org/IRI-2026/. Where the code pairs two switches into one
//! choice of four (the topside, the F1 layer, hmF2, the bottomside,
//! sporadic E), the pair is one option here.

use super::{group, Opt, Val, Values};

pub const FULL_NAME: &str = "International Reference Ionosphere 2026";

pub const ABOUT: &str = "The COSPAR and URSI reference model: monthly averages of electron density from 65 km (80 km at night) to 30,000 km, electron and ion temperatures, ion composition, and electron content between two heights, for any place and time. Built from ionosondes, incoherent-scatter radars, topside sounders, satellites and rockets. Released on irimodel.org in July 2026.";

pub const SOURCES: &str = "Options from the JF switch table in irisub.for (version 2026.04), the prompts of iritest.for and 00_readme.txt at irimodel.org/IRI-2026. The label beside each option is the switch it sets.";

const MODEL_USER: [(&str, &str); 2] = [("model", "Model"), ("user", "User value")];
const FILE_USER: [(&str, &str); 2] = [("file", "Indices file"), ("user", "User value")];
const MHZ: (f64, f64, f64, usize) = (0.1, 99.9, 0.1, 2);

pub fn options() -> Vec<Opt> {
    let mut v = Vec::new();
    group(&mut v, "What to compute", None, vec![
        Opt::toggle("ne", "Electron density", "JF(1)", true,
            "The electron density profile used for plasma frequency. Off leaves only the temperatures and the ions."),
        Opt::toggle("temperatures", "Electron, ion and neutral temperatures", "JF(2)", true,
            "Te, Ti and Tn profiles. These can be turned off when only electron density is needed."),
        Opt::toggle("ion_composition", "Ion composition", "JF(3)", true,
            "The share of O+, H+, He+, O2+, NO+, N+ and cluster ions with height. Optional for electron density profiles."),
        Opt::toggle("ion_drift", "Equatorial vertical ion drift", "JF(21)", true,
            "Vertical plasma drift at the magnetic equator (Fejer et al. 2008). An output of its own; it does not change the density profile."),
        Opt::toggle("spread_f", "Spread-F probability", "JF(28)", true,
            "Chance of equatorial spread F, from a model fitted to ionosondes in the Brazilian sector. An output of its own."),
        Opt::toggle("bubbles", "Plasma bubble probability (IBP-2023)", "JF(38)", true,
            "Chance of equatorial plasma bubbles (Stolle et al. 2023), new in IRI-2026 and computed within 45° of the equator. Bubbles scatter HF and satellite signals after sunset at low latitudes; the density profile itself is not changed."),
        Opt::choice("es_prob", "Sporadic-E occurrence probability", "JF(45), JF(46)",
            &[("esprob", "ESPROB"), ("f107", "ESPROB with F10.7 dependence"),
              ("f107_kp", "ESPROB with F10.7 and magnetic activity dependence"), ("off", "Off")],
            "esprob",
            "Chance in percent that a sporadic-E layer is present. The two variants let it vary with solar flux, or with solar flux and magnetic activity. It is an output of its own: the density profile carries no Es layer."),
        Opt::toggle("auroral_boundary", "Auroral boundaries", "JF(33)", false,
            "Latitude of the equatorward edge of the auroral oval for each hour of magnetic local time, moving with Kp. An output of its own; off by default."),
        Opt::toggle("cgm", "Corrected geomagnetic coordinates", "JF(47)", false,
            "CGM latitude, longitude and magnetic local time of the point. Off in the standard version."),
    ]);
    group(&mut v, "F2 peak", Some(("ne", &["on"])), vec![
        Opt::choice("fof2_source", "foF2", "JF(8)", &[("model", "Model map"), ("user", "User value")], "model",
            "Where the F2 peak density comes from. Model map: the monthly median below. User value: you give foF2 and the whole profile is scaled to it, which is how a measured value is fed in; the storm model is then switched off."),
        Opt::number("fof2_user", "foF2 value", "OARR(1)", MHZ, "MHz", 7.0,
            "The critical frequency to use. The reference code also takes NmF2 here: a value of 100 or more is read as a density in electrons per cubic metre.")
            .when("fof2_source", &["user"]).sub(),
        Opt::choice("fof2_map", "foF2 map", "JF(5)", &[("ursi", "URSI-88"), ("ccir", "CCIR-67")], "ursi",
            "The world map of monthly median foF2. URSI-88 is the IRI standard and is better over the oceans, where it was filled in with theory. CCIR-67 is the ITU set that VOACAP and ITU-R P.533 use, so choose it to compare with those.")
            .when("fof2_source", &["model"]),
        Opt::toggle("fof2_storm", "foF2 storm model", "JF(26)", true,
            "Raises or lowers foF2 during geomagnetic storms from the ap index of the hours before (the STORM model). Off gives the quiet monthly median.")
            .when("fof2_source", &["model"]),
        Opt::choice("hmf2_source", "hmF2", "JF(9)", &MODEL_USER, "model",
            "Where the height of the F2 peak comes from: one of the models below, or a value you give."),
        Opt::number("hmf2_user", "hmF2 value", "OARR(2)", (1.5, 1000.0, 1.0, 1), "km", 300.0,
            "The peak height to use. A value under 50 is read as M(3000)F2 instead, and the height is worked out from it.")
            .when("hmf2_source", &["user"]).sub(),
        Opt::choice("hmf2_model", "hmF2 model", "JF(39), JF(40)",
            &[("shubin2015", "Shubin-2015"), ("amtb2013", "AMTB-2013"), ("bse1979", "BSE-1979, from M(3000)F2")],
            "shubin2015",
            "Shubin-2015 (standard) is built from radio occultation and Digisonde data, so it also covers the oceans. AMTB-2013 is fitted to Digisonde stations. BSE-1979 is the older conversion from the CCIR M(3000)F2 map, the way HF prediction programs get the height.")
            .when("hmf2_source", &["model"]),
        Opt::toggle("hmf2_storm", "hmF2 follows the foF2 storm correction", "JF(36)", false,
            "BSE-1979 works hmF2 out from M(3000)F2 and the ratio of foF2 to foE. Off (standard) uses the quiet foF2 there; on uses the storm-corrected foF2.")
            .when("hmf2_source", &["model"]).when("hmf2_model", &["bse1979"]),
    ]);
    group(&mut v, "Bottomside, F1, E and D regions", Some(("ne", &["on"])), vec![
        Opt::choice("bottomside", "Bottomside thickness and shape (B0, B1)", "JF(4), JF(31)",
            &[("abt2009", "ABT-2009"), ("bil2000", "Bil-2000"), ("gul1987", "Gul-1987")], "abt2009",
            "How thick the layer is below the F2 peak and how it falls off, which sets the height a given frequency reflects at. ABT-2009 (standard) is fitted to Digisonde profiles. Bil-2000 is the older table of values. Gul-1987 takes the thickness from the height where the density is half the peak's."),
        Opt::choice("b0_source", "B0", "JF(43)", &MODEL_USER, "model",
            "The bottomside thickness parameter: from the model chosen above, or a value you give."),
        Opt::number("b0_user", "B0 value", "OARR(10)", (10.0, 500.0, 1.0, 1), "km", 100.0,
            "Thickness of the bottomside in km: larger is a thicker layer under the peak.")
            .when("b0_source", &["user"]).sub(),
        Opt::choice("b1_source", "B1", "JF(44)", &MODEL_USER, "model",
            "The bottomside shape parameter: from the model, or a value you give. The reference code uses a B1 you give only when B0 is given too.")
            .when("b0_source", &["user"]),
        Opt::number("b1_user", "B1 value", "OARR(35)", (0.61, 5.99, 0.05, 2), "", 3.0,
            "Shape of the bottomside: the code accepts values between 0.6 and 6.")
            .when("b1_source", &["user"]).sub(),
        Opt::choice("f1_layer", "F1 layer", "JF(19), JF(20)",
            &[("scotto", "Scotto-1997 probability"), ("scotto_l", "Scotto-1997 with L condition"),
              ("ducharme", "Ducharme-1973"), ("none", "No F1 layer")], "scotto",
            "When the profile gets an F1 ledge. Scotto-1997 (standard) puts it in where its occurrence probability is high enough; the L-condition variant also counts cases where the layer shows only as a ledge. Ducharme-1973 is the old rule: whenever foF1 exists and it is not night."),
        Opt::choice("fof1_source", "foF1", "JF(13)", &MODEL_USER, "model",
            "The F1 critical frequency: from the model, or a value you give. With a value given the F1 layer is always put in."),
        Opt::number("fof1_user", "foF1 value", "OARR(3)", MHZ, "MHz", 4.5,
            "The F1 critical frequency to use. A value of 100 or more is read as NmF1, a density per cubic metre.")
            .when("fof1_source", &["user"]).sub(),
        Opt::choice("foe_source", "foE", "JF(15)", &MODEL_USER, "model",
            "The E-layer critical frequency: from the model, or a value you give."),
        Opt::number("foe_user", "foE value", "OARR(5)", MHZ, "MHz", 3.0,
            "The E critical frequency to use. A value of 100 or more is read as NmE, a density per cubic metre.")
            .when("foe_source", &["user"]).sub(),
        Opt::choice("hme_source", "hmE", "JF(16)", &MODEL_USER, "model",
            "The height of the E peak: from the model, or a value you give."),
        Opt::number("hme_user", "hmE value", "OARR(6)", (80.0, 200.0, 1.0, 1), "km", 110.0,
            "The height of the E peak to use.")
            .when("hme_source", &["user"]).sub(),
        Opt::toggle("foe_storm", "Auroral foE storm model", "JF(35)", false,
            "Raises foE in the auroral zone with magnetic activity, where particle precipitation thickens the E layer at night. Off in the standard version.")
            .when("foe_source", &["model"]),
        Opt::choice("d_region", "D region", "JF(24)",
            &[("iri1990", "IRI-1990"), ("ft2001", "IRI-1990 plus FT-2001 and DRS-1995")], "iri1990",
            "The density below about 110 km, which governs HF absorption. The second choice keeps the standard profile and also returns the Friedrich-Torkar rocket-data model and the Danilov model, with its stratospheric-warming and winter-anomaly cases, as extra tables from 60 to 110 km."),
        Opt::choice("profile_form", "Profile form", "JF(11)",
            &[("standard", "Standard"), ("lay", "LAY functions")], "standard",
            "How the E to F2 region is put together. Standard joins the layers with IRI's valley and intermediate-region functions. LAY writes the whole profile as a sum of LAY functions; the code warns that it is preliminary and can give wrong profile features."),
        Opt::choice("hmf1_source", "hmF1", "JF(14)", &MODEL_USER, "model",
            "The height of the F1 layer: from the model, or a value you give. Only the LAY form of the profile uses it.")
            .when("profile_form", &["lay"]),
        Opt::number("hmf1_user", "hmF1 value", "OARR(4)", (120.0, 400.0, 1.0, 1), "km", 190.0,
            "The height of the F1 layer to use.")
            .when("hmf1_source", &["user"]).sub(),
    ]);
    group(&mut v, "Topside and plasmasphere", Some(("ne", &["on"])), vec![
        Opt::choice("topside", "Topside", "JF(29), JF(30)",
            &[("cor2", "IRI-2001 cor2"), ("nequick", "NeQuick"), ("cor", "IRI-2001 cor"), ("iri2001", "IRI-2001")],
            "cor2",
            "The shape of the profile above the F2 peak. It hardly matters for HF reflection but sets the electron content above the peak, so it matters for satellite paths and TEC. cor2 is the IRI-2026 standard. NeQuick is the NeQuick model's topside, IRI's standard for many years. cor is the first correction of IRI-2001, and IRI-2001 the original."),
        Opt::toggle("topside_f107_limit", "Hold F10.7 at 188 in the topside", "JF(7)", true,
            "On (standard), a solar flux above 188 is held at 188 in the topside formulas. Off removes the limit."),
        Opt::toggle("topside_storm", "Topside follows the foF2 storm correction", "JF(37)", false,
            "Off (standard) builds the topside on the quiet foF2; on builds it on the storm-corrected foF2."),
        Opt::choice("plasmasphere", "Plasmasphere", "JF(49)",
            &[("ozhogin2012", "Ozhogin-2012"), ("hartley2023", "Hartley-2023")], "ozhogin2012",
            "The density the profile runs into above the topside, out to 30,000 km. It matters only for paths to satellites. Ozhogin-2012 (standard) comes from radio sounding by the IMAGE satellite; Hartley-2023 is newer and also varies with magnetic local time."),
        Opt::choice("plasmapause", "Plasmapause", "JF(50)",
            &[("without", "Without"), ("with", "With")], "without",
            "Without (standard) the density falls off smoothly out to 30,000 km. With, it drops tenfold across a plasmapause fixed at L = 5 and follows the Carpenter-Anderson trough beyond it."),
    ]);
    group(&mut v, "Temperatures", Some(("temperatures", &["on"])), vec![
        Opt::choice("te_topside", "Electron temperature model", "JF(23)",
            &[("tbps2026", "TBPS-2026"), ("bil1985", "Bil-1985")], "tbps2026",
            "TBPS-2026 is new in IRI-2026, where it takes the place of TBT-2012. Bil-1985 is the older model built on the AEROS and ISIS satellites."),
        Opt::toggle("te_pf107", "Te varies with solar activity", "JF(42)", true,
            "Lets the TBPS-2026 electron temperature depend on the solar index PF10.7 (standard). Off gives the model without that dependence.")
            .when("te_topside", &["tbps2026"]),
        Opt::choice("te_ne", "Te from measured density", "JF(10)",
            &[("standard", "Not used"), ("correlation", "Te-Ne correlation")], "standard",
            "Normally off. With the correlation, electron densities you give at two heights adjust the electron temperature through the known link between the two."),
        Opt::number("ne300_user", "Ne at 300 km", "OARR(15)", (-1.0, 10000.0, 1.0, 1), "x 10^10 per m3", -1.0,
            "Electron density at 300 km for the correlation; -1 when it is not available.")
            .when("te_ne", &["correlation"]).sub(),
        Opt::number("ne400_user", "Ne at 400 km (550 km with TBPS-2026)", "OARR(16)", (-1.0, 10000.0, 1.0, 1), "x 10^10 per m3", -1.0,
            "Electron density at the upper height for the correlation: 400 km with Bil-1985, 550 km with TBPS-2026; -1 when it is not available.")
            .when("te_ne", &["correlation"]).sub(),
        Opt::choice("ti_model", "Ion temperature model", "JF(48)",
            &[("tru2021", "Tru-2021"), ("bil1981", "Bil-1981")], "tru2021",
            "Tru-2021 (standard) is the newer global model from satellite data; Bil-1981 is the original IRI ion temperature."),
    ]);
    group(&mut v, "Ion composition", Some(("ion_composition", &["on"])), vec![
        Opt::choice("ion_model", "Ion composition model", "JF(6)",
            &[("rbv2010", "RBV-2010 and TBT-2015"), ("ds1995", "DS-1995 and DY-1985")], "rbv2010",
            "RBV-2010 for the bottomside and TBT-2015 for the topside (standard), or the older pair DS-1995 and DY-1985."),
        Opt::choice("ion_units", "Ion output", "JF(22)",
            &[("percent", "Percent of all ions"), ("density", "Density per cubic metre")], "percent",
            "Whether each ion is given as a share of the total or as a density."),
    ]);
    group(&mut v, "Indices and magnetic field", None, vec![
        Opt::choice("indices_files", "Indices files", "IG_RZ.DAT, APF107.DAT",
            &[("iri", "irimodel.org release"), ("daily", "Daily updates (E-CHAIM site)")], "iri",
            "IRI reads its solar, ionospheric and magnetic indices from two files. The IRI site renews them a few times a year, so recent dates run on predicted values; the E-CHAIM project publishes daily updates of the same two files, which matters for the storm models and for recent dates."),
        Opt::choice("rz12_source", "Sunspot number Rz12", "JF(17)", &FILE_USER, "file",
            "The 12-month running mean sunspot number: read from the indices file for the date, or a value you give. If you give Rz12 and not IG12, IG12 is worked out from it."),
        Opt::number("rz12_user", "Rz12 value", "OARR(33)", (0.0, 400.0, 1.0, 1), "", 70.0,
            "The 12-month running mean sunspot number to use.")
            .when("rz12_source", &["user"]).sub(),
        Opt::choice("ig12_source", "Ionospheric index IG12", "JF(27)", &FILE_USER, "file",
            "The 12-month running mean of the global ionosonde index IG, which drives the foF2 map: read from the indices file, or a value you give."),
        Opt::number("ig12_user", "IG12 value", "OARR(39)", (-50.0, 400.0, 1.0, 1), "", 70.0,
            "The IG12 index to use.")
            .when("ig12_source", &["user"]).sub(),
        Opt::choice("f107d_source", "Daily F10.7", "JF(25)", &FILE_USER, "file",
            "The solar radio flux of the day: read from the indices file, or a value you give. A value given alone is also used for the 81-day and yearly means."),
        Opt::number("f107d_user", "Daily F10.7 value", "OARR(41)", (50.0, 500.0, 1.0, 1), "sfu", 120.0,
            "The daily 10.7 cm solar flux to use.")
            .when("f107d_source", &["user"]).sub(),
        Opt::choice("f107_81_source", "81-day mean F10.7", "JF(32)", &FILE_USER, "file",
            "The 81-day average solar flux: read from the indices file, or a value you give. A value given alone is also used for the daily and yearly values."),
        Opt::number("f107_81_user", "81-day F10.7 value", "OARR(46)", (50.0, 500.0, 1.0, 1), "sfu", 120.0,
            "The 81-day mean 10.7 cm solar flux to use.")
            .when("f107_81_source", &["user"]).sub(),
        Opt::choice("cov", "Solar activity value COV", "JF(41)",
            &[("f107_365", "12-month F10.7"), ("ig12", "From IG12")], "f107_365",
            "COV is the solar activity value several parts of the model run on. The standard is the 12-month mean of F10.7; before October 2015 IRI worked it out from IG12, which this choice brings back."),
        Opt::choice("magnetic_field", "Magnetic field", "JF(18)",
            &[("igrf", "IGRF"), ("fieldg", "FIELDG (POGO 68/10, 1973)")], "igrf",
            "Where dip, field strength and modified dip come from. IGRF for the date is the standard; the old FIELDG field of 1973 is there only to reproduce results of old IRI versions."),
    ]);
    group(&mut v, "Electron content", Some(("ne", &["on"])), vec![
        Opt::toggle("tec", "Compute electron content (TEC)", "h_tec_min, h_tec_max", false,
            "Integrates the profile between two heights to give the vertical electron content. The reference program asks for the two heights and takes 0, 0 as no TEC."),
        Opt::number("tec_min", "From", "h_tec_min", (65.0, 30000.0, 5.0, 0), "km", 65.0,
            "Lower height of the integration; the valid range is 65 to 30,000 km.")
            .when("tec", &["on"]).sub(),
        Opt::number("tec_max", "To", "h_tec_max", (65.0, 30000.0, 50.0, 0), "km", 2000.0,
            "Upper height of the integration. About 2,000 km covers the ionosphere; GNSS satellites are near 20,000 km.")
            .when("tec", &["on"]).sub(),
    ]);
    v
}

/// The 50 `JF` switches a set of values stands for (`[0]` is `JF(1)`).
/// The two message switches, `JF(12)` and `JF(34)`, are left true.
pub fn iri_switches(values: &Values) -> [bool; 50] {
    let defaults = super::ModelType::Iri2026.defaults();
    let get = |key: &str| values.get(key).or_else(|| defaults.get(key));
    let on = |key: &str| matches!(get(key), Some(Val::Toggle(true)));
    let is = |key: &str, want: &str| matches!(get(key), Some(Val::Choice(c)) if c == want);
    let mut jf = [true; 50];
    let mut set = |n: usize, v: bool| jf[n - 1] = v;
    set(1, on("ne"));
    set(2, on("temperatures"));
    set(3, on("ion_composition"));
    // (4, 31): (t,t) Bil-2000, (f,t) ABT-2009, (f,f) Gul-1987.
    set(4, is("bottomside", "bil2000"));
    set(31, !is("bottomside", "gul1987"));
    set(5, is("fof2_map", "ccir"));
    set(6, is("ion_model", "ds1995"));
    set(7, on("topside_f107_limit"));
    set(8, is("fof2_source", "model"));
    set(9, is("hmf2_source", "model"));
    set(10, is("te_ne", "standard"));
    set(11, is("profile_form", "standard"));
    set(13, is("fof1_source", "model"));
    set(14, is("hmf1_source", "model"));
    set(15, is("foe_source", "model"));
    set(16, is("hme_source", "model"));
    set(17, is("rz12_source", "file"));
    set(18, is("magnetic_field", "igrf"));
    // (19, 20): (t,t) Scotto, (t,f) with L condition, (f,t) Ducharme, (f,f) none.
    set(19, is("f1_layer", "scotto") || is("f1_layer", "scotto_l"));
    set(20, is("f1_layer", "scotto") || is("f1_layer", "ducharme"));
    set(21, on("ion_drift"));
    set(22, is("ion_units", "percent"));
    set(23, is("te_topside", "bil1985"));
    set(24, is("d_region", "iri1990"));
    set(25, is("f107d_source", "file"));
    set(26, on("fof2_storm"));
    set(27, is("ig12_source", "file"));
    set(28, on("spread_f"));
    // (29, 30): (t,t) IRI-2001, (f,t) cor, (f,f) NeQuick, (t,f) cor2.
    set(29, is("topside", "iri2001") || is("topside", "cor2"));
    set(30, is("topside", "iri2001") || is("topside", "cor"));
    set(32, is("f107_81_source", "file"));
    set(33, on("auroral_boundary"));
    set(35, on("foe_storm"));
    // True is "without the foF2 storm model".
    set(36, !on("hmf2_storm"));
    set(37, !on("topside_storm"));
    set(38, on("bubbles"));
    // (39, 40): (t,t) BSE-1979, (f,t) AMTB-2013, (f,f) Shubin-2015.
    set(39, is("hmf2_model", "bse1979"));
    set(40, !is("hmf2_model", "shubin2015"));
    set(41, is("cov", "f107_365"));
    set(42, on("te_pf107"));
    set(43, is("b0_source", "model"));
    set(44, is("b1_source", "model"));
    // (45, 46): (t,t) ESPROB, (t,f) with F10.7, (f,t) with F10.7 and
    // magnetic activity, (f,f) off.
    set(45, is("es_prob", "esprob") || is("es_prob", "f107"));
    set(46, is("es_prob", "esprob") || is("es_prob", "f107_kp"));
    set(47, on("cgm"));
    set(48, is("ti_model", "tru2021"));
    set(49, is("plasmasphere", "ozhogin2012"));
    set(50, is("plasmapause", "without"));
    jf
}

/// The switches the IRI-2026 documentation sets false for its standard
/// version; every other one is true.
pub const STANDARD_FALSE: [usize; 10] = [4, 5, 6, 23, 30, 33, 35, 39, 40, 47];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ionoconfig::ModelType;

    fn falses(v: &Values) -> Vec<usize> {
        iri_switches(v)
            .iter()
            .enumerate()
            .filter(|(_, on)| !**on)
            .map(|(i, _)| i + 1)
            .collect()
    }

    #[test]
    fn the_defaults_are_the_documented_standard_switches() {
        // irisub.for: "jf(4,5,6,23,30,33,35,39,40,47)=.false. all others =.true."
        assert_eq!(falses(&ModelType::Iri2026.defaults()), STANDARD_FALSE);
    }

    #[test]
    fn paired_switches_follow_the_documented_combinations() {
        let m = ModelType::Iri2026;
        let with = |key: &str, choice: &str| {
            let mut v = m.defaults();
            v.insert(key.into(), Val::Choice(choice.into()));
            iri_switches(&v)
        };
        let pair = |jf: [bool; 50], a: usize, b: usize| (jf[a - 1], jf[b - 1]);
        // Topside, JF(29,30).
        assert_eq!(pair(with("topside", "iri2001"), 29, 30), (true, true));
        assert_eq!(pair(with("topside", "cor"), 29, 30), (false, true));
        assert_eq!(pair(with("topside", "nequick"), 29, 30), (false, false));
        assert_eq!(pair(with("topside", "cor2"), 29, 30), (true, false));
        // hmF2, JF(39,40).
        assert_eq!(pair(with("hmf2_model", "bse1979"), 39, 40), (true, true));
        assert_eq!(pair(with("hmf2_model", "amtb2013"), 39, 40), (false, true));
        assert_eq!(pair(with("hmf2_model", "shubin2015"), 39, 40), (false, false));
        // Bottomside, JF(4,31).
        assert_eq!(pair(with("bottomside", "bil2000"), 4, 31), (true, true));
        assert_eq!(pair(with("bottomside", "abt2009"), 4, 31), (false, true));
        assert_eq!(pair(with("bottomside", "gul1987"), 4, 31), (false, false));
        // F1, JF(19,20).
        assert_eq!(pair(with("f1_layer", "scotto"), 19, 20), (true, true));
        assert_eq!(pair(with("f1_layer", "scotto_l"), 19, 20), (true, false));
        assert_eq!(pair(with("f1_layer", "ducharme"), 19, 20), (false, true));
        assert_eq!(pair(with("f1_layer", "none"), 19, 20), (false, false));
        // Sporadic E, JF(45,46).
        assert_eq!(pair(with("es_prob", "esprob"), 45, 46), (true, true));
        assert_eq!(pair(with("es_prob", "f107"), 45, 46), (true, false));
        assert_eq!(pair(with("es_prob", "f107_kp"), 45, 46), (false, true));
        assert_eq!(pair(with("es_prob", "off"), 45, 46), (false, false));
        // Single switches whose true side is not the option's "on".
        assert!(with("fof2_map", "ccir")[4]);
        let mut v = m.defaults();
        v.insert("hmf2_storm".into(), Val::Toggle(true));
        v.insert("topside_storm".into(), Val::Toggle(true));
        let jf = iri_switches(&v);
        assert!(!jf[35] && !jf[36]);
    }

    #[test]
    fn every_switch_but_the_message_ones_is_reachable() {
        // Each of the 48 model switches flips for some value of some option.
        let m = ModelType::Iri2026;
        let base = iri_switches(&m.defaults());
        let mut flipped = [false; 50];
        for o in m.options() {
            let alternatives: Vec<Val> = match &o.kind {
                crate::ionoconfig::Kind::Choice(c) => {
                    c.iter().map(|(k, _)| Val::Choice((*k).to_owned())).collect()
                }
                crate::ionoconfig::Kind::Toggle => vec![Val::Toggle(true), Val::Toggle(false)],
                _ => continue,
            };
            for alt in alternatives {
                let mut v = m.defaults();
                v.insert(o.key.to_owned(), alt);
                for (i, on) in iri_switches(&v).iter().enumerate() {
                    flipped[i] |= *on != base[i];
                }
            }
        }
        let stuck: Vec<usize> = (1..=50).filter(|n| !flipped[n - 1]).collect();
        assert_eq!(stuck, vec![12, 34], "only the message switches have no option");
    }
}
