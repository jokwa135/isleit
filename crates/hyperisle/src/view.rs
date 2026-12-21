//! Navisle-faithful Dynamic Island UI rendered over live HyperGlass.
//!
//! Design principles:
//! - Compact pill is ultra-minimal: crisp left icon/art + right time/waveform/dot (zero clutter).
//! - Expanded island dynamically morphs its width & height to fit each activity organically.
//! - Zero text-heavy tab bar: a quiet bottom icon rail with crisp Lucide vector icons (`gpui_kit::component::Icon`).
//! - Clear GPUI surface over the live D3D11 HyperGlass shader so optical refraction & specular rim lead.

use std::time::{Duration, Instant};

use chrono::{FixedOffset, Local, Utc};
use gpui_kit::assets::IconName as L;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hi_core::agents::AgentStatus;
use hi_core::focus::FocusPhase;
use hi_core::ipc::IpcCommand;
use hi_core::physics::{IslandPose, Spring, evaluate_vertical_drag};
use hi_core::settings::{AmbientNoise, IslandShape};
use hi_core::stores::{format_bytes, relative_age};
use hi_glass::{GlassOptions, GlassState, LookParams, Shadow, island_win};
use hi_win::media::MediaAction;

use crate::state::{BgUpdate, IslandRuntime, WidgetTab};
use crate::theme::GlassPalette;

/// Outer transparent GPUI window dimensions (centered at top of primary monitor).
pub const WINDOW_W: f32 = 480.0;
pub const WINDOW_H: f32 = 320.0;

pub struct IslandView {
    pub rt: IslandRuntime,
    hwnd: isize,
    drag_start_y: Option<f32>,
    drag_current_dy: f32,
    pressing: bool,
    dragging_master_vol: bool,
    dragging_app_pid: Option<u32>,
    last_frame: Instant,
    last_second_tick: Instant,
    last_glass_sync: Instant,
    anim_phase: f32,
    clock_phase: f32,
    last_pulse_paint: Instant,
    hovered: bool,
    unhovered_at: Option<Instant>,
    scroll_accum: f32,
    last_scroll_switch: Instant,
    // Seamless motion springs for section crossfade+glide, switcher pill glide, and expand fade
    prev_tab: Option<WidgetTab>,
    transition_dir: f32,
    section_progress: Spring,
    switcher_y: Spring,
    expand_alpha: Spring,
    glass_attached: bool,
    last_hit_rgn: (i32, i32, i32, i32, i32),
    manually_hidden: bool,
    fullscreen_tucked: bool,
    last_active_at: Instant,
}

