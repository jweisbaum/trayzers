//! IRI-2026, the International Reference Ionosphere, rewritten from the
//! reference Fortran code.
//!
//! A port of `irisub.for` (IRI_SUB, version 2026.04), `irifun.for`,
//! `iritec.for`, `igrf.for` and `rocdrift.for` of IRI-2026 as published
//! on irimodel.org, with the coefficient files `ccirNN.asc`,
//! `ursiNN.asc`, `mcsatNN.dat`, `dgrf*.dat`/`igrf2025*.dat` and
//! `ibp_emp_coeffs.dat`. It was checked against the original built with
//! gfortran (see the test at the end).
//!
//! Acknowledgement, as the IRI licence asks: the International Reference
//! Ionosphere is a joint project of COSPAR and URSI, developed and
//! maintained by the IRI Working Group (irimodel.org); this module is
//! derived from its software. Papers using it should acknowledge the IRI
//! Working Group and cite the paper of the version, for IRI-2020/2026:
//! D. Bilitza et al., "The International Reference Ionosphere model: A
//! review and description of an ionospheric benchmark", Reviews of
//! Geophysics 60, e2022RG000792 (2022). The licence of the IRI software
//! (`00_iri2026-License.txt`), which must be kept with copies:
//!
//! > Copyright (c) 2016 International Reference Ionosphere
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
//! > OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
//! > MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
//! > IN NO EVENT SHALL THE IRI AUTHORS OR THE IRI WORKING GROUP MEMBERS BE
//! > LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
//! > OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION
//! > WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining a
//! > copy of this software and associated documentation files (the
//! > "Software"), to use, copy, and modify the Software subject to the
//! > following conditions: The above copyright notice and this permission
//! > notice shall be included in all copies or substantial portions of the
//! > Software and the IRI Working Group should be acknowledged in scientific
//! > papers that make use of the Software and the scientific paper
//! > describing the specific version of the IRI model should be referenced.
//!
//! The IGRF coefficients are those IRI ships (DGRF 1945-2020, IGRF-14
//! 2025 with its secular variation to 2030).
//!
//! What is computed: the electron density profile from 65/80 km to
//! 30,000 km with every switch of the standard and its alternatives
//! (foF2 from URSI or CCIR, hmF2 from Shubin-2015, AMTB-2013 or BSE-1979,
//! B0/B1 from ABT-2009, Bil-2000 or Gul-1987, the F1 options, the four
//! topside options and both plasmasphere models), the user values of the
//! peak parameters and indices, the storm models (foF2, foE), the
//! occurrence probabilities (F1, spread F, sporadic E, bubbles), the
//! equatorial drift, the auroral boundary and the vertical electron
//! content between two heights (`IRITEC`, 1 km steps). Not ported: the
//! electron and ion temperatures and the ion composition (they need the
//! NRLMSIS model), the FT-2001 D region (FIRI tables), the LAY-functions
//! profile, the FIELDG magnetic field option and the CGM coordinates.

// The Fortran's constants (6.2832, 3.1416...) are kept as they are.
#![allow(clippy::approx_constant, clippy::needless_range_loop, clippy::int_plus_one)]

mod data;
mod extras;
mod igrf;
mod peaks;
mod profile;

use chrono::{Datelike, Timelike};

use super::{Drivers, Env, Output};
use crate::geo::LatLon;
use crate::ionoconfig::{Val, Values};

use data::{ccir_month, NF2, NM3};
use extras::{Drift, Esprob, Ibp, SpreadF};
use igrf::{Dipole, Field, MltFrame};
use peaks::{ShModel, Shubin, StormTables};
use profile::{booker, hpol, regfa1, soco, tal, Profile};

/// The settings of a config, from the option keys of `ionoconfig::iri`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// JF(1..50) as `[0..50]`.
    pub jf: [bool; 50],
    pub fof2_user: f64,
    pub hmf2_user: f64,
    pub fof1_user: f64,
    pub hmf1_user: f64,
    pub foe_user: f64,
    pub hme_user: f64,
    pub b0_user: f64,
    pub b1_user: f64,
    pub rz12_user: f64,
    pub ig12_user: f64,
    pub f107d_user: f64,
    pub f107_81_user: f64,
    pub tec: bool,
    pub tec_min: f64,
    pub tec_max: f64,
}

impl Settings {
    pub fn from_values(v: &Values) -> Self {
        let num = |k: &str, d: f64| match v.get(k) {
            Some(Val::Number(x)) => *x,
            _ => d,
        };
        Self {
            jf: crate::ionoconfig::iri_switches(v),
            fof2_user: num("fof2_user", 7.0),
            hmf2_user: num("hmf2_user", 300.0),
            fof1_user: num("fof1_user", 4.5),
            hmf1_user: num("hmf1_user", 190.0),
            foe_user: num("foe_user", 3.0),
            hme_user: num("hme_user", 110.0),
            b0_user: num("b0_user", 100.0),
            b1_user: num("b1_user", 3.0),
            rz12_user: num("rz12_user", 70.0),
            ig12_user: num("ig12_user", 70.0),
            f107d_user: num("f107d_user", 120.0),
            f107_81_user: num("f107_81_user", 120.0),
            tec: matches!(v.get("tec"), Some(Val::Toggle(true))),
            tec_min: num("tec_min", 65.0),
            tec_max: num("tec_max", 2000.0),
        }
    }

    fn jf(&self, n: usize) -> bool {
        self.jf[n - 1]
    }

    /// Topside option: 0 IRI-2001, 1 IRI-cor, 2 NeQuick, 3 IRI-cor2.
    fn itopn(&self) -> u8 {
        match (self.jf(29), self.jf(30)) {
            (true, true) => 0,
            (true, false) => 3,
            (false, true) => 1,
            (false, false) => 2,
        }
    }

    /// Sporadic-E option: 0 ESPROB, 1 with F10.7, 2 with F10.7 and Kp, 3 off.
    fn iesn(&self) -> u8 {
        match (self.jf(45), self.jf(46)) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        }
    }

    fn has_f1(&self) -> bool {
        self.jf(19) || self.jf(20)
    }
}

/// The layers a config gives with a height and a thickness: D, E and F2
/// whenever it computes electron density, F1 when an F1 option is on.
pub fn layer_support(s: &Settings) -> [bool; 4] {
    let ne = s.jf(1);
    [ne, ne, ne && s.has_f1(), ne]
}

