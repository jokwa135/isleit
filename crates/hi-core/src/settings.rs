//! Settings, Rustyfiles HyperGlass theme sync, and world clock definitions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ZonedDateTime};
use serde::{Deserialize, Serialize};

use crate::dock::Spot;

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

/// Overall look. All but Glass are flat and opaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Solid,
    Glass,
    /// Dark or light surface in the main color of the desktop picture.
    Wallpaper,
    Outline,
    Paper,
    Retro,
}

impl Theme {
    pub const ALL: [Self; 6] = [Self::Solid, Self::Wallpaper, Self::Outline, Self::Paper, Self::Retro, Self::Glass];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Glass => "Glass",
            Self::Wallpaper => "Wallpaper",
            Self::Outline => "Outline",
            Self::Paper => "Paper",
            Self::Retro => "Retro",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.label().eq_ignore_ascii_case(s.trim()))
    }
}

/// How the volume bar moves with the sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeStyle {
    #[default]
    Tube,
    Wave,
    Bars,
    Pulse,
    Ripple,
}

impl VolumeStyle {
    pub const ALL: [Self; 5] = [Self::Tube, Self::Wave, Self::Bars, Self::Pulse, Self::Ripple];

    pub fn label(self) -> &'static str {
        match self {
            Self::Tube => "Tube",
            Self::Wave => "Wave",
            Self::Bars => "Bars",
            Self::Pulse => "Pulse",
            Self::Ripple => "Ripple",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.label().eq_ignore_ascii_case(s.trim()))
    }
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

