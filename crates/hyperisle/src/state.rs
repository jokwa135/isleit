//! Shared runtime state connecting background pollers, IPC, agent pipes, and the GPUI island view.

use std::path::PathBuf;
use std::sync::Arc;

use crossbeam_channel::{Receiver, Sender, unbounded};
use hi_core::agents::ActivityHub;
use hi_core::focus::FocusEngine;
use hi_core::ipc::IpcCommand;
use hi_core::physics::{IslandMotion, IslandPose};
use hi_core::settings::Settings;
use hi_core::stores::{ClipboardStore, InboxStore, NotesStore, ShelfStore};
use hi_win::audio::{AudioSnapshot, ZenNoiseSynth};
use hi_win::media::MediaSnapshot;
use hi_win::privacy::PrivacyStatus;
use hi_win::system::{ForegroundInfo, SystemPulse, ZenDimOverlay};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetTab {
    Media,
    Inbox,
    Focus,
    Clipboard,
    Notes,
    Mixer,
    Shelf,
    Agents,
    Clock,
    Settings,
}

impl WidgetTab {
    pub const ALL: &'static [WidgetTab] = &[
        Self::Media,
        Self::Inbox,
        Self::Focus,
        Self::Clipboard,
        Self::Notes,
        Self::Mixer,
        Self::Shelf,
        Self::Agents,
        Self::Clock,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Media => "Media",
            Self::Inbox => "Inbox",
            Self::Focus => "Focus",
            Self::Clipboard => "Clips",
            Self::Notes => "Notes",
            Self::Mixer => "Mixer",
            Self::Shelf => "Shelf",
            Self::Agents => "Agents",
            Self::Clock => "Clock",
            Self::Settings => "Config",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "media" | "music" => Some(Self::Media),
            "inbox" | "notifications" => Some(Self::Inbox),
            "focus" | "zen" | "timer" => Some(Self::Focus),
            "clipboard" | "clips" => Some(Self::Clipboard),
            "notes" => Some(Self::Notes),
            "mixer" | "volume" | "audio" => Some(Self::Mixer),
            "shelf" | "files" => Some(Self::Shelf),
            "agents" | "claude" => Some(Self::Agents),
            "clock" | "pulse" => Some(Self::Clock),
            "settings" | "config" => Some(Self::Settings),
            _ => None,
        }
    }

    pub fn cycle(self, delta: isize) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0) as isize;
        let len = Self::ALL.len() as isize;
        let next = ((idx + delta) % len + len) % len;
        Self::ALL[next as usize]
    }
}

pub enum BgUpdate {
    Media(MediaSnapshot),
    Audio(AudioSnapshot),
    Privacy(PrivacyStatus),
    Pulse(SystemPulse),
    Foreground(ForegroundInfo),
    ClipboardText(String),
    ClipboardFiles(Vec<String>),
    Notifications(Vec<hi_core::stores::NotificationItem>),
    Ipc(IpcCommand),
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
    pub foreground: ForegroundInfo,
    pub hub: Arc<ActivityHub>,
    pub zen_synth: ZenNoiseSynth,
    pub zen_dim: ZenDimOverlay,
    pub bg_rx: Receiver<BgUpdate>,
    pub bg_tx: Sender<BgUpdate>,
    pub volume_hud_ticks: u32,
    pub status_banner: Option<String>,
    pub last_master_vol: f32,
}

impl IslandRuntime {
    pub fn new(data_dir: PathBuf, hub: Arc<ActivityHub>) -> Self {
        let settings = Settings::load(&data_dir);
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
            active_tab: WidgetTab::Media,
            focus,
            clipboard,
            notes,
            inbox,
            shelf,
            media: MediaSnapshot::default(),
            audio: AudioSnapshot::default(),
            privacy: PrivacyStatus::default(),
            pulse: SystemPulse::default(),
            foreground: ForegroundInfo::default(),
            hub,
            zen_synth: ZenNoiseSynth::new(),
            zen_dim: ZenDimOverlay::default(),
            bg_rx,
            bg_tx,
            volume_hud_ticks: 0,
            status_banner: None,
            last_master_vol: -1.0,
        }
    }

    pub fn desired_compact_width(&self) -> f32 {
        if !self.hub.activities().is_empty() {
            return 340.0;
        }
        if self.hub.active_agent().is_some() {
            return 320.0;
        }
        if self.volume_hud_ticks > 0 {
            return 270.0;
        }
        if self.focus.running {
            return 280.0;
        }
        if self.media.active && self.media.playing {
            return 330.0;
        }
        if self.settings.show_system_pulse {
            return 295.0;
        }
        240.0
    }

    pub fn sync_zen_outputs(&mut self) {
        if self.focus.zen_active {
            self.zen_synth.set(self.focus.noise, self.focus.noise_volume);
            self.zen_dim.set_active(self.focus.dim_screen);
        } else {
            self.zen_synth.set(hi_core::settings::AmbientNoise::Off, 0.0);
            self.zen_dim.set_active(false);
        }
    }
}