/// The outputs of a config, in the order of [`super::Model::eval`].
pub fn outputs(s: &Settings) -> Vec<Output> {
    let mut v = Vec::new();
    if !s.jf(1) {
        return v;
    }
    v.push(Output::new("fof2", "foF2", "MHz", 1.0, 16.0, "F2 critical frequency: the URSI or CCIR map of the month interpolated to the day, with the storm model if on, or the value given."));
    v.push(Output::new("nmf2", "NmF2", "10^11 m^-3", 0.0, 30.0, "F2 peak electron density."));
    v.push(Output::new("hmf2", "hmF2", "km", 200.0, 450.0, "F2 peak height from the chosen model, or the value given."));
    v.push(Output::new("m3000", "M(3000)F2", "", 2.0, 4.0, "Propagation factor from the CCIR map; none when hmF2 is given in km."));
    if s.has_f1() {
        v.push(Output::new("fof1", "foF1", "MHz", 2.0, 6.0, "F1 critical frequency of the model (also where the profile has no F1 layer); none at night."));
        v.push(Output::new("hmf1", "hmF1", "km", 150.0, 250.0, "F1 peak height where the profile has an F1 layer."));
        v.push(Output::new("f1prob", "F1 probability", "", 0.0, 1.0, "Probability of an F1 layer (Scotto-1997 or Ducharme); 1 for a given foF1."));
    }
    v.push(Output::new("foe", "foE", "MHz", 0.0, 4.5, "E critical frequency, with the auroral storm model if on."));
    v.push(Output::new("hme", "hmE", "km", 90.0, 130.0, "E peak height."));
    v.push(Output::new("nme", "NmE", "10^11 m^-3", 0.0, 2.5, "E peak electron density."));
    v.push(Output::new("b0", "B0", "km", 50.0, 250.0, "Bottomside thickness parameter."));
    v.push(Output::new("b1", "B1", "", 1.0, 6.0, "Bottomside shape parameter."));
    v.push(Output::new("ne80", "Ne at 80 km", "10^9 m^-3", 0.0, 2.0, "D-region electron density at 80 km (none below the lower boundary, 80 km at night)."));
    v.push(Output::new("ne300", "Ne at 300 km", "10^11 m^-3", 0.0, 20.0, "Electron density at 300 km."));
    if s.jf(26) && s.jf(8) {
        v.push(Output::new("fof2_storm", "foF2 storm ratio", "", 0.5, 1.5, "foF2 storm/quiet ratio of the STORM model from the 3-hourly ap of the last 39 hours."));
    }
    if s.jf(35) && s.jf(15) {
        v.push(Output::new("foe_storm", "foE storm ratio", "", 1.0, 2.0, "foE storm/quiet ratio (auroral E-region storm model, from the current 3-hourly ap)."));
    }
    if s.jf(28) {
        v.push(Output::new("spread_f", "Spread-F probability", "", 0.0, 1.0, "Spread-F occurrence probability (Brazilian-sector model), within 25° of the equator at night."));
    }
    if s.iesn() < 3 {
        v.push(Output::new("es_prob", "Es probability", "", 0.0, 1.0, "Sporadic-E occurrence probability (ESPROB)."));
    }
    if s.jf(38) {
        v.push(Output::new("bubble", "Bubble probability", "", 0.0, 1.0, "Plasma bubble occurrence probability (IBP-2023), within 45° of the equator, 18 to 6 LT."));
    }
    if s.jf(21) {
        v.push(Output::new("drift", "Equatorial drift", "m/s", -40.0, 40.0, "Vertical ion drift at the magnetic equator (within 25° dip latitude)."));
    }
    if s.jf(33) {
        v.push(Output::new("aurora", "Auroral boundary", "°", 50.0, 80.0, "Corrected magnetic latitude of the equatorward auroral boundary at the point's magnetic local time."));
    }
    if s.tec {
        let (a, b) = (s.tec_min, s.tec_max);
        v.push(Output { label: format!("TEC {a:.0}-{b:.0} km"), ..Output::new("tec", "TEC", "TECU", 0.0, 60.0, "Vertical electron content between the two heights (1 km steps as IRITEC).") });
        v.push(Output::new("tec_top", "Topside TEC", "%", 0.0, 100.0, "Part of the electron content above hmF2."));
    }
    v
}

/// The quantities of one place (OARR of IRI_SUB and what the profile needs).
#[derive(Clone, Debug)]
struct Point {
    p: Profile,
    lat: f64,
    lon: f64,
    hour: f64,
    modip: f64,
    daynr_local: f64,
    // cor/cor2 topside
    hcor1: f64,
    hcor2: f64,
    shc: f64,
    pah: [f64; 6],
    palogne: [f64; 6],
    hnea: f64,
    // outputs
    fof2: f64,
    nmf2: f64,
    m3000: f64,
    fof1: f64,
    hmf1: f64,
    f1pb: f64,
    foe: f64,
    nme: f64,
    stormcorr: f64,
    estormcor: f64,
    esp: f64,
    ibp: f64,
    spreadf: f64,
    drift: f64,
    aurora: f64,
}

/// IRI-2026 made ready for one time.
pub struct Model {
    peaks: crate::ionoconfig::peaks::Peaks,
    s: Settings,
    year: i32,
    month: usize,
    iday: u32,
    daynr: i32,
    idayy: i32,
    nrdaym: i32,
    hourut: f64,
    zmonth: f64,
    rssn: f64,
    gind: f64,
    cov: f64,
    covsat: f64,
    f107d: f64,
    f10781: f64,
    f107_365_file: f64,
    pf107: f64,
    field: Field,
    dipole: Dipole,
    mlt: MltFrame,
    /// Time-reduced foF2 and M(3000)F2 map coefficients, day-blended.
    fof2_coef: Vec<f64>,
    m3000_coef: Vec<f64>,
    shubin: Option<Shubin>,
    amtb: Option<ShModel>,
    abt_b0: Option<ShModel>,
    abt_b1: Option<ShModel>,
    storm: StormTables,
    indap: [i32; 13],
    esprob: Option<Esprob>,
    spreadf: Option<SpreadF>,
    ibp: Option<Ibp>,
    drift: Option<Drift>,
    kp_fallback: f64,
    /// cos of the sunrise/sunset zenith angle at each TEC height.
    tec_grid: Vec<f64>,
    /// AP01 of `tops_cor2` at each TEC height (IRI-cor2 only).
    tec_ap: Vec<[f64; 12]>,
    notes: Vec<String>,
}

/// `MODA(0, ...)`: (day of year, days in the month), IRI's leap rule.
fn moda(year: i32, month: usize, day: i32) -> (i32, i32) {
    let mut mm = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if year % 4 == 0 {
        mm[1] = 29;
    }
    (mm[..month - 1].iter().sum::<i32>() + day, mm[month - 1])
}

impl Model {
    pub fn new(s: &Settings, d: &Drivers, _env: &Env) -> Self {
        let year = d.time.year();
        let month = d.time.month() as usize;
        let iday = d.time.day();
        let ut = d.time.hour() as f64 + d.time.minute() as f64 / 60.0 + d.time.second() as f64 / 3600.0;
        let file = Indices::from_drivers(d);
        let mut model = Self::build(s, year, month, iday, ut, &file);
        model.peaks = d.peaks.clone();
        model
    }

