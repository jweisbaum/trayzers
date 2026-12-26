//! Import wire projects as models for the internal solver. External far-field
//! results use a separate path so they never acquire fictional wires or feeds.

use super::model::AntennaModel;
use std::path::Path;

mod autoez;
mod expr;
pub mod eznec;
pub mod field;
pub mod mmana;
pub mod nec;
pub mod ve3ksm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Eznec,
    AutoEz,
    Mmana,
    Nec,
    Ve3ksm,
    /// Made inside the app (a standard antenna), not read from a file.
    Builtin,
}

impl Format {
    pub fn label(self) -> &'static str {
        match self {
            Format::Eznec => "EZNEC",
            Format::AutoEz => "AutoEZ",
            Format::Mmana => "MMANA-GAL",
            Format::Nec => "NEC wire deck",
            Format::Ve3ksm => "VE3KSM Antenna Studio",
            Format::Builtin => "built-in",
        }
    }

    fn from_extension(ext: &str) -> Option<Self> {
        match ext {
            "ez" => Some(Format::Eznec),
            "maa" => Some(Format::Mmana),
            "weq" => Some(Format::AutoEz),
            "nec" | "nec1" | "nec2" | "nec3" | "nec4" | "nec5" | "inp" | "in" | "deck" => {
                Some(Format::Nec)
            }
            "json" => Some(Format::Ve3ksm),
            _ => None,
        }
    }

    fn import(self, name: &str, data: &[u8]) -> Result<AntennaModel, String> {
        match self {
            Format::Eznec => eznec::import(name, data),
            Format::AutoEz => autoez::import(name, data),
            Format::Mmana => mmana::import(name, data),
            Format::Nec => nec::import(name, data),
            Format::Ve3ksm => ve3ksm::import(name, data),
            Format::Builtin => Err(format!("{name}: built-in antennas are not read from files")),
        }
    }
}

/// File extensions the importer recognises, lower case, without the dot.
pub const EXTENSIONS: &[&str] = &[
    "ez", "weq", "maa", "nec", "nec1", "nec2", "nec3", "nec4", "nec5", "inp", "in", "deck", "json",
];

/// Guess the format from the content first (EZNEC's integrity word at byte
/// 0x3F, a JSON object with a `wires` array, MMANA's bare `*` second line,
/// NEC `GW` cards), then from the file extension.
pub fn detect(name: &str, data: &[u8]) -> Option<Format> {
    if data
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(data)
        .starts_with(b"MultiNEC\t")
    {
        return Some(Format::AutoEz);
    }
    if eznec::looks_like(data) {
        return Some(Format::Eznec);
    }
    if ve3ksm::looks_like(data) {
        return Some(Format::Ve3ksm);
    }
    if mmana::looks_like(data) {
        return Some(Format::Mmana);
    }
    if nec::looks_like(data) {
        return Some(Format::Nec);
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| EXTENSIONS.contains(&e.as_str()))?;
    Format::from_extension(&ext)
}

pub enum Import {
    Model(Format, AntennaModel),
    Patterns(Vec<field::Imported>),
}

/// Read a project or already solved far-field data without running other applications.
pub fn read(path: &Path, options: field::Options) -> Result<Import, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let help = match ext.as_str() {
        "emm" | "wre" | "pwr" => {
            Some("AN-SOF · export a NEC deck or the Far-Field Angular Table as CSV.")
        }
        "cfx" | "fek" | "bof" => Some("Altair FEKO · export a spherical gain .ffe."),
        "cst" => Some("CST Studio Suite · export a far-field source .ffs or ASCII gain table."),
        "aedt" | "hfss" => Some("Ansys HFSS · export a .ffd or a 3D gain CSV."),
        "mph" => Some("COMSOL RF · export a theta, phi and gain (dBi) table."),
        "xml" | "m" => Some("openEMS · import the CalcNF2FF .h5 results."),
        _ => None,
    };
    if let Some(help) = help {
        return Err(help.into());
    }
    if path
        .metadata()
        .is_ok_and(|m| !m.is_file() || m.len() > 512 * 1024 * 1024)
    {
        return Err("Select an antenna file up to 512 MiB.".into());
    }

    let data = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("antenna");
    if data.starts_with(b"\x89HDF")
        || field::EXTENSIONS.contains(&ext.as_str())
            && (ext == "out" || detect(name, &data).is_none())
    {
        return field::read(name, &ext, &data, options)
            .map(Import::Patterns)
            .map_err(|e| format!("{name} · {e}"));
    }
    import_bytes(name, &data).map(|(format, model)| Import::Model(format, model))
}

/// Import a saved project from its bytes; `name` is used for format detection
/// and, when the file carries no title, for the model's title.
pub fn import_bytes(name: &str, data: &[u8]) -> Result<(Format, AntennaModel), String> {
    let format = detect(name, data).ok_or_else(|| {
        format!(
            "{name}: unrecognised file type (expected a wire project or an exported 3D far-field pattern)"
        )
    })?;
    let mut model = format.import(name, data)?;
    if model.title.trim().is_empty() {
        model.title = stem(name);
    }
    model.validate().map_err(|e| format!("{name}: {e}"))?;
    Ok((format, model))
}

/// The file name without directory and extension: the fallback title.
pub(crate) fn stem(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("antenna")
        .to_string()
}

