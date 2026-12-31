//! One persistent policy, captured when a benchmark or interactive job starts.
use crate::dropdown::DropdownUi;
use crate::i18n::tr;
use hf_raytracers::Backend;
use sami_rust::sami3::acceleration::{Accelerator, Backend as SamiBackend};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use std::sync::{LazyLock, RwLock};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputeBackend {
    #[default]
    Auto,
    ForceGpu,
    ForceCpu,
}

static CURRENT: LazyLock<RwLock<ComputeBackend>> = LazyLock::new(|| {
    RwLock::new(
        crate::locations::config_dir()
            .as_deref()
            .map(load)
            .unwrap_or_default(),
    )
});

fn load(dir: &Path) -> ComputeBackend {
    std::fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|v| serde_json::from_value(v.get("compute_backend")?.clone()).ok())
        .unwrap_or_default()
}

pub fn current() -> ComputeBackend {
    *CURRENT.read().unwrap()
}

// Global settings share this file, including the default Station A.
pub fn save_setting(key: &str, value: Value) -> Result<(), String> {
    let dir = crate::locations::config_dir().ok_or("No settings folder is available.")?;
    update(&dir, key, value).map_err(|e| format!("Could not save Settings. {e}"))
}

fn update(dir: &Path, key: &str, value: Value) -> std::io::Result<()> {
    use std::fs;
    fs::create_dir_all(dir)?;
    let path = dir.join("settings.json");
    let mut settings = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Map<String, Value>>(&bytes)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(e),
    };
    settings.insert(key.into(), value);
    let temp = dir.join(format!("settings.{}.tmp", std::process::id()));
    fs::write(&temp, serde_json::to_vec_pretty(&settings)?)?;
    fs::rename(temp, path)
}

impl ComputeBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::ForceGpu => "Force GPU",
            Self::ForceCpu => "Force CPU",
        }
    }

    pub fn rays(self) -> Backend {
        match self {
            Self::ForceCpu => Backend::Cpu,
            Self::ForceGpu => Backend::Gpu,
            // Retain the existing diagnostics override in automatic mode.
            Self::Auto => match crate::identity::var("RAY_BACKEND").as_deref() {
                Ok("cpu") => Backend::Cpu,
                Ok("wgpu") => Backend::Wgpu,
                Ok("cubecl") => Backend::CubeCl,
                _ => Backend::Auto,
            },
        }
    }

    pub fn sami3(self) -> Accelerator {
        match self {
            // SAMI's own Auto is a product timing policy. Trayzers has
            // always tried CubeCL, then direct wgpu, then CPU.
            Self::Auto => Accelerator::new(SamiBackend::CubeCl),
            Self::ForceGpu => Accelerator::gpu_only(),
            Self::ForceCpu => Accelerator::new(SamiBackend::Cpu),
        }
    }
}