    /// The model for a date, UT and the values that IRI would read from
    /// its index files.
    fn build(s: &Settings, year: i32, month: usize, iday: u32, hourut: f64, file: &Indices) -> Self {
        let mut notes = Vec::new();
        let jf = |n: usize| s.jf(n);
        let idayy = if year % 4 == 0 { 366 } else { 365 };
        let (daynr, nrdaym) = moda(year, month, iday as i32);
        let ryear = year as f64 + (daynr as f64 - 1.0) / idayy as f64;
        let zmonth = month as f64 + (iday as f64 - 1.0) / nrdaym as f64;

        // Indices (IRI_SUB lines "rz12, IG12, F10.7D, PF10.7").
        let rzin = !jf(17);
        let igin = !jf(27);
        let f107in = !jf(25);
        let f107_81in = !jf(32);
        let midm = if month == 2 { 14 } else { 15 };
        let (ttt, nmonth);
        let (mut rzar, mut arig);
        if rzin || igin {
            let (idd1, _) = moda(year, month, midm);
            let (imm2, idd2) = if month == 12 { (1, if year % 4 == 0 { 381 } else { 380 }) } else { (month + 1, moda(year, month + 1, midm).0) };
            ttt = (daynr - idd1) as f64 / (idd2 - idd1) as f64;
            nmonth = imm2;
            rzar = [file.rz[0]; 3];
            arig = [file.ig[0]; 3];
        } else {
            // tcon with the file values.
            let (idd1, _) = moda(year, month, midm);
            if (iday as i32) < midm {
                let imm2 = if month == 1 { 12 } else { month - 1 };
                let idd2 = if month == 1 { -16 } else { moda(year, imm2, if imm2 == 2 { 14 } else { 15 }).0 };
                ttt = (daynr - idd2) as f64 / (idd1 - idd2) as f64;
                nmonth = imm2;
            } else {
                let imm2 = if month == 12 { 1 } else { month + 1 };
                let idd2 = if month == 12 { if year % 4 == 0 { 381 } else { 380 } } else { moda(year, imm2, if imm2 == 2 { 14 } else { 15 }).0 };
                ttt = (daynr - idd1) as f64 / (idd2 - idd1) as f64;
                nmonth = imm2;
            }
            rzar = file.rz;
            arig = file.ig;
            if (iday as i32) < midm {
                rzar[2] = rzar[1] + (rzar[0] - rzar[1]) * ttt;
                arig[2] = arig[1] + (arig[0] - arig[1]) * ttt;
            } else {
                rzar[2] = rzar[0] + (rzar[1] - rzar[0]) * ttt;
                arig[2] = arig[0] + (arig[1] - arig[0]) * ttt;
            }
        }
        if rzin {
            let r = s.rz12_user;
            rzar = [r; 3];
            let zi = if igin { s.ig12_user } else { (-0.0031 * r + 1.5332) * r - 11.5634 };
            arig = [zi; 3];
        }
        if igin {
            let zi = s.ig12_user;
            arig = [zi; 3];
            let r = if rzin {
                s.rz12_user
            } else {
                // IRI-2026 reads an unset variable here; this is the
                // intended inverse of the IG12(R12) relation.
                247.29 - 17.96 * (178.0066 - zi.min(178.0066)).sqrt()
            };
            rzar = [r; 3];
        }
        let rssn = rzar[2];
        let gind = arig[2];
        let mut cov = 63.75 + rssn * (0.728 + rssn * 0.00089);
        let (mut f107d, mut f10781, mut f107365) = (cov, cov, cov);
        if (!f107in || !f107_81in) && file.f107d > -11.1 {
            f107d = file.f107d;
            f10781 = file.f107_81;
            f107365 = file.f107_365;
        }
        if f107in {
            f107d = s.f107d_user;
            if !f107_81in {
                f10781 = s.f107d_user;
                f107365 = s.f107d_user;
            }
        }
        if f107_81in {
            f10781 = s.f107_81_user;
            f107365 = s.f107_81_user;
            if !f107in {
                f107d = s.f107_81_user;
            }
        }
        let pf107 = (f107d + f10781) / 2.0;
        if jf(41) {
            cov = f107365;
        }
        let covsat = cov.min(188.0);

        let field = Field::new(ryear);
        let dipole = Dipole::new(year);
        let mlt = MltFrame::new(&field, year, daynr, hourut);

        // foF2 and M(3000)F2 maps: month and NMONTH, blended in activity,
        // reduced to this UT and combined with the day weights.
        let ursif2 = !jf(5);
        let (c1, m1, u1) = ccir_month(month);
        let (c2, m2, u2) = ccir_month(nmonth);
        let f2a = if ursif2 { u1 } else { c1 };
        let f2b = if ursif2 { u2 } else { c2 };
        let ff0 = peaks::blend(&f2a, NF2 / 2, arig[0]);
        let ff0n = peaks::blend(&f2b, NF2 / 2, arig[1]);
        let xm0 = peaks::blend(&m1, NM3 / 2, rzar[0]);
        let xm0n = peaks::blend(&m2, NM3 / 2, rzar[1]);
        let (w0, wn) = if (iday as i32) < midm { (ttt, 1.0 - ttt) } else { (1.0 - ttt, ttt) };
        let comb = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| w0 * x + wn * y).collect::<Vec<_>>();
        let fof2_coef = comb(&peaks::gamma1_time(&ff0, 6, 76, hourut), &peaks::gamma1_time(&ff0n, 6, 76, hourut));
        let m3000_coef = comb(&peaks::gamma1_time(&xm0, 4, 49, hourut), &peaks::gamma1_time(&xm0n, 4, 49, hourut));

        let hmf2_model = jf(9) && !jf(39);
        let shubin = (hmf2_model && !jf(40)).then(|| Shubin::new(iday, month as u32, hourut, f10781));
        let amtb = (hmf2_model && jf(40)).then(|| ShModel::new(data::Sec::Amtb, zmonth, rssn));
        let abt = !jf(4) && jf(31);
        let abt_b0 = abt.then(|| ShModel::new(data::Sec::AbtB0, zmonth, rssn));
        let abt_b1 = abt.then(|| ShModel::new(data::Sec::AbtB1, zmonth, rssn));

        // 3-hourly ap: the last 13 values, the last one for the current UT.
        let mut indap = [-1i32; 13];
        let n = file.ap.len().min(13);
        for k in 0..n {
            indap[13 - n + k] = file.ap[file.ap.len() - n + k].round() as i32;
        }
        if n < 13 {
            indap[0] = -5;
        }

        let esprob = (s.iesn() < 3).then(Esprob::new);
        let spreadf = jf(28).then(SpreadF::new);
        let ibp = jf(38).then(Ibp::new);
        let drift = jf(21).then(|| Drift::new(f107d, daynr));

        let tec_ap = if s.tec && s.itopn() == 3 { tec_heights(s.tec_min, s.tec_max).iter().map(|&h| profile::tops_cor2_ap(h)).collect() } else { Vec::new() };
        let tec_grid = if s.tec { tec_heights(s.tec_min, s.tec_max).iter().map(|&h| ((90.83 + 0.0347 * (h * 1000.0).sqrt()) * igrf::UMR).cos()).collect() } else { Vec::new() };

        if !jf(11) {
            notes.push("the LAY profile is not ported, the standard profile is used".into());
        }
        if !jf(24) {
            notes.push("FT-2001 D region not ported: densities below 140 km are IRI-1990's".into());
        }
        if !jf(18) {
            notes.push("FIELDG is not ported, IGRF is used".into());
        }
        if !jf(14) && jf(11) {
            notes.push("a given hmF1 is used only by the LAY profile, so it has no effect".into());
        }
        if jf(2) || jf(3) {
            notes.push("electron and ion temperatures and ion composition are not ported (they need NRLMSIS)".into());
        }
        if jf(47) {
            notes.push("CGM coordinates are not ported".into());
        }
        if (jf(26) && jf(8)) || (jf(35) && jf(15)) {
            if file.ap.is_empty() {
                notes.push("no 3-hourly ap, so the storm models are off".into());
            } else if file.ap.len() < 13 && jf(26) && jf(8) {
                notes.push("fewer than 13 3-hourly ap values, so the foF2 storm model is off".into());
            }
        }