impl IslandView {
    pub fn new(rt: IslandRuntime, hwnd: isize, cx: &mut Context<Self>) -> Self {
        let initial_idx = WidgetTab::ALL
            .iter()
            .position(|&t| t == rt.active_tab)
            .unwrap_or(0) as f32;
        let mut view = Self {
            rt,
            hwnd,
            drag_start_y: None,
            drag_current_dy: 0.0,
            pressing: false,
            dragging_master_vol: false,
            dragging_app_pid: None,
            last_frame: Instant::now(),
            last_second_tick: Instant::now(),
            last_glass_sync: Instant::now(),
            anim_phase: 0.0,
            clock_phase: 0.0,
            last_pulse_paint: Instant::now(),
            hovered: false,
            unhovered_at: None,
            scroll_accum: 0.0,
            last_scroll_switch: Instant::now() - Duration::from_secs(1),
            prev_tab: None,
            transition_dir: 1.0,
            section_progress: Spring::new(1.0, 360.0, 28.0),
            switcher_y: Spring::new(initial_idx * 10.0, 480.0, 28.0),
            expand_alpha: Spring::new(0.0, 380.0, 28.0),
            glass_attached: false,
            last_hit_rgn: (0, 0, 0, 0, 0),
            manually_hidden: false,
            fullscreen_tucked: false,
            last_active_at: Instant::now(),
        };
        view.attach_or_update_glass(cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let alive = this.update(cx, |v, cx| {
                    v.tick(cx);
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();

        view
    }

    fn effective_dark(&self) -> bool {
        if self.rt.settings.adaptive_tone && hi_glass::state(self.hwnd) == GlassState::Running {
            hi_glass::backdrop_luma(self.hwnd) < 0.58
        } else {
            self.rt.settings.dark_mode
        }
    }

    fn expanded_size(&self) -> (f32, f32) {
        match self.rt.active_tab {
            WidgetTab::Media => (372.0, 148.0),
            WidgetTab::Focus => (372.0, 174.0),
            WidgetTab::Clock => (388.0, 178.0),
            WidgetTab::Mixer => (388.0, 212.0),
            WidgetTab::Settings => (388.0, 192.0),
            WidgetTab::Inbox
            | WidgetTab::Clipboard
            | WidgetTab::Notes
            | WidgetTab::Shelf
            | WidgetTab::Agents => (396.0, 224.0),
        }
    }

    fn compact_width(&self) -> f32 {
        if !self.rt.hub.activities().is_empty() {
            return 280.0;
        }
        if self.rt.hub.active_agent().is_some() {
            return 264.0;
        }
        if self.rt.volume_hud_ticks > 0 {
            return 236.0;
        }
        if self.rt.focus.running {
            return 216.0;
        }
        if self.rt.media.active && self.rt.media.playing {
            return 268.0;
        }
        192.0
    }

    fn attach_or_update_glass(&mut self, cx: &mut Context<Self>) {
        if self.hwnd == 0 {
            return;
        }
        let scale = island_win::dpi_scale(self.hwnd);
        let w = self.rt.motion.width.value;
        let h = self.rt.motion.height.value;
        let top_gap = self.rt.motion.top_gap.value;
        let left_css = (WINDOW_W - w) * 0.5;
        let shape_dev = [left_css * scale, top_gap * scale, w * scale, h * scale];

        // Compute target hit region (update on pose/target change, not 60x/sec during spring motion,
        // so DWM never stutters re-clipping the window mid-animation)
        let tw = self.rt.motion.width.target.max(w);
        let th = self.rt.motion.height.target.max(h);
        let tgap = self.rt.motion.top_gap.target.min(top_gap);
        let tleft_css = (WINDOW_W - tw) * 0.5;
        let pad = if self.rt.settings.silhouette_enabled && self.rt.pose != IslandPose::Tucked {
            (10.0 * scale) as i32
        } else {
            0
        };
        let rgn = (
            (tleft_css * scale) as i32,
            (tgap * scale) as i32,
            (tw * scale) as i32,
            (th * scale) as i32,
            (self.rt.motion.corner_radius.target * scale) as i32 + pad,
        );
        if rgn != self.last_hit_rgn {
            self.last_hit_rgn = rgn;
            let hwnd = self.hwnd;
            let is_notch = self.rt.motion.notch_factor.target > 0.5;
            let top_pad = if is_notch { 0 } else { pad };
            cx.spawn(async move |_, _| {
                island_win::set_hit_region(
                    hwnd,
                    (rgn.0 - pad).max(0),
                    (rgn.1 - top_pad).max(0),
                    rgn.2 + pad * 2,
                    rgn.3 + top_pad + pad,
                    rgn.4,
                    is_notch,
                );
            })
            .detach();
        }

        let opts = GlassOptions {
            dark: self.effective_dark(),
            scale,
            radius_css: self.rt.motion.corner_radius.value,
            shape: shape_dev,
            notch_factor: self.rt.motion.notch_factor.value,
            opacity: if self.rt.settings.glass_enabled && !self.manually_hidden {
                self.rt.motion.opacity.value * self.rt.settings.opacity
            } else {
                0.0
            },
            shadow: Some(Shadow::SOFT),
            silhouette_glow: self.rt.settings.silhouette_enabled.then(|| {
                let [r, g, b] = self.rt.settings.silhouette_rgb();
                [r, g, b, self.rt.settings.silhouette_intensity]
            }),
        };

        if !self.glass_attached && self.rt.settings.glass_enabled {
            hi_glass::set_look(LookParams {
                frost: self.rt.settings.frost,
                tint: self.rt.settings.tint,
                refraction: self.rt.settings.refraction,
                saturation: self.rt.settings.saturation,
            });
            hi_glass::attach(self.hwnd, opts);
            self.glass_attached = true;
        } else if self.glass_attached {
            hi_glass::set_options(self.hwnd, opts);
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut dirty = false;

        while let Ok(msg) = self.rt.bg_rx.try_recv() {
            dirty = true;
            match msg {
                BgUpdate::Media(m) => self.rt.media = m,
                BgUpdate::Audio(a) => {
                    if self.rt.last_master_vol >= 0.0
                        && (a.master_volume - self.rt.last_master_vol).abs() > 0.015
                    {
                        self.rt.volume_hud_ticks = 90;
                    }
                    self.rt.last_master_vol = a.master_volume;
                    self.rt.audio = a;
                }
                BgUpdate::Privacy(p) => self.rt.privacy = p,
                BgUpdate::Pulse(p) => self.rt.pulse = p,
                BgUpdate::Foreground(fg) => {
                    if self.rt.settings.tuck_in_fullscreen {
                        if fg.is_fullscreen && !self.hovered {
                            if self.rt.pose != IslandPose::Tucked {
                                self.rt.pose = IslandPose::Tucked;
                                self.fullscreen_tucked = true;
                            }
                        } else if !fg.is_fullscreen && self.fullscreen_tucked {
                            self.fullscreen_tucked = false;
                            if self.rt.pose == IslandPose::Tucked && !self.manually_hidden {
                                self.rt.pose = IslandPose::Compact;
                            }
                        }
                    }
                    self.rt.foreground = fg;
                }
                BgUpdate::ClipboardText(t) => {
                    self.rt.clipboard.push_text(t);
                }
                BgUpdate::ClipboardFiles(f) => {
                    self.rt.clipboard.push_files(f);
                }
                BgUpdate::Notifications(list) => {
                    for n in list {
                        self.rt.inbox.upsert(n);
                    }
                }
                BgUpdate::Ipc(cmd) => self.handle_ipc(cmd, cx),
                BgUpdate::Tray(act) => self.handle_tray(act, cx),
            }
        }

        if self.rt.volume_hud_ticks > 0 {
            self.rt.volume_hud_ticks -= 1;
            dirty = true;
        }

        if self.last_second_tick.elapsed() >= Duration::from_secs(1) {
            self.last_second_tick = Instant::now();
            let _ = self.rt.focus.tick_second(&self.rt.data_dir);
            dirty = true;
        }

        if self.rt.settings.sync_rustyfiles_glass
            && self.last_glass_sync.elapsed() >= Duration::from_secs(3)
        {
            self.last_glass_sync = Instant::now();
            if self.rt.settings.apply_rustyfiles_glass_sync() {
                hi_glass::set_look(LookParams {
                    frost: self.rt.settings.frost,
                    tint: self.rt.settings.tint,
                    refraction: self.rt.settings.refraction,
                    saturation: self.rt.settings.saturation,
                });
                dirty = true;
            }
        }

        // Reliable Win32 cursor-outside check (WS_EX_NOACTIVATE + SetWindowRgn can miss GPUI on_hover(false))
        if !self.dragging_master_vol
            && self.dragging_app_pid.is_none()
            && self.drag_start_y.is_none()
            && let Some((cx_px, cy_px)) = hi_win::system::cursor_pos()
        {
            let (mon_l, mon_t, mon_w, _) = island_win::primary_monitor_rect();
            let scale = island_win::dpi_scale(self.hwnd);
            let inside = if self.rt.pose == IslandPose::Tucked {
                let trigger_w = (200.0 * scale) as i32;
                let left = mon_l + (mon_w - trigger_w) / 2;
                let right = left + trigger_w;
                let top = mon_t;
                let bottom = mon_t + (10.0 * scale) as i32;
                cx_px >= left && cx_px <= right && cy_px >= top && cy_px <= bottom
            } else {
                let pill_w = (self.rt.motion.width.value * scale) as i32;
                let pill_h = (self.rt.motion.height.value * scale) as i32;
                let gap = (self.rt.motion.top_gap.value * scale) as i32;
                let left = mon_l + (mon_w - pill_w) / 2 - 6;
                let right = left + pill_w + 12;
                let top = mon_t + gap - 4;
                let bottom = top + pill_h + 10;
                cx_px >= left && cx_px <= right && cy_px >= top && cy_px <= bottom
            };
            if inside {
                self.last_active_at = Instant::now();
                if self.rt.pose == IslandPose::Tucked && !self.manually_hidden {
                    self.hovered = true;
                    self.rt.pose = IslandPose::Compact;
                    dirty = true;
                }
            } else if self.hovered {
                self.hovered = false;
                self.last_active_at = Instant::now();
                if self.rt.pose == IslandPose::Expanded && self.unhovered_at.is_none() {
                    self.unhovered_at = Some(Instant::now());
                }
                dirty = true;
            } else if self.rt.pose == IslandPose::Expanded && self.unhovered_at.is_none() {
                self.unhovered_at = Some(Instant::now());
            }
        }

        if self.rt.pose == IslandPose::Expanded
            && !self.hovered
            && let Some(left_at) = self.unhovered_at
            && left_at.elapsed() >= Duration::from_millis(450)
        {
            self.rt.pose = if self.rt.settings.tuck_in_fullscreen && self.rt.foreground.is_fullscreen {
                self.fullscreen_tucked = true;
                IslandPose::Tucked
            } else {
                IslandPose::Compact
            };
            self.unhovered_at = None;
            self.last_active_at = Instant::now();
            dirty = true;
        }

        // Auto-hide smoothly into top edge when idle and not hovered
        if self.rt.settings.auto_hide
            && !self.manually_hidden
            && !self.hovered
            && self.rt.pose == IslandPose::Compact
            && self.rt.volume_hud_ticks == 0
            && self.last_active_at.elapsed()
                >= Duration::from_secs(self.rt.settings.auto_rehide_secs.max(1) as u64)
        {
            self.rt.pose = IslandPose::Tucked;
            dirty = true;
        }

        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();

        if self.rt.media.active && self.rt.media.playing {
            self.anim_phase = (self.anim_phase + dt * 5.2) % (std::f32::consts::TAU);
            dirty = true;
        }

        // Living mini-screen heartbeat: smooth 1 Hz colon pulse + 0.5 Hz micro-LED breath
        if !self.manually_hidden && self.rt.pose != IslandPose::Tucked {
            self.clock_phase = (self.clock_phase + dt * std::f32::consts::TAU) % (std::f32::consts::TAU * 2.0);
            if self.last_pulse_paint.elapsed() >= Duration::from_millis(45) {
                self.last_pulse_paint = Instant::now();
                dirty = true;
            }
        }

        let mut cw = self.compact_width();
        let es = self.expanded_size();
        // Hover anticipation bloom + tactile press squish (like Navisle's FollowHover + PressMotion)
        if self.rt.pose == IslandPose::Compact {
            if self.hovered {
                cw += 22.0;
            }
            if self.pressing {
                cw -= 8.0;
            }
        }
        self.rt
            .motion
            .set_pose_sized(self.rt.pose, self.rt.settings.shape, cw, es);
        if self.rt.pose == IslandPose::Compact && self.hovered && !self.pressing {
            self.rt.motion.height.set_target(38.0);
        } else if self.rt.pose == IslandPose::Compact && self.pressing {
            self.rt.motion.height.set_target(32.0);
        }
        // Live liquid drag suction while pulling the notch down or pushing up
        if self.drag_start_y.is_some() && self.drag_current_dy.abs() > 2.0 {
            let pull = self.drag_current_dy.clamp(-24.0, 42.0);
            if self.rt.pose == IslandPose::Compact {
                if pull > 0.0 {
                    let t = (pull / 36.0).clamp(0.0, 1.0);
                    self.rt.motion.top_gap.set_target(t * 14.0);
                    self.rt.motion.notch_factor.set_target(1.0 - t);
                } else {
                    self.rt.motion.height.set_target((34.0 + pull * 0.7).max(10.0));
                }
            }
        }
        let was_settled = self.rt.motion.is_settled()
            && self.section_progress.is_settled()
            && self.switcher_y.is_settled()
            && self.expand_alpha.is_settled();

        self.rt.motion.step(dt);

        // Advance section crossfade+glide, switcher pill glide, and expand opacity springs
        self.expand_alpha
            .set_target(if self.rt.pose == IslandPose::Expanded { 1.0 } else { 0.0 });
        self.section_progress.step(dt);
        self.switcher_y.step(dt);
        self.expand_alpha.step(dt);
        if self.section_progress.is_settled() && self.section_progress.value >= 0.99 {
            self.prev_tab = None;
        }

        let now_settled = self.rt.motion.is_settled()
            && self.section_progress.is_settled()
            && self.switcher_y.is_settled()
            && self.expand_alpha.is_settled();
        if !was_settled || !now_settled {
            dirty = true;
        }

        if dirty {
            self.attach_or_update_glass(cx);
            cx.notify();
        }
    }

    pub fn apply_external_settings(&mut self, next: hi_core::settings::Settings, cx: &mut Context<Self>) {
        self.rt.settings = next;
        let tabs = self.enabled_tabs();
        if !tabs.contains(&self.rt.active_tab) {
            if let Some(&first) = tabs.first() {
                self.rt.active_tab = first;
            }
        }
        let idx = tabs
            .iter()
            .position(|&t| t == self.rt.active_tab)
            .unwrap_or(0) as f32;
        self.switcher_y.set_target(idx * 10.0);
        hi_glass::set_look(LookParams {
            frost: self.rt.settings.frost,
            tint: self.rt.settings.tint,
            refraction: self.rt.settings.refraction,
            saturation: self.rt.settings.saturation,
        });
        self.attach_or_update_glass(cx);
        cx.notify();
    }

    fn enabled_tabs(&self) -> Vec<WidgetTab> {
        WidgetTab::ALL
            .iter()
            .copied()
            .filter(|&t| match t {
                WidgetTab::Media => self.rt.settings.is_widget_enabled("media"),
                WidgetTab::Inbox => self.rt.settings.is_widget_enabled("inbox"),
                WidgetTab::Focus => self.rt.settings.is_widget_enabled("focus"),
                WidgetTab::Clipboard => self.rt.settings.is_widget_enabled("clipboard"),
                WidgetTab::Notes => self.rt.settings.is_widget_enabled("notes"),
                WidgetTab::Mixer => self.rt.settings.is_widget_enabled("mixer"),
                WidgetTab::Shelf => self.rt.settings.is_widget_enabled("shelf"),
                WidgetTab::Agents => self.rt.settings.is_widget_enabled("agents"),
                WidgetTab::Clock => self.rt.settings.is_widget_enabled("clock"),
                WidgetTab::Settings => true,
            })
            .collect()
    }

    fn open_settings(&self, cx: &mut Context<Self>) {
        log::info!("HyperIsle: open_settings requested");
        let dir = self.rt.data_dir.clone();
        let s = self.rt.settings.clone();
        let weak = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            let _ = cx.update(|cx| {
                crate::settings_win::open_settings_window(dir, s, weak, cx);
            });
        })
        .detach();
    }

    fn handle_tray(&mut self, act: hi_win::tray::TrayAction, cx: &mut Context<Self>) {
        use hi_win::tray::TrayAction;
        match act {
            TrayAction::Toggle => {
                if self.manually_hidden {
                    self.manually_hidden = false;
                    island_win::set_visible(self.hwnd, true);
                    self.rt.pose = IslandPose::Compact;
                } else {
                    self.rt.pose = match self.rt.pose {
                        IslandPose::Expanded => IslandPose::Compact,
                        _ => IslandPose::Expanded,
                    };
                }
            }
            TrayAction::OpenSettings => self.open_settings(cx),
            TrayAction::Tuck => {
                self.manually_hidden = !self.manually_hidden;
                if self.manually_hidden {
                    self.rt.pose = IslandPose::Tucked;
                    island_win::set_visible(self.hwnd, false);
                } else {
                    island_win::set_visible(self.hwnd, true);
                    self.rt.pose = IslandPose::Compact;
                }
            }
            TrayAction::OpenPluginsDir => {
                let dir = self.rt.data_dir.join("plugins");
                let _ = std::fs::create_dir_all(&dir);
                hi_win::system::shell_open(&dir.display().to_string());
            }
            TrayAction::Quit => {
                hi_glass::detach(self.hwnd);
                std::process::exit(0);
            }
        }
    }

    fn handle_ipc(&mut self, cmd: IpcCommand, cx: &mut Context<Self>) {
        match cmd {
            IpcCommand::Show => {
                self.manually_hidden = false;
                island_win::set_visible(self.hwnd, true);
                if self.rt.pose == IslandPose::Tucked {
                    self.rt.pose = IslandPose::Compact;
                }
            }
            IpcCommand::Hide => {
                self.manually_hidden = true;
                self.rt.pose = IslandPose::Tucked;
                island_win::set_visible(self.hwnd, false);
            }
            IpcCommand::Toggle => {
                if self.manually_hidden {
                    self.manually_hidden = false;
                    island_win::set_visible(self.hwnd, true);
                    self.rt.pose = IslandPose::Compact;
                } else {
                    self.rt.pose = match self.rt.pose {
                        IslandPose::Expanded => IslandPose::Compact,
                        _ => IslandPose::Expanded,
                    };
                }
            }
            IpcCommand::OpenSettings => self.open_settings(cx),
            IpcCommand::SetWidget(w) => {
                if let Some(tab) = WidgetTab::from_name(&w) {
                    self.switch_tab(tab, 1.0);
                    self.rt.pose = IslandPose::Expanded;
                }
            }
            IpcCommand::ShelfAdd(paths) => {
                if self.rt.shelf.add_paths(&paths) > 0 {
                    self.switch_tab(WidgetTab::Shelf, 1.0);
                    self.rt.pose = IslandPose::Expanded;
                }
            }
            IpcCommand::ActivityUpdate(act) => self.rt.hub.upsert_activity(act),
            IpcCommand::ActivityClear(id) => self.rt.hub.remove_activity(&id),
            IpcCommand::SyncGlass {
                frost,
                tint,
                refraction,
                saturation,
                dark,
            } => {
                if let Some(v) = frost {
                    self.rt.settings.frost = v.clamp(0.0, 1.0);
                }
                if let Some(v) = tint {
                    self.rt.settings.tint = v.clamp(0.0, 1.0);
                }
                if let Some(v) = refraction {
                    self.rt.settings.refraction = v.clamp(0.0, 1.0);
                }
                if let Some(v) = saturation {
                    self.rt.settings.saturation = v.clamp(0.0, 1.0);
                }
                if let Some(d) = dark {
                    self.rt.settings.dark_mode = d;
                }
                hi_glass::set_look(LookParams {
                    frost: self.rt.settings.frost,
                    tint: self.rt.settings.tint,
                    refraction: self.rt.settings.refraction,
                    saturation: self.rt.settings.saturation,
                });
            }
            IpcCommand::AgentEvent(ev) => self.rt.hub.record_event(ev),
        }
    }

    fn switch_tab(&mut self, next: WidgetTab, explicit_dir: f32) {
        if next == self.rt.active_tab {
            return;
        }
        let tabs = self.enabled_tabs();
        let old_idx = tabs
            .iter()
            .position(|&t| t == self.rt.active_tab)
            .unwrap_or(0) as isize;
        let new_idx = tabs
            .iter()
            .position(|&t| t == next)
            .unwrap_or(0) as isize;
        self.prev_tab = Some(self.rt.active_tab);
        self.rt.active_tab = next;
        self.transition_dir = if explicit_dir != 0.0 {
            explicit_dir
        } else if new_idx >= old_idx {
            1.0
        } else {
            -1.0
        };
        self.section_progress.snap(0.0);
        self.section_progress.set_target(1.0);
        self.switcher_y.set_target(new_idx as f32 * 10.0);
        if next == WidgetTab::Inbox {
            self.rt.inbox.mark_all_read();
        }
    }

    fn colon_alpha(&self) -> f32 {
        // Smooth 1 Hz OLED heartbeat: stays bright for most of the second, then breathes cleanly down to 0.16
        let wave = (self.clock_phase.cos() * 0.5 + 0.5).clamp(0.0, 1.0);
        0.16 + 0.84 * wave.powf(0.75)
    }

    fn led_alpha(&self) -> f32 {
        let wave = ((self.clock_phase * 0.5).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        0.48 + 0.52 * wave
    }

    /// Renders `HH:MM` or `MM:SS` with a living, smoothly blinking dual-dot hardware colon (perfectly centered, zero jitter).
    fn glow_clock_time(
        &self,
        left: impl Into<SharedString>,
        right: impl Into<SharedString>,
        size_px: f32,
        weight: FontWeight,
        color: Hsla,
        p: &GlassPalette,
    ) -> AnyElement {
        let alpha = self.colon_alpha();
        let dot_sz = (size_px * 0.16).clamp(2.0, 4.5);
        let dot_gap = (size_px * 0.22).clamp(2.5, 6.5);
        let colon_w = (size_px * 0.46).clamp(6.0, 14.0);
        div()
            .flex()
            .items_center()
            .child(self.glow_label(left, size_px, weight, color, p))
            .child(
                div()
                    .w(px(colon_w))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(dot_gap))
                    .opacity(alpha)
                    .child(div().size(px(dot_sz)).rounded_full().bg(color))
                    .child(div().size(px(dot_sz)).rounded_full().bg(color)),
            )
            .child(self.glow_label(right, size_px, weight, color, p))
            .into_any_element()
    }

    fn save_settings(&self) {
        let _ = self.rt.settings.save(&self.rt.data_dir);
    }

    fn glow_color(&self, _p: &GlassPalette) -> Hsla {
        let [r, g, b] = self.rt.settings.font_glow_rgb();
        let rb = (r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let gb = (g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let bb = (b.clamp(0.0, 1.0) * 255.0).round() as u32;
        let a = (self.rt.settings.font_glow_intensity.clamp(0.0, 1.0) * 220.0).round() as u32;
        rgba((rb << 24) | (gb << 16) | (bb << 8) | a).into()
    }

    /// Renders crisp text with a luminous multi-layer halo when `font_glow` is enabled.
    fn glow_label(
        &self,
        text: impl Into<SharedString>,
        size_px: f32,
        weight: FontWeight,
        color: Hsla,
        p: &GlassPalette,
    ) -> AnyElement {
        let text: SharedString = text.into();
        let intensity = self.rt.settings.font_glow_intensity.clamp(0.0, 1.0);
        if !self.rt.settings.font_glow || intensity <= 0.01 {
            return div()
                .whitespace_nowrap()
                .text_size(px(size_px))
                .font_weight(weight)
                .text_color(color)
                .child(text)
                .into_any_element();
        }
        let glow = self.glow_color(p);
        let mut soft = glow;
        soft.a = glow.a * 0.50;
        let spread = 0.5 + intensity * 0.9;
        div()
            .relative()
            .whitespace_nowrap()
            .child(
                div()
                    .absolute()
                    .left(px(-spread))
                    .top(px(0.0))
                    .whitespace_nowrap()
                    .text_size(px(size_px))
                    .font_weight(weight)
                    .text_color(soft)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(spread))
                    .top(px(0.0))
                    .whitespace_nowrap()
                    .text_size(px(size_px))
                    .font_weight(weight)
                    .text_color(soft)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(-spread))
                    .whitespace_nowrap()
                    .text_size(px(size_px))
                    .font_weight(weight)
                    .text_color(soft)
                    .child(text.clone()),
            )
            .child(
                div()
                    .absolute()
                    .left(px(0.0))
                    .top(px(spread))
                    .whitespace_nowrap()
                    .text_size(px(size_px))
                    .font_weight(weight)
                    .text_color(glow)
                    .child(text.clone()),
            )
            .child(
                div()
                    .relative()
                    .whitespace_nowrap()
                    .text_size(px(size_px))
                    .font_weight(weight)
                    .text_color(color)
                    .child(text),
            )
            .into_any_element()
    }

    // ----------------------------------------------------------------------- Compact Pill (Navisle minimal)

    fn render_compact(&self, p: &GlassPalette) -> AnyElement {
        let activities = self.rt.hub.activities();
        let active_agent = self.rt.hub.active_agent();

        // 1. Live Rustyfiles / HyperDownload activity
        if let Some(act) = activities.first() {
            let pct = (act.progress.clamp(0.0, 1.0) * 100.0) as u32;
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_3p5()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(L::Download).size(px(13.0)).text_color(p.accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(truncate(&act.label, 20)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(format!("{pct}%")),
                )
                .into_any_element();
        }

        // 2. Active coding agent
        if let Some(agent) = active_agent {
            let dot = match agent.status {
                AgentStatus::WaitingForInput => p.amber,
                AgentStatus::Working => p.accent,
                AgentStatus::Error => p.red,
                _ => p.green,
            };
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_3p5()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(L::Terminal).size(px(13.0)).text_color(dot))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.ink)
                                .child(truncate(agent.kind.display_name(), 16)),
                        ),
                )
                .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(dot))
                .into_any_element();
        }

        // 3. Volume HUD
        if self.rt.volume_hud_ticks > 0 {
            let icon = if self.rt.audio.master_muted {
                L::VolumeX
            } else {
                L::Volume2
            };
            return div()
                .flex()
                .items_center()
                .w_full()
                .h_full()
                .px_3p5()
                .gap_2p5()
                .child(Icon::new(icon).size(px(14.0)).text_color(p.ink))
                .child(
                    div()
                        .flex_1()
                        .h(px(4.0))
                        .rounded_full()
                        .bg(p.track_bg)
                        .child(
                            div()
                                .h_full()
                                .w(relative(self.rt.audio.master_volume.clamp(0.0, 1.0)))
                                .rounded_full()
                                .bg(p.ink),
                        ),
                )
                .into_any_element();
        }

        // 4. Active Focus Timer
        if self.rt.focus.running {
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_3p5()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1p5()
                        .child(Icon::new(L::Timer).size(px(13.0)).text_color(p.green))
                        .child(
                            div()
                                .text_xs()
                                .text_color(p.ink_secondary)
                                .child(if self.rt.focus.zen_active { "Zen" } else { "Focus" }),
                        ),
                )
                .child({
                    let rem = self.rt.focus.formatted_remaining();
                    let (mm, ss) = rem.split_once(':').unwrap_or((&rem, "00"));
                    self.glow_clock_time(mm.to_string(), ss.to_string(), 12.0, FontWeight::SEMIBOLD, p.ink, p)
                })
                .into_any_element();
        }

        // 5. Now Playing compact pill: artwork chip on left, animated AudioMeter bars on right
        if self.rt.media.active && self.rt.media.playing {
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_3()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size(px(20.0))
                                .rounded(px(6.0))
                                .bg(p.accent_soft)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Icon::new(L::Music).size(px(11.0)).text_color(p.accent)),
                        )
                        .child(self.glow_label(
                            truncate(&self.rt.media.title, 18),
                            12.0,
                            FontWeight::MEDIUM,
                            p.ink,
                            p,
                        )),
                )
                .child(self.audio_meter(p, 5))
                .into_any_element();
        }

        // 6. Clean Resting Notch / Pill: crisp date on left, time + subtle privacy/unread dots on right
        let now = Local::now();
        let unread = self.rt.inbox.unread_count();
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h_full()
            .px_4()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(crate::components::animated_clock_icon(14.0, p))
                    .child(self.glow_label(
                        now.format("%a %d").to_string(),
                        12.0,
                        FontWeight::NORMAL,
                        p.ink_secondary,
                        p,
                    ))
                    .when(self.rt.privacy.cam_in_use, |el| {
                        el.child(div().size(px(6.0)).rounded_full().bg(p.green).opacity(self.led_alpha()))
                    })
                    .when(self.rt.privacy.mic_in_use, |el| {
                        el.child(div().size(px(6.0)).rounded_full().bg(p.amber).opacity(self.led_alpha()))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(self.glow_clock_time(
                        now.format("%H").to_string(),
                        now.format("%M").to_string(),
                        12.0,
                        FontWeight::SEMIBOLD,
                        p.ink,
                        p,
                    ))
                    .when(unread > 0, |el| {
                        el.child(div().size(px(6.0)).rounded_full().bg(p.accent).opacity(self.led_alpha()))
                    }),
            )
            .into_any_element()
    }

    fn audio_meter(&self, p: &GlassPalette, bars: usize) -> AnyElement {
        crate::components::spectrum_visualizer(self.anim_phase, self.rt.media.playing, bars, 14.0, p)
    }

    // ----------------------------------------------------------------------- Expanded Island (Seamless crossfade + glide + gliding dot pill)

    fn render_tab_body(&self, tab: WidgetTab, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        match tab {
            WidgetTab::Media => self.render_media(p, cx),
            WidgetTab::Inbox => self.render_inbox(p, cx),
            WidgetTab::Focus => self.render_focus(p, cx),
            WidgetTab::Clipboard => self.render_clipboard(p, cx),
            WidgetTab::Notes => self.render_notes(p, cx),
            WidgetTab::Mixer => self.render_mixer(p, cx),
            WidgetTab::Shelf => self.render_shelf(p, cx),
            WidgetTab::Agents => self.render_agents(p, cx),
            WidgetTab::Clock => self.render_clock(p),
            WidgetTab::Settings => self.render_settings(p, cx),
        }
    }

    fn render_expanded(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let active = self.rt.active_tab;
        let prog = self.section_progress.value.clamp(0.0, 1.0);
        let exp_a = self.expand_alpha.value.clamp(0.0, 1.0);
        let dir = self.transition_dir;

        // Incoming view glides smoothly into place + fades in
        let in_offset_y = (1.0 - prog) * 20.0 * dir + (1.0 - exp_a) * 10.0;
        let in_opacity = prog * exp_a;
        let current_layer = div()
            .absolute()
            .inset_0()
            .pl_4()
            .pr_2()
            .pt(px((14.0 + in_offset_y).max(0.0)))
            .pb_3p5()
            .opacity(in_opacity)
            .overflow_hidden()
            .child(self.render_tab_body(active, p, cx));

        // Outgoing view simultaneously glides away + fades out (zero hard snap)
        let outgoing_layer = self.prev_tab.filter(|&pt| pt != active && prog < 0.98).map(|pt| {
            let out_offset_y = -prog * 16.0 * dir;
            let out_opacity = ((1.0 - prog) * exp_a).clamp(0.0, 1.0);
            div()
                .absolute()
                .inset_0()
                .pl_4()
                .pr_2()
                .pt(px((14.0 + out_offset_y).max(0.0)))
                .pb_3p5()
                .opacity(out_opacity)
                .overflow_hidden()
                .child(self.render_tab_body(pt, p, cx))
        });

        // Right-edge vertical dot switcher with a liquid spring-gliding active pill marker
        let enabled_tabs = self.enabled_tabs();
        let total_h = (enabled_tabs.len().saturating_sub(1) as f32) * 10.0 + 12.0;
        let marker_y = self.switcher_y.value.clamp(0.0, (total_h - 12.0).max(0.0));

        let dot_switcher = div()
            .flex()
            .items_center()
            .justify_center()
            .pr_2()
            .pl_0p5()
            .h_full()
            .opacity(exp_a)
            .child(
                div()
                    .relative()
                    .w(px(18.0))
                    .h(px(total_h))
                    .children(enabled_tabs.into_iter().enumerate().map(|(i, tab)| {
                        div()
                            .id(SharedString::from(format!("dot-{}", tab.label())))
                            .absolute()
                            .left(px(0.0))
                            .top(px(i as f32 * 10.0))
                            .w(px(18.0))
                            .h(px(10.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.switch_tab(tab, 0.0);
                                log::info!("hyperisle dot click -> {:?}", tab);
                                cx.notify();
                            }))
                            .child(div().size(px(4.0)).rounded_full().bg(p.ink_muted))
                    }))
                    .child(
                        div()
                            .absolute()
                            .left(px(7.0))
                            .top(px(marker_y))
                            .w(px(4.0))
                            .h(px(12.0))
                            .rounded_full()
                            .bg(p.ink),
                    ),
            );

        div()
            .flex()
            .items_center()
            .w_full()
            .h_full()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .overflow_hidden()
                    .children(outgoing_layer)
                    .child(current_layer),
            )
            .child(dot_switcher)
            .into_any_element()
    }

    fn render_media(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.rt.media;
        let ratio = if m.duration_secs > 1.0 {
            (m.position_secs / m.duration_secs).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .size(px(52.0))
                                    .rounded(px(14.0))
                                    .bg(p.accent_soft)
                                    .border_1()
                                    .border_color(p.accent_border)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(Icon::new(L::Music).size(px(22.0)).text_color(p.accent)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(self.glow_label(
                                        if m.active {
                                            truncate(&m.title, 28)
                                        } else {
                                            "Not Playing".into()
                                        },
                                        14.0,
                                        FontWeight::SEMIBOLD,
                                        p.ink,
                                        p,
                                    ))
                                    .child(self.glow_label(
                                        if m.active {
                                            truncate(&m.artist, 30)
                                        } else {
                                            "Waiting for media".into()
                                        },
                                        12.0,
                                        FontWeight::NORMAL,
                                        p.ink_secondary,
                                        p,
                                    )),
                            ),
                    )
                    .child(crate::components::spectrum_visualizer(self.anim_phase, m.active && m.playing, 7, 16.0, p)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id("m-seek")
                            .w_full()
                            .py_1()
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(|v, ev: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                if v.rt.media.duration_secs > 1.0 {
                                    let bar_left = (WINDOW_W - 372.0) * 0.5 + 16.0;
                                    let bar_w: f32 = 372.0 - 16.0 - 8.0 - 26.0;
                                    let frac = ((f32::from(ev.position.x) - bar_left) / bar_w.max(40.0)).clamp(0.0, 1.0);
                                    let target = frac as f64 * v.rt.media.duration_secs;
                                    v.rt.media.position_secs = target;
                                    cx.notify();
                                    std::thread::spawn(move || hi_win::media::send_media_action(MediaAction::Seek(target)));
                                }
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .h(px(4.0))
                                    .rounded_full()
                                    .bg(p.track_bg)
                                    .child(div().h_full().w(relative(ratio)).rounded_full().bg(p.ink)),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(self.glow_label(
                                fmt_mmss(m.position_secs as u32),
                                12.0,
                                FontWeight::NORMAL,
                                p.ink_muted,
                                p,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon_circle("m-prev", L::SkipBack, 30.0, 14.0, false, p, cx.listener(|_, _, _, _| {
                                        std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::Prev));
                                    })))
                                    .child(icon_circle(
                                        "m-pp",
                                        if m.playing { L::Pause } else { L::Play },
                                        34.0,
                                        15.0,
                                        true,
                                        p,
                                        cx.listener(|v, _, _, cx| {
                                            v.rt.media.playing = !v.rt.media.playing;
                                            cx.notify();
                                            std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::PlayPause));
                                        }),
                                    ))
                                    .child(icon_circle("m-next", L::SkipForward, 30.0, 14.0, false, p, cx.listener(|_, _, _, _| {
                                        std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::Next));
                                    }))),
                            )
                            .child(self.glow_label(
                                fmt_mmss(m.duration_secs as u32),
                                12.0,
                                FontWeight::NORMAL,
                                p.ink_muted,
                                p,
                            )),
                    ),
            )
            .into_any_element()
    }

    fn render_focus(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let f = &self.rt.focus;
        let subtitle = match f.phase {
            FocusPhase::Idle => format!("Session {} of {}", f.session_index, f.cycles),
            FocusPhase::Work => format!("Focus · {} of {}", f.session_index, f.cycles),
            FocusPhase::ShortBreak => "Short Break".into(),
            FocusPhase::LongBreak => "Long Break".into(),
        };

        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(crate::components::focus_progress_ring(
                                f.progress(),
                                36.0,
                                p,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child({
                                        let rem = f.formatted_remaining();
                                        let (mm, ss) = rem.split_once(':').unwrap_or((&rem, "00"));
                                        self.glow_clock_time(mm.to_string(), ss.to_string(), 28.0, FontWeight::BOLD, p.ink, p)
                                    })
                                    .child(self.glow_label(
                                        subtitle,
                                        12.0,
                                        FontWeight::NORMAL,
                                        p.ink_secondary,
                                        p,
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon_circle(
                                "f-play",
                                if f.running { L::Pause } else { L::Play },
                                36.0,
                                15.0,
                                true,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.toggle_start_pause();
                                    cx.notify();
                                }),
                            ))
                            .child(icon_circle(
                                "f-skip",
                                L::SkipForward,
                                30.0,
                                13.0,
                                false,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.skip_phase();
                                    cx.notify();
                                }),
                            ))
                            .child(icon_circle(
                                "f-reset",
                                L::RotateCcw,
                                30.0,
                                13.0,
                                false,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.reset();
                                    cx.notify();
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.0))
                    .rounded_full()
                    .bg(p.track_bg)
                    .child(div().h_full().w(relative(f.progress().clamp(0.0, 1.0))).rounded_full().bg(p.green)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(soft_chip(
                                "zen-on",
                                if f.zen_active { "Zen On" } else { "Zen" },
                                f.zen_active,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.zen_active = !v.rt.focus.zen_active;
                                    v.rt.sync_zen_outputs();
                                    cx.notify();
                                }),
                            ))
                            .child(soft_chip(
                                "zen-dim",
                                "Dim",
                                f.dim_screen,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.dim_screen = !v.rt.focus.dim_screen;
                                    v.rt.settings.zen_dim_screen = v.rt.focus.dim_screen;
                                    v.rt.sync_zen_outputs();
                                    v.save_settings();
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .children(
                                [
                                    (AmbientNoise::Off, "Off"),
                                    (AmbientNoise::White, "White"),
                                    (AmbientNoise::Pink, "Pink"),
                                    (AmbientNoise::Brown, "Brown"),
                                ]
                                .into_iter()
                                .map(|(n, lbl)| {
                                    soft_chip(
                                        SharedString::from(format!("zn-{lbl}")),
                                        lbl,
                                        f.noise == n,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.focus.noise = n;
                                            v.rt.settings.zen_noise = n;
                                            v.rt.focus.zen_active = n != AmbientNoise::Off;
                                            v.rt.sync_zen_outputs();
                                            v.save_settings();
                                            cx.notify();
                                        }),
                                    )
                                }),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_mixer(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.rt.audio;
        let apps: Vec<_> = a.app_sessions.iter().take(4).cloned().collect();
        let master_pct = (a.master_volume * 100.0).round() as u32;

        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2p5()
                    .child(
                        div()
                            .id("mx-mute")
                            .size(px(28.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if !a.master_muted { p.accent_soft } else { p.lens_fill })
                            .border_1()
                            .border_color(if !a.master_muted { p.accent_border } else { p.lens_border })
                            .hover(|s| s.bg(p.lens_hover))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(|v, _, _, cx| {
                                cx.stop_propagation();
                                v.rt.audio.master_muted = !v.rt.audio.master_muted;
                                cx.notify();
                                std::thread::spawn(hi_win::audio::toggle_master_mute);
                            }))
                            .child(crate::components::animated_speaker_icon(
                                a.master_volume,
                                a.master_muted,
                                self.clock_phase,
                                16.0,
                                p,
                            )),
                    )
                    .child(self.master_volume_slider(a.master_volume, master_pct, p, cx))
                    .child(icon_circle(
                        "mx-mic",
                        if a.mic_muted { L::MicOff } else { L::Mic },
                        28.0,
                        14.0,
                        !a.mic_muted,
                        p,
                        cx.listener(|v, _, _, cx| {
                            v.rt.audio.mic_muted = !v.rt.audio.mic_muted;
                            cx.notify();
                            std::thread::spawn(hi_win::audio::toggle_mic_mute);
                        }),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(apps.into_iter().map(|s| {
                        let pid = s.pid;
                        let vol = s.volume;
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2p5()
                            .child(
                                div()
                                    .w(px(96.0))
                                    .child(self.glow_label(
                                        truncate(&s.name, 14),
                                        12.0,
                                        FontWeight::NORMAL,
                                        p.ink_secondary,
                                        p,
                                    )),
                            )
                            .child(
                                div()
                                    .id(SharedString::from(format!("app-bar-{pid}")))
                                    .flex_1()
                                    .h(px(18.0))
                                    .rounded_full()
                                    .bg(p.track_bg)
                                    .border_1()
                                    .border_color(p.hairline)
                                    .overflow_hidden()
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        v.dragging_app_pid = Some(pid);
                                        let frac = app_slider_frac(f32::from(ev.position.x));
                                        if let Some(sess) = v.rt.audio.app_sessions.iter_mut().find(|s| s.pid == pid) {
                                            sess.volume = frac;
                                        }
                                        std::thread::spawn(move || hi_win::audio::set_app_volume(pid, frac));
                                        cx.notify();
                                    }))
                                    .on_mouse_move(cx.listener(move |v, ev: &MouseMoveEvent, _, cx| {
                                        if v.dragging_app_pid == Some(pid) && ev.pressed_button == Some(MouseButton::Left) {
                                            let frac = app_slider_frac(f32::from(ev.position.x));
                                            if let Some(sess) = v.rt.audio.app_sessions.iter_mut().find(|s| s.pid == pid) {
                                                sess.volume = frac;
                                            }
                                            std::thread::spawn(move || hi_win::audio::set_app_volume(pid, frac));
                                            cx.notify();
                                        }
                                    }))
                                    .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| {
                                        cx.stop_propagation();
                                        v.dragging_app_pid = None;
                                    }))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(vol.clamp(0.0, 1.0)))
                                            .rounded_full()
                                            .bg(p.accent_soft),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(32.0))
                                    .child(self.glow_label(
                                        format!("{}%", (vol * 100.0).round() as u32),
                                        12.0,
                                        FontWeight::NORMAL,
                                        p.ink_muted,
                                        p,
                                    )),
                            )
                    })),
            )
            .into_any_element()
    }

    fn master_volume_slider(
        &self,
        val: f32,
        pct: u32,
        p: &GlassPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id("mx-master")
            .flex_1()
            .h(px(28.0))
            .rounded_full()
            .bg(p.track_bg)
            .border_1()
            .border_color(p.lens_border)
            .overflow_hidden()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, cx.listener(|v, ev: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                v.dragging_master_vol = true;
                let frac = master_slider_frac(f32::from(ev.position.x));
                v.rt.audio.master_volume = frac;
                v.rt.audio.master_muted = false;
                log::info!("hyperisle master_vol -> {:.0}%", frac * 100.0);
                std::thread::spawn(move || hi_win::audio::set_master_volume(frac));
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, cx| {
                if v.dragging_master_vol && ev.pressed_button == Some(MouseButton::Left) {
                    let frac = master_slider_frac(f32::from(ev.position.x));
                    v.rt.audio.master_volume = frac;
                    std::thread::spawn(move || hi_win::audio::set_master_volume(frac));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| {
                cx.stop_propagation();
                v.dragging_master_vol = false;
            }))
            .relative()
            .child(
                div()
                    .h_full()
                    .w(relative(val.clamp(0.0, 1.0)))
                    .rounded_full()
                    .bg(p.accent_soft),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .child(self.glow_label("Master", 12.0, FontWeight::SEMIBOLD, p.ink, p))
                    .child(self.glow_label(format!("{pct}%"), 12.0, FontWeight::SEMIBOLD, p.ink, p)),
            )
            .into_any_element()
    }

    fn render_inbox(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.inbox.items.iter().take(4).cloned().collect();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.glow_label("Inbox", 12.0, FontWeight::SEMIBOLD, p.ink_secondary, p))
                    .when(!items.is_empty(), |el| {
                        el.child(soft_chip("inb-clr", "Clear", false, p, cx.listener(|v, _, _, cx| {
                            v.rt.inbox.clear();
                            cx.notify();
                        })))
                    }),
            )
            .child(if items.is_empty() {
                empty_state(L::Bell, "No notifications", p)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.into_iter().map(|n| {
                        let id = n.id;
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(10.0))
                            .hover(|s| s.bg(p.lens_hover))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(p.ink)
                                            .child(format!("{} · {}", n.app_name, truncate(&n.title, 28))),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.ink_muted)
                                            .child(truncate(&n.body, 42)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(div().text_xs().text_color(p.ink_muted).child(relative_age(n.received_at)))
                                    .child(icon_circle(
                                        SharedString::from(format!("nd-{id}")),
                                        L::X,
                                        22.0,
                                        11.0,
                                        false,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.inbox.dismiss(id);
                                            cx.notify();
                                        }),
                                    )),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_clipboard(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.clipboard.search("").into_iter().take(4).cloned().collect();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .child(self.glow_label("Clipboard", 12.0, FontWeight::SEMIBOLD, p.ink_secondary, p))
            .child(if items.is_empty() {
                empty_state(L::Clipboard, "Clipboard history is empty", p)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.into_iter().map(|c| {
                        let id = c.id.clone();
                        let id_rm = c.id.clone();
                        let cp = c.text.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.lens_fill)
                            .hover(|s| s.bg(p.lens_hover))
                            .child(
                                div()
                                    .id(SharedString::from(format!("cl-cp-{}", c.id)))
                                    .flex_1()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(p.ink)
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        hi_win::clipboard::write_clipboard_text(&cp);
                                        log::info!("hyperisle clipboard copied");
                                    }))
                                    .child(truncate(&c.text.replace('\n', " "), 38)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(icon_circle(
                                        SharedString::from(format!("cl-p-{id}")),
                                        L::Pin,
                                        22.0,
                                        11.0,
                                        c.pinned,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.clipboard.toggle_pin(&id);
                                            cx.notify();
                                        }),
                                    ))
                                    .child(icon_circle(
                                        SharedString::from(format!("cl-d-{id_rm}")),
                                        L::Trash,
                                        22.0,
                                        11.0,
                                        false,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.clipboard.remove(&id_rm);
                                            cx.notify();
                                        }),
                                    )),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_notes(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.notes.ordered().into_iter().take(4).cloned().collect();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.glow_label("Notes", 12.0, FontWeight::SEMIBOLD, p.ink_secondary, p))
                    .child(soft_chip("nt-add", "+ From Clipboard", false, p, cx.listener(|v, _, _, cx| {
                        if let Some(hi_win::clipboard::ClipboardPayload::Text(t)) = hi_win::clipboard::read_clipboard() {
                            v.rt.notes.add(t);
                        } else {
                            v.rt.notes.add(format!("Note {}", Local::now().format("%H:%M")));
                        }
                        cx.notify();
                    }))),
            )
            .child(if items.is_empty() {
                empty_state(L::FileText, "No saved notes", p)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.into_iter().map(|n| {
                        let id_p = n.id.clone();
                        let id_d = n.id.clone();
                        let cp = n.body.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.lens_fill)
                            .hover(|s| s.bg(p.lens_hover))
                            .child(
                                div()
                                    .id(SharedString::from(format!("nt-cp-{}", n.id)))
                                    .flex_1()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(p.ink)
                                    .on_mouse_down(MouseButton::Left, cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        hi_win::clipboard::write_clipboard_text(&cp);
                                        log::info!("hyperisle note copied");
                                    }))
                                    .child(truncate(&n.body.replace('\n', " "), 36)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(icon_circle(
                                        SharedString::from(format!("nt-p-{id_p}")),
                                        L::Pin,
                                        22.0,
                                        11.0,
                                        n.pinned,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.notes.toggle_pin(&id_p);
                                            cx.notify();
                                        }),
                                    ))
                                    .child(icon_circle(
                                        SharedString::from(format!("nt-d-{id_d}")),
                                        L::Trash,
                                        22.0,
                                        11.0,
                                        false,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.notes.remove(&id_d);
                                            cx.notify();
                                        }),
                                    )),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_shelf(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.shelf.items.iter().take(4).cloned().collect();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(self.glow_label("File Shelf", 12.0, FontWeight::SEMIBOLD, p.ink_secondary, p))
                    .when(!items.is_empty(), |el| {
                        el.child(
                            div()
                                .flex()
                                .gap_1()
                                .child(soft_chip("sh-zip", "Zip", false, p, cx.listener(|v, _, _, _| {
                                    if let Some(dl) = dirs::download_dir() {
                                        let out = dl.join(format!("HyperIsle-{}.zip", Local::now().format("%Y%m%d-%H%M%S")));
                                        let _ = v.rt.shelf.quick_zip(&out);
                                    }
                                })))
                                .child(soft_chip("sh-clr", "Clear", false, p, cx.listener(|v, _, _, cx| {
                                    v.rt.shelf.clear();
                                    cx.notify();
                                }))),
                        )
                    }),
            )
            .child(if items.is_empty() {
                empty_state(L::FolderOpen, "Shelf is empty", p)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.into_iter().map(|it| {
                        let open_p = it.path.display().to_string();
                        let rm_p = it.path.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.lens_fill)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(Icon::new(L::FolderOpen).size(px(13.0)).text_color(p.ink_secondary))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .child(div().text_xs().text_color(p.ink).child(truncate(&it.name, 28)))
                                            .child(div().text_xs().text_color(p.ink_muted).child(if it.is_dir { "Folder".into() } else { format_bytes(it.size_bytes) })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(icon_circle(
                                        SharedString::from(format!("sho-{}", it.name)),
                                        L::ExternalLink,
                                        22.0,
                                        11.0,
                                        false,
                                        p,
                                        cx.listener(move |_, _, _, _| hi_win::system::shell_open(&open_p)),
                                    ))
                                    .child(icon_circle(
                                        SharedString::from(format!("shr-{}", it.name)),
                                        L::X,
                                        22.0,
                                        11.0,
                                        false,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.shelf.remove(&rm_p);
                                            cx.notify();
                                        }),
                                    )),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_agents(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let sessions = self.rt.hub.sessions();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .child(self.glow_label("Agents", 12.0, FontWeight::SEMIBOLD, p.ink_secondary, p))
            .child(if sessions.is_empty() {
                empty_state(L::Terminal, "No active agent sessions", p)
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(sessions.into_iter().take(3).map(|s| {
                        let dot = match s.status {
                            AgentStatus::WaitingForInput => p.amber,
                            AgentStatus::Working => p.accent,
                            AgentStatus::Error => p.red,
                            _ => p.green,
                        };
                        let q = s.pending_question.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .px_3()
                            .py_2()
                            .rounded(px(12.0))
                            .bg(p.lens_fill)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(div().size(px(7.0)).rounded_full().bg(dot))
                                            .child(div().text_xs().font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!("{} · {}", s.kind.display_name(), truncate(&s.detail, 26)))),
                                    )
                                    .child(div().text_xs().text_color(p.ink_muted).child(relative_age(s.updated_at))),
                            )
                            .when_some(q, |el, q| {
                                let aid = q.ask_id.clone();
                                el.child(
                                    div()
                                        .flex()
                                        .gap_1p5()
                                        .children(q.options.into_iter().map(|opt| {
                                            let a = aid.clone();
                                            let ans = opt.clone();
                                            soft_chip(
                                                SharedString::from(format!("ag-{a}-{opt}")),
                                                opt,
                                                true,
                                                p,
                                                cx.listener(move |v, _, _, cx| {
                                                    v.rt.hub.answer_question(&a, ans.clone());
                                                    cx.notify();
                                                }),
                                            )
                                        })),
                                )
                            })
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_clock(&self, p: &GlassPalette) -> AnyElement {
        let now_local = Local::now();
        let now_utc = Utc::now();
        let sec_frac = (now_local.format("%S").to_string().parse::<f32>().unwrap_or(0.0) / 60.0).clamp(0.0, 1.0);
        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(crate::components::animated_clock_icon(26.0, p))
                                    .child(
                                        div()
                                            .flex()
                                            .items_end()
                                            .gap_1p5()
                                            .child(self.glow_clock_time(
                                                now_local.format("%H").to_string(),
                                                now_local.format("%M").to_string(),
                                                28.0,
                                                FontWeight::BOLD,
                                                p.ink,
                                                p,
                                            ))
                                            .child(
                                                div()
                                                    .pb(px(3.0))
                                                    .child(self.glow_label(
                                                        now_local.format("%S").to_string(),
                                                        13.0,
                                                        FontWeight::MEDIUM,
                                                        p.ink_muted,
                                                        p,
                                                    )),
                                            ),
                                    ),
                            )
                            .child(self.glow_label(
                                now_local.format("%A, %b %d").to_string(),
                                12.0,
                                FontWeight::NORMAL,
                                p.ink_secondary,
                                p,
                            )),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(2.0))
                            .rounded_full()
                            .bg(p.track_bg)
                            .overflow_hidden()
                            .child(div().h_full().w(relative(sec_frac)).rounded_full().bg(p.accent)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .children(self.rt.settings.world_clocks.iter().take(4).map(|z| {
                        let offset = FixedOffset::east_opt(z.offset_minutes * 60)
                            .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
                        let dt = now_utc.with_timezone(&offset);
                        let zh = dt.format("%H").to_string();
                        let zm = dt.format("%M").to_string();
                        let hour = zh.parse::<u32>().unwrap_or(12);
                        let is_day = (6..18).contains(&hour);
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .px_2p5()
                            .py_2()
                            .rounded(px(12.0))
                            .bg(p.lens_fill)
                            .border_1()
                            .border_color(p.hairline)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(self.glow_label(z.label.clone(), 12.0, FontWeight::NORMAL, p.ink_muted, p))
                                    .child(
                                        Icon::new(if is_day { L::Sun } else { L::Moon })
                                            .size(px(11.0))
                                            .text_color(if is_day { p.amber } else { p.accent }),
                                    ),
                            )
                            .child(self.glow_clock_time(zh, zm, 14.0, FontWeight::SEMIBOLD, p.ink, p))
                    })),
            )
            .into_any_element()
    }

    fn render_settings(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.rt.settings;
        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .gap_1p5()
            .child(self.setting_row(
                "Style",
                p,
                soft_chip(
                    "cfg-sh",
                    match s.shape {
                        IslandShape::Notch => "Notch",
                        IslandShape::Floating => "Floating",
                    },
                    true,
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.rt.settings.shape = match v.rt.settings.shape {
                            IslandShape::Notch => IslandShape::Floating,
                            IslandShape::Floating => IslandShape::Notch,
                        };
                        v.save_settings();
                        cx.notify();
                    }),
                ),
            ))
            .child(self.setting_row(
                "Sync with Rustyfiles",
                p,
                soft_chip(
                    "cfg-sy",
                    if s.sync_rustyfiles_glass { "On" } else { "Off" },
                    s.sync_rustyfiles_glass,
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.rt.settings.sync_rustyfiles_glass = !v.rt.settings.sync_rustyfiles_glass;
                        if v.rt.settings.sync_rustyfiles_glass {
                            v.rt.settings.apply_rustyfiles_glass_sync();
                        }
                        v.save_settings();
                        cx.notify();
                    }),
                ),
            ))
            .child(self.setting_row(
                "Hide in Fullscreen",
                p,
                soft_chip(
                    "cfg-tk",
                    if s.tuck_in_fullscreen { "On" } else { "Off" },
                    s.tuck_in_fullscreen,
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.rt.settings.tuck_in_fullscreen = !v.rt.settings.tuck_in_fullscreen;
                        v.save_settings();
                        cx.notify();
                    }),
                ),
            ))
            .child(self.setting_row(
                "Settings",
                p,
                soft_chip(
                    "cfg-open-win",
                    "Open",
                    true,
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.open_settings(cx);
                    }),
                ),
            ))
            .into_any_element()
    }

    fn setting_row(&self, label: &str, p: &GlassPalette, control: AnyElement) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .h(px(34.0))
            .px_2p5()
            .rounded(px(8.0))
            .bg(p.lens_fill)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.glow_label(label.to_string(), 12.0, FontWeight::NORMAL, p.ink, p)),
            )
            .child(div().flex_shrink_0().child(control))
            .into_any_element()
    }
}

