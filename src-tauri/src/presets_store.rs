//! Persistent JSON configuration and saved custom 6/9-band EQ profiles (M60 / M90 / MR3).

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::version::APP_VERSION;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedEqProfile {
    pub id: String,
    pub name: String,
    pub gains_db: Vec<f64>,
    pub freqs: Vec<u16>,
    #[serde(default = "default_profile_model")]
    pub model: String,
    #[serde(default)]
    pub builtin: bool,
}

fn default_profile_model() -> String {
    "m60".into()
}

fn starter_profiles() -> Vec<SavedEqProfile> {
    let m60_freqs = vec![62, 250, 1000, 4000, 8000, 16000];
    let m90_freqs = vec![62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    vec![
        SavedEqProfile {
            id: "builtin-flat".into(),
            name: "Flat Reference".into(),
            model: "m60".into(),
            gains_db: vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            freqs: m60_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-warm-desk".into(),
            name: "Warm Nearfield".into(),
            model: "m60".into(),
            gains_db: vec![1.5, 0.5, 0.0, -0.5, 0.5, 0.5],
            freqs: m60_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-vocal".into(),
            name: "Vocal & Podcast".into(),
            model: "m60".into(),
            gains_db: vec![-1.0, -0.5, 1.5, 2.0, 1.0, 0.0],
            freqs: m60_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-punch".into(),
            name: "Late-Night Punch".into(),
            model: "m60".into(),
            gains_db: vec![2.5, 1.0, 0.0, 1.0, 1.5, 1.0],
            freqs: m60_freqs,
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-m90-flat".into(),
            name: "Flat Reference".into(),
            model: "m90".into(),
            gains_db: vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            freqs: m90_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-m90-warm-desk".into(),
            name: "Warm Nearfield".into(),
            model: "m90".into(),
            gains_db: vec![1.5, 1.0, 0.5, 0.0, 0.0, -0.5, -0.5, 0.5, 0.5],
            freqs: m90_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-m90-vocal".into(),
            name: "Vocal & Podcast".into(),
            model: "m90".into(),
            gains_db: vec![-1.0, -1.0, -0.5, 0.5, 1.5, 2.0, 1.5, 1.0, 0.0],
            freqs: m90_freqs.clone(),
            builtin: true,
        },
        SavedEqProfile {
            id: "builtin-m90-punch".into(),
            name: "Late-Night Punch".into(),
            model: "m90".into(),
            gains_db: vec![2.5, 2.0, 1.0, 0.0, 0.0, 0.5, 1.0, 1.5, 1.0],
            freqs: m90_freqs,
            builtin: true,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredConfig {
    #[serde(default)]
    last_device_address: Option<String>,
    #[serde(default)]
    last_device_name: Option<String>,
    #[serde(default)]
    last_classic_mac: Option<String>,
    #[serde(default)]
    hotkey_sync_enabled: bool,
    #[serde(default = "default_true")]
    lock_usb_volume_on_sync: bool,
    #[serde(default = "default_true")]
    auto_check_updates: bool,
    #[serde(default = "default_true")]
    auto_reconnect: bool,
    #[serde(default)]
    dismissed_alerts: Vec<String>,
    #[serde(default)]
    saved_eq_presets: Vec<SavedEqProfile>,
}

fn default_true() -> bool {
    true
}

impl Default for StoredConfig {
    fn default() -> Self {
        Self {
            last_device_address: None,
            last_device_name: None,
            last_classic_mac: None,
            hotkey_sync_enabled: false,
            lock_usb_volume_on_sync: true,
            auto_check_updates: true,
            auto_reconnect: true,
            dismissed_alerts: Vec::new(),
            saved_eq_presets: starter_profiles(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    pub last_device_address: Option<String>,
    pub last_device_name: Option<String>,
    pub last_classic_mac: Option<String>,
    pub hotkey_sync_enabled: bool,
    pub lock_usb_volume_on_sync: bool,
    pub auto_check_updates: bool,
    pub auto_reconnect: bool,
    pub dismissed_alerts: Vec<String>,
    pub app_version: String,
    pub platform: String,
}

pub fn default_config_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        if !local.is_empty() {
            return PathBuf::from(local).join("EdifierDesktop").join("config.json");
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            if !xdg.is_empty() {
                return PathBuf::from(xdg).join("EdifierDesktop").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".config")
                .join("EdifierDesktop")
                .join("config.json");
        }
    }
    if let Some(proj) = ProjectDirs::from("com", "Droid567492", "EdifierDesktop") {
        return proj.config_dir().join("config.json");
    }
    PathBuf::from("data").join("config.json")
}

fn current_platform_label() -> &'static str {
    if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    }
}

pub struct PresetsStore {
    path: Mutex<PathBuf>,
    data: Mutex<StoredConfig>,
}

impl PresetsStore {
    pub fn open(path: Option<PathBuf>) -> Self {
        let p = path.unwrap_or_else(default_config_path);
        let mut cfg = StoredConfig::default();
        let mut needs_save = false;

        if p.exists() {
            if let Ok(text) = fs::read_to_string(&p) {
                if let Ok(parsed) = serde_json::from_str::<StoredConfig>(&text) {
                    cfg = parsed;
                }
            }
        } else if let Some(parent) = p.parent().and_then(|pp| pp.parent()) {
            let legacy = parent.join("EdifierM60Desktop").join("config.json");
            if legacy.exists() {
                if let Ok(text) = fs::read_to_string(&legacy) {
                    if let Ok(parsed) = serde_json::from_str::<StoredConfig>(&text) {
                        cfg = parsed;
                        needs_save = true;
                    }
                }
            } else {
                needs_save = true;
            }
        } else {
            needs_save = true;
        }

        if cfg.saved_eq_presets.is_empty() {
            cfg.saved_eq_presets = starter_profiles();
            needs_save = true;
        } else {
            let mut ids: HashSet<String> = HashSet::new();
            for item in &mut cfg.saved_eq_presets {
                ids.insert(item.id.clone());
                if item.freqs.len() == 9 && item.model != "m90" {
                    item.model = "m90".into();
                    needs_save = true;
                }
            }
            for starter in starter_profiles() {
                if !ids.contains(&starter.id) {
                    cfg.saved_eq_presets.push(starter);
                    needs_save = true;
                }
            }
        }

        let store = Self {
            path: Mutex::new(p),
            data: Mutex::new(cfg),
        };
        if needs_save {
            let guard = store.data.lock().unwrap();
            store.save_locked(&guard);
        }
        store
    }

    fn save_locked(&self, cfg: &StoredConfig) {
        let mut path = self.path.lock().unwrap();
        let Ok(json) = serde_json::to_string_pretty(cfg) else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&*path, &json).is_err() {
            let fallback = PathBuf::from("data").join("config.json");
            if *path != fallback {
                if let Some(p) = fallback.parent() {
                    let _ = fs::create_dir_all(p);
                }
                if fs::write(&fallback, &json).is_ok() {
                    *path = fallback;
                }
            }
        }
    }

    fn settings_from(cfg: &StoredConfig) -> SettingsSnapshot {
        SettingsSnapshot {
            last_device_address: cfg.last_device_address.clone(),
            last_device_name: cfg.last_device_name.clone(),
            last_classic_mac: cfg.last_classic_mac.clone(),
            hotkey_sync_enabled: cfg.hotkey_sync_enabled,
            lock_usb_volume_on_sync: cfg.lock_usb_volume_on_sync,
            auto_check_updates: cfg.auto_check_updates,
            auto_reconnect: cfg.auto_reconnect,
            dismissed_alerts: cfg.dismissed_alerts.clone(),
            app_version: APP_VERSION.to_string(),
            platform: current_platform_label().to_string(),
        }
    }

    pub fn get_settings(&self) -> SettingsSnapshot {
        let cfg = self.data.lock().unwrap();
        Self::settings_from(&cfg)
    }

    pub fn set_last_device(&self, address: &str, name: Option<&str>, classic_mac: Option<&str>) {
        let mut cfg = self.data.lock().unwrap();
        cfg.last_device_address = Some(address.to_string());
        if let Some(n) = name {
            if !n.is_empty() {
                cfg.last_device_name = Some(n.to_string());
            }
        }
        if let Some(mac) = classic_mac {
            let trimmed = mac.trim();
            if !trimmed.is_empty() {
                cfg.last_classic_mac = Some(trimmed.to_string());
            }
        }
        self.save_locked(&cfg);
    }

    pub fn clear_last_device(&self) -> SettingsSnapshot {
        let mut cfg = self.data.lock().unwrap();
        cfg.last_device_address = None;
        cfg.last_device_name = None;
        cfg.last_classic_mac = None;
        self.save_locked(&cfg);
        Self::settings_from(&cfg)
    }

    pub fn set_hotkey_settings(&self, enabled: bool, lock_usb_100: bool) -> SettingsSnapshot {
        let mut cfg = self.data.lock().unwrap();
        cfg.hotkey_sync_enabled = enabled;
        cfg.lock_usb_volume_on_sync = lock_usb_100;
        self.save_locked(&cfg);
        Self::settings_from(&cfg)
    }

    pub fn set_auto_check_updates(&self, enabled: bool) -> SettingsSnapshot {
        let mut cfg = self.data.lock().unwrap();
        cfg.auto_check_updates = enabled;
        self.save_locked(&cfg);
        Self::settings_from(&cfg)
    }

    pub fn set_auto_reconnect(&self, enabled: bool) -> SettingsSnapshot {
        let mut cfg = self.data.lock().unwrap();
        cfg.auto_reconnect = enabled;
        self.save_locked(&cfg);
        Self::settings_from(&cfg)
    }

    pub fn dismiss_alert(&self, alert_id: &str) -> SettingsSnapshot {
        let clean = alert_id.trim().to_string();
        let mut cfg = self.data.lock().unwrap();
        if !clean.is_empty() && !cfg.dismissed_alerts.contains(&clean) {
            cfg.dismissed_alerts.push(clean);
            self.save_locked(&cfg);
        }
        Self::settings_from(&cfg)
    }

    pub fn reset_dismissed_alerts(&self) -> SettingsSnapshot {
        let mut cfg = self.data.lock().unwrap();
        cfg.dismissed_alerts.clear();
        self.save_locked(&cfg);
        Self::settings_from(&cfg)
    }

    pub fn list_eq_presets(&self) -> Vec<SavedEqProfile> {
        self.data.lock().unwrap().saved_eq_presets.clone()
    }

    pub fn save_eq_preset(
        &self,
        name: &str,
        gains_db: &[f64],
        freqs: &[u16],
        model: Option<&str>,
    ) -> SavedEqProfile {
        let clean = name.trim();
        let final_name: String = if clean.is_empty() {
            "Custom Profile".into()
        } else {
            clean.chars().take(32).collect()
        };
        let resolved_model = match model {
            Some(m) if !m.trim().is_empty() => m.trim().to_ascii_lowercase(),
            _ if freqs.len() == 9 || gains_db.len() == 9 => "m90".into(),
            _ => "m60".into(),
        };
        let max_bands = if matches!(resolved_model.as_str(), "m90" | "mr3") {
            9
        } else {
            6
        };
        let short_id = &uuid::Uuid::new_v4().simple().to_string()[..8];
        let profile = SavedEqProfile {
            id: format!("user-{short_id}"),
            name: final_name,
            gains_db: gains_db
                .iter()
                .take(max_bands)
                .map(|g| (g * 10.0).round() / 10.0)
                .collect(),
            freqs: freqs.iter().take(max_bands).copied().collect(),
            model: resolved_model,
            builtin: false,
        };
        let mut cfg = self.data.lock().unwrap();
        cfg.saved_eq_presets.push(profile.clone());
        self.save_locked(&cfg);
        profile
    }

    pub fn delete_eq_preset(&self, preset_id: &str) -> bool {
        let mut cfg = self.data.lock().unwrap();
        let before = cfg.saved_eq_presets.len();
        cfg.saved_eq_presets
            .retain(|p| p.id != preset_id || p.builtin);
        let removed = cfg.saved_eq_presets.len() < before;
        if removed {
            self.save_locked(&cfg);
        }
        removed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistence_and_legacy_migration() {
        let tmp = std::env::temp_dir().join(format!(
            "edifier_store_test_{}",
            uuid::Uuid::new_v4().simple()
        ));
        let legacy_dir = tmp.join("EdifierM60Desktop");
        fs::create_dir_all(&legacy_dir).unwrap();
        fs::write(
            legacy_dir.join("config.json"),
            r#"{"last_device_address":"AA:BB:CC:11:22:33","auto_check_updates":false}"#,
        )
        .unwrap();

        let new_path = tmp.join("EdifierDesktop").join("config.json");
        let store = PresetsStore::open(Some(new_path.clone()));
        let settings = store.get_settings();
        assert_eq!(
            settings.last_device_address.as_deref(),
            Some("AA:BB:CC:11:22:33")
        );
        assert!(!settings.auto_check_updates);
        assert!(new_path.exists());
        assert!(store.list_eq_presets().len() >= 8);

        let created = store.save_eq_preset(
            "My M90 Curve",
            &[1.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0, 0.5, 0.0],
            &[62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000],
            Some("m90"),
        );
        assert_eq!(created.model, "m90");
        assert_eq!(created.freqs.len(), 9);
        assert!(store.delete_eq_preset(&created.id));
        assert!(!store.delete_eq_preset("builtin-flat"));

        let _ = fs::remove_dir_all(&tmp);
    }
}