        Model {
            peaks: Default::default(),
            s: s.clone(),
            year,
            month,
            iday,
            daynr,
            idayy,
            nrdaym,
            hourut,
            zmonth,
            rssn,
            gind,
            cov,
            covsat,
            f107d,
            f10781,
            f107_365_file: file.f107_365,
            pf107,
            field,
            dipole,
            mlt,
            fof2_coef,
            m3000_coef,
            shubin,
            amtb,
            abt_b0,
            abt_b1,
            storm: StormTables::new(),
            indap,
            esprob,
            spreadf,
            ibp,
            drift,
            kp_fallback: file.kp,
            tec_grid,
            tec_ap,
            notes,
        }
    }

    fn jf(&self, n: usize) -> bool {
        self.s.jf(n)
    }

    /// IRI_SUB without the height loop: all parameters of one place.
    fn point(&self, pt: LatLon) -> Point {
        let mut local = self.s.clone();
        self.peaks.iri_at(&mut local, pt);
        let s = &local;
        let jf = |n: usize| s.jf(n);
        let lati = pt.lat;
        let longi = if pt.lon < 0.0 { pt.lon + 360.0 } else { pt.lon };
        let daynr = self.daynr;
        let ld = daynr as f64;
        let (mlat, mlong) = self.dipole.geo_to_mag(lati, longi);
        let (_dec, _dip, magbr, modip) = self.field.dip(lati, longi, 300.0);
        let iesn = s.iesn();
        let abslat = lati.abs();
        let absmdp = modip.abs();
        let absmbr = magbr.abs();
        let hourut = self.hourut;
        let mut hour = hourut + longi / 15.0;
        if hour > 24.0 {
            hour -= 24.0;
        }
        let xmlt = self.mlt.mlt(lati, longi);
        let mut season = ((daynr as f64 + 45.0) / 92.0) as i32;
        if season < 1 {
            season = 4;
        }
        let nseasn = season as usize;
        let mut seaday = daynr;
        if lati < 0.0 {
            season -= 2;
            if season < 1 {
                season += 4;
            }
            seaday = (daynr as f64 + self.idayy as f64 / 2.0) as i32;
            if seaday > self.idayy {
                seaday -= self.idayy;
            }
        }
        let season = season as usize;

        let (_sundec, xhi1, sax80, sux80) = soco(ld, hour, lati, longi, 80.);
        let (_, xhi2, sax110, sux110) = soco(ld, hour, lati, longi, 110.);
        let (_, xhi3, sax200, sux200) = soco(ld, hour, lati, longi, 200.);
        let (_, _xhi4, sax300, sux300) = soco(ld, hour, lati, longi, 300.);
        let (_, xhinon, _, _) = soco(ld, 12.0, lati, longi, 110.);
        let (_, _, sax2, sux2) = soco(ld, 12.0, lati, longi, 200.);
        let night = |sax: f64, sux: f64| -> bool {
            if sax.abs() > 25.0 {
                return sax < 0.0;
            }
            if sax <= sux {
                hour > sux || hour < sax
            } else {
                hour > sux && hour < sax
            }
        };
        let dnight = night(sax80, sux80);
        let enight = night(sax110, sux110);
        let fnight = night(sax200, sux200);
        let hnea = if dnight { 80.0 } else { 65.0 };

        let dela = if absmdp >= 18. { 1.0 + (-(absmdp - 30.0) / 10.0).exp() } else { 4.32 };
        let dell = 1.0 + (-(abslat - 20.) / 10.).exp();
        let foein = !jf(15);
        let (foe, nme) = if foein {
            user_freq(s.foe_user)
        } else {
            let foe = peaks::foeedi(self.cov, xhi2, xhinon, abslat);
            (foe, 1.24e10 * foe * foe)
        };
        let hme = if !jf(16) { s.hme_user } else { 110.0 };

        // Sporadic E.
        let mut esp = f64::NAN;
        if let Some(es) = &self.esprob {
            let (fl, dipl, babs) = self.field.l_value(lati, longi, 110.0);
            let fl = fl.min(10.0);
            let invdip = peaks::invdpc_old(fl, self.field.dimo, babs, dipl);
            let kpsum = if self.indap[4..12].iter().all(|&a| a > -1) {
                self.indap[4..12].iter().map(|&a| peaks::ckp(a)).sum()
            } else {
                8.0 * self.kp_fallback
            };
            let xmlloo = if mlong == 360.0 { 0.0 } else { mlong };
            esp = es.prob(iesn > 0, iesn > 1, invdip, xmlloo, xmlt, daynr, self.f107_365_file, kpsum);
        }
        // Bubbles.
        let mut ibp = f64::NAN;
        if let Some(b) = &self.ibp {
            if abslat <= 45.0 && !(hour < 18.0 && hour > 6.0) {
                let xlongi = if longi > 180.0 { longi - 360.0 } else { longi };
                ibp = b.prob(self.month, daynr, hour, xlongi, self.f107d);
            }
        }

        // foF2, M(3000)F2.
        let fof2in = !jf(8);
        let hmf2in = !jf(9);
        let yfof2 = peaks::gamma1_space(&self.fof2_coef, &peaks::QF, modip, lati, longi);
        let xm3_ccir = peaks::gamma1_space(&self.m3000_coef, &peaks::QM, modip, lati, longi);
        let mut xm3000 = xm3_ccir;
        let (fof2, nmf2) = if fof2in { user_freq(s.fof2_user) } else { (yfof2, 1.24e10 * yfof2 * yfof2) };
        let mut fof2s = fof2;
        let mut foes = foe;
        let mut nmf2s = nmf2;
        let mut nmes = nme;
        let mut stormcorr = f64::NAN;
        let mut estormcor = f64::NAN;
        let index_3h_ap = self.indap[12];
        let xkp = if index_3h_ap > -1 { peaks::ckp(index_3h_ap) } else { self.kp_fallback };
        if jf(26) && jf(8) && self.indap[0] > -1 {
            let kut = hourut as i32;
            stormcorr = self.storm.storm(&self.indap, lati, longi, kut, daynr);
            fof2s = fof2 * stormcorr;
            nmf2s = 1.24e10 * fof2s * fof2s;
        }
        if jf(35) && jf(15) && index_3h_ap > -1 {
            let e = self.storm.storme_ap(daynr, mlat, index_3h_ap as f64);
            estormcor = e;
            if e > -2.0 {
                foes = foe * e;
            }
            nmes = 1.24e10 * foes * foes;
        }
        let aurora = if jf(33) {
            let zmlt = if !(0.0..=24.0).contains(&xmlt) { -1.0 } else { xmlt };
            self.storm.auroral_boundary(xkp, zmlt)
        } else {
            f64::NAN
        };

        // RLAT for AMTB-2013 and ABT-2009.
        let mut flon = longi + 15. * hourut;
        if flon > 360. {
            flon -= 360.;
        }
        let rlat = if (!jf(4) && jf(31)) || (!jf(39) && jf(40)) {
            let fm = |x: f64| self.field.dip(x, flon, 300.0).3;
            regfa1(-90.0, 90.0, fm(-90.0), fm(90.0), 0.001, modip, &fm).unwrap_or(lati)
        } else {
            lati
        };

        // hmF2.
        let hmf2 = if hmf2in {
            if s.hmf2_user < 50.0 {
                xm3000 = s.hmf2_user;
                let ratf = if !jf(36) { fof2s / foe } else { fof2 / foe };
                peaks::hmf2ed(magbr, self.rssn, ratf, xm3000)
            } else {
                xm3000 = f64::NAN;
                s.hmf2_user
            }
        } else if jf(39) {
            let ratf = if !jf(36) { fof2s / foe } else { fof2 / foe };
            peaks::hmf2ed(magbr, self.rssn, ratf, xm3000)
        } else if let Some(a) = &self.amtb {
            a.eval(rlat, flon)
        } else if let Some(sh) = &self.shubin {
            sh.hmf2(modip, longi)
        } else {
            f64::NAN
        };

        let mut p = Profile { hmf2, nmf2: nmf2s, itopn: s.itopn(), ..Default::default() };
        // Topside parameters.
        if p.itopn == 2 {
            let fo2 = if jf(37) { fof2 } else { fof2s };
            let dndhmx = (-3.467 + 1.714 * fo2.ln() + 2.02 * xm3_ccir.ln()).exp() * 0.01;
            let b2bot = 0.04774 * fo2 * fo2 / dndhmx;
            let mut b2k = 3.22 - 0.0538 * fo2 - 0.00664 * hmf2 + 0.113 * hmf2 / b2bot + 0.00257 * self.rssn;
            let ee = (2.0 * (b2k - 1.0)).exp();
            b2k = (b2k * ee + 1.0) / (ee + 1.0);
            p.b2top = b2k * b2bot;
        } else {
            let cos2 = (mlat * igrf::UMR).cos().powi(2);
            let flu = if jf(7) { (self.covsat - 40.0) / 30.0 } else { (self.cov - 40.0) / 30.0 };
            let fo1 = if jf(37) { fof2 } else { fof2s };
            let ex = (-mlat / 15.).exp();
            let ex1 = ex + 1.;
            let epin = 4. * ex / (ex1 * ex1);
            let eta1 = -0.02 * epin;
            let eta = 0.058798 + eta1 - flu * (0.014065 - 0.0069724 * cos2) + fo1 * (0.0024287 + 0.0042810 * cos2 - 0.0001528 * fo1);
            let zeta = 0.078922 - 0.0046702 * cos2 - flu * (0.019132 - 0.0076545 * cos2) + fo1 * (0.0032513 + 0.0060290 * cos2 - 0.00020872 * fo1);
            let beta = -128.03 + 20.253 * cos2 - flu * (8.0755 + 0.65896 * cos2) + fo1 * (0.44041 + 0.71458 * cos2 - 0.042966 * fo1);
            let z = (94.5 / beta).exp();
            let z1 = z + 1.;
            let z2 = z / (beta * z1 * z1);
            let delta = (eta / z1 - zeta / 2.0) / (eta * z2 + zeta / 400.0);
            p.set_topside(beta, eta, zeta, delta);
        }

        // IRI-cor and IRI-cor2 parameters with the plasmasphere.
        let (mut hcor1, mut hcor2, mut shc) = (f64::NAN, f64::NAN, f64::NAN);
        let mut pah = [0.0; 6];
        let mut palogne = [0.0; 6];
        if p.itopn == 1 || p.itopn == 3 {
            let zmp111 = profile::epla(modip, 10.0, 0.0);
            let zmp222 = profile::epla(modip, 19.0, 0.0);
            let r2n = -0.84 - 1.60 * zmp111;
            let r2d = -0.84 - 0.64 * zmp111;
            let x1n = 230. - 700. * zmp222;
            let x1d = 550. - 1900. * zmp222;
            let r2 = hpol(hour, r2d, r2n, sax300, sux300, 1., 1.);
            let x1 = hpol(hour, x1d, x1n, sax300, sux300, 1., 1.);
            hcor1 = hmf2 + x1;
            hcor2 = (hcor1 + hmf2) / 2.0;
            shc = (hcor2 - hmf2) / 2f64.ln();
            let era = 6371.2;
            let ppmlat = mlat.clamp(-60.0, 60.0);
            let cosmag2 = (ppmlat * igrf::UMR).cos().powi(2);
            let mut hpla = [5000., 10000., 20000., 30000.];
            let mut xlpl = [0.0; 4];
            if jf(50) {
                for i in 0..4 {
                    xlpl[i] = (1.0 + hpla[i] / era) / cosmag2;
                }
            } else {
                xlpl[1] = 5.0;
                xlpl[2] = 5.1;
                hpla[1] = era * (xlpl[1] * cosmag2 - 1.0);
                hpla[2] = era * (xlpl[2] * cosmag2 - 1.0);
                hpla[0] = (hpla[1] + hmf2 + 1500.0) / 2.0;
                hpla[3] = 2. * hpla[1] - hpla[0];
                xlpl[0] = (1.0 + hpla[0] / era) / cosmag2;
                xlpl[3] = (1.0 + hpla[3] / era) / cosmag2;
            }
            let mut xnpla = [0.0; 4];
            for i in 0..4 {
                xnpla[i] = if jf(49) { ohzden(xlpl[i], ppmlat) } else { harden(xlpl[i], xmlt, ppmlat) };
            }
            if !jf(50) {
                xnpla[2] = xnpla[1] / 10.0;
                xnpla[3] = caadenet(xlpl[3], xmlt);
            }
            pah[0] = hcor1;
            pah[1] = hmf2 + 1500.0;
            palogne[0] = 0.0;
            palogne[1] = r2 * 10f64.ln();
            for i in 0..4 {
                pah[i + 2] = hpla[i];
                palogne[i + 2] = (xnpla[i] / nmf2s).ln();
            }
            for i in 0..4 {
                let (_, _, sap, sup) = soco(ld, hour, lati, longi, hpla[i]);
                let tcor2 = tcor2cal(hpla[i], hour, modip, self.pf107, sap, sup);
                // XE_1 at hpla(i) > hmF2 is the topside with tcor1 = 0.
                let znep = (p.xe1(hpla[i], 0.0, tcor2) / nmf2s).ln();
                palogne[i + 2] -= znep;
            }
        }

        // B0, B1.
        let (mut b0, mut b1);
        if jf(4) {
            b0 = peaks::b0_98(hour, sax200, sux200, nseasn, self.rssn, longi, modip);
            b1 = hpol(hour, 1.9, 2.6, sax200, sux200, 1., 1.);
        } else if jf(31) {
            b0 = self.abt_b0.as_ref().map_or(f64::NAN, |m| m.eval(rlat, flon));
            b1 = self.abt_b1.as_ref().map_or(f64::NAN, |m| m.eval(lati, flon));
        } else {
            let (_seax, grat) = peaks::rogul(seaday, xhi3);
            b1 = hpol(hour, 1.9, 2.6, sax200, sux200, 1., 1.);
            let bcoef = b1 * (b1 * (0.0046 * b1 - 0.0548) + 0.2546) + 0.3606;
            b0 = hmf2 * (1.0 - grat) / bcoef;
        }
        if !jf(43) {
            b0 = s.b0_user;
        }
        if !jf(44) && !jf(43) {
            b1 = s.b1_user;
        }
        b1 = b1.clamp(1.2, 6.0);
        p.b0 = b0;
        p.b1 = b1;

        // F1 layer.
        let (mut nmf1, mut f1pb) = (f64::NAN, f64::NAN);
        let mut f1reg = false;
        let mut c1 = 0.0;
        if s.has_f1() {
            c1 = peaks::f1_c1(absmdp, hour, sax2, sux2);
            if !jf(13) {
                nmf1 = user_freq(s.fof1_user).1;
                f1reg = true;
                f1pb = 1.0;
            } else {
                let fof1 = peaks::fof1ed(absmbr, self.rssn, xhi3);
                nmf1 = 1.24e10 * fof1 * fof1;
                f1pb = if jf(19) {
                    let (w, l) = peaks::f1_prob(xhi3, mlat, self.rssn);
                    if !jf(20) {
                        l
                    } else {
                        w
                    }
                } else if !fnight && fof1 > 0.0 {
                    1.0
                } else {
                    0.0
                };
                f1reg = f1pb >= 0.5;
            }
        }
        p.c1 = c1;
        p.f1reg = f1reg;

        // E valley.
        let xdel = [5., 5., 5., 10.][season - 1] / dela;
        let dndhbr = [0.016, 0.01, 0.016, 0.016][season - 1] / dela;
        let hdeep = hpol(hour, 10.5 / dela, 28., sax110, sux110, 1., 1.);
        let mut width = hpol(hour, 17.8 / dela, 45. + 22. / dela, sax110, sux110, 1., 1.);
        let mut depth = hpol(hour, xdel, 81., sax110, sux110, 1., 1.);
        let dlndh = hpol(hour, dndhbr, 0.06, sax110, sux110, 1., 1.);
        if depth >= 1.0 {
            if enight {
                depth = -depth;
            }
            let (e, d) = tal(hdeep, depth, width, dlndh);
            depth = d;
            match e {
                Some(e) => p.e = e,
                None => width = 0.0,
            }
        } else {
            width = 0.0;
        }
        p.enight = enight;
        p.hme = hme;
        p.nme = nmes;
        p.hef = hme + width;
        let _vner = (1. - depth.abs() / 100.) * nmes;

        // D region and the region below E.
        let nmd = peaks::xmded(xhi1, self.rssn, 4.0e8);
        let hmd = hpol(hour, 81.0, 88.0, sax80, sux80, 1., 1.);
        let f = [
            hpol(hour, 0.02 + 0.03 / dell, 0.05, sax80, sux80, 1., 1.),
            hpol(hour, 4.6, 4.5, sax80, sux80, 1., 1.),
            hpol(hour, -11.5, -4.0, sax80, sux80, 1., 1.),
        ];
        let fp1 = f[0];
        let fp2 = -fp1 * fp1 / 2.0;
        let fp30 = (-f[1] * fp2 - fp1 + 1.0 / f[1]) / (f[1] * f[1]);
        let fp3u = (-f[2] * fp2 - fp1 - 1.0 / f[2]) / (f[2] * f[2]);
        let hdx = hmd + f[1];
        let x = hdx - hmd;
        let xdx = nmd * (x * (fp1 + x * (fp2 + x * fp30))).exp();
        let dxdx = xdx * (fp1 + x * (2.0 * fp2 + x * 3.0 * fp30));
        let x = hme - hdx;
        let mut xkk = -dxdx * x / (xdx * (xdx / nmes).ln());
        let d1 = if xkk > 5.0 {
            xkk = 5.0;
            -(xdx / nmes).ln() / x.powf(xkk)
        } else {
            dxdx / (xdx * xkk * x.powf(xkk - 1.0))
        };
        p.nmd = nmd;
        p.hmd = hmd;
        p.hdx = hdx;
        p.hdl = hmd + f[2];
        p.fp1 = fp1;
        p.fp2 = fp2;
        p.fp30 = fp30;
        p.fp3u = fp3u;
        p.xkk = xkk;
        p.d1 = d1;

        // hmF1.
        let mut hmf1 = 0.0;
        if f1reg {
            let bnme = 1.2 * nmes;
            let bnmf2 = 0.8 * nmf2;
            let mut ok = !(nmf1 < bnme || nmf1 > bnmf2);
            if ok {
                let xxe1 = p.xe2(p.hef);
                if nmf1 < xxe1 {
                    ok = false;
                } else {
                    let pp = p.clone();
                    match regfa1(p.hef, hmf2, xxe1, nmf2s, 0.001, nmf1, &|h| pp.xe2(h)) {
                        Some(h) => hmf1 = h,
                        None => ok = false,
                    }
                }
            }
            if !ok {
                hmf1 = 0.0;
                f1reg = false;
                p.c1 = 0.0;
                p.f1reg = false;
            }
        }
        p.hmf1 = hmf1;

        // HST: where the F1/bottomside function reaches NmE.
        let (mut hf1, mut xf1) = if f1reg { (hmf1, nmf1) } else {
            let h = 2. * (hmf2 + p.hef) / 3.;
            (h, p.xe2(h))
        };
        let mut hf2 = 100.0;
        let mut linear = false;
        let mut xf2 = p.xe3(hf2);
        while xf2 > nmes {
            hf2 -= 10.0;
            if hf2 < hnea {
                linear = true;
                break;
            }
            xf2 = p.xe3(hf2);
        }
        if !linear {
            while xf1 < nmes {
                hf1 += 10.0;
                if hf1 > hmf2 - 10. {
                    linear = true;
                    break;
                }
                xf1 = p.xe2(hf1);
            }
        }
        if !linear {
            let pp = p.clone();
            match regfa1(hf1, hf2, xf1, xf2, 0.001, nmes, &|h| pp.xe3(h)) {
                Some(hst) => {
                    p.hst = hst;
                    p.hz = (hst + hf1) / 2.0;
                }
                None => linear = true,
            }
        }
        if linear {
            p.hz = (p.hef + hf1) / 2.;
            let xnehz = p.xe3(p.hz);
            p.t = (xnehz - nmes) / (p.hz - p.hef);
            p.hst = -333.;
        }
        if p.hmf1 <= 0.0 {
            p.hmf1 = p.hz;
        }

        // Drift and spread F.
        let mut drift = f64::NAN;
        if let Some(d) = &self.drift {
            if magbr.abs() < 25.0 {
                drift = d.drift(hour, longi);
            }
        }
        let mut spreadf = f64::NAN;
        if let Some(sf) = &self.spreadf {
            if !(hour > 7.25 && hour < 17.75) && abslat <= 25.0 {
                let mut spfhour = hour;
                let mut daynr1 = daynr;
                let mut month1 = self.month;
                if hour < 12.0 {
                    spfhour = hour + 24.0;
                    daynr1 = daynr - 1;
                    if daynr1 < 1 {
                        month1 = self.month - 1;
                        if month1 < 1 {
                            month1 = 12;
                            daynr1 = self.idayy;
                        } else {
                            daynr1 = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month1 - 1];
                        }
                    }
                }
                let ispf = ((spfhour - 17.75) / 0.5) as i32 + 1;
                if ispf > 0 && ispf < 26 {
                    spreadf = sf.prob(daynr1, month1, self.f107d, lati, ispf as usize);
                }
            }
        }

        let fof1_out = if nmf1 > 0.0 { (nmf1 / 1.24e10).sqrt() } else { f64::NAN };
        Point {
            lat: lati,
            lon: longi,
            hour,
            modip,
            daynr_local: ld,
            hcor1,
            hcor2,
            shc,
            pah,
            palogne,
            hnea,
            fof2: fof2s,
            nmf2: nmf2s,
            m3000: xm3000,
            fof1: fof1_out,
            hmf1: if f1reg { hmf1 } else { f64::NAN },
            f1pb,
            foe: foes,
            nme: nmes,
            stormcorr,
            estormcor,
            esp,
            ibp,
            spreadf,
            drift,
            aurora,
            p,
        }
    }

    /// The topside corrections (tcor1, tcor2) at a height.
    fn tcor(&self, q: &Point, h: f64) -> (f64, f64) {
        let it = q.p.itopn;
        if it != 1 && it != 3 {
            return (0.0, 0.0);
        }
        let tcor1 = if h >= q.hcor1 { booker(h, &q.pah, &q.palogne, &[100., 150., 10., 10.]) } else { 0.0 };
        let mut tcor2 = 0.0;
        if it == 3 && h > q.p.hmf2 {
            let (_, _, sap, sup) = soco(q.daynr_local, q.hour, q.lat, q.lon, h);
            tcor2 = tcor2cal(h, q.hour, q.modip, self.pf107, sap, sup);
            if h < q.hcor2 {
                tcor2 *= ((h - q.p.hmf2) / q.shc).exp() - 1.0;
            }
        }
        (tcor1, tcor2)
    }

    /// Electron density at a height as IRI_SUB's height loop gives it.
    fn ne(&self, q: &Point, h: f64) -> f64 {
        if h < q.hnea || h > 30000.0 {
            return f64::NAN;
        }
        let (t1, t2) = self.tcor(q, h);
        let mut e = q.p.xe(h, t1, t2);
        if h > q.p.hmf2 && e > q.nmf2 {
            e = q.nmf2;
        }
        e
    }

    /// Evaluate the location-dependent profile once for an entire vertical.
    pub(crate) fn density_profile(&self, point: LatLon, heights: &[f64]) -> Vec<f64> {
        let q = self.point(point);
        heights.iter().map(|&h| self.ne(&q, h)).collect()
    }

    /// `IRITEC` with 1 km steps: (total in m⁻², part above hmF2).
    fn tec(&self, q: &Point) -> (f64, f64) {
        let hs = tec_heights(self.s.tec_min, self.s.tec_max);
        let xnorm = q.nmf2 / 1000.0;
        let (mut tecb, mut tect) = (0.0, 0.0);
        // The sun's geometry at the point, for sunrise/sunset per height.
        let geo = SunGeo::new(q.daynr_local, q.hour, q.lat, q.lon);
        let cor = q.p.itopn == 1 || q.p.itopn == 3;
        let w = if q.p.itopn == 3 { profile::tops_cor2_weights(q.modip) } else { [0.0; 7] };
        let bb: Vec<f64> = (0..4).map(|i| profile::eptr(q.pah[i], [100., 150., 10., 10.][i], q.pah[i + 1])).collect();
        for (k, &h) in hs.iter().enumerate() {
            let ne = if h < q.hnea {
                -1.0
            } else {
                let mut t1 = 0.0;
                let mut t2 = 0.0;
                if cor {
                    if h >= q.hcor1 {
                        t1 = booker_bb(h, &q.pah, &q.palogne, &[100., 150., 10., 10.], &bb);
                    }
                    if q.p.itopn == 3 && h > q.p.hmf2 {
                        let (sap, sup) = geo.rise_set(self.tec_grid[k]);
                        let a = profile::tops_cor2_a01(&self.tec_ap[k], &w);
                        let tc2d = a[0][0] + a[0][1] * self.pf107;
                        let tc2n = a[1][0] + a[1][1] * self.pf107;
                        t2 = hpol(q.hour, tc2d, tc2n, sap, sup, 1., 1.);
                        if h < q.hcor2 {
                            t2 *= ((h - q.p.hmf2) / q.shc).exp() - 1.0;
                        }
                    }
                }
                let mut e = q.p.xe(h, t1, t2);
                if h > q.p.hmf2 && e > q.nmf2 {
                    e = q.nmf2;
                }
                e
            };
            let yyy = ne / xnorm;
            // IRITEC compares the point half a step above with hmF2.
            if h + 0.5 <= q.p.hmf2 {
                tecb += yyy;
            } else {
                tect += yyy;
            }
        }
        (tecb * q.nmf2 + tect * q.nmf2, tect * q.nmf2)
    }
}

