//! Shared runtime state connecting background pollers, IPC, plugins, and the native D3D11 + DirectWrite island.

use std::path::PathBuf;
use std::time::Instant;

use crossbeam_channel::{Receiver, Sender, unbounded};
use hi_core::activity::ActivityHub;
use hi_core::focus::FocusEngine;
use hi_core::ipc::{IpcCommand, LivePluginCard, LiveToast};
use hi_core::physics::{IslandMotion, IslandPose};
use hi_core::settings::Settings;
use hi_core::stores::{ClipboardStore, InboxStore, NotesStore, ShelfStore};
use hi_win::audio::{AudioSnapshot, ZenNoiseSynth};
use hi_win::battray::BatteryDeviceInfo;
use hi_win::media::MediaSnapshot;
use hi_win::privacy::PrivacyStatus;
use hi_win::system::{SystemPulse, ZenDimOverlay};

use crate::tandem::Assist;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetTab {
    Live,
    Media,
    Battery,
    Focus,
    Mixer,
    Shelf,
    Clipboard,
    Notes,
    Inbox,
    Plugins,
    Clock,
    Tandem,
}

impl WidgetTab {
    pub const ALL: &'static [WidgetTab] = &[
        Self::Live,
        Self::Tandem,
        Self::Media,
        Self::Battery,
        Self::Focus,
        Self::Mixer,
        Self::Shelf,
        Self::Clipboard,
        Self::Notes,
        Self::Inbox,
        Self::Plugins,
        Self::Clock,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Media => "media",
            Self::Battery => "battery",
            Self::Focus => "focus",
            Self::Mixer => "mixer",
            Self::Shelf => "shelf",
            Self::Clipboard => "clipboard",
            Self::Notes => "notes",
            Self::Inbox => "inbox",
            Self::Plugins => "plugins",
            Self::Clock => "clock",
            Self::Tandem => "tandem",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "Live",
            Self::Media => "Media",
            Self::Battery => "Battery",
            Self::Focus => "Focus",
            Self::Mixer => "Mixer",
            Self::Shelf => "Shelf",
            Self::Clipboard => "Clips",
            Self::Notes => "Notes",
            Self::Inbox => "Inbox",
            Self::Plugins => "Add-ons",
            Self::Clock => "Clock",
            Self::Tandem => "Tandem",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "live" | "home" | "dashboard" => Some(Self::Live),
            "media" | "music" => Some(Self::Media),
            "battery" | "battray" | "power" => Some(Self::Battery),
            "focus" | "zen" | "timer" => Some(Self::Focus),
            "mixer" | "volume" | "audio" => Some(Self::Mixer),
            "shelf" | "files" => Some(Self::Shelf),
            "clipboard" | "clips" => Some(Self::Clipboard),
            "notes" => Some(Self::Notes),
            "inbox" | "notifications" => Some(Self::Inbox),
            "plugins" | "addons" | "agents" => Some(Self::Plugins),
            "clock" | "pulse" => Some(Self::Clock),
            "tandem" | "assistant" => Some(Self::Tandem),
            _ => None,
        }
    }
}

