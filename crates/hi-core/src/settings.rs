//! Settings, Rustyfiles HyperGlass theme sync, and world clock definitions.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IslandShape {
    Notch,
    Floating,
    Minimal,
    Dock,
}

impl IslandShape {
    pub const ALL: [Self; 4] = [Self::Floating, Self::Notch, Self::Minimal, Self::Dock];

    pub fn label(self) -> &'static str {
        match self {
            Self::Floating => "Pill",
            Self::Notch => "Notch",
            Self::Minimal => "Slim",
            Self::Dock => "Dock",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "floating" | "pill" => Some(Self::Floating),
            "notch" => Some(Self::Notch),
            "minimal" | "slim" | "bar" => Some(Self::Minimal),
            "dock" | "capsule" => Some(Self::Dock),
            _ => None,
        }
    }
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavStyle {
    #[default]
    Dots,
    Dock,
}

impl NavStyle {
    pub const ALL: [Self; 2] = [Self::Dots, Self::Dock];

    pub fn label(self) -> &'static str {
        match self {
            Self::Dots => "Dots",
            Self::Dock => "Dock",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dots" | "dot" | "rail" | "side" => Some(Self::Dots),
            "dock" | "bar" | "bottom" => Some(Self::Dock),
            _ => None,
        }
    }
}

pub const WORLD_CLOCK_PRESETS: &[(&str, &str, i32)] = &[
    ("Manila", "PHT", 8 * 60),
    ("London", "UTC", 0),
    ("NYC", "EST", -5 * 60),
    ("Tokyo", "JST", 9 * 60),
    ("LA", "PST", -8 * 60),
    ("Chicago", "CST", -6 * 60),
    ("Paris", "CET", 60),
    ("Dubai", "GST", 4 * 60),
    ("Singapore", "SGT", 8 * 60),
    ("Seoul", "KST", 9 * 60),
    ("Sydney", "AEST", 10 * 60),
    ("UTC", "UTC", 0),
];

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
    #[serde(default)]
    pub description: String,
    /// Optional executable or URL to launch when triggered from the island or Settings.
    #[serde(default)]
    pub command: String,
    /// Optional command polled every `poll_secs` whose stdout (JSON or plain text) updates a live card.
    #[serde(default)]
    pub poll_command: String,
    #[serde(default = "default_poll_secs")]
    pub poll_secs: u32,
    /// Optional accent hex color (`#RRGGBB`) for this plugin's live dashboard badge.
    #[serde(default)]
    pub accent: Option<String>,
    /// Optional source tag (`addon`, `plugin`, `rpc`).
    #[serde(default)]
    pub source: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_poll_secs() -> u32 {
    5
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub shape: IslandShape,
    #[serde(default)]
    pub nav_style: NavStyle,
    #[serde(default)]
    pub clock_12h: bool,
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
    pub bg_color_enabled: bool,
    pub bg_color: String,
    pub big_text_color_enabled: bool,
    pub big_text_color: String,
    pub small_text_color_enabled: bool,
    pub small_text_color: String,
    pub light_bg_color_enabled: bool,
    pub light_bg_color: String,
    pub light_big_text_color_enabled: bool,
    pub light_big_text_color: String,
    pub light_small_text_color_enabled: bool,
    pub light_small_text_color: String,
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
    pub widgets_migrated: bool,
    pub plugins: Vec<PluginEntry>,
    pub world_clocks: Vec<WorldClockZone>,
    pub max_clipboard_items: usize,
    pub max_inbox_items: usize,
    pub show_system_pulse: bool,

    // Synced live from Rustyfiles (not persisted into ISLEit's settings.json)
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
    pub card_bg: Option<u32>,
    pub tile_bg: Option<u32>,
    pub tile_hover: Option<u32>,
    pub border: Option<u32>,
    pub divider: Option<u32>,
    pub text: Option<u32>,
    pub text_secondary: Option<u32>,
    pub text_tertiary: Option<u32>,
    pub accent: Option<u32>,
    pub accent_text: Option<u32>,
    pub selection: Option<u32>,
    pub selection_border: Option<u32>,
    pub tab_active: Option<u32>,
    pub danger: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shape: IslandShape::Floating,
            nav_style: NavStyle::Dots,
            clock_12h: false,
            allow_drag_reshape: true,
            auto_hide: false,
            tuck_in_fullscreen: true,
            start_with_windows: false,
            hover_to_show_ms: 180,
            auto_rehide_secs: 8,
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
            bg_color_enabled: false,
            bg_color: "#1A1D1E".into(),
            big_text_color_enabled: false,
            big_text_color: "#CFC2A7".into(),
            small_text_color_enabled: false,
            small_text_color: "#B0A58E".into(),
            light_bg_color_enabled: false,
            light_bg_color: "#D9CBA9".into(),
            light_big_text_color_enabled: false,
            light_big_text_color: "#1E2A32".into(),
            light_small_text_color_enabled: false,
            light_small_text_color: "#45505A".into(),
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
                "live".into(),
                "media".into(),
                "battery".into(),
                "focus".into(),
                "mixer".into(),
                "shelf".into(),
                "clipboard".into(),
                "notes".into(),
                "inbox".into(),
                "plugins".into(),
                "clock".into(),
            ],
            widgets_migrated: false,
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

