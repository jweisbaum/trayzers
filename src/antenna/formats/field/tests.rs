use super::*;
fn rows(f: impl Fn(i32, i32) -> String) -> String {
    let mut text = String::new();
    for t in [0, 45, 90] {
        for p in [0, 90, 180, 270, 360] {
            text.push_str(&f(t, p));
            text.push('\n');
        }
    }
    text
}

#[test]
fn table_headers_angles_sweeps_and_seams() {
    for (header, sep) in [
        (
            "Freq [GHz],Theta [deg],Phi [deg],dB(RealizedGainTotal)",
            ",",
        ),
        ("Freq (GHz);Theta (deg);Phi (deg);Gain (dBi)", ";"),
        (
            "% freq (GHz)  theta (deg)   phi (deg)  emw.gaindBEfar (dBi)",
            " ",
        ),
        (
            "Freq[GHz] Theta [deg.]  Phi [deg.]   Abs(Gain   )[dBi]",
            " ",
        ),
    ] {
        let mut s = format!("{header}\n");
        for f in ["0.007", "0.014"] {
            s += &rows(|t, p| {
                [
                    f.into(),
                    t.to_string(),
                    p.to_string(),
                    if p == 270 { "10".into() } else { "0".into() },
                ]
                .join(sep)
            })
        }
        let answer = read("data.csv", "csv", s.as_bytes(), Options::default())
            .unwrap_or_else(|e| panic!("{header} · {e}"));
        assert_eq!(answer.len(), 2);
        assert_eq!(answer[0].pattern.freq_mhz, 7.);
        assert_eq!(answer[1].pattern.freq_mhz, 14.);
        assert!(!answer[1].polarized);
        assert!((answer[1].pattern.at(12, 315) - db(5.5)).abs() < 1e-5);
    }
}
#[test]
fn spherical_feko_fields_and_components() {
    let mut s="##File Type: Far Field\n#Frequency: 1.41E+07\n#Coordinate System: Spherical\n#Result Type: Gain\n#No. of Header Lines: 1\n# \"Theta\" \"Phi\" \"Re(Etheta)\" \"Im(Etheta)\" \"Re(Ephi)\" \"Im(Ephi)\" \"Gain(Theta)\" \"Gain(Phi)\" \"Gain(Total)\"\n".to_string();
    s += &rows(|t, p| format!("{t} {p} 1 2 3 4 -2 -1 1.539"));
    let r = read("test.ffe", "ffe", s.as_bytes(), Options::default())
        .unwrap()
        .remove(0);
    assert!(r.polarized);
    assert!((r.pattern.freq_mhz - 14.1).abs() < 1e-8);
    assert_eq!(r.pattern.vertical[0], -2.);
    assert_eq!(r.pattern.horizontal[0], -1.);
    assert_eq!(r.pattern.total[0], 1.539);
}

#[test]
fn cst_hfss_and_nec_sources() {
    let mut s="// CST Farfield Source File\n// Accepted Power\n1\n// Frequency\n1.42e7\n// >> Total #phi samples, total #theta samples\n5 3\n// >> Phi, Theta, Re(E_Theta), Im(E_Theta), Re(E_Phi), Im(E_Phi):\n".to_string();
    s += &rows(|t, p| format!("{p} {t} 3 4 0 0"));
    let r = read("dipole.ffs", "ffs", s.as_bytes(), Options::default())
        .unwrap()
        .remove(0);
    assert!((r.pattern.total[0] - db(25. * 2. * PI / crate::antenna::model::ETA0)).abs() < 1e-5);
    let mut ffd = "0 180 3\n-180 180 5\nFrequencies 1\nFrequency 14200000\n".to_string();
    for i in 0..15 {
        ffd += if i == 8 { "3 4 0 0\n" } else { "0 0 1 0\n" };
    }
    let f = read(
        "test.ffd",
        "ffd",
        ffd.as_bytes(),
        Options {
            accepted_w: Some(1.),
            ..Default::default()
        },
    )
    .unwrap()
    .remove(0);
    assert_eq!(f.pattern.peak(), (r.pattern.total[0], 0, 90));
    assert_eq!(f.pattern.el_min_deg, -90);
    let mut s="FREQUENCY= 1.42D+01 MHZ\n --- RADIATION PATTERNS ---\n THETA PHI VERTICAL HORIZONTAL TOTAL\n".to_string();
    s += &rows(|t, p| format!("{t} {p} 0 0 3.01 1 2 RIGHT"));
    let r = read("test.out", "out", s.as_bytes(), Options::default())
        .unwrap()
        .remove(0);
    assert_eq!(r.pattern.at(90, 0), 3.01);
}
#[test]
fn openems_legacy_and_complex_agree() {
    let data = |name| {
        std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/data/antennas")
                .join(name),
        )
        .unwrap()
    };
    let imported = |name| {
        read(name, "h5", &data(name), Options::default())
            .unwrap()
            .remove(0)
    };
    let p = imported("nf2ff.h5");
    let q = imported("nf2ff-legacy.h5");
    assert!(p.polarized);
    assert_eq!(p.pattern.peak(), (db(4.), 45, 180));
    assert_eq!(p.pattern, q.pattern);
}
#[test]
fn invalid_and_incomplete_grids_fail() {
    let h = "Elevation,Azimuth,Gain [dBi]\n";
    let s = h.to_owned() + &rows(|t, p| format!("{t},{p},0"));
    let read = |name, s: &str| read(name, "csv", s.as_bytes(), Options::default());
    assert!(read("test.csv", &s).is_err());
    let patterns = read("test_7.1MHz.csv", &s).unwrap();
    assert_eq!(patterns[0].pattern.freq_mhz, 7.1);
    for invalid in [
        s.replace("45,90,0\n", ""),
        s.replace("90,90,0", "90,90,NaN"),
        s.replace("0,360,0", "0,360,8"),
        h.to_owned() + "0,0,1\n",
    ] {
        assert!(read("test_7.1MHz.csv", &invalid).is_err());
    }
}

#[test]
fn cst_multiple_frequencies_with_one_power_value_per_line() {
    let mut s = "// #Frequencies\n2\n// Radiated/Accepted/Stimulated Power , Frequency\n1\n1\n1\n7000000\n\n2\n2\n2\n14000000\n".to_string();
    for _ in 0..2 {
        s += "// >> Total #phi samples, total #theta samples\n5 3\n// >> Phi, Theta, Re(E_Theta), Im(E_Theta), Re(E_Phi), Im(E_Phi):\n";
        s += &rows(|t, p| format!("{p} {t} 3 4 0 0"));
    }
    let patterns = read("sweep.ffs", "ffs", s.as_bytes(), Options::default()).unwrap();
    assert_eq!(patterns.len(), 2);
    let (first, last) = (&patterns[0].pattern, &patterns[1].pattern);
    assert_eq!((first.freq_mhz, last.freq_mhz), (7., 14.));
    assert!((first.total[0] - last.total[0] - db(2.)).abs() < 1e-5);
    assert!(read(
        "sweep.ffs",
        "ffs",
        s.trim_end().rsplit_once('\n').unwrap().0.as_bytes(),
        Options::default()
    )
    .is_err());
}
