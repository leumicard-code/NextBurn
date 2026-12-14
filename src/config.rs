// ============================================================================
// config.rs — Persistent User Settings for NextBurn V2 (~/.config/nextburn)
// ============================================================================

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NextBurnConfig {
    pub theme_index: usize,
    pub default_label: String,
    pub win11_bypass_default: bool,
    pub use_pkexec: bool,
    pub sync_interval_mb: u64,
}

impl Default for NextBurnConfig {
    fn default() -> Self {
        Self {
            theme_index: 0,
            default_label: "NEXTBURN".to_string(),
            win11_bypass_default: true,
            use_pkexec: true,
            sync_interval_mb: 32,
        }
    }
}

impl NextBurnConfig {
    pub fn config_path() -> PathBuf {
        let base = dirs::config_dir()
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join(".config"));
        base.join("nextburn/config.json")
    }

    pub fn load_from(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<NextBurnConfig>(&s).ok())
            .unwrap_or_default()
    }

    pub fn load() -> Self {
        Self::load_from(&Self::config_path())
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)? + "\n";
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&Self::config_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn config_roundtrip() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("nextburn_cfg_{}_{}", std::process::id(), nanos));
        let path = dir.join("config.json");

        let cfg = NextBurnConfig {
            theme_index: 4,
            default_label: "WIN11_PRO".to_string(),
            win11_bypass_default: false,
            use_pkexec: true,
            sync_interval_mb: 64,
        };
        cfg.save_to(&path).unwrap();

        let loaded = NextBurnConfig::load_from(&path);
        assert_eq!(loaded, cfg);

        let _ = fs::remove_dir_all(&dir);
    }
}