/// `BOOKER` with the height-independent terms given.
fn booker_bb(h: f64, ah: &[f64; 6], av: &[f64; 6], d: &[f64; 4], bb: &[f64]) -> f64 {
    let mut st_prev = (av[1] - av[0]) / (ah[1] - ah[0]);
    let mut sum = av[0] + st_prev * (h - ah[0]);
    for i in 0..4 {
        let aa = profile::eptr(h, d[i], ah[i + 1]);
        let st = (av[i + 2] - av[i + 1]) / (ah[i + 2] - ah[i + 1]);
        sum += (st - st_prev) * (aa - bb[i]) * d[i];
        st_prev = st;
    }
    sum
}

/// The heights of `IRITEC` with 1 km steps: hbeg+0.5, hbeg+1.5, ...
fn tec_heights(hbeg: f64, hend: f64) -> Vec<f64> {
    let hstep = 1.0;
    let iisect = (((hend - hbeg) / hstep) / 1000.0) as i64;
    let mut v = Vec::new();
    for j in 0..iisect.max(0) {
        let abeg = hbeg + j as f64 * 1000.0 + 0.5;
        for jj in 0..1000 {
            v.push(abeg + jj as f64);
        }
    }
    let hlastbeg = hbeg + iisect.max(0) as f64 * 1000.0;
    let ilast = ((hend - hlastbeg) / hstep) as i64;
    for jj in 0..ilast.max(0) {
        v.push(hlastbeg + 0.5 + jj as f64);
    }
    v
}