/// `(label, abbreviation, standard UTC offset in minutes, IANA time zone)`.
pub const WORLD_CLOCK_PRESETS: &[(&str, &str, i32, &str)] = &[
    ("Manila", "PHT", 8 * 60, "Asia/Manila"),
    ("London", "UTC", 0, "Europe/London"),
    ("NYC", "EST", -5 * 60, "America/New_York"),
    ("Tokyo", "JST", 9 * 60, "Asia/Tokyo"),
    ("LA", "PST", -8 * 60, "America/Los_Angeles"),
    ("Chicago", "CST", -6 * 60, "America/Chicago"),
    ("Paris", "CET", 60, "Europe/Paris"),
    ("Dubai", "GST", 4 * 60, "Asia/Dubai"),
    ("Singapore", "SGT", 8 * 60, "Asia/Singapore"),
    ("Seoul", "KST", 9 * 60, "Asia/Seoul"),
    ("Sydney", "AEST", 10 * 60, "Australia/Sydney"),
    ("UTC", "UTC", 0, "UTC"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldClockZone {
    pub label: String,
    pub abbr: String,
    /// Offset from UTC in minutes, used only when `label` is not a known preset city.
    pub offset_minutes: i32,
}

impl WorldClockZone {
    /// Wall-clock time in this zone, with daylight saving applied for preset cities.
    pub fn time_at(&self, now: Timestamp) -> ZonedDateTime {
        let tz = WORLD_CLOCK_PRESETS
            .iter()
            .find(|(label, ..)| label.eq_ignore_ascii_case(&self.label))
            .and_then(|(.., name)| TimeZone::get(name).ok())
            .unwrap_or_else(|| {
                let offset = Offset::from_seconds(self.offset_minutes.saturating_mul(60));
                TimeZone::fixed(offset.unwrap_or(Offset::UTC))
            });
        now.to_zoned_datetime(tz)
    }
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

pub const SIDE_LEN: f32 = 98.0;
pub const ARMS: (f32, f32) = (110.0, 98.0);
/// Shortest the island gets: a round dot with the avatar in it.
pub const MIN_LEN: f32 = 38.0;
pub const MAX_LEN: f32 = 380.0;
pub const MAX_SIDE: f32 = 190.0;
/// Smallest and largest size of the open panel.
pub const PANEL_ZOOM: (f32, f32) = (0.8, 1.5);
pub const SCREEN_W: (f32, f32) = (280.0, 680.0);

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    pub shape: IslandShape,
    #[serde(default)]
    pub nav_style: NavStyle,
    #[serde(default)]
    pub clock_12h: bool,
    pub volume_style: VolumeStyle,

    // Place and size, changed by dragging
    pub spot: Spot,
    /// Device name of the island's screen; empty or gone means the main one.
    pub screen: String,
    pub drag_to_move: bool,
    /// Length along the top or bottom; 0 fits what is shown.
    pub compact_len: f32,
    /// Length on the left or right.
    pub side_len: f32,
    /// Arm lengths in a corner, along the top or bottom and along the side.
    pub arms: (f32, f32),
    pub panel_zoom: f32,
    /// Section last used at each spot, shown again when the island returns there.
    pub spot_tabs: BTreeMap<String, String>,

    /// The agent's avatar.
    pub face: bool,
    pub tandem: bool,
    /// Full path of Tandem's tandem.exe when it is not in its usual place.
    pub tandem_exe: String,
    /// Leaves a thin strip at the edge when the island hides.
    pub peek_strip: bool,
    /// Folder for the screen's web cache and sign-ins; empty keeps it with the other data.
    pub web_cache_dir: String,
    /// Width of a 16:9 picture while the island is a screen. Other shapes take up about as much room.
    pub screen_w: f32,

    pub auto_hide: bool,
    pub tuck_in_fullscreen: bool,
    pub start_with_windows: bool,
    pub auto_rehide_secs: u32,

    // HyperGlass look (auto-synced with Rustyfiles when `sync_rustyfiles_glass` is true)
    pub sync_rustyfiles_glass: bool,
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
    /// Sections this settings file has already been offered.
    pub known_widgets: Vec<String>,
    pub plugins: Vec<PluginEntry>,
    pub world_clocks: Vec<WorldClockZone>,
    pub max_clipboard_items: usize,
    pub max_inbox_items: usize,

    // Synced live from Rustyfiles (not persisted into ISLEit's settings.json)
    #[serde(skip)]
    pub synced_font: Option<String>,
    #[serde(skip)]
    pub synced_theme: Option<SyncedTheme>,
    /// Main color of the desktop picture.
    #[serde(skip)]
    pub wallpaper: Option<[f32; 3]>,
}

/// Theme colors mirrored live from Rustyfiles' active `theme.toml` (e.g. `rafo-ember`).
#[derive(Clone, Debug, Default)]
pub struct SyncedTheme {
    pub window_bg: Option<u32>,
    pub sidebar_bg: Option<u32>,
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
            theme: Theme::Solid,
            shape: IslandShape::Floating,
            nav_style: NavStyle::Dots,
            clock_12h: false,
            volume_style: VolumeStyle::Tube,

            spot: Spot::Top,
            screen: String::new(),
            drag_to_move: true,
            compact_len: 0.0,
            side_len: SIDE_LEN,
            arms: ARMS,
            panel_zoom: 1.0,
            spot_tabs: BTreeMap::new(),

            face: true,
            tandem: true,
            tandem_exe: String::new(),
            peek_strip: true,
            web_cache_dir: String::new(),
            screen_w: 480.0,

            auto_hide: false,
            tuck_in_fullscreen: true,
            start_with_windows: false,
            auto_rehide_secs: 8,

            sync_rustyfiles_glass: true,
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
            known_widgets: Vec::new(),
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
            synced_font: None,
            synced_theme: None,
            wallpaper: None,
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
        // Current Rustyfiles add-ons first, then legacy folder, then per-user sibling -it installs
        let addon_roots: Vec<PathBuf> = dirs::data_local_dir()
            .map(|d| vec![d.join("rustyfiles-addons"), d.join("rustyfiles").join("addons")])
            .unwrap_or_default();
        let programs_dir = dirs::data_local_dir().map(|d| d.join("Programs"));
        self.load_plugins_from(&data_dir.join("plugins"), &addon_roots, programs_dir.as_deref());
    }

    fn load_plugins_from(&mut self, plugins_dir: &Path, addon_roots: &[PathBuf], programs_dir: Option<&Path>) {
        use std::collections::HashSet;

        let mut seen_file_plugins: HashSet<String> = HashSet::new();
        let mut seen_addons: HashSet<String> = HashSet::new();

        // 1. Drop-in manifests from `%LOCALAPPDATA%\isleit\plugins\*.json`
        if let Ok(rd) = std::fs::read_dir(plugins_dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
                    && let Ok(bytes) = std::fs::read(&path)
                    && let Ok(mut plugin) = serde_json::from_slice::<PluginEntry>(&bytes)
                    && !is_own_id(&plugin.id)
                {
                    if plugin.source.is_empty() {
                        plugin.source = "plugin".into();
                    }
                    seen_file_plugins.insert(plugin.id.to_ascii_lowercase());
                    self.upsert_plugin(plugin);
                }
            }
        }

        // 2. Installed Rustyfiles add-ons: a shipped `isleit-plugin.json`, else the add-on's exe
        for root in addon_roots {
            let Ok(rd) = std::fs::read_dir(root) else { continue };
            for entry in rd.flatten() {
                let path = entry.path();
                let Some(folder_name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let id = folder_name.to_ascii_lowercase();
                if !path.is_dir() || is_own_id(&id) || id == "logos" || seen_addons.contains(&id) {
                    continue;
                }
                let installed = std::fs::read(path.join("installed.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .unwrap_or_default();
                let field = |key: &str| installed.get(key).and_then(|v| v.as_str()).unwrap_or("");
                let version_dir = path.join(field("version"));

                if let Some(plugin) = read_addon_manifest(&version_dir).or_else(|| read_addon_manifest(&path)) {
                    if !is_own_id(&plugin.id) {
                        seen_addons.insert(id);
                        seen_addons.insert(plugin.id.to_ascii_lowercase());
                        self.upsert_plugin(plugin);
                    }
                    continue;
                }

                let listed = version_dir.join(field("exe"));
                let exe = if listed.is_file() {
                    Some(listed.to_string_lossy().into_owned())
                } else {
                    find_first_exe(&path, 0)
                };
                let Some(exe) = exe else { continue };
                let (name, accent) = addon_display_meta(&id, folder_name);
                seen_addons.insert(id.clone());
                self.upsert_discovered_addon(id, name, exe, accent);
            }
        }

        // 3. Installed sibling -it suite apps in `%LOCALAPPDATA%\Programs\<AppName>`
        if let Some(programs) = programs_dir {
            for &(id, folder) in SIBLING_APPS {
                if seen_file_plugins.contains(id) || seen_addons.contains(id) {
                    continue;
                }
                let dir = programs.join(folder);
                if !dir.is_dir() {
                    continue;
                }
                if let Some(plugin) = read_addon_manifest(&dir) {
                    if !is_own_id(&plugin.id) {
                        seen_addons.insert(id.to_string());
                        seen_addons.insert(plugin.id.to_ascii_lowercase());
                        self.upsert_plugin(plugin);
                    }
                    continue;
                }
                let Some(exe) = find_first_exe(&dir, 0) else { continue };
                let (name, accent) = addon_display_meta(id, folder);
                seen_addons.insert(id.to_string());
                self.upsert_discovered_addon(id.to_string(), name, exe, accent);
            }
        }

        // Remove deleted drop-in manifests and stale/uninstalled add-on entries
        self.plugins.retain(|p| {
            let key = p.id.to_ascii_lowercase();
            if is_own_id(&key) {
                return false;
            }
            if p.source == "plugin" {
                return seen_file_plugins.contains(&key);
            }
            if p.source == "addon" && p.poll_command.is_empty() {
                return seen_addons.contains(&key) || (!p.command.is_empty() && Path::new(&p.command).exists());
            }
            true
        });
    }

    fn upsert_discovered_addon(&mut self, id: String, name: String, exe: String, accent: Option<String>) {
        if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&id)) {
            existing.name = name;
            existing.command = exe;
            if existing.accent.is_none() {
                existing.accent = accent;
            }
            if existing.source.is_empty() {
                existing.source = "addon".into();
            }
        } else {
            self.plugins.push(PluginEntry {
                id,
                name,
                description: String::new(),
                command: exe,
                poll_command: String::new(),
                poll_secs: default_poll_secs(),
                accent,
                source: "addon".into(),
                enabled: true,
            });
        }
    }

    /// Adds or replaces a plugin, keeping the user's on/off choice.
    fn upsert_plugin(&mut self, plugin: PluginEntry) {
        if let Some(existing) = self.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&plugin.id)) {
            let enabled = existing.enabled;
            *existing = plugin;
            existing.enabled = enabled;
        } else {
            self.plugins.push(plugin);
        }
    }

    pub fn effective_font(&self) -> &str {
        self.synced_font
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("GoldmanUI")
    }

    /// Parses `silhouette_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn silhouette_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.silhouette_color)
    }

    /// Parses `font_glow_color` (`#RRGGBB`) into normalized `[r, g, b]` floats.
    pub fn font_glow_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(&self.font_glow_color)
    }

    /// Whether the look follows the user's own colors; the others bring their own.
    pub fn takes_colors(&self) -> bool {
        matches!(self.theme, Theme::Solid | Theme::Glass | Theme::Outline)
    }

    pub fn is_dark(&self) -> bool {
        match self.theme {
            Theme::Paper => false,
            Theme::Retro => true,
            _ => self.dark_mode,
        }
    }

    pub fn active_bg_enabled(&self) -> bool {
        if !self.takes_colors() {
            return false;
        }
        if self.dark_mode { self.bg_color_enabled } else { self.light_bg_color_enabled }
    }

    pub fn active_bg_color(&self) -> &str {
        if self.dark_mode { &self.bg_color } else { &self.light_bg_color }
    }

    pub fn active_bg_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(self.active_bg_color())
    }

    pub fn active_big_text_enabled(&self) -> bool {
        if !self.takes_colors() {
            return false;
        }
        if self.dark_mode { self.big_text_color_enabled } else { self.light_big_text_color_enabled }
    }

    pub fn active_big_text_color(&self) -> &str {
        if self.dark_mode { &self.big_text_color } else { &self.light_big_text_color }
    }

    pub fn active_big_text_rgb(&self) -> [f32; 3] {
        parse_rgb_f32(self.active_big_text_color())
    }

    pub fn active_small_text_enabled(&self) -> bool {
        if !self.takes_colors() {
            return false;
        }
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

    pub fn load_with_system_dark(data_dir: &Path, system_dark: bool) -> Self {
        let path = data_dir.join("settings.json");
        let mut s = read_settings_file(&path);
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
        // Sections added later start out on
        let key = "tandem";
        if !s.known_widgets.iter().any(|w| w == key) {
            s.known_widgets.push(key.into());
            if !s.enabled_widgets.is_empty() && !s.is_widget_enabled(key) {
                s.enabled_widgets.push(key.into());
            }
        }
        // A hand-edited size must not leave the island too small to grab or larger than its window
        let len = |v: f32, max: f32, normal: f32| if v.is_finite() { v.clamp(MIN_LEN, max) } else { normal };
        s.compact_len = if s.compact_len > 0.0 { len(s.compact_len, MAX_LEN, 0.0) } else { 0.0 };
        s.side_len = len(s.side_len, MAX_SIDE, SIDE_LEN);
        s.arms = (len(s.arms.0, MAX_SIDE, ARMS.0), len(s.arms.1, MAX_SIDE, ARMS.1));
        s.screen_w = if s.screen_w.is_finite() { s.screen_w.clamp(SCREEN_W.0, SCREEN_W.1) } else { 480.0 };
        s.panel_zoom = if s.panel_zoom.is_finite() { s.panel_zoom.clamp(PANEL_ZOOM.0, PANEL_ZOOM.1) } else { 1.0 };
        if s.sync_rustyfiles_glass {
            s.sync_rustyfiles_glass_values(true, system_dark);
        } else {
            s.reload_rustyfiles_theme_with_system(false, system_dark);
        }
        s.load_plugins_folder(data_dir);
        for p in &mut s.plugins {
            if p.id.eq_ignore_ascii_case("hyperclack") || p.name.eq_ignore_ascii_case("HyperClack") {
                p.name = "CLACKit".into();
            }
        }
        s
    }

    pub fn save(&self, data_dir: &Path) {
        crate::disk::write(data_dir.join("settings.json"), serde_json::to_vec_pretty(self).unwrap_or_default());
        #[cfg(test)]
        crate::disk::flush();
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

/// Reads `settings.json`, keeping every value that is still valid when some are not.
/// The original file is copied to `settings.json.bak` before a later save can replace it.
fn read_settings_file(path: &Path) -> Settings {
    let Ok(raw) = std::fs::read(path) else {
        return Settings::default();
    };
    let bytes = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    if let Ok(s) = serde_json::from_slice(bytes) {
        return s;
    }
    let _ = std::fs::copy(path, path.with_extension("json.bak"));

    let mut best = Settings::default();
    let (Ok(serde_json::Value::Object(saved)), Ok(serde_json::Value::Object(mut merged))) =
        (serde_json::from_slice(bytes), serde_json::to_value(&best))
    else {
        return best;
    };
    for (key, value) in saved {
        let mut trial = merged.clone();
        trial.insert(key, value);
        if let Ok(s) = serde_json::from_value(serde_json::Value::Object(trial.clone())) {
            best = s;
            merged = trial;
        }
    }
    best
}

/// Reads an add-on's `isleit-plugin.json`, resolving a relative `command` against its folder.
fn read_addon_manifest(dir: &Path) -> Option<PluginEntry> {
    let bytes = std::fs::read(dir.join("isleit-plugin.json")).ok()?;
    let mut plugin: PluginEntry = serde_json::from_slice(&bytes).ok()?;
    let local = dir.join(&plugin.command);
    if !plugin.command.is_empty() && local.is_file() {
        plugin.command = local.to_string_lossy().into_owned();
    }
    if plugin.source.is_empty() {
        plugin.source = "addon".into();
    }
    Some(plugin)
}

/// Sibling `-it` suite apps auto-discovered from `%LOCALAPPDATA%\Programs\<Folder>`.
const SIBLING_APPS: &[(&str, &str)] = &[
    ("clackit", "CLACKit"),
    ("stackit", "STACKit"),
    ("rgbit", "RGBit"),
    ("ripit", "RIPit"),
    ("wipeit", "WIPEit"),
    ("infraredit", "INFRAREDit"),
];

pub fn is_own_id(id: &str) -> bool {
    id.eq_ignore_ascii_case("isleit") || id.eq_ignore_ascii_case("hyperisle")
}

fn addon_display_meta(id: &str, raw_folder: &str) -> (String, Option<String>) {
    match id {
        "battray" => ("BatTray".into(), Some("#4ADE80".into())),
        "hyperclack" | "clackit" => ("CLACKit".into(), Some("#F2D08F".into())),
        "stackit" => ("STACKit".into(), Some("#60A5FA".into())),
        "rgbit" => ("RGBit".into(), Some("#A78BFA".into())),
        "ripit" => ("RIPit".into(), Some("#F87171".into())),
        "wipeit" => ("WIPEit".into(), Some("#34D399".into())),
        "infraredit" => ("INFRAREDit".into(), Some("#FB7185".into())),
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
        s.save(&tmp);

        let loaded = Settings::load_with_system_dark(&tmp, true);
        assert_eq!(loaded.shape, IslandShape::Floating);
        assert!((loaded.frost - 0.77).abs() < 1e-5);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn invalid_value_does_not_reset_other_settings() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-salvage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let saved = r##"{"shape":"notch","sync_rustyfiles_glass":false,"nav_style":"from_the_future","frost":0.9,"opacity":"x"}"##;
        std::fs::write(tmp.join("settings.json"), saved).unwrap();

        let loaded = Settings::load_with_system_dark(&tmp, true);
        assert_eq!(loaded.shape, IslandShape::Notch);
        assert!((loaded.frost - 0.9).abs() < 1e-5);
        assert_eq!(loaded.nav_style, NavStyle::default());
        assert_eq!(std::fs::read_to_string(tmp.join("settings.json.bak")).unwrap(), saved);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn world_clocks_follow_daylight_saving() {
        let hour = |label: &str, offset_minutes: i32, at: &str| {
            let zone = WorldClockZone { label: label.into(), abbr: String::new(), offset_minutes };
            zone.time_at(at.parse().unwrap()).hour()
        };
        assert_eq!(hour("Sydney", 600, "2026-12-24T00:00:00Z"), 11);
        assert_eq!(hour("Sydney", 600, "2026-07-01T00:00:00Z"), 10);
        assert_eq!(hour("NYC", -300, "2026-12-24T12:00:00Z"), 7);
        assert_eq!(hour("NYC", -300, "2026-07-01T12:00:00Z"), 8);
        assert_eq!(hour("Custom", 330, "2026-07-01T00:00:00Z"), 5);
    }

    #[test]
    fn addon_manifest_is_read_from_its_installed_version() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-addon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let version = tmp.join("addons").join("demo").join("1.2.0");
        std::fs::create_dir_all(&version).unwrap();
        std::fs::write(version.join("demo.exe"), b"").unwrap();
        std::fs::write(tmp.join("addons/demo/installed.json"), r#"{"version":"1.2.0","exe":"demo.exe"}"#).unwrap();
        std::fs::write(version.join("isleit-plugin.json"), r#"{"id":"demo","name":"Demo App","command":"demo.exe"}"#).unwrap();

        let mut s = Settings::default();
        s.load_plugins_from(&tmp.join("plugins"), &[tmp.join("addons")], None);
        assert_eq!(s.plugins.len(), 1);
        assert_eq!(s.plugins[0].name, "Demo App");
        assert_eq!(s.plugins[0].command, version.join("demo.exe").to_string_lossy());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sibling_it_apps_are_discovered_from_programs_folder() {
        let tmp = std::env::temp_dir().join(format!("hi-settings-siblings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let programs = tmp.join("Programs");
        for (folder, exe) in [
            ("CLACKit", "clackit.exe"),
            ("STACKit", "stackit.exe"),
            ("RGBit", "rgbit.exe"),
            ("RIPit", "ripit.exe"),
            ("WIPEit", "wipeit.exe"),
            ("INFRAREDit", "infraredit.exe"),
        ] {
            let dir = programs.join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(exe), b"").unwrap();
        }
        let mut s = Settings::default();
        assert_eq!(s.effective_font(), "GoldmanUI");
        s.load_plugins_from(&tmp.join("plugins"), &[], Some(&programs));
        let names: Vec<&str> = s.plugins.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["CLACKit", "STACKit", "RGBit", "RIPit", "WIPEit", "INFRAREDit"]);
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
        s.save(&tmp);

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
        std::fs::create_dir_all(&tmp).unwrap();
        let fake_exe = tmp.join("clack.exe");
        std::fs::write(&fake_exe, b"").unwrap();
        let mut s = Settings::default();
        s.plugins.push(PluginEntry {
            id: "hyperclack".into(),
            name: "HyperClack".into(),
            description: String::new(),
            command: fake_exe.to_string_lossy().into_owned(),
            poll_command: String::new(),
            poll_secs: 5,
            accent: Some("#F2D08F".into()),
            source: "addon".into(),
            enabled: true,
        });
        s.save(&tmp);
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
        s.save(&tmp);
        let loaded = Settings::load_with_system_dark(&tmp, true);
        assert_eq!(loaded.nav_style, NavStyle::Dock);
        assert!(loaded.clock_12h);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
