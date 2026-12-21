//! Settings, Rustyfiles HyperGlass theme sync, and world clock definitions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IslandShape {
    Notch,
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TuckRule {
    Never,
    FullscreenOnly,
    Always,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AmbientNoise {
    Off,
    White,
    Pink,
    Brown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldClockZone {
    pub label: String,
    pub abbr: String,
    /// Offset from UTC in minutes (e.g. +480 for Manila/Singapore, -300 for New York EST).
    pub offset_minutes: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Optional executable or URL to launch when triggered from the island or Settings.
    #[serde(default)]
    pub command: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shape: IslandShape,
    pub allow_drag_reshape: bool,
    pub tuck_in_fullscreen: bool,
    pub start_with_windows: bool,
    pub hover_to_show_ms: u32,
    pub auto_rehide_secs: u32,
    pub per_app_tuck: HashMap<String, TuckRule>,

    // HyperGlass look (auto-synced with Rustyfiles when `sync_rustyfiles_glass` is true)
    pub sync_rustyfiles_glass: bool,
    pub glass_enabled: bool,
    pub adaptive_tone: bool,
    pub dark_mode: bool,
    pub frost: f32,
    pub tint: f32,
    pub refraction: f32,
    pub saturation: f32,
    pub opacity: f32,

    // Focus & Zen
    pub focus_work_mins: u32,
    pub focus_short_break_mins: u32,
    pub focus_long_break_mins: u32,
    pub focus_cycles: u32,
    pub zen_noise: AmbientNoise,
    pub zen_volume: f32,
    pub zen_dim_screen: bool,

    // Widgets & Plugins
    pub enabled_widgets: Vec<String>,
    pub plugins: Vec<PluginEntry>,
    pub world_clocks: Vec<WorldClockZone>,
    pub max_clipboard_items: usize,
    pub max_inbox_items: usize,
    pub show_system_pulse: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shape: IslandShape::Floating,
            allow_drag_reshape: true,
            tuck_in_fullscreen: true,
            start_with_windows: false,
            hover_to_show_ms: 180,
            auto_rehide_secs: 6,
            per_app_tuck: HashMap::new(),

            sync_rustyfiles_glass: true,
            glass_enabled: true,
            adaptive_tone: true,
            dark_mode: true,
            frost: 0.52,
            tint: 0.50,
            refraction: 0.67,
            saturation: 0.62,
            opacity: 1.0,

            focus_work_mins: 25,
            focus_short_break_mins: 5,
            focus_long_break_mins: 15,
            focus_cycles: 4,
            zen_noise: AmbientNoise::Brown,
            zen_volume: 0.35,
            zen_dim_screen: true,

            enabled_widgets: vec![
                "media".into(),
                "inbox".into(),
                "focus".into(),
                "clipboard".into(),
                "notes".into(),
                "mixer".into(),
                "shelf".into(),
                "agents".into(),
                "clock".into(),
            ],
            plugins: Vec::new(),
            world_clocks: vec![
                WorldClockZone {
                    label: "Manila".into(),
                    abbr: "PHT".into(),
                    offset_minutes: 8 * 60,
                },
                WorldClockZone {
                    label: "London".into(),
                    abbr: "UTC".into(),
                    offset_minutes: 0,
                },
                WorldClockZone {
                    label: "NYC".into(),
                    abbr: "EST".into(),
                    offset_minutes: -5 * 60,
                },
                WorldClockZone {
                    label: "Tokyo".into(),
                    abbr: "JST".into(),
                    offset_minutes: 9 * 60,
                },
            ],
            max_clipboard_items: 120,
            max_inbox_items: 150,
            show_system_pulse: true,
        }
    }
}

/// Resolves HyperIsle's data directory (respects `--data` override or `%LOCALAPPDATA%\hyperisle`).
pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("HYPERISLE_DATA_DIR")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("hyperisle")
}

/// Resolves Rustyfiles' config directory for seamless HyperGlass theme syncing.
pub fn rustyfiles_config_dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("RUSTYFILES_CONFIG_DIR")
        && !custom.trim().is_empty()
    {
        return Some(PathBuf::from(custom));
    }
    dirs::config_dir().map(|d| d.join("rustyfiles"))
}

impl Settings {
    pub fn is_widget_enabled(&self, key: &str) -> bool {
        self.enabled_widgets.is_empty()
            || self.enabled_widgets.iter().any(|w| w.eq_ignore_ascii_case(key))
    }

    pub fn toggle_widget(&mut self, key: &str) {
        if let Some(pos) = self.enabled_widgets.iter().position(|w| w.eq_ignore_ascii_case(key)) {
            if self.enabled_widgets.len() > 1 {
                self.enabled_widgets.remove(pos);
            }
        } else {
            self.enabled_widgets.push(key.to_string());
        }
    }

    pub fn load_plugins_folder(&mut self, data_dir: &Path) {
        let dir = data_dir.join("plugins");
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
                && let Ok(bytes) = std::fs::read(&path)
                && let Ok(plugin) = serde_json::from_slice::<PluginEntry>(&bytes)
                && !self.plugins.iter().any(|p| p.id == plugin.id)
            {
                self.plugins.push(plugin);
            }
        }
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        let mut s: Self = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if s.sync_rustyfiles_glass {
            s.apply_rustyfiles_glass_sync();
        }
        s.load_plugins_folder(data_dir);
        s
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let path = data_dir.join("settings.json");
        let tmp = data_dir.join("settings.json.tmp");
        let bytes = serde_json::to_vec_pretty(self).unwrap_or_default();
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(tmp, path)
    }

    /// Reads Rustyfiles' `settings.json` if present and mirrors its HyperGlass look values.
    pub fn apply_rustyfiles_glass_sync(&mut self) -> bool {
        let Some(rf_dir) = rustyfiles_config_dir() else {
            return false;
        };
        let path = rf_dir.join("settings.json");
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
            return false;
        };
        let mut changed = false;
        if let Some(f) = v.get("hg_frost").and_then(|x| x.as_f64()) {
            self.frost = (f as f32 / 100.0).clamp(0.0, 1.0);
            changed = true;
        }
        if let Some(t) = v.get("hg_tint").and_then(|x| x.as_f64()) {
            self.tint = (t as f32 / 100.0).clamp(0.0, 1.0);
            changed = true;
        }
        if let Some(r) = v.get("hg_refraction").and_then(|x| x.as_f64()) {
            self.refraction = (r as f32 / 100.0).clamp(0.0, 1.0);
            changed = true;
        }
        if let Some(s) = v.get("hg_saturation").and_then(|x| x.as_f64()) {
            self.saturation = (s as f32 / 100.0).clamp(0.0, 1.0);
            changed = true;
        }
        if let Some(op) = v.get("dock_opacity").and_then(|x| x.as_f64()) {
            self.opacity = (op as f32 / 100.0).clamp(0.0, 1.0);
            changed = true;
        }
        if let Some(at) = v.get("dock_adaptive_tone").and_then(|x| x.as_bool()) {
            self.adaptive_tone = at;
            changed = true;
        }
        if let Some(theme) = v.get("theme").and_then(|x| x.as_str()) {
            self.dark_mode = !theme.eq_ignore_ascii_case("light");
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut s = Settings::default();
        s.shape = IslandShape::Floating;
        s.sync_rustyfiles_glass = false;
        s.frost = 0.77;
        s.save(&tmp).unwrap();

        let loaded = Settings::load(&tmp);
        assert_eq!(loaded.shape, IslandShape::Floating);
        assert!((loaded.frost - 0.77).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