impl Render for IslandView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.effective_dark();
        let p = GlassPalette::from_settings(dark, &self.rt.settings);
        let font = self.rt.settings.effective_font().to_string();
        let glass_live = self.rt.settings.glass_enabled && hi_glass::state(self.hwnd) == GlassState::Running;
        // Completely clear over live HyperGlass so the D3D11 concave-ear liquid glass IS the shape
        let bg: Hsla = if glass_live { rgba(0x00000000).into() } else { p.surface_fallback };

        let w = self.rt.motion.width.value;
        let h = self.rt.motion.height.value;
        let top_gap = self.rt.motion.top_gap.value;
        let r = self.rt.motion.corner_radius.value;
        let notch_top_r = r * (1.0 - self.rt.motion.notch_factor.value).max(0.0);

        let content: AnyElement = match self.rt.pose {
            IslandPose::Tucked => div().w_full().h_full().into_any_element(),
            IslandPose::Compact => self.render_compact(&p),
            IslandPose::Expanded => self.render_expanded(&p, cx),
        };

        div()
            .w(px(WINDOW_W))
            .h(px(WINDOW_H))
            .font_family(font)
            .flex()
            .flex_col()
            .items_center()
            .pt(px(top_gap))
            .child(
                div()
                    .id("hyperisle-pill")
                    .w(px(w))
                    .h(px(h))
                    .bg(bg)
                    .when(!glass_live, |el| el.border_1().border_color(p.hairline))
                    .rounded_tl(px(notch_top_r))
                    .rounded_tr(px(notch_top_r))
                    .rounded_bl(px(r))
                    .rounded_br(px(r))
                    .overflow_hidden()
                    .on_hover(cx.listener(|v, hovered, _, cx| {
                        v.hovered = *hovered;
                        if *hovered {
                            v.unhovered_at = None;
                            if v.rt.pose == IslandPose::Tucked {
                                v.rt.pose = IslandPose::Compact;
                            }
                        } else if v.rt.pose == IslandPose::Expanded {
                            v.unhovered_at = Some(Instant::now());
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(|v, _, _, cx| {
                        v.open_settings(cx);
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(|v, ev: &MouseDownEvent, _, cx| {
                        v.drag_start_y = Some(f32::from(ev.position.y));
                        v.drag_current_dy = 0.0;
                        v.pressing = true;
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, cx| {
                        if let Some(start_y) = v.drag_start_y {
                            v.drag_current_dy = f32::from(ev.position.y) - start_y;
                            cx.notify();
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|v, ev: &MouseUpEvent, _, cx| {
                        v.pressing = false;
                        v.dragging_master_vol = false;
                        v.dragging_app_pid = None;
                        v.drag_current_dy = 0.0;
                        if let Some(start_y) = v.drag_start_y.take() {
                            let dy = f32::from(ev.position.y) - start_y;
                            if dy.abs() > 16.0 {
                                let (new_pose, new_shape) = evaluate_vertical_drag(
                                    v.rt.pose,
                                    v.rt.settings.shape,
                                    v.rt.settings.allow_drag_reshape,
                                    dy,
                                );
                                v.rt.pose = new_pose;
                                if new_shape != v.rt.settings.shape {
                                    v.rt.settings.shape = new_shape;
                                    v.save_settings();
                                }
                            } else if v.rt.pose == IslandPose::Compact {
                                v.rt.pose = IslandPose::Expanded;
                            } else if v.rt.pose == IslandPose::Tucked {
                                v.rt.pose = IslandPose::Compact;
                            }
                            cx.notify();
                        }
                    }))
                    .on_scroll(cx.listener(|v, ev: &ScrollEvent, _, cx| {
                        let dy = f32::from(ev.delta.pixel_delta(px(16.0)).y);
                        if dy.abs() < 0.25 {
                            return;
                        }
                        v.unhovered_at = None;
                        // Accumulate smooth-scroll / trackpad deltas and enforce a 200ms detent cooldown
                        if v.last_scroll_switch.elapsed() < Duration::from_millis(200) {
                            return;
                        }
                        v.scroll_accum += dy;
                        if v.scroll_accum.abs() >= 12.0 {
                            let step = if v.scroll_accum < 0.0 { 1isize } else { -1isize };
                            v.scroll_accum = 0.0;
                            v.last_scroll_switch = Instant::now();
                            let tabs = v.enabled_tabs();
                            let cur = tabs
                                .iter()
                                .position(|&t| t == v.rt.active_tab)
                                .unwrap_or(0) as isize;
                            let next_idx = (cur + step).rem_euclid(tabs.len().max(1) as isize) as usize;
                            let next = tabs.get(next_idx).copied().unwrap_or(v.rt.active_tab);
                            v.switch_tab(next, step as f32);
                            log::info!("hyperisle scroll -> {:?}", v.rt.active_tab);
                            if v.rt.pose == IslandPose::Compact {
                                v.rt.pose = IslandPose::Expanded;
                            }
                            cx.notify();
                        }
                    }))
                    .child(content),
            )
    }
}

fn icon_circle(
    id: impl Into<ElementId>,
    icon: L,
    size_px: f32,
    icon_px: f32,
    active: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .size(px(size_px))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(if active { p.accent_soft } else { p.lens_fill })
        .border_1()
        .border_color(if active { p.accent_border } else { p.lens_border })
        .hover(|s| s.bg(p.lens_hover))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
            cx.stop_propagation();
            on_press(ev, w, cx);
        })
        .child(Icon::new(icon).size(px(icon_px)).text_color(if active { p.accent } else { p.ink_secondary }))
        .into_any_element()
}

fn soft_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_2p5()
        .py(px(4.0))
        .rounded_full()
        .bg(if active { p.accent_soft } else { p.lens_fill })
        .border_1()
        .border_color(if active { p.accent_border } else { p.lens_border })
        .hover(|s| s.bg(p.lens_hover))
        .text_xs()
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(if active { p.accent } else { p.ink_secondary })
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |ev, w, cx| {
            cx.stop_propagation();
            on_press(ev, w, cx);
        })
        .child(label.into())
        .into_any_element()
}

/// Maps a window-relative X coordinate onto [0.0, 1.0] for the Master volume bar in Mixer (388px wide).
fn master_slider_frac(win_x: f32) -> f32 {
    // Mixer pill is centered in WINDOW_W (480px): left = 46px, pl_4 = 16px, mute btn = 28px, gap = 10px -> bar starts at ~100px, width ~258px
    let bar_left = (WINDOW_W - 388.0) * 0.5 + 16.0 + 28.0 + 10.0;
    let bar_w: f32 = 388.0 - 16.0 - 8.0 - 26.0 - 28.0 - 10.0 - 28.0 - 10.0;
    ((win_x - bar_left) / bar_w.max(40.0)).clamp(0.0, 1.0)
}

/// Maps a window-relative X coordinate onto [0.0, 1.0] for per-app volume bars in Mixer (388px wide).
fn app_slider_frac(win_x: f32) -> f32 {
    let bar_left = (WINDOW_W - 388.0) * 0.5 + 16.0 + 96.0 + 10.0;
    let bar_w: f32 = 388.0 - 16.0 - 8.0 - 26.0 - 96.0 - 10.0 - 32.0 - 10.0;
    ((win_x - bar_left) / bar_w.max(40.0)).clamp(0.0, 1.0)
}

fn empty_state(icon: L, label: &str, p: &GlassPalette) -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_2()
        .child(Icon::new(icon).size(px(22.0)).text_color(p.ink_muted))
        .child(div().text_xs().text_color(p.ink_muted).child(label.to_string()))
        .into_any_element()
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn fmt_mmss(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}