/// The sun's position terms of `SOCO` for a place and time, from which
/// sunrise and sunset at any height follow.
struct SunGeo {
    a: f64,
    b: f64,
    et: f64,
    lat: f64,
    ld: f64,
}

impl SunGeo {
    fn new(ld: f64, t: f64, flat: f64, elon: f64) -> Self {
        let dtr = igrf::UMR;
        let (p1, p2, p3, p4, p6) = (0.017203534, 0.034407068, 0.051610602, 0.068814136, 0.103221204);
        let wlon = 360. - elon;
        let td = ld + (t + wlon / 15.) / 24.;
        let te = td + 0.9369;
        let dcl = 23.256 * (p1 * (te - 82.242)).sin() + 0.381 * (p2 * (te - 44.855)).sin() + 0.167 * (p3 * (te - 23.355)).sin()
            - 0.013 * (p4 * (te + 11.97)).sin()
            + 0.011 * (p6 * (te - 10.41)).sin()
            + 0.339137;
        let dc = dcl * dtr;
        let tf = te - 0.5;
        let eqt = -7.38 * (p1 * (tf - 4.)).sin() - 9.87 * (p2 * (tf + 9.)).sin() + 0.27 * (p3 * (tf - 53.)).sin()
            - 0.2 * (p4 * (tf - 17.)).cos();
        let et = eqt * dtr / 4.;
        let fa = flat * dtr;
        SunGeo { a: fa.sin() * dc.sin(), b: fa.cos() * dc.cos(), et, lat: flat, ld }
    }

