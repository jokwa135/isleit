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
    pub auto_hide: bool,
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
    pub silhouette_enabled: bool,
    pub silhouette_color: String,
    pub silhouette_intensity: f32,
    pub font_glow: bool,
    pub font_glow_color: String,
    pub font_glow_intensity: f32,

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

    // Synced live from Rustyfiles (not persisted into HyperIsle's settings.json)
    #[serde(skip)]
    pub synced_font: Option<String>,
    #[serde(skip)]
    pub synced_theme: Option<SyncedTheme>,
}

/// Theme colors mirrored live from Rustyfiles' active `theme.toml` (e.g. `rafo-ember`).
#[derive(Clone, Debug, Default)]
pub struct SyncedTheme {
    pub window_bg: Option<u32>,
    pub sidebar_bg: Option<u32>,
    pub content_bg: Option<u32>,
    pub tile_bg: Option<u32>,
    pub tile_hover: Option<u32>,
    pub border: Option<u32>,
    pub divider: Option<u32>,
    pub text: Option<u32>,
    pub text_secondary: Option<u32>,
    pub text_tertiary: Option<u32>,
    pub accent: Option<u32>,
    pub accent_text: Option<u32>,
    pub danger: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shape: IslandShape::Floating,
            allow_drag_reshape: true,
            auto_hide: true,
            tuck_in_fullscreen: true,
            start_with_windows: false,
            hover_to_show_ms: 180,
            auto_rehide_secs: 3,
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
            silhouette_enabled: true,
            silhouette_color: "#D36468".into(),
            silhouette_intensity: 0.75,
            font_glow: true,
            font_glow_color: "#D36468".into(),
            font_glow_intensity: 0.70,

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
            synced_font: None,
            synced_theme: None,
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

    pub fn effective_font(&self) -> &str {
        self.synced_font
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Segoe UI Variable Text")
    }

    /// Parses `silhouette_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn silhouette_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.silhouette_color)
    }

    /// Parses `font_glow_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn font_glow_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.font_glow_color)
    }

    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("settings.json");
        let mut s: Self = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.apply_rustyfiles_theme_and_font();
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

    /// Reads Rustyfiles' `settings.toml` and active `theme.toml` to mirror font and palette colors.
    pub fn apply_rustyfiles_theme_and_font(&mut self) -> bool {
        let Some(rf_dir) = rustyfiles_config_dir() else {
            return false;
        };
        let toml_path = rf_dir.join("settings.toml");
        let Ok(text) = std::fs::read_to_string(&toml_path) else {
            return false;
        };
        let mut changed = false;
        let mut theme_folder = String::new();
        let mut accent_override: Option<u32> = None;

        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k, raw_v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = raw_v.trim().trim_matches('"').trim_matches('\'');
            match k {
                "font" if !v.is_empty() => {
                    if self.synced_font.as_deref() != Some(v) {
                        self.synced_font = Some(v.to_string());
                        changed = true;
                    }
                }
                "theme" => {
                    let dark = !v.eq_ignore_ascii_case("light");
                    if self.dark_mode != dark {
                        self.dark_mode = dark;
                        changed = true;
                    }
                }
                "theme_folder" if !v.is_empty() => {
                    theme_folder = v.to_string();
                }
                "accent_color" if !v.is_empty() => {
                    accent_override = parse_rgba_hex(v);
                }
                _ => {}
            }
        }

        if !theme_folder.is_empty() {
            let tpath = rf_dir.join("themes").join(&theme_folder).join("theme.toml");
            if let Ok(ttext) = std::fs::read_to_string(tpath) {
                let mut st = parse_theme_toml(&ttext, self.dark_mode);
                if accent_override.is_some() {
                    st.accent = accent_override;
                }
                self.synced_theme = Some(st);
                changed = true;
            }
        } else if let Some(ac) = accent_override {
            let st = self.synced_theme.get_or_insert_with(SyncedTheme::default);
            st.accent = Some(ac);
            changed = true;
        }
        changed
    }

    /// Reads Rustyfiles' `settings.toml` if present and mirrors its HyperGlass look values.
    pub fn apply_rustyfiles_glass_sync(&mut self) -> bool {
        let mut changed = self.apply_rustyfiles_theme_and_font();
        let Some(rf_dir) = rustyfiles_config_dir() else {
            return changed;
        };
        let toml_path = rf_dir.join("settings.toml");
        let Ok(text) = std::fs::read_to_string(&toml_path) else {
            return changed;
        };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
                continue;
            }
            let Some((k, raw_v)) = line.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = raw_v.trim();
            match k {
                "hg_frost" => {
                    if let Ok(n) = v.parse::<f32>() {
                        let next = (n / 100.0).clamp(0.0, 1.0);
                        if (self.frost - next).abs() > 0.001 {
                            self.frost = next;
                            changed = true;
                        }
                    }
                }
                "hg_tint" => {
                    if let Ok(n) = v.parse::<f32>() {
                        let next = (n / 100.0).clamp(0.0, 1.0);
                        if (self.tint - next).abs() > 0.001 {
                            self.tint = next;
                            changed = true;
                        }
                    }
                }
                "hg_refraction" => {
                    if let Ok(n) = v.parse::<f32>() {
                        let next = (n / 100.0).clamp(0.0, 1.0);
                        if (self.refraction - next).abs() > 0.001 {
                            self.refraction = next;
                            changed = true;
                        }
                    }
                }
                "hg_saturation" => {
                    if let Ok(n) = v.parse::<f32>() {
                        let next = (n / 100.0).clamp(0.0, 1.0);
                        if (self.saturation - next).abs() > 0.001 {
                            self.saturation = next;
                            changed = true;
                        }
                    }
                }
                _ => {}
            }
        }
        changed
    }
}