pub fn controls(ui: &mut egui::Ui, error: &mut Option<String>) {
    let before = current();
    let mut selected = before;
    ui.horizontal_wrapped(|ui| {
        ui.strong(tr("Compute Backend"));
        egui::ComboBox::from_id_salt("compute_backend")
            .selected_text(tr(before.label()))
            .width(178.)
            .show_ui(ui, |ui| {
                use ComputeBackend::*;
                for b in [Auto, ForceGpu, ForceCpu] {
                    ui.dropdown_value(&mut selected, b, tr(b.label()));
                }
            });
    });
    if selected != before {
        match save_setting("compute_backend", serde_json::json!(selected)) {
            Ok(()) => {
                *CURRENT.write().unwrap() = selected;
                *error = None;
            }
            Err(e) => *error = Some(e),
        }
    }
    crate::i18n::small(ui, "Applies to new raytraces, benchmarks and SAMI3 runs. Display rendering is unchanged.");
    let backend = current();
    crate::i18n::small(ui, match backend {
        ComputeBackend::Auto => "Auto tries the GPU and falls back to the CPU when needed.",
        ComputeBackend::ForceGpu => "GPU acceleration is required. If it fails, the operation stops. CPU-only stages still run on the CPU.",
        ComputeBackend::ForceCpu => "Run calculations on the CPU without using GPU acceleration.",
    });
    if backend == ComputeBackend::Auto && backend.rays() != Backend::Auto {
        ui.small(crate::i18n::msg("Raytracing environment override active · {0}", &[&format_args!("{:?}", backend.rays())]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hf_raytracers::{
        Chapman, Control, Engine, Error, FrequencyBatch, Geo, Launch, Medium, Search, Station, Vec3,
    };

    #[test]
    fn settings_default_to_auto_and_preserve_the_cache_and_other_fields() {
        let dir = std::env::temp_dir().join(crate::antenna::store::new_id("compute-settings"));
        assert_eq!(load(&dir), ComputeBackend::Auto);
        update(&dir, "cache_limit_mb", 512.into()).unwrap();
        update(&dir, "other", true.into()).unwrap();
        update(&dir, "language", "ja".into()).unwrap();
        update(&dir, "default_station_a", "home_id".into()).unwrap();
        for backend in [
            ComputeBackend::ForceGpu,
            ComputeBackend::ForceCpu,
            ComputeBackend::Auto,
        ] {
            update(&dir, "compute_backend", serde_json::json!(backend)).unwrap();
            assert_eq!(load(&dir), backend);
            let json: Value =
                serde_json::from_slice(&std::fs::read(dir.join("settings.json")).unwrap()).unwrap();
            assert_eq!(json["cache_limit_mb"], 512);
            assert_eq!(json["other"], true);
            assert_eq!(json["language"], "ja");
            assert_eq!(json["default_station_a"], "home_id");
            update(&dir, "cache_limit_mb", 512.into()).unwrap();
            assert_eq!(load(&dir), backend);
        }
        update(&dir, "compute_backend", "unrecognized".into()).unwrap();
        assert_eq!(load(&dir), ComputeBackend::Auto);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn force_cpu_disables_both_accelerators() {
        assert_eq!(ComputeBackend::ForceCpu.rays(), Backend::Cpu);
        let sami = ComputeBackend::ForceCpu.sami3();
        assert_eq!(sami.preference(), SamiBackend::Cpu);
        assert!(sami.adapter().is_none() && sami.notes().is_empty());
    }

    #[test]
    #[ignore = "requires WGPU_ADAPTER_NAME set to a name that matches no device"]
    fn no_adapter_allows_auto_but_blocks_forced_gpu() {
        let tx = Station::at(Geo::new(0., 0.));
        let shots = [Launch::new(90., 12.)];
        let ctl = Control::default();
        let field = Chapman::default();
        for policy in [ComputeBackend::Auto, ComputeBackend::ForceGpu] {
            let engine = Engine::new(&field, Default::default())
                .unwrap()
                .with_acceleration(policy.rays());
            let result = engine.survey(&tx, &shots, &ctl);
            let stats = engine.acceleration_stats();
            assert_eq!(stats.gpu_legs, 0);
            if policy == ComputeBackend::Auto {
                assert!(result.is_ok() && stats.cpu_legs > 0);
            } else {
                assert!(matches!(result, Err(Error::GpuRequired)));
                assert_eq!(stats.cpu_legs, 0);
                let sami = policy.sami3();
                assert_eq!(sami.backend(), SamiBackend::Cpu);
                assert!(sami.adapter().is_none());
            }
        }
    }

    #[test]
    fn force_gpu_rejects_host_only_density_in_fans_batches_and_homing() {
        struct Host;
        impl Medium for Host {
            fn ne(&self, p: Vec3) -> f64 {
                Chapman::default().ne(p)
            }
        }
        let tx = Station::at(Geo::new(0., 0.));
        let shots = [Launch::new(90., 12.)];
        let ctl = Control::default();
        let cpu = Engine::new(&Host, Default::default())
            .unwrap()
            .with_acceleration(Backend::Auto);
        assert!(cpu.survey(&tx, &shots, &ctl).is_ok());
        assert!(cpu.acceleration_stats().cpu_legs > 0);
        let batch = FrequencyBatch::new(&Host, ComputeBackend::ForceGpu.rays());
        let gpu = batch.engine(Default::default()).unwrap();
        assert!(matches!(
            gpu.survey(&tx, &shots, &ctl),
            Err(Error::GpuRequired)
        ));
        assert!(matches!(
            batch.surveys(&[(&gpu, &tx, &shots)], &ctl),
            Err(Error::GpuRequired)
        ));
        assert!(matches!(
            gpu.connect(&tx, Geo::new(0., 10.), Search::default(), &ctl),
            Err(Error::GpuRequired)
        ));
        assert_eq!(gpu.acceleration_stats().cpu_legs, 0);
    }
}
