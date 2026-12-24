//! Trayzers uses the existing Library and cache in place on upgrades.
use std::{env, ffi::OsString, path::PathBuf};

pub const NAME: &str = env!("CARGO_PKG_NAME");

pub fn var_os(suffix: &str) -> Option<OsString> {
    env::var_os(format!("TRAYZERS_{suffix}")).or_else(|| env::var_os(format!("AZIMUTH_{suffix}")))
}

pub fn var(suffix: &str) -> Result<String, env::VarError> {
    var_os(suffix)
        .ok_or(env::VarError::NotPresent)?
        .into_string()
        .map_err(env::VarError::NotUnicode)
}

pub fn data_dir(key: &str, base: fn() -> Option<PathBuf>) -> Option<PathBuf> {
    if let Some(path) = var_os(key).filter(|p| !p.is_empty()) {
        return Some(path.into());
    }
    Some(default_dir(base()?))
}

fn default_dir(base: PathBuf) -> PathBuf {
    let existing = base.join("azimuth_dashboard");
    if existing.is_dir() {
        existing
    } else {
        base.join(NAME)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upgrades_reuse_existing_directories_and_new_installs_use_trayzers() {
        let dir = env::temp_dir().join(crate::antenna::store::new_id("trayzers-test"));
        assert_eq!(default_dir(dir.clone()), dir.join("Trayzers"));
        let previous = dir.join("azimuth_dashboard");
        std::fs::create_dir_all(&previous).unwrap();
        assert_eq!(default_dir(dir.clone()), previous);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