pub enum BgUpdate {
    Media(MediaSnapshot),
    Audio(AudioSnapshot),
    AudioPeak(f32),
    Privacy(PrivacyStatus),
    Pulse(SystemPulse),
    ForegroundFullscreen(bool),
    ClipboardText(String),
    ClipboardFiles(Vec<String>),
    Notifications(Vec<hi_core::stores::NotificationItem>),
    /// Finished Shelf zip, or `None` when it failed.
    ShelfZipped(Option<PathBuf>),
    BatTray(Vec<BatteryDeviceInfo>),
    PluginCards(Vec<LivePluginCard>),
    PluginsReloaded(Vec<hi_core::settings::PluginEntry>),
    Ipc(IpcCommand),
    Tray(hi_win::tray::TrayAction),
    Assist(crate::tandem::Update),
    Wallpaper([f32; 3]),
    /// Rustyfiles' theme or font changed on disk.
    ThemeFiles,
    /// Finished one-off job, with what to say about it.
    Done(&'static str),
    /// A video picked in the file dialog.
    Watch(String),
}

/// The live picture. While it shows, it is all there is of the island.
#[derive(Default)]
pub struct ScreenState {
    pub source: Option<crate::screen::Source>,
    /// It keeps playing while the user looks at the island's sections.
    pub aside: bool,
    /// The page has not shown anything yet.
    pub loading: bool,
    /// Where the open page is now.
    pub address: Option<String>,
    /// Width over height.
    pub aspect: f32,
}

pub struct IslandRuntime {
    pub data_dir: PathBuf,
    pub settings: Settings,
    pub pose: IslandPose,
    pub motion: IslandMotion,
    pub active_tab: WidgetTab,
    pub focus: FocusEngine,
    pub clipboard: ClipboardStore,
    pub notes: NotesStore,
    pub inbox: InboxStore,
    pub shelf: ShelfStore,
    pub media: MediaSnapshot,
    pub audio: AudioSnapshot,
    pub privacy: PrivacyStatus,
    pub pulse: SystemPulse,
    pub hub: ActivityHub,
    pub battery_devices: Vec<BatteryDeviceInfo>,
    pub live_cards: Vec<LivePluginCard>,
    pub active_toast: Option<(LiveToast, Instant)>,
    pub active_toast_tab: Option<WidgetTab>,
    /// The notification in the popup, when its tab is the inbox.
    pub toast_note: u64,
    pub notifications_seeded: bool,
    pub zen_synth: ZenNoiseSynth,
    pub zen_dim: ZenDimOverlay,
    pub assist: Assist,
    pub screen: ScreenState,
    pub drop: Option<crate::pages::Drop>,
    /// Set when a move, resize or section change has to be saved.
    pub place_changed: bool,
    pub spot_tabs_changed: bool,
    /// The windows must be placed again.
    pub relayout: bool,
    pub bg_rx: Receiver<BgUpdate>,
    pub bg_tx: Sender<BgUpdate>,
}

impl IslandRuntime {
    pub fn new(data_dir: PathBuf) -> Self {
        let settings = Settings::load_with_system_dark(
            &data_dir,
            hi_win::system::system_prefers_dark(),
        );
        let motion = IslandMotion::new(settings.shape);
        let focus = FocusEngine::from_settings(&settings, &data_dir);
        let clipboard = ClipboardStore::load(&data_dir, settings.max_clipboard_items);
        let notes = NotesStore::load(&data_dir);
        let inbox = InboxStore::load(&data_dir, settings.max_inbox_items);
        let shelf = ShelfStore::load(&data_dir);
        let (bg_tx, bg_rx) = unbounded();

        Self {
            data_dir,
            settings,
            pose: IslandPose::Compact,
            motion,
            active_tab: WidgetTab::Live,
            focus,
            clipboard,
            notes,
            inbox,
            shelf,
            media: MediaSnapshot::default(),
            audio: AudioSnapshot::default(),
            privacy: PrivacyStatus::default(),
            pulse: SystemPulse::default(),
            hub: ActivityHub::default(),
            battery_devices: Vec::new(),
            live_cards: Vec::new(),
            active_toast: None,
            active_toast_tab: None,
            toast_note: 0,
            notifications_seeded: false,
            zen_synth: ZenNoiseSynth::new(),
            zen_dim: ZenDimOverlay::default(),
            assist: Assist::default(),
            screen: ScreenState::default(),
            drop: None,
            place_changed: false,
            spot_tabs_changed: false,
            relayout: false,
            bg_rx,
            bg_tx,
        }
    }

    /// The island is a screen right now.
    pub fn showing(&self) -> bool {
        self.screen.source.is_some() && !self.screen.aside
    }

    pub fn enabled_tabs(&self) -> Vec<WidgetTab> {
        let has_addons = self.settings.plugins.iter().any(|p| p.enabled)
            || !self.hub.is_empty();
        let mut tabs: Vec<WidgetTab> = WidgetTab::ALL
            .iter()
            .copied()
            .filter(|t| {
                if *t == WidgetTab::Tandem && !self.settings.tandem {
                    false
                } else if *t == WidgetTab::Plugins {
                    has_addons && self.settings.is_widget_enabled(t.key())
                } else {
                    self.settings.is_widget_enabled(t.key())
                }
            })
            .collect();
        if tabs.is_empty() {
            tabs.push(WidgetTab::Live);
        }
        tabs
    }

    pub fn upsert_live_card(&mut self, card: LivePluginCard) {
        if let Some(existing) = self.live_cards.iter_mut().find(|c| c.id == card.id) {
            *existing = card;
        } else {
            self.live_cards.push(card);
        }
    }

    pub fn remove_live_card(&mut self, id: &str) {
        self.live_cards.retain(|c| c.id != id);
    }

    /// Removes expired or dead-process live cards and stale activities.
    /// Returns `true` if any item was removed.
    pub fn prune_stale_cards(&mut self) -> bool {
        let now = jiff::Timestamp::now();
        let before = self.live_cards.len();
        self.live_cards.retain(|c| {
            if c.is_expired(now) {
                return false;
            }
            if let Some(pid) = c.pid
                && !hi_win::system::is_process_alive(pid)
            {
                return false;
            }
            true
        });
        let cards_pruned = self.live_cards.len() != before;
        let acts_pruned = self.hub.prune_stale(now);
        cards_pruned || acts_pruned
    }

    pub fn sync_zen_outputs(&mut self, island_hwnd: isize) {
        self.zen_synth.set(self.focus.effective_noise(), self.focus.noise_volume);
        let dim = self.focus.effective_dim();
        self.zen_dim.set_active(dim, island_hwnd);
        if dim {
            hi_glass::island_win::ensure_topmost(island_hwnd);
        }
    }
}