fn parse_rgb_f32(s: &str) -> [f32; 3] {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() >= 6
        && let Ok(v) = u32::from_str_radix(&hex[..6], 16)
    {
        return [
            ((v >> 16) & 0xFF) as f32 / 255.0,
            ((v >> 8) & 0xFF) as f32 / 255.0,
            (v & 0xFF) as f32 / 255.0,
        ];
    }
    [0.83, 0.39, 0.41]
}

fn parse_rgba_hex(s: &str) -> Option<u32> {
    let hex = s.trim().trim_start_matches('#');
    match hex.len() {
        6 => u32::from_str_radix(hex, 16).ok().map(|rgb| (rgb << 8) | 0xFF),
        8 => u32::from_str_radix(hex, 16).ok(),
        _ => None,
    }
}

fn parse_theme_toml(text: &str, dark: bool) -> SyncedTheme {
    let want = if dark { "[dark]" } else { "[light]" };
    let mut in_section = false;
    let mut out = SyncedTheme::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            in_section = line.eq_ignore_ascii_case(want);
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((k, raw_v)) = line.split_once('=') else {
            continue;
        };
        let v = raw_v.trim().trim_matches('"').trim_matches('\'');
        let Some(c) = parse_rgba_hex(v) else {
            continue;
        };
        match k.trim() {
            "window_bg" => out.window_bg = Some(c),
            "sidebar_bg" => out.sidebar_bg = Some(c),
            "content_bg" => out.content_bg = Some(c),
            "tile_bg" => out.tile_bg = Some(c),
            "tile_hover" => out.tile_hover = Some(c),
            "border" => out.border = Some(c),
            "divider" => out.divider = Some(c),
            "text" => out.text = Some(c),
            "text_secondary" => out.text_secondary = Some(c),
            "text_tertiary" => out.text_tertiary = Some(c),
            "accent" => out.accent = Some(c),
            "accent_text" => out.accent_text = Some(c),
            "danger" => out.danger = Some(c),
            _ => {}
        }
    }
    out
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