    fn rise_set(&self, ch: f64) -> (f64, f64) {
        profile::sun_times_ch(self.a, self.b, self.et, self.lat, self.ld, ch)
    }
}

/// The values IRI reads from `ig_rz.dat` and `apf107.dat`.
#[derive(Clone, Debug)]
struct Indices {
    /// R12 and IG12 of the month and of the other month used for the day
    /// interpolation (`tcon`); the third value is not used.
    rz: [f64; 3],
    ig: [f64; 3],
    f107d: f64,
    f107_81: f64,
    f107_365: f64,
    /// 3-hourly ap, oldest first, the last for the current UT.
    ap: Vec<f64>,
    /// Kp when the ap values are missing.
    kp: f64,
}

impl Indices {
    fn from_drivers(d: &Drivers) -> Self {
        Indices {
            rz: [d.r12; 3],
            ig: [d.ig12; 3],
            f107d: d.f107,
            f107_81: d.f107_81,
            f107_365: d.f107_365,
            ap: d.ap_3h.clone(),
            kp: d.kp,
        }
    }
}

/// foF2-style user input: a frequency in MHz below 100, a density in m⁻³
/// from 100 up. Returns (frequency, density).
fn user_freq(v: f64) -> (f64, f64) {
    if v < 100.0 {
        (v, 1.24e10 * v * v)
    } else {
        ((v / 1.24e10).sqrt(), v)
    }
}