/// Resolves ISLEit's data directory (respects `--data` override or `%LOCALAPPDATA%\isleit`).
pub fn default_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("ISLEIT_DATA_DIR")
        && !custom.trim().is_empty()
    {
        return PathBuf::from(custom);
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("isleit")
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

    pub fn has_world_clock(&self, label: &str) -> bool {
        self.world_clocks.iter().any(|z| z.label.eq_ignore_ascii_case(label))
    }

    pub fn toggle_world_clock(&mut self, label: &str, abbr: &str, offset_minutes: i32) {
        if let Some(pos) = self.world_clocks.iter().position(|z| z.label.eq_ignore_ascii_case(label)) {
            if self.world_clocks.len() > 1 {
                self.world_clocks.remove(pos);
            }
        } else {
            if self.world_clocks.len() >= 4 {
                self.world_clocks.remove(0);
            }
            self.world_clocks.push(WorldClockZone {
                label: label.to_string(),
                abbr: abbr.to_string(),
                offset_minutes,
            });
        }
    }

    pub fn load_plugins_folder(&mut self, data_dir: &Path) {
        use std::collections::HashSet;

        let mut seen_file_plugins: HashSet<String> = HashSet::new();
        let mut seen_addons: HashSet<String> = HashSet::new();

        // 1. Load drop-in manifests from `%LOCALAPPDATA%\isleit\plugins\*.json`
        let dir = data_dir.join("plugins");
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    && let Ok(bytes) = std::fs::read(&path)
                    && let Ok(mut plugin) = serde_json::from_slice::<PluginEntry>(&bytes)
                {
                    if plugin.id.eq_ignore_ascii_case("isleit") || plugin.id.eq_ignore_ascii_case("hyperisle") {
                        continue;
                    }
                    if plugin.source.is_empty() {
                        plugin.source = "plugin".into();
                    }
                    seen_file_plugins.insert(plugin.id.to_ascii_lowercase());
                    if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&plugin.id)) {
                        let was_enabled = existing.enabled;
                        *existing = plugin;
                        existing.enabled = was_enabled;
                    } else {
                        self.plugins.push(plugin);
                    }
                }
            }
        }

        // 2. Auto-discover Rustyfiles add-ons in `%LOCALAPPDATA%\rustyfiles-addons\*`
        if let Some(addons_dir) = dirs::data_local_dir().map(|d| d.join("rustyfiles-addons"))
            && let Ok(rd) = std::fs::read_dir(&addons_dir)
        {
            for entry in rd.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let id = folder_name.to_ascii_lowercase();
                if id == "isleit" || id == "hyperisle" || id == "logos" {
                    continue;
                }
                let mut exe = String::new();
                let inst_path = path.join("installed.json");
                if let Ok(bytes) = std::fs::read(&inst_path)
                    && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                {
                    let ver = val.get("version").and_then(|v| v.as_str()).unwrap_or("");
                    let bin = val.get("exe").and_then(|v| v.as_str()).unwrap_or("");
                    if !ver.is_empty() && !bin.is_empty() {
                        let cand = path.join(ver).join(bin);
                        if cand.is_file() {
                            exe = cand.to_string_lossy().into_owned();
                        }
                    }
                }
                if exe.is_empty() {
                    exe = find_first_exe(&path, 0).unwrap_or_default();
                }
                if exe.is_empty() {
                    continue;
                }
                let (pretty_name, default_accent) = addon_display_meta(&id, folder_name);
                seen_addons.insert(id.clone());
                if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&id)) {
                    existing.name = pretty_name;
                    existing.command = exe;
                    if existing.accent.is_none() {
                        existing.accent = default_accent;
                    }
                    if existing.source.is_empty() {
                        existing.source = "addon".into();
                    }
                } else {
                    self.plugins.push(PluginEntry {
                        id,
                        name: pretty_name,
                        description: String::new(),
                        command: exe,
                        poll_command: String::new(),
                        poll_secs: 5,
                        accent: default_accent,
                        source: "addon".into(),
                        enabled: true,
                    });
                }
            }
        }

        // 3. Auto-discover legacy Rustyfiles add-ons in `%LOCALAPPDATA%\rustyfiles\addons\*` (only if manifest or .exe exists)
        if let Some(addons_dir) = dirs::data_local_dir().map(|d| d.join("rustyfiles").join("addons"))
            && let Ok(rd) = std::fs::read_dir(&addons_dir)
        {
            for entry in rd.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let id = folder_name.to_ascii_lowercase();
                if id == "isleit" || id == "hyperisle" || seen_addons.contains(&id) {
                    continue;
                }
                let manifest = path.join("isleit-plugin.json");
                if let Ok(bytes) = std::fs::read(&manifest)
                    && let Ok(mut plugin) = serde_json::from_slice::<PluginEntry>(&bytes)
                {
                    if plugin.source.is_empty() {
                        plugin.source = "addon".into();
                    }
                    seen_addons.insert(plugin.id.to_ascii_lowercase());
                    if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&plugin.id)) {
                        let was_enabled = existing.enabled;
                        *existing = plugin;
                        existing.enabled = was_enabled;
                    } else {
                        self.plugins.push(plugin);
                    }
                    continue;
                }
                if let Some(exe) = find_first_exe(&path, 0) {
                    let (pretty_name, default_accent) = addon_display_meta(&id, folder_name);
                    seen_addons.insert(id.clone());
                    if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&id)) {
                        existing.name = pretty_name;
                        existing.command = exe;
                        if existing.accent.is_none() {
                            existing.accent = default_accent;
                        }
                    } else {
                        self.plugins.push(PluginEntry {
                            id,
                            name: pretty_name,
                            description: String::new(),
                            command: exe,
                            poll_command: String::new(),
                            poll_secs: 5,
                            accent: default_accent,
                            source: "addon".into(),
                            enabled: true,
                        });
                    }
                }
            }
        }

        // Remove deleted drop-in manifests and stale empty addon placeholders
        self.plugins.retain(|p| {
            let key = p.id.to_ascii_lowercase();
            if key == "isleit" || key == "hyperisle" {
                return false;
            }
            if p.source == "plugin" {
                return seen_file_plugins.contains(&key);
            }
            if p.source == "addon" && p.command.is_empty() && p.poll_command.is_empty() {
                return seen_addons.contains(&key);
            }
            true
        });
    }

    pub fn effective_font(&self) -> &str {
        self.synced_font
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Segoe UI Variable Text")
    }

    /// Parses `bg_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn bg_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.bg_color)
    }

    /// Parses `big_text_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn big_text_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.big_text_color)
    }

    /// Parses `small_text_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn small_text_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.small_text_color)
    }

    /// Parses `silhouette_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn silhouette_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.silhouette_color)
    }

    /// Parses `font_glow_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn font_glow_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.font_glow_color)
    }

    pub fn active_bg_enabled(&self) -> bool {
        if self.dark_mode { self.bg_color_enabled } else { self.light_bg_color_enabled }
    }

    pub fn active_bg_color(&self) -> &str {
        if self.dark_mode { &self.bg_color } else { &self.light_bg_color }
    }

    pub fn active_bg_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(self.active_bg_color())
    }

    pub fn active_big_text_enabled(&self) -> bool {
        if self.dark_mode { self.big_text_color_enabled } else { self.light_big_text_color_enabled }
    }

    pub fn active_big_text_color(&self) -> &str {
        if self.dark_mode { &self.big_text_color } else { &self.light_big_text_color }
    }

    pub fn active_big_text_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(self.active_big_text_color())
    }

    pub fn active_small_text_enabled(&self) -> bool {
        if self.dark_mode { self.small_text_color_enabled } else { self.light_small_text_color_enabled }
    }

    pub fn active_small_text_color(&self) -> &str {
        if self.dark_mode { &self.small_text_color } else { &self.light_small_text_color }
    }

    pub fn active_small_text_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(self.active_small_text_color())
    }

    pub fn toggle_active_bg(&mut self) {
        if self.dark_mode {
            self.bg_color_enabled = !self.bg_color_enabled;
        } else {
            self.light_bg_color_enabled = !self.light_bg_color_enabled;
        }
    }

    pub fn set_active_bg(&mut self, hex: String) {
        if self.dark_mode {
            self.bg_color = hex;
            self.bg_color_enabled = true;
        } else {
            self.light_bg_color = hex;
            self.light_bg_color_enabled = true;
        }
    }

    pub fn toggle_active_big_text(&mut self) {
        if self.dark_mode {
            self.big_text_color_enabled = !self.big_text_color_enabled;
        } else {
            self.light_big_text_color_enabled = !self.light_big_text_color_enabled;
        }
    }

    pub fn set_active_big_text(&mut self, hex: String) {
        if self.dark_mode {
            self.big_text_color = hex;
            self.big_text_color_enabled = true;
        } else {
            self.light_big_text_color = hex;
            self.light_big_text_color_enabled = true;
        }
    }

    pub fn toggle_active_small_text(&mut self) {
        if self.dark_mode {
            self.small_text_color_enabled = !self.small_text_color_enabled;
        } else {
            self.light_small_text_color_enabled = !self.light_small_text_color_enabled;
        }
    }

    pub fn set_active_small_text(&mut self, hex: String) {
        if self.dark_mode {
            self.small_text_color = hex;
            self.small_text_color_enabled = true;
        } else {
            self.light_small_text_color = hex;
            self.light_small_text_color_enabled = true;
        }
    }

    pub fn load(data_dir: &Path) -> Self {
        Self::load_with_system_dark(data_dir, true)
    }

    pub fn load_with_system_dark(data_dir: &Path, system_dark: bool) -> Self {
        let path = data_dir.join("settings.json");
        let mut s: Self = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        // One-time migration for older widget lists; once migrated, user widget disables persist.
        if !s.widgets_migrated && !s.enabled_widgets.is_empty() {
            if !s.enabled_widgets.iter().any(|w| w.eq_ignore_ascii_case("live")) {
                s.enabled_widgets.insert(0, "live".into());
            }
            if !s.enabled_widgets.iter().any(|w| w.eq_ignore_ascii_case("battery")) {
                let pos = s.enabled_widgets.len().min(2);
                s.enabled_widgets.insert(pos, "battery".into());
            }
            if !s.enabled_widgets.iter().any(|w| w.eq_ignore_ascii_case("plugins")) {
                s.enabled_widgets.push("plugins".into());
            }
            s.widgets_migrated = true;
        }
        if s.sync_rustyfiles_glass {
            s.sync_rustyfiles_glass_values(true, system_dark);
        } else {
            s.reload_rustyfiles_theme_with_system(false, system_dark);
        }
        s.load_plugins_folder(data_dir);
        s.plugins.retain(|p| !p.id.eq_ignore_ascii_case("isleit") && !p.id.eq_ignore_ascii_case("hyperisle"));
        for p in &mut s.plugins {
            if p.id.eq_ignore_ascii_case("hyperclack") || p.name.eq_ignore_ascii_case("HyperClack") {
                p.name = "CLACKit".into();
            }
        }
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
        self.reload_rustyfiles_theme(true)
    }

    /// Reloads Rustyfiles' `theme.toml` and `font`, optionally respecting Rustyfiles' `theme` mode.
    /// Pass `respect_rf_mode = false` after the user manually toggles Dark Mode in Settings.
    pub fn reload_rustyfiles_theme(&mut self, respect_rf_mode: bool) -> bool {
        self.reload_rustyfiles_theme_with_system(respect_rf_mode, true)
    }

    /// Reloads Rustyfiles' `theme.toml` and `font` with explicit OS dark-mode resolution for `theme = "system"`.
    pub fn reload_rustyfiles_theme_with_system(&mut self, respect_rf_mode: bool, system_dark: bool) -> bool {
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
                "theme" if respect_rf_mode => {
                    let dark = if v.eq_ignore_ascii_case("light") {
                        false
                    } else if v.eq_ignore_ascii_case("dark") {
                        true
                    } else {
                        system_dark
                    };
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
        self.sync_rustyfiles_glass_values(true, true)
    }

    /// Syncs Rustyfiles' theme, font, and HyperGlass sliders (`hg_*`).
    pub fn sync_rustyfiles_glass_values(&mut self, respect_rf_mode: bool, system_dark: bool) -> bool {
        let mut changed = self.reload_rustyfiles_theme_with_system(respect_rf_mode, system_dark);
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

fn addon_display_meta(id: &str, raw_folder: &str) -> (String, Option<String>) {
    match id {
        "battray" => ("BatTray".into(), Some("#4ADE80".into())),
        "hyperclack" | "clackit" => ("CLACKit".into(), Some("#F2D08F".into())),
        "hyperdownload" => ("HyperDownload".into(), Some("#60A5FA".into())),
        "hypersnip" => ("HyperSnip".into(), Some("#D36468".into())),
        "hypertask" => ("HyperTask".into(), Some("#A78BFA".into())),
        _ => {
            let mut chars = raw_folder.chars();
            let name = match chars.next() {
                Some(c) => format!("{}{}", c.to_ascii_uppercase(), chars.as_str()),
                None => raw_folder.to_string(),
            };
            (name, None)
        }
    }
}

fn find_first_exe(dir: &Path, depth: u32) -> Option<String> {
    if depth > 3 {
        return None;
    }
    let rd = std::fs::read_dir(dir).ok()?;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            let fname = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if fname.starts_with("unins") || fname.starts_with("uninstall") || fname.starts_with("setup") {
                continue;
            }
            return Some(p.to_string_lossy().into_owned());
        }
        if p.is_dir()
            && let Some(found) = find_first_exe(&p, depth + 1)
        {
            return Some(found);
        }
    }
    None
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
            "card_bg" => out.card_bg = Some(c),
            "tile_bg" => out.tile_bg = Some(c),
            "tile_hover" => out.tile_hover = Some(c),
            "border" => out.border = Some(c),
            "divider" => out.divider = Some(c),
            "text" => out.text = Some(c),
            "text_secondary" => out.text_secondary = Some(c),
            "text_tertiary" => out.text_tertiary = Some(c),
            "accent" => out.accent = Some(c),
            "accent_text" => out.accent_text = Some(c),
            "selection" => out.selection = Some(c),
            "selection_border" => out.selection_border = Some(c),
            "tab_active" => out.tab_active = Some(c),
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
        let s = Settings {
            shape: IslandShape::Floating,
            sync_rustyfiles_glass: false,
            frost: 0.77,
            ..Default::default()
        };
        s.save(&tmp).unwrap();

        let loaded = Settings::load(&tmp);
        assert_eq!(loaded.shape, IslandShape::Floating);
        assert!((loaded.frost - 0.77).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn theme_toml_parses_dark_and_light_sections() {
        let sample = r##"
[dark]
window_bg = "#1A1D1E"
text = "#CFC2A7"
accent = "#D36468"
tab_active = "#F2D08F2B"

[light]
window_bg = "#D9CBA9"
text = "#1E2A32"
accent = "#A9434A"
tab_active = "#B477092B"
"##;
        let dark = parse_theme_toml(sample, true);
        let light = parse_theme_toml(sample, false);
        assert_eq!(dark.window_bg, Some(0x1A1D_1EFF));
        assert_eq!(light.window_bg, Some(0xD9CB_A9FF));
        assert_eq!(dark.tab_active, Some(0xF2D0_8F2B));
        assert_eq!(light.tab_active, Some(0xB477_092B));
    }

    #[test]
    fn settings_disabled_widgets_and_light_overrides_persist() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-w-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut s = Settings {
            dark_mode: false,
            sync_rustyfiles_glass: false,
            widgets_migrated: true,
            ..Default::default()
        };
        s.toggle_widget("focus");
        s.set_active_bg("#EEEEEE".into());
        s.save(&tmp).unwrap();

        let loaded = Settings::load_with_system_dark(&tmp, false);
        assert!(!loaded.is_widget_enabled("focus"));
        assert!(loaded.active_bg_enabled());
        assert_eq!(loaded.active_bg_color(), "#EEEEEE");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn clackit_renames_legacy_hyperclack_addon() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-clackit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let mut s = Settings::default();
        s.plugins.push(PluginEntry {
            id: "hyperclack".into(),
            name: "HyperClack".into(),
            description: String::new(),
            command: "C:\\clack.exe".into(),
            poll_command: String::new(),
            poll_secs: 5,
            accent: Some("#F2D08F".into()),
            source: "addon".into(),
            enabled: true,
        });
        s.save(&tmp).unwrap();
        let loaded = Settings::load_with_system_dark(&tmp, true);
        let p = loaded.plugins.iter().find(|p| p.id == "hyperclack").unwrap();
        assert_eq!(p.name, "CLACKit");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn world_clock_toggle_caps_at_four_and_keeps_one() {
        let mut s = Settings::default();
        assert_eq!(s.world_clocks.len(), 4);
        assert!(s.has_world_clock("Manila"));
        s.toggle_world_clock("LA", "PST", -8 * 60);
        assert_eq!(s.world_clocks.len(), 4);
        assert!(!s.has_world_clock("Manila"));
        assert!(s.has_world_clock("LA"));
        for label in ["London", "NYC", "Tokyo", "LA"] {
            s.toggle_world_clock(label, "X", 0);
        }
        assert_eq!(s.world_clocks.len(), 1);
    }

    #[test]
    fn nav_style_and_clock_12h_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-nav12-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let s = Settings {
            nav_style: NavStyle::Dock,
            clock_12h: true,
            sync_rustyfiles_glass: false,
            ..Default::default()
        };
        s.save(&tmp).unwrap();
        let loaded = Settings::load_with_system_dark(&tmp, true);
        assert_eq!(loaded.nav_style, NavStyle::Dock);
        assert!(loaded.clock_12h);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