/// The text of a saved file: UTF-8 (a byte-order mark stripped), else
/// Windows-1251, which MMANA-GAL writes for Cyrillic titles and comments.
pub(crate) fn decode_text(data: &[u8]) -> String {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    match std::str::from_utf8(data) {
        Ok(s) => s.to_string(),
        Err(_) => data.iter().map(|&b| cp1251(b)).collect(),
    }
}

fn cp1251(b: u8) -> char {
    match b {
        0x00..=0x7F => char::from(b),
        0xA8 => 'Ё',
        0xB8 => 'ё',
        0xC0..=0xFF => char::from_u32(0x0410 + u32::from(b - 0xC0)).unwrap_or('\u{FFFD}'),
        _ => '\u{FFFD}',
    }
}

/// A number as NEC and MMANA write them: Fortran `D` exponents allowed, a
/// trailing comma ignored. None for anything else, infinities included.
pub(crate) fn parse_num(tok: &str) -> Option<f64> {
    let t = tok.trim().trim_end_matches(',');
    if t.is_empty() {
        return None;
    }
    let t = t.replace(['D', 'd'], "E");
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/antennas/");
    const FIXTURES: [(&str, Format); 7] = [
        ("40m-Dipole.ez", Format::Eznec),
        ("20m-10m-GP-WA7ARK.ez", Format::Eznec),
        ("W6NBC_40m_Vert_2El_OVF.ez", Format::Eznec),
        ("K6STI-RX-Loop.ez", Format::Eznec),
        ("dipole_20m.maa", Format::Mmana),
        ("yagi3.nec", Format::Nec),
        ("ve3ksm_dipole.json", Format::Ve3ksm),
    ];

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(format!("{DIR}{name}")).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    #[test]
    fn detects_by_content_when_the_extension_lies() {
        assert_eq!(
            detect("renamed.txt", &fixture("40m-Dipole.ez")),
            Some(Format::Eznec)
        );
        assert_eq!(
            detect("renamed.nec", &fixture("dipole_20m.maa")),
            Some(Format::Mmana)
        );
        assert_eq!(
            detect("renamed.maa", &fixture("yagi3.nec")),
            Some(Format::Nec)
        );
        assert_eq!(
            detect("renamed.ez", &fixture("ve3ksm_dipole.json")),
            Some(Format::Ve3ksm)
        );
        assert_eq!(
            detect("no-extension", &fixture("K6STI-RX-Loop.ez")),
            Some(Format::Eznec)
        );
        // Without a content match the extension decides.
        assert_eq!(detect("plain.MAA", b""), Some(Format::Mmana));
        assert_eq!(detect("plain.json", b"[1, 2]"), Some(Format::Ve3ksm));
        assert_eq!(detect("plain.dat", b"hello"), None);
    }

    #[test]
    fn every_fixture_imports_validates_and_round_trips() {
        for (name, expected) in FIXTURES {
            let (format, model) =
                import_bytes(name, &fixture(name)).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(format, expected, "{name}");
            model.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(!model.title.trim().is_empty(), "{name} has no title");
            let back =
                AntennaModel::from_json(&model.to_json()).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(back, model, "{name} did not round-trip through JSON");
        }
    }

    #[test]
    fn corrupt_and_empty_files_are_errors() {
        for name in ["empty.ez", "empty.maa", "empty.nec", "empty.json", "empty"] {
            assert!(import_bytes(name, b"").is_err(), "{name}");
        }
        let mut bad = fixture("40m-Dipole.ez");
        bad[0x3F] ^= 0xFF;
        let err = import_bytes("40m-Dipole.ez", &bad).unwrap_err();
        assert!(err.contains("integrity"), "{err}");
        assert!(import_bytes("short.ez", &fixture("40m-Dipole.ez")[..120]).is_err());
        assert!(import_bytes("short.ez", &fixture("40m-Dipole.ez")[..300]).is_err());
        assert!(import_bytes("nothing.xyz", b"not an antenna").is_err());
        let err = import_bytes("nothing.xyz", b"not an antenna").unwrap_err();
        assert!(err.contains("nothing.xyz"), "{err}");
    }

    #[test]
    fn import_reads_a_path() {
        let Import::Model(format, model) = read(
            Path::new(&format!("{DIR}40m-Dipole.ez")),
            Default::default(),
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(format, Format::Eznec);
        assert_eq!(model.wires.len(), 1);
        assert!(read(
            Path::new(&format!("{DIR}does-not-exist.ez")),
            Default::default()
        )
        .is_err());
    }

    #[test]
    fn title_falls_back_to_the_file_stem() {
        let (_, model) =
            import_bytes("ve3ksm_dipole.json", &fixture("ve3ksm_dipole.json")).unwrap();
        assert_eq!(model.title, "ve3ksm_dipole");
        assert_eq!(stem("/some/dir/My Yagi.NEC"), "My Yagi");
        assert_eq!(stem(""), "antenna");
    }

    #[test]
    fn helpers() {
        assert_eq!(parse_num("1.0D-3"), Some(1e-3));
        assert_eq!(parse_num(" 5., "), Some(5.0));
        assert_eq!(parse_num("+7"), Some(7.0));
        assert_eq!(parse_num("abc"), None);
        assert_eq!(parse_num("inf"), None);
        assert_eq!(decode_text(b"\xEF\xBB\xBFabc"), "abc");
        assert_eq!(decode_text(b"\xC4\xE8\xEF\xEE\xEB\xFC"), "Диполь");
        for ext in EXTENSIONS {
            assert!(Format::from_extension(ext).is_some(), "{ext}");
        }
        assert_eq!(Format::Nec.label(), "NEC wire deck");
    }
}