/// `TCOR2CAL`.
fn tcor2cal(h: f64, hour: f64, xmodip: f64, pf107: f64, srh: f64, ssh: f64) -> f64 {
    let a = profile::tops_cor2_a01(&profile::tops_cor2_ap(h), &profile::tops_cor2_weights(xmodip));
    let tc2d = a[0][0] + a[0][1] * pf107;
    let tc2n = a[1][0] + a[1][1] * pf107;
    hpol(hour, tc2d, tc2n, srh, ssh, 1., 1.)
}

/// `OHZDEN`, Ozhogin-2012 plasmasphere.
fn ohzden(xl: f64, xmlat: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let y1 = (4.4693 - 0.4903 * xl).clamp(-38.0, 38.0);
    let xneq = 10f64.powf(y1);
    let xinv = (1.0 / xl).sqrt().acos() / igrf::UMR;
    let y2 = 1.01 * xmlat / xinv;
    let y3 = (pi * y2 / 2.0).cos();
    1.0e6 * xneq * y3.powf(-0.75)
}

/// `HARDEN`, Hartley-2023 plasmasphere.
fn harden(xl: f64, xmlt: f64, xmlat: f64) -> f64 {
    let pi = std::f64::consts::PI;
    let y1 = 4.4693 - 0.4903 * xl;
    let y1a = 4.03 - (xl - 1.24) * (2.05 - 3.76 * (xl - 1.24));
    let expo = if xl > 1.45 { y1 } else { y1a }.clamp(-38.0, 38.0);
    let xneq = 10f64.powf(expo);
    let xinv = (1.0 / xl).sqrt().acos() / igrf::UMR;
    let y2 = 1.03 * xmlat / xinv;
    let y4 = (pi * y2 / 2.0).cos().powf(-0.44);
    let tr2 = (pi / 12.0 * (xmlt - 8.0)).sin();
    let tr3 = 0.15 + 0.6 * (-0.5 * ((xl - 1.0) / 0.2).powi(2)).exp();
    1.0e6 * xneq * y4 * (1.0 + tr3 * tr2)
}

/// `CAADENET`, Carpenter & Anderson extended trough.
fn caadenet(xl: f64, xmlt: f64) -> f64 {
    let mut y1 = 5800. + 300. * xmlt;
    if (6.0..=15.0).contains(&xmlt) {
        y1 = -800. + 1400. * xmlt;
    }
    let y2 = y1 / xl.powf(4.5);
    let y3 = 1.0 - (-(xl - 2.0) / 10.0).exp();
    (y2 + y3) * 1.0e6
}

fn f32n(x: f64) -> f32 {
    if x.is_finite() {
        x as f32
    } else {
        f32::NAN
    }
}

impl super::Model for Model {
    fn eval(&self, pt: LatLon) -> Vec<f32> {
        let keys = outputs(&self.s);
        if keys.is_empty() {
            return Vec::new();
        }
        let q = self.point(pt);
        let mut tec = None;
        keys.iter()
            .map(|o| {
                let v = match o.key {
                    "fof2" => q.fof2,
                    "nmf2" => q.nmf2 / 1e11,
                    "hmf2" => q.p.hmf2,
                    "m3000" => q.m3000,
                    "fof1" => q.fof1,
                    "hmf1" => q.hmf1,
                    "f1prob" => q.f1pb,
                    "foe" => q.foe,
                    "hme" => q.p.hme,
                    "nme" => q.nme / 1e11,
                    "b0" => q.p.b0,
                    "b1" => q.p.b1,
                    "ne80" => self.ne(&q, 80.0) / 1e9,
                    "ne300" => self.ne(&q, 300.0) / 1e11,
                    "fof2_storm" => q.stormcorr,
                    "foe_storm" => q.estormcor,
                    "spread_f" => q.spreadf,
                    "es_prob" => q.esp,
                    "bubble" => q.ibp,
                    "drift" => q.drift,
                    "aurora" => q.aurora,
                    "tec" | "tec_top" => {
                        let (t, top) = *tec.get_or_insert_with(|| self.tec(&q));
                        if o.key == "tec" {
                            t / 1e16
                        } else {
                            top / t * 100.0
                        }
                    }
                    _ => f64::NAN,
                };
                f32n(v)
            })
            .collect()
    }

    fn density(&self, pt: LatLon, h_km: f64) -> f64 {
        if !self.jf(1) {
            return f64::NAN;
        }
        let q = self.point(pt);
        self.ne(&q, h_km)
    }

    fn bands(&self, pt: LatLon) -> super::Bands {
        use super::{plasma_mhz, Band};
        if !self.jf(1) {
            return [None; 4];
        }
        let q = self.point(pt);
        let p = &q.p;
        let d = Band::new(p.hmd, p.hdl, p.hdx, plasma_mhz(p.nmd));
        let e = Band::new(p.hme, p.hdx.min(p.hme), p.hef.max(p.hme), q.foe);
        let f1 = if p.f1reg && self.s.has_f1() {
            Band::new(q.hmf1, p.hz.min(q.hmf1), q.hmf1, q.fof1)
        } else {
            None
        };
        // The topside height where the density is down to 0.24 NmF2,
        // the level B0 marks below the peak.
        let level = 0.24 * q.nmf2;
        let mut top = f64::NAN;
        let mut prev = (p.hmf2, q.nmf2);
        let mut h = p.hmf2;
        while h < p.hmf2 + 1500.0 {
            h += 5.0;
            let n = self.ne(&q, h);
            if !n.is_finite() {
                break;
            }
            if n <= level {
                let t = (prev.1 - level) / (prev.1 - n).max(1e-30);
                top = prev.0 + t * (h - prev.0);
                break;
            }
            prev = (h, n);
        }
        let f2 = Band::new(p.hmf2, p.hmf2 - p.b0, top, q.fof2);
        [d, e, f1, f2]
    }

    fn note(&self) -> String {
        let mut s = format!(
            "Run on R12 = {:.1}, IG12 = {:.1}, F10.7 = {:.1} (81-day {:.1}), {:04}-{:02}-{:02} {:.2} UT.",
            self.rssn, self.gind, self.f107d, self.f10781, self.year, self.month, self.iday, self.hourut
        );
        for n in &self.notes {
            s.push(' ');
            s.push_str(&format!("{}{}.", n[..1].to_uppercase(), &n[1..]));
        }
        let _ = (self.nrdaym, self.zmonth, self.covsat);
        s
    }
}

#[cfg(test)]
mod tests;
