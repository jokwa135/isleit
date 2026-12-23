//! Native D3D11 + DirectWrite Dynamic Live Small-Screen Dashboard UI.
//!
//! Grounded in Rustyfiles' live theme (`rafo-ember` / `GoldmanUI` + `Segoe UI Variable Text`),
//! zero dev jargon, zero inline explanations, strict 1st/2nd/3rd visual hierarchy,
//! 60fps spring & odometer motion, WASAPI-reactive spectrum, and crisp vector iconography.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use chrono::{Local, Timelike, Utc};
use hi_core::focus::FocusPhase;
use hi_core::physics::{IslandPose, Spring};
use hi_core::settings::{AmbientNoise, IslandShape, NavStyle};
use hi_glass::canvas::{Canvas, Color, FontWeight, GlassKind, TextAlign};

use crate::components::{
    BarTone, PillStyle, draw_circle_danger_btn, draw_circle_glass_btn, draw_divider,
    draw_dock_capsule, draw_dock_lens, draw_dock_tab_hover, draw_dropzone, draw_focus_ring_mini,
    draw_focus_tip_orb, draw_focus_well, draw_glass_card, draw_glass_pill_btn, draw_glass_slider,
    draw_grabber, draw_hud_toast, draw_input_field, draw_island_wash, draw_media_tile,
    draw_mini_clock, draw_nav_dot, draw_nav_dot_active, draw_peripheral_icon, draw_play_disc,
    draw_progress_bar, draw_row_hover, draw_scrollbar_thumb, draw_sparkline, draw_spectrum_bars,
    draw_status_led, draw_tabular_time, draw_watch_dial, icons, tab_icon,
};
use crate::state::{IslandRuntime, WidgetTab};
use crate::theme::{Palette, lerp_color};

pub const WINDOW_W: f32 = 480.0;
pub const WINDOW_H: f32 = 316.0;
const EXPANDED_W: f32 = 440.0;

fn format_hm(hour24: u32, minute: u32, clock_12h: bool) -> (String, Option<&'static str>) {
    if clock_12h {
        let mer = if hour24 >= 12 { "PM" } else { "AM" };
        let h12 = match hour24 % 12 {
            0 => 12,
            h => h,
        };
        (format!("{h12:02}:{minute:02}"), Some(mer))
    } else {
        (format!("{hour24:02}:{minute:02}"), None)
    }
}
const MAX_VIS_TABS: usize = 5;

#[derive(Clone, Debug)]
pub enum IslandAction {
    ExpandOrCollapse,
    ToastClicked,
    OpenTab(WidgetTab),
    SelectTab(WidgetTab),
    TabScrollPrev,
    TabScrollNext,
    OpenSettings,
    MediaPrev,
    MediaPlayPause,
    MediaNext,
    MediaSeek(f32),
    FocusToggle,
    FocusReset,
    FocusSkip,
    SetZenNoise(AmbientNoise),
    ToggleZenDim,
    ToggleMute,
    ToggleMicMute,
    ToggleAppMute(u32),
    SetMasterVol(f32),
    SetAppVol(u32, f32),
    ShelfZip,
    ShelfClear,
    ShelfRemove(PathBuf),
    ShelfReveal(PathBuf),
    CopyClip(usize),
    PinClip(String),
    RemoveClip(String),
    ClearClips,
    NoteStartEdit,
    NotePaste,
    NoteCopy(String),
    NotePin(String),
    NoteDelete(String),
    InboxReadAll,
    InboxClear,
    InboxDismiss(u64),
    InboxMarkRead(u64),
    LaunchPlugin(String),
}

#[derive(Clone, Debug)]
pub struct HitTarget {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: IslandAction,
    pub slider: Option<SliderKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderKind {
    MasterVol,
    AppVol(u32),
    MediaSeek,
}

pub struct IslandUi {
    pub hovered: bool,
    pub pressing: bool,
    pub manually_hidden: bool,
    pub hidden_at: Option<Instant>,
    pub fullscreen_tucked: bool,
    pub cursor_css: (f32, f32),
    pub anim_phase: f32,
    pub clock_phase: f32,
    pub beam_phase: f32,
    pub time_secs: f32,
    pub last_min: u32,
    pub last_sec: u32,
    pub min_flip: f32,
    pub sec_flip: f32,
    pub expand_alpha: Spring,
    pub tab_slide: Spring,
    pub tab_pill_local_x: Spring,
    pub tab_pill_w: Spring,
    pub dot_marker_y: Spring,
    pub gear_angle: Spring,
    pub tab_scroll_idx: usize,
    pub list_scroll: usize,
    pub list_max_scroll: usize,
    pub cpu_smooth: Spring,
    pub ram_smooth: Spring,
    pub vol_smooth: Spring,
    pub cpu_history: VecDeque<f32>,
    pub ram_history: VecDeque<f32>,
    pub spectrum: [f32; 12],
    pub feedback_pill: Option<(String, Instant)>,
    pub note_editing: bool,
    pub note_draft: String,
    pub last_active_at: Instant,
    pub unhovered_at: Option<Instant>,
    pub drag_start_y: Option<f32>,
    pub drag_current_dy: f32,
    pub active_slider: Option<(SliderKind, f32, f32)>,
    pub hits: Vec<HitTarget>,
    pub pill_rect: (f32, f32, f32, f32),
}

impl IslandUi {
    pub fn new() -> Self {
        let now = Local::now();
        let mut cpu_history = VecDeque::with_capacity(28);
        let mut ram_history = VecDeque::with_capacity(28);
        for _ in 0..24 {
            cpu_history.push_back(0.0);
            ram_history.push_back(0.0);
        }
        Self {
            hovered: false,
            pressing: false,
            manually_hidden: false,
            hidden_at: None,
            fullscreen_tucked: false,
            cursor_css: (-100.0, -100.0),
            anim_phase: 0.0,
            clock_phase: 0.0,
            beam_phase: 0.0,
            time_secs: now.second() as f32 + (now.timestamp_subsec_nanos() as f32 / 1e9),
            last_min: now.minute(),
            last_sec: now.second(),
            min_flip: 1.0,
            sec_flip: 1.0,
            expand_alpha: Spring::new(0.0, 340.0, 26.0),
            tab_slide: Spring::new(0.0, 420.0, 28.0),
            tab_pill_local_x: Spring::new(22.0, 480.0, 29.0),
            tab_pill_w: Spring::new(62.0, 480.0, 29.0),
            dot_marker_y: Spring::new(0.0, 280.0, 32.0),
            gear_angle: Spring::new(0.0, 320.0, 24.0),
            tab_scroll_idx: 0,
            list_scroll: 0,
            list_max_scroll: 0,
            cpu_smooth: Spring::new(0.0, 220.0, 24.0),
            ram_smooth: Spring::new(0.0, 220.0, 24.0),
            vol_smooth: Spring::new(0.5, 320.0, 26.0),
            cpu_history,
            ram_history,
            spectrum: [0.08; 12],
            feedback_pill: None,
            note_editing: false,
            note_draft: String::new(),
            last_active_at: Instant::now(),
            unhovered_at: None,
            drag_start_y: None,
            drag_current_dy: 0.0,
            active_slider: None,
            hits: Vec::with_capacity(48),
            pill_rect: (136.0, 8.0, 208.0, 34.0),
        }
    }

    pub fn set_feedback(&mut self, msg: &str) {
        self.feedback_pill = Some((msg.to_string(), Instant::now() + Duration::from_millis(1400)));
    }

    pub fn push_pulse_sample(&mut self, cpu_pct: u8, ram_pct: u8) {
        if self.cpu_history.len() >= 28 {
            self.cpu_history.pop_front();
        }
        if self.ram_history.len() >= 28 {
            self.ram_history.pop_front();
        }
        self.cpu_history.push_back((cpu_pct as f32 / 100.0).clamp(0.0, 1.0));
        self.ram_history.push_back((ram_pct as f32 / 100.0).clamp(0.0, 1.0));
    }

    pub fn switch_tab(&mut self, rt: &mut IslandRuntime, tab: WidgetTab, dir: f32) {
        if rt.active_tab != tab {
            rt.active_tab = tab;
            self.list_scroll = 0;
            self.list_max_scroll = 0;
            if tab != WidgetTab::Notes {
                self.note_editing = false;
            }
            self.tab_slide.value = dir * 18.0;
            self.tab_slide.target = 0.0;
            self.tab_slide.velocity = -dir * 45.0;
            self.ensure_tab_visible(rt);
            rt.motion.kick_pulse(10.0, 4.0);
        }
    }

    pub fn ensure_tab_visible(&mut self, rt: &IslandRuntime) {
        let tabs = rt.enabled_tabs();
        if tabs.len() <= MAX_VIS_TABS {
            self.tab_scroll_idx = 0;
            return;
        }
        let max_start = tabs.len() - MAX_VIS_TABS;
        if let Some(idx) = tabs.iter().position(|&t| t == rt.active_tab) {
            if idx < self.tab_scroll_idx {
                self.tab_scroll_idx = idx;
            } else if idx >= self.tab_scroll_idx + MAX_VIS_TABS {
                self.tab_scroll_idx = idx + 1 - MAX_VIS_TABS;
            }
        }
        self.tab_scroll_idx = self.tab_scroll_idx.min(max_start);
    }

    pub fn scroll_list(&mut self, delta: isize) {
        if self.list_max_scroll == 0 {
            self.list_scroll = 0;
            return;
        }
        self.list_scroll = (self.list_scroll as isize + delta)
            .clamp(0, self.list_max_scroll as isize) as usize;
    }

    pub fn scroll_tabs(&mut self, rt: &IslandRuntime, delta: isize) {
        let tabs = rt.enabled_tabs();
        if tabs.len() <= MAX_VIS_TABS {
            self.tab_scroll_idx = 0;
            return;
        }
        let max_start = (tabs.len() - MAX_VIS_TABS) as isize;
        self.tab_scroll_idx = (self.tab_scroll_idx as isize + delta).clamp(0, max_start) as usize;
    }

    pub fn compact_width(&self, rt: &IslandRuntime) -> f32 {
        if rt.active_toast.is_some() {
            return 360.0;
        }
        let has_media = rt.media.active && rt.media.playing;
        let has_focus = rt.focus.running;
        let has_plugin = !rt.live_cards.is_empty();
        let has_privacy = rt.privacy.mic_in_use || rt.privacy.cam_in_use;
        let has_unread = rt.inbox.unread_count() > 0;
        let mut w: f32 = match rt.settings.shape {
            IslandShape::Minimal => 222.0,
            IslandShape::Dock => 238.0,
            _ => 214.0,
        };
        if has_media {
            w += 42.0;
        }
        if has_focus {
            w += 44.0;
        }
        if has_plugin {
            w += 48.0;
        }
        if has_privacy {
            w += 14.0;
        }
        if has_unread {
            w += 44.0;
        }
        if rt.settings.clock_12h {
            w += 20.0;
        }
        w.clamp(204.0, 392.0)
    }

    pub fn expanded_size(&self, rt: &IslandRuntime) -> (f32, f32) {
        let mut h = match rt.active_tab {
            WidgetTab::Live => 244.0,
            WidgetTab::Media => 212.0,
            WidgetTab::Battery => {
                let count = if rt.battery_devices.is_empty() {
                    usize::from(rt.pulse.battery_percent.is_some())
                } else {
                    rt.battery_devices.len()
                };
                if count == 0 {
                    192.0
                } else {
                    (118.0 + count.clamp(1, 3) as f32 * 52.0).clamp(192.0, 274.0)
                }
            }
            WidgetTab::Focus => 226.0,
            WidgetTab::Mixer => 236.0,
            WidgetTab::Shelf => 222.0,
            WidgetTab::Clipboard => 232.0,
            WidgetTab::Notes => 232.0,
            WidgetTab::Inbox => 246.0,
            WidgetTab::Plugins => 236.0,
            WidgetTab::Clock => 218.0,
        };
        if rt.settings.nav_style == NavStyle::Dots {
            h = (h - 34.0).max(168.0);
        }
        (EXPANDED_W, h)
    }

    pub fn is_settled(&self, rt: &IslandRuntime) -> bool {
        let base = rt.motion.is_settled()
            && self.expand_alpha.is_settled()
            && self.min_flip >= 0.999;
        if rt.pose == IslandPose::Expanded {
            let nav_settled = if rt.settings.nav_style == NavStyle::Dots {
                self.dot_marker_y.is_settled()
            } else {
                self.tab_pill_local_x.is_settled() && self.tab_pill_w.is_settled()
            };
            base && nav_settled
                && self.tab_slide.is_settled()
                && self.gear_angle.is_settled()
                && self.cpu_smooth.is_settled()
                && self.ram_smooth.is_settled()
                && self.vol_smooth.is_settled()
                && self.sec_flip >= 0.999
        } else {
            base
        }
    }

    pub fn is_live_animating(&self, rt: &IslandRuntime) -> bool {
        !self.is_settled(rt)
            || (rt.media.active && rt.media.playing)
            || rt.focus.running
            || (((rt.media.active && rt.media.playing)
                || (rt.pose == IslandPose::Expanded
                    && matches!(rt.active_tab, WidgetTab::Media | WidgetTab::Mixer)))
                && rt.audio.master_peak > 0.015)
            || rt.active_toast.is_some()
            || self.feedback_pill.is_some()
            || self.note_editing
    }

    pub fn step(&mut self, rt: &mut IslandRuntime, dt: f32) -> bool {
        let dt = dt.clamp(0.001, 0.05);
        let mut dirty = false;

        if let Some((_, expires)) = &rt.active_toast
            && Instant::now() >= *expires
        {
            rt.active_toast = None;
            rt.active_toast_tab = None;
            dirty = true;
        }
        if let Some((_, expires)) = &self.feedback_pill
            && Instant::now() >= *expires
        {
            self.feedback_pill = None;
            dirty = true;
        }

        // Smooth 60fps clock & odometer digit flips (only animate seconds when seconds are visible)
        let now = Local::now();
        self.time_secs = now.second() as f32 + (now.timestamp_subsec_nanos() as f32 / 1e9);
        if now.minute() != self.last_min {
            self.last_min = now.minute();
            self.min_flip = 0.0;
        }
        let show_secs = rt.pose == IslandPose::Expanded
            && matches!(rt.active_tab, WidgetTab::Live | WidgetTab::Clock);
        if now.second() != self.last_sec {
            self.last_sec = now.second();
            if show_secs {
                self.sec_flip = 0.0;
            }
        }
        if self.min_flip < 1.0 {
            self.min_flip = (self.min_flip + dt * 5.2).min(1.0);
            dirty = true;
        }
        if self.sec_flip < 1.0 {
            self.sec_flip = (self.sec_flip + dt * 6.5).min(1.0);
            dirty = true;
        }

        // Reactive audio spectrum (real WASAPI peak + subtle organic harmonic when playing)
        let peak = rt.audio.master_peak.clamp(0.0, 1.0);
        let playing = rt.media.active && rt.media.playing;
        if playing || peak > 0.01 {
            self.anim_phase = (self.anim_phase + dt * 6.2) % std::f32::consts::TAU;
            dirty = true;
        }
        let drive = if peak > 0.015 {
            (peak * 1.45).clamp(0.12, 1.0)
        } else if playing {
            0.52
        } else {
            0.0
        };
        for (i, bar) in self.spectrum.iter_mut().enumerate() {
            let f = i as f32 * 0.72;
            let wave = 0.35 + 0.65 * (0.5 + 0.5 * (self.anim_phase + f).sin()) * (0.6 + 0.4 * (self.anim_phase * 1.55 - f).cos());
            let target = if drive > 0.01 { (0.14 + wave * 0.86) * drive } else { 0.08 };
            let rate = if target > *bar { 22.0 } else { 10.0 };
            *bar += (target - *bar) * (dt * rate).min(1.0);
            if (*bar - target).abs() > 0.01 {
                dirty = true;
            }
        }

        if !self.manually_hidden && rt.pose != IslandPose::Tucked {
            self.clock_phase =
                (self.clock_phase + dt * std::f32::consts::TAU) % (std::f32::consts::TAU * 2.0);
            let beam_speed = if self.hovered || playing || rt.focus.running { 0.24 } else { 0.11 };
            self.beam_phase = (self.beam_phase + dt * beam_speed) % 1.0;
        }

        // Smooth telemetry springs (snap when collapsed/tucked so idle CPU stays near 0%)
        let cpu_t = (rt.pulse.cpu_percent as f32 / 100.0).clamp(0.0, 1.0);
        let ram_t = (rt.pulse.ram_percent as f32 / 100.0).clamp(0.0, 1.0);
        let vol_t = rt.audio.master_volume.clamp(0.0, 1.0);
        if rt.pose == IslandPose::Expanded {
            self.cpu_smooth.set_target(cpu_t);
            self.ram_smooth.set_target(ram_t);
            self.vol_smooth.set_target(vol_t);
        } else {
            self.cpu_smooth.snap(cpu_t);
            self.ram_smooth.snap(ram_t);
            self.vol_smooth.snap(vol_t);
        }

        let mut cw = self.compact_width(rt);
        let es = self.expanded_size(rt);
        if rt.pose == IslandPose::Compact {
            if self.hovered {
                cw += 18.0;
            }
            if self.pressing {
                cw -= 8.0;
            }
        }
        rt.motion.set_pose_sized(rt.pose, rt.settings.shape, cw, es);
        if rt.pose == IslandPose::Compact {
            let base_h = match rt.settings.shape {
                IslandShape::Minimal => 26.0,
                IslandShape::Dock => 38.0,
                _ => 34.0,
            };
            if self.hovered && !self.pressing {
                rt.motion.height.set_target(base_h + 3.0);
            } else if self.pressing {
                rt.motion.height.set_target((base_h - 2.0).max(22.0));
            }
        }

        if self.drag_start_y.is_some() && self.drag_current_dy.abs() > 2.0 {
            let pull = self.drag_current_dy.clamp(-24.0, 42.0);
            if rt.pose == IslandPose::Compact {
                if pull > 0.0 {
                    let t = (pull / 36.0).clamp(0.0, 1.0);
                    rt.motion.top_gap.set_target(t * 14.0);
                    rt.motion.notch_factor.set_target(1.0 - t);
                } else {
                    rt.motion.height.set_target((34.0 + pull * 0.7).max(10.0));
                }
            }
        }

        let was_settled = self.is_settled(rt);
        rt.motion.step(dt);
        self.expand_alpha
            .set_target(if rt.pose == IslandPose::Expanded { 1.0 } else { 0.0 });
        self.expand_alpha.step(dt);
        self.tab_slide.step(dt);
        self.tab_pill_local_x.step(dt);
        self.tab_pill_w.step(dt);
        self.dot_marker_y.step(dt);
        self.gear_angle.step(dt);
        self.cpu_smooth.step(dt);
        self.ram_smooth.step(dt);
        self.vol_smooth.step(dt);
        let now_settled = self.is_settled(rt);

        let w = rt.motion.width.value;
        let h = rt.motion.height.value;
        let x = (WINDOW_W - w) * 0.5;
        let y = rt.motion.top_gap.value;
        self.pill_rect = (x, y, w, h);

        dirty || !was_settled || !now_settled
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitTarget> {
        for h in self.hits.iter().rev() {
            if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
                return Some(h.clone());
            }
        }
        None
    }

    pub fn draw(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime) {
        self.hits.clear();
        let (px, py, pw, ph) = self.pill_rect;
        let op = (rt.motion.opacity.value * rt.settings.opacity).clamp(0.0, 1.0);
        if op <= 0.01 || pw < 24.0 || ph < 12.0 {
            return;
        }

        let pal = Palette::from_settings(&rt.settings);
        let r = rt.motion.corner_radius.value;
        let glow = if rt.settings.font_glow && rt.settings.font_glow_intensity > 0.02 {
            Some((rt.settings.font_glow_rgb(), rt.settings.font_glow_intensity))
        } else {
            None
        };

        c.push_clip_round_rect(px, py, pw, ph, r);

        // Surface wash + ambient drifting glass light + cursor-tracking radial sheen
        draw_island_wash(c, px, py, pw, ph, &pal, op * 0.72);
        let drift_x = px + pw * (0.5 + 0.34 * (self.clock_phase * 0.22).sin());
        c.fill_radial_glow(drift_x, py + 4.0, (pw * 0.38).max(72.0), Color::rgba(1.0, 1.0, 1.0, 0.04 * op));
        if self.hovered {
            let (cx_pos, cy_pos) = self.cursor_css;
            if cx_pos >= px && cx_pos <= px + pw && cy_pos >= py && cy_pos <= py + ph {
                c.fill_radial_glow(cx_pos, cy_pos, 96.0, pal.accent.with_alpha(0.09 * op));
            }
        }

        let exp = self.expand_alpha.value.clamp(0.0, 1.0);
        if exp < 0.85 {
            let ca = ((1.0 - exp * 1.45).clamp(0.0, 1.0)) * op;
            if ca > 0.02 {
                self.draw_compact(c, rt, &pal, glow, px, py, pw, ph, ca);
            }
        }
        if exp > 0.08 {
            let ea = ((exp - 0.08) / 0.92).clamp(0.0, 1.0) * op;
            let scale = 0.95 + 0.05 * ea;
            c.set_scale_around(px + pw * 0.5, py + ph * 0.5, scale, scale);
            self.draw_expanded(c, rt, &pal, glow, px, py, pw, ph, ea);
            c.reset_transform();
        }

        c.pop_clip();
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_compact(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        px: f32,
        py: f32,
        pw: f32,
        ph: f32,
        alpha: f32,
    ) {
        let cy = py + ph * 0.5;
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        let accent = pal.accent.with_alpha(alpha);

        // Ephemeral Dynamic Island Toast banner with animated countdown underline (clickable)
        if let Some((toast, expires)) = &rt.active_toast {
            let dot_col = toast
                .accent
                .as_deref()
                .map(|h| Color::from_hex(h, alpha))
                .unwrap_or(accent);
            let pulse = 0.72 + 0.28 * (self.clock_phase * 1.6).sin().abs();
            if rt.active_toast_tab == Some(WidgetTab::Inbox) {
                icons::draw(c, icons::BELL, px + 13.0, cy - 6.0, 12.0, dot_col);
            } else {
                draw_status_led(c, px + 18.0, cy, 4.2 * pulse, dot_col);
            }
            let has_val = !toast.value.trim().is_empty();
            let title_w = if has_val { pw * 0.40 } else { pw - 44.0 };
            c.draw_glow_text_font(
                &pal.display_font,
                &toast.title,
                px + 30.0,
                py,
                title_w,
                ph,
                11.8,
                FontWeight::SemiBold,
                big,
                glow,
                TextAlign::Left,
            );
            if has_val {
                c.draw_text_font(
                    &pal.ui_font,
                    &toast.value,
                    px + 34.0 + title_w,
                    py,
                    pw - 48.0 - title_w,
                    ph,
                    11.0,
                    FontWeight::Medium,
                    small,
                    TextAlign::Right,
                );
            }
            let rem = expires
                .saturating_duration_since(Instant::now())
                .as_secs_f32()
                / (toast.duration_ms.max(1) as f32 / 1000.0);
            let prog = rem.clamp(0.0, 1.0);
            draw_progress_bar(c, px + 20.0, py + ph - 5.0, pw - 40.0, 2.5, prog, BarTone::Accent, pal, alpha);
            self.hits.push(HitTarget {
                x: px,
                y: py,
                w: pw,
                h: ph,
                action: IslandAction::ToastClicked,
                slider: None,
            });
            return;
        }

        let now = Local::now();
        let (hhmm, mer) = format_hm(now.hour(), now.minute(), rt.settings.clock_12h);
        let date = now.format("%a %d").to_string();

        // Left flank: 60fps sweeping analog watch + optional Privacy Mic/Cam LED
        let left_x = px + 16.0;
        draw_mini_clock(c, left_x, cy, 6.8, now.hour(), now.minute(), self.time_secs, big, accent, pal.is_dark);
        let mut date_x = left_x + 13.0;
        if rt.privacy.mic_in_use || rt.privacy.cam_in_use {
            let p_col = if rt.privacy.cam_in_use { pal.green } else { pal.danger };
            let breath = 0.55 + 0.45 * (self.clock_phase * 1.4).sin().abs();
            draw_status_led(c, left_x + 13.0, cy, 2.8, p_col.with_alpha(breath * alpha));
            date_x += 10.0;
        }
        c.draw_text_font(
            &pal.ui_font,
            &date,
            date_x,
            py,
            52.0,
            ph,
            11.0,
            FontWeight::Medium,
            small,
            TextAlign::Left,
        );

        // Hero live clock with equal-width tabular cells + mathematically centered hardware colon
        let colon_a = (0.38 + 0.62 * (0.5 + 0.5 * self.clock_phase.cos())) * alpha;
        let time_x = if mer.is_some() { px - 9.0 } else { px };
        let tw = draw_tabular_time(
            c,
            &pal.display_font,
            &hhmm,
            time_x,
            py,
            pw,
            ph,
            13.5,
            FontWeight::Bold,
            big,
            accent.with_alpha(colon_a),
            glow,
            self.min_flip,
            1.0,
            TextAlign::Center,
        );
        if let Some(m) = mer {
            c.draw_text_font(
                &pal.ui_font,
                m,
                time_x + pw * 0.5 + tw * 0.5 + 3.0,
                py + 1.0,
                22.0,
                ph,
                9.0,
                FontWeight::SemiBold,
                small,
                TextAlign::Left,
            );
        }

        // Right flank: Live Media spectrum OR Focus ring+time OR Live Plugin badge OR live CPU activity pulse
        let right_x = px + pw - 14.0;
        let mut right_used_w = 0.0f32;
        if rt.media.active && rt.media.playing {
            draw_spectrum_bars(c, right_x - 24.0, cy, 24.0, 13.0, &self.spectrum[..5], accent);
            right_used_w = 30.0;
        } else if rt.focus.running {
            let prog = rt.focus.progress();
            draw_focus_ring_mini(c, right_x - 7.0, cy, 6.0, pal, alpha);
            c.draw_liquid_arc(right_x - 7.0, cy, 6.0, -90.0, prog * 360.0, 1.8, accent);
            draw_tabular_time(
                c,
                &pal.display_font,
                &rt.focus.formatted_remaining(),
                right_x - 56.0,
                py,
                40.0,
                ph,
                10.5,
                FontWeight::SemiBold,
                big,
                accent,
                None,
                1.0,
                1.0,
                TextAlign::Right,
            );
            right_used_w = 58.0;
        } else if let Some(card) = rt.live_cards.first() {
            let ac = card
                .accent
                .as_deref()
                .map(|h| Color::from_hex(h, alpha))
                .unwrap_or_else(|| pal.gold.with_alpha(alpha));
            draw_status_led(c, right_x - 4.0, cy, 3.2, ac);
            if !card.value.is_empty() {
                c.draw_text_font(
                    &pal.display_font,
                    &card.value,
                    right_x - 56.0,
                    py,
                    46.0,
                    ph,
                    10.5,
                    FontWeight::SemiBold,
                    small,
                    TextAlign::Right,
                );
                right_used_w = 48.0;
            } else {
                right_used_w = 14.0;
            }
        } else if rt.audio.master_peak > 0.02 {
            draw_spectrum_bars(c, right_x - 22.0, cy, 22.0, 12.0, &self.spectrum[..4], accent);
            right_used_w = 28.0;
        } else if rt.inbox.unread_count() == 0 {
            // Subtle live CPU micro-bar when idle
            let cpu = self.cpu_smooth.value.clamp(0.05, 1.0);
            draw_progress_bar(c, right_x - 22.0, cy - 2.5, 18.0, 5.0, cpu, BarTone::Accent, pal, alpha);
            right_used_w = 26.0;
        }

        self.hits.push(HitTarget {
            x: px,
            y: py,
            w: pw,
            h: ph,
            action: IslandAction::ExpandOrCollapse,
            slider: None,
        });

        // Unread notification bell badge (click to open Inbox directly)
        let unread = rt.inbox.unread_count();
        if unread > 0 {
            let badge_txt = if unread > 99 { "99+".to_string() } else { unread.to_string() };
            let bw = if unread >= 10 { 36.0 } else { 30.0 };
            let bh = 18.0;
            let bx = right_x - right_used_w - bw;
            let by = cy - bh * 0.5;
            let bhov = self.is_hovered(bx, by, bw, bh);
            let tint_a = if bhov { 0.72 } else { 0.52 };
            c.draw_liquid_glass_box(
                bx,
                by,
                bw,
                bh,
                bh * 0.5,
                pal.accent,
                GlassKind::Jewel,
                if bhov { 0.75 } else { 0.45 },
                pal.is_dark,
                tint_a * alpha,
            );
            let badge_fg = Color::rgba(1.0, 0.99, 0.98, alpha);
            icons::draw(c, icons::BELL, bx + 4.5, by + 3.5, 10.5, badge_fg);
            c.draw_text_font(
                &pal.display_font,
                &badge_txt,
                bx + 15.0,
                by,
                bw - 18.0,
                bh,
                9.5,
                FontWeight::Bold,
                badge_fg,
                TextAlign::Center,
            );
            self.hits.push(HitTarget {
                x: bx - 2.0,
                y: py,
                w: bw + 4.0,
                h: ph,
                action: IslandAction::OpenTab(WidgetTab::Inbox),
                slider: None,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_expanded(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        px: f32,
        py: f32,
        pw: f32,
        ph: f32,
        alpha: f32,
    ) {
        let pad = 16.0;
        let dots_mode = rt.settings.nav_style == NavStyle::Dots;
        let nav_h = if dots_mode { 0.0 } else { 36.0 };
        let rail_w = if dots_mode { 24.0 } else { 0.0 };
        let content_x = px + pad + self.tab_slide.value;
        let content_y = py + 14.0;
        let content_w = if dots_mode {
            pw - pad - rail_w - 14.0
        } else {
            pw - pad * 2.0
        };
        let content_h = if dots_mode {
            ph - 26.0
        } else {
            ph - 14.0 - nav_h - 14.0
        };

        // Subtle top-center collapse grabber
        let grab_hov = self.is_hovered(px + (pw - 68.0) * 0.5, py, 68.0, 14.0);
        draw_grabber(c, px + (pw - 36.0) * 0.5, py + 5.0, 36.0, 4.0, grab_hov, pal, alpha);
        if grab_hov {
            icons::draw(c, icons::CHEVRON_UP, px + (pw + 38.0) * 0.5, py + 1.5, 10.0, pal.big_text.with_alpha(0.75 * alpha));
        }
        self.hits.push(HitTarget {
            x: px + (pw - 68.0) * 0.5,
            y: py,
            w: 68.0,
            h: 14.0,
            action: IslandAction::ExpandOrCollapse,
            slider: None,
        });

        let slide_a = (1.0 - (self.tab_slide.value.abs() / 24.0)).clamp(0.35, 1.0) * alpha;
        self.list_max_scroll = 0;
        // Leave room around the content for text and bar halos; the rounded panel clip still bounds them
        c.push_clip_rect(px + pad - 12.0, content_y - 10.0, content_w + 22.0, content_h + 18.0);
        match rt.active_tab {
            WidgetTab::Live => self.draw_tab_live(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Media => self.draw_tab_media(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Battery => self.draw_tab_battery(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Focus => self.draw_tab_focus(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Mixer => self.draw_tab_mixer(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Shelf => self.draw_tab_shelf(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Clipboard => self.draw_tab_clips(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Notes => self.draw_tab_notes(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Inbox => self.draw_tab_inbox(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Plugins => self.draw_tab_plugins(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
            WidgetTab::Clock => self.draw_tab_clock(c, rt, pal, glow, content_x, content_y, content_w, content_h, slide_a),
        }
        c.pop_clip_rect();

        let nav_y = if dots_mode { py + ph - 6.0 } else { py + ph - nav_h - 8.0 };

        // Centered floating feedback HUD pill
        if let Some((msg, expires)) = &self.feedback_pill {
            let rem = expires.saturating_duration_since(Instant::now()).as_secs_f32();
            let fade = (rem / 0.25).clamp(0.0, 1.0) * alpha;
            if fade > 0.02 {
                let tw = c.measure_text_width(&pal.ui_font, msg, 11.0, FontWeight::SemiBold);
                let fw = (tw + 36.0).clamp(72.0, 140.0);
                let fx = px + (pw - fw) * 0.5;
                let fy = if dots_mode { py + ph - 32.0 } else { nav_y - 30.0 };
                draw_hud_toast(c, fx, fy, fw, 23.0, pal, fade);
                icons::draw(c, icons::CHECK, fx + 9.0, fy + 5.5, 12.0, pal.accent.with_alpha(fade));
                c.draw_text_font(&pal.ui_font, msg, fx + 22.0, fy, fw - 30.0, 23.0, 11.0, FontWeight::SemiBold, pal.big_text.with_alpha(fade), TextAlign::Center);
            }
        }
        let tabs = rt.enabled_tabs();
        if dots_mode {
            let rail_x = px + pw - rail_w - 6.0;
            let gear_d = 22.0;
            let gx = rail_x + (rail_w - gear_d) * 0.5;
            let gy = py + ph - gear_d - 10.0;
            let g_hov = self.is_hovered(gx, gy, gear_d, gear_d);
            self.gear_angle.set_target(if g_hov { 45.0 } else { 0.0 });
            draw_circle_glass_btn(c, gx, gy, gear_d, g_hov, pal, alpha);
            icons::draw_rotated(
                c,
                icons::SETTINGS,
                gx + gear_d * 0.5,
                gy + gear_d * 0.5,
                11.5,
                self.gear_angle.value,
                if g_hov { pal.big_text.with_alpha(alpha) } else { pal.small_text.with_alpha(alpha) },
            );
            self.hits.push(HitTarget {
                x: gx,
                y: gy,
                w: gear_d,
                h: gear_d,
                action: IslandAction::OpenSettings,
                slider: None,
            });

            let avail_top = py + 14.0;
            let avail_bot = gy - 8.0;
            let count = tabs.len().max(1);
            let step_y = if count <= 1 {
                10.0
            } else {
                ((avail_bot - avail_top - 14.0) / (count - 1) as f32).clamp(8.5, 11.5)
            };
            let stack_h = (count.saturating_sub(1) as f32) * step_y + 14.0;
            let stack_top = avail_top + ((avail_bot - avail_top - stack_h) * 0.5).max(0.0);
            let dot_cx = rail_x + rail_w * 0.5;

            let active_idx = tabs.iter().position(|&t| t == rt.active_tab).unwrap_or(0);
            let target_y = active_idx as f32 * step_y;
            if (self.dot_marker_y.value - target_y).abs() > 140.0 {
                self.dot_marker_y.snap(target_y);
            } else {
                self.dot_marker_y.set_target(target_y);
            }

            let unread_inbox = rt.inbox.unread_count() > 0;
            for (i, &tab) in tabs.iter().enumerate() {
                let dy = stack_top + i as f32 * step_y + 4.5;
                let hit_y = dy - step_y * 0.5;
                let hov = self.is_hovered(rail_x, hit_y, rail_w, step_y);
                let dot_a = if hov { alpha } else { alpha * 0.72 };
                if tab == WidgetTab::Inbox && unread_inbox && tab != rt.active_tab {
                    draw_status_led(c, dot_cx, dy + 2.5, 2.8, pal.accent.with_alpha(alpha));
                } else {
                    draw_nav_dot(c, dot_cx - 2.5, dy, 5.0, pal, dot_a);
                }
                self.hits.push(HitTarget {
                    x: rail_x,
                    y: hit_y,
                    w: rail_w,
                    h: step_y,
                    action: IslandAction::SelectTab(tab),
                    slider: None,
                });
            }
            let active_y = stack_top + self.dot_marker_y.value.clamp(0.0, (stack_h - 14.0).max(0.0));
            draw_nav_dot_active(c, dot_cx - 2.5, active_y, 5.0, 14.0, pal, alpha);
            return;
        }
        let gear_d = 34.0;
        let dock_w = pw - pad * 2.0 - gear_d - 8.0;
        let dock_x = px + pad;
        draw_dock_capsule(c, dock_x, nav_y, dock_w, nav_h, pal, alpha);

        let need_scroll = tabs.len() > MAX_VIS_TABS;
        let chev_w = if need_scroll { 18.0 } else { 0.0 };
        let start = if need_scroll {
            self.tab_scroll_idx.min(tabs.len() - MAX_VIS_TABS)
        } else {
            0
        };
        let end = (start + MAX_VIS_TABS).min(tabs.len());
        let visible = &tabs[start..end];
        let bar_x = dock_x + 4.0 + if need_scroll { chev_w + 2.0 } else { 0.0 };
        let bar_w = dock_w - 8.0 - if need_scroll { (chev_w + 2.0) * 2.0 } else { 0.0 };
        let tab_w = (bar_w / visible.len().max(1) as f32).min(68.0);

        if need_scroll {
            let can_prev = start > 0;
            let prev_x = dock_x + 4.0;
            let p_hov = can_prev && self.is_hovered(prev_x, nav_y + 3.0, chev_w, nav_h - 6.0);
            if p_hov {
                draw_dock_tab_hover(c, prev_x, nav_y + 3.0, chev_w, nav_h - 6.0, pal, alpha);
            }
            let p_col = if can_prev { pal.big_text.with_alpha(0.88 * alpha) } else { pal.muted_text.with_alpha(0.32 * alpha) };
            icons::draw(c, icons::CHEVRON_LEFT, prev_x + (chev_w - 13.0) * 0.5, nav_y + (nav_h - 13.0) * 0.5, 13.0, p_col);
            if can_prev {
                self.hits.push(HitTarget {
                    x: prev_x,
                    y: nav_y,
                    w: chev_w,
                    h: nav_h,
                    action: IslandAction::TabScrollPrev,
                    slider: None,
                });
            }

            let can_next = end < tabs.len();
            let next_x = bar_x + visible.len() as f32 * tab_w + 2.0;
            let n_hov = can_next && self.is_hovered(next_x, nav_y + 3.0, chev_w, nav_h - 6.0);
            if n_hov {
                draw_dock_tab_hover(c, next_x, nav_y + 3.0, chev_w, nav_h - 6.0, pal, alpha);
            }
            let n_col = if can_next { pal.big_text.with_alpha(0.88 * alpha) } else { pal.muted_text.with_alpha(0.32 * alpha) };
            icons::draw(c, icons::CHEVRON_RIGHT, next_x + (chev_w - 13.0) * 0.5, nav_y + (nav_h - 13.0) * 0.5, 13.0, n_col);
            if can_next {
                self.hits.push(HitTarget {
                    x: next_x,
                    y: nav_y,
                    w: chev_w,
                    h: nav_h,
                    action: IslandAction::TabScrollNext,
                    slider: None,
                });
            }
        }

        // Gliding Liquid Glass lens pill behind the active tab (island-local coordinates)
        if let Some(vis_i) = visible.iter().position(|&t| t == rt.active_tab) {
            let local_target_x = (bar_x - px) + vis_i as f32 * tab_w + 1.0;
            if (self.tab_pill_local_x.value - local_target_x).abs() > 180.0 {
                self.tab_pill_local_x.snap(local_target_x);
                self.tab_pill_w.snap(tab_w - 2.0);
            } else {
                self.tab_pill_local_x.set_target(local_target_x);
                self.tab_pill_w.set_target(tab_w - 2.0);
            }
            let lx = px + self.tab_pill_local_x.value;
            let lw = self.tab_pill_w.value;
            draw_dock_lens(c, lx, nav_y + 3.0, lw, nav_h - 6.0, pal, alpha);
        }

        for (i, &tab) in visible.iter().enumerate() {
            let tx = bar_x + i as f32 * tab_w;
            let active = tab == rt.active_tab;
            let hov = self.is_hovered(tx, nav_y + 3.0, tab_w - 2.0, nav_h - 6.0);
            if !active && hov {
                draw_dock_tab_hover(c, tx, nav_y + 3.0, tab_w - 2.0, nav_h - 6.0, pal, 0.85 * alpha);
            }
            let ic_col = if active {
                pal.accent.with_alpha(alpha)
            } else if hov {
                pal.big_text.with_alpha(0.90 * alpha)
            } else {
                pal.small_text.with_alpha(pal.small_text.a * alpha * 0.85)
            };
            let tx_col = if active {
                pal.big_text.with_alpha(alpha)
            } else {
                pal.small_text.with_alpha(pal.small_text.a * alpha * 0.82)
            };
            icons::draw(c, tab_icon(tab), tx + (tab_w - 2.0 - 12.5) * 0.5, nav_y + 5.5, 12.5, ic_col);
            if tab == WidgetTab::Inbox && rt.inbox.unread_count() > 0 {
                draw_status_led(c, tx + (tab_w - 2.0) * 0.5 + 8.0, nav_y + 7.5, 2.3, pal.accent.with_alpha(alpha));
            }
            c.draw_text_font(
                &pal.ui_font,
                tab.label(),
                tx,
                nav_y + 19.0,
                tab_w - 2.0,
                13.0,
                8.2,
                if active { FontWeight::SemiBold } else { FontWeight::Medium },
                tx_col,
                TextAlign::Center,
            );
            self.hits.push(HitTarget {
                x: tx,
                y: nav_y,
                w: tab_w,
                h: nav_h,
                action: IslandAction::SelectTab(tab),
                slider: None,
            });
        }

        // Detached circular Liquid Glass Settings button with real FigCraft Lucide Settings gear
        let gx = px + pw - pad - gear_d;
        let gy = nav_y + (nav_h - gear_d) * 0.5;
        let g_hov = self.is_hovered(gx, gy, gear_d, gear_d);
        self.gear_angle.set_target(if g_hov { 45.0 } else { 0.0 });
        draw_circle_glass_btn(c, gx, gy, gear_d, g_hov, pal, alpha);
        icons::draw_rotated(
            c,
            icons::SETTINGS,
            gx + gear_d * 0.5,
            gy + gear_d * 0.5,
            15.5,
            self.gear_angle.value,
            if g_hov { pal.big_text.with_alpha(alpha) } else { pal.small_text.with_alpha(alpha) },
        );
        self.hits.push(HitTarget {
            x: gx,
            y: gy,
            w: gear_d,
            h: gear_d,
            action: IslandAction::OpenSettings,
            slider: None,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_live(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let accent = pal.accent.with_alpha(a);
        let now = Local::now();

        // Top hero row: Equal-width tabular HH:MM + baseline seconds + Date on left | Sparkline CPU/RAM gauges on right
        let (hhmm, mer) = format_hm(now.hour(), now.minute(), rt.settings.clock_12h);
        let ss = format!("{:02}", now.second());
        let date_str = now.format("%A, %b %d").to_string();
        let hw = draw_tabular_time(c, &pal.display_font, &hhmm, x, y - 2.0, 128.0, 34.0, 28.0, FontWeight::Bold, big, accent, glow, self.min_flip, 1.0, TextAlign::Left);
        if let Some(m) = mer {
            c.draw_glow_text_font(&pal.ui_font, m, x + hw + 5.0, y + 1.0, 26.0, 14.0, 9.5, FontWeight::SemiBold, small, glow, TextAlign::Left);
        }
        draw_tabular_time(c, &pal.display_font, &ss, x + hw + 5.0, y + 12.0, 32.0, 16.0, 12.0, FontWeight::SemiBold, small, small, glow, 1.0, self.sec_flip, TextAlign::Left);
        c.draw_text_font(&pal.ui_font, &date_str, x + 2.0, y + 34.0, 180.0, 18.0, 11.5, FontWeight::Medium, small, TextAlign::Left);

        let rx = x + w - 166.0;
        draw_spark_meter(c, rx, y + 2.0, 166.0, "CPU", self.cpu_smooth.value, &self.cpu_history, pal, glow, a);
        draw_spark_meter(c, rx, y + 26.0, 166.0, "RAM", self.ram_smooth.value, &self.ram_history, pal, glow, a);

        let mid_y = y + 60.0;
        draw_divider(c, x, mid_y, w, pal, a);

        // Middle live strip: Media OR Master Volume + Mic Mute
        let row_y = mid_y + 10.0;
        if rt.media.active {
            let title = if rt.media.title.is_empty() { "Playing" } else { &rt.media.title };
            let artist = &rt.media.artist;
            draw_spectrum_bars(c, x, row_y + 18.0, 30.0, 20.0, &self.spectrum[..6], accent);
            c.draw_glow_text_font(&pal.ui_font, title, x + 38.0, row_y, w - 144.0, 19.0, 13.5, FontWeight::SemiBold, big, glow, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, artist, x + 38.0, row_y + 18.0, w - 144.0, 16.0, 11.0, FontWeight::Normal, small, TextAlign::Left);
            self.draw_media_transport(c, rt.media.playing, x + w - 98.0, row_y + 4.0, pal, a);
        } else {
            let vol = self.vol_smooth.value.clamp(0.0, 1.0);
            draw_speaker_icon(c, x + 10.0, row_y + 16.0, vol, rt.audio.master_muted, big);
            self.hits.push(HitTarget {
                x,
                y: row_y + 4.0,
                w: 24.0,
                h: 24.0,
                action: IslandAction::ToggleMute,
                slider: None,
            });
            self.draw_slider(
                c,
                x + 30.0,
                row_y + 10.0,
                w - 110.0,
                vol,
                rt.audio.master_peak,
                pal,
                a,
                SliderKind::MasterVol,
                IslandAction::SetMasterVol(vol),
            );
            c.draw_glow_text_font(
                &pal.display_font,
                &format!("{}%", (vol * 100.0).round() as i32),
                x + w - 74.0,
                row_y + 6.0,
                40.0,
                20.0,
                12.0,
                FontWeight::SemiBold,
                big,
                glow,
                TextAlign::Right,
            );
            self.draw_mic_btn(c, x + w - 28.0, row_y + 2.0, 28.0, rt.audio.mic_muted, pal, a);
        }

        // Bottom live plugin / addon strip
        let plug_y = (y + h - 46.0).max(row_y + 42.0);
        draw_divider(c, x, plug_y - 8.0, w, pal, a);
        if !rt.live_cards.is_empty() {
            let count = rt.live_cards.len().min(2);
            let cw = (w - (count as f32 - 1.0) * 10.0) / count as f32;
            for (i, card) in rt.live_cards.iter().take(2).enumerate() {
                let cx = x + i as f32 * (cw + 10.0);
                let tone = card
                    .progress
                    .map(|p| BarTone::from_pct((p * 100.0).round() as u8, false))
                    .unwrap_or(BarTone::Accent);
                let ac = if card.id.starts_with("battray:") {
                    match tone {
                        BarTone::Green => pal.green.with_alpha(a),
                        BarTone::Amber => pal.gold.with_alpha(a),
                        BarTone::Danger => pal.danger.with_alpha(a),
                        BarTone::Accent => accent,
                    }
                } else {
                    card.accent
                        .as_deref()
                        .map(|h| Color::from_hex(h, a))
                        .unwrap_or(accent)
                };
                let val_glow = if pal.is_dark {
                    glow.map(|(_, inten)| ([ac.r, ac.g, ac.b], inten * 0.65))
                } else {
                    None
                };
                let hov = self.is_hovered(cx, plug_y, cw, 40.0);
                draw_glass_card(c, cx, plug_y, cw, 40.0, pal, (if hov && !card.command.is_empty() { 1.0 } else { 0.90 }) * a);
                if let Some(kind) = card.badge.as_deref() {
                    draw_peripheral_icon(c, &card.title, kind, cx + 6.0, plug_y + 6.5, 25.0, pal, a);
                } else {
                    draw_status_led(c, cx + 18.0, plug_y + 19.0, 3.5, ac);
                }
                if let Some(p) = card.progress {
                    draw_progress_bar(c, cx + 12.0, plug_y + 34.0, cw - 24.0, 3.0, p, tone, pal, a);
                }
                c.draw_glow_text_font(&pal.ui_font, &card.title, cx + 36.0, plug_y + 3.0, cw - 84.0, 16.0, 11.2, FontWeight::SemiBold, big, glow, TextAlign::Left);
                c.draw_text_font(&pal.ui_font, &card.sub, cx + 36.0, plug_y + 17.0, cw - 84.0, 14.0, 10.0, FontWeight::Normal, small, TextAlign::Left);
                c.draw_glow_text_font(&pal.display_font, &card.value, cx + cw - 52.0, plug_y + 9.0, 42.0, 20.0, 11.8, FontWeight::Bold, ac, val_glow, TextAlign::Right);
                if !card.command.is_empty() {
                    self.hits.push(HitTarget {
                        x: cx,
                        y: plug_y,
                        w: cw,
                        h: 40.0,
                        action: IslandAction::LaunchPlugin(card.command.clone()),
                        slider: None,
                    });
                }
            }
        } else {
            let enabled_plugs: Vec<_> = rt.settings.plugins.iter().filter(|p| p.enabled).take(3).collect();
            if enabled_plugs.is_empty() {
                let status = if rt.focus.running {
                    format!("Focus {}", rt.focus.formatted_remaining())
                } else {
                    "Add-ons".to_string()
                };
                c.draw_text_font(&pal.ui_font, &status, x, plug_y + 10.0, 160.0, 20.0, 11.5, FontWeight::Medium, small, TextAlign::Left);
                let act = if rt.focus.running {
                    IslandAction::SelectTab(WidgetTab::Focus)
                } else if rt.enabled_tabs().contains(&WidgetTab::Plugins) {
                    IslandAction::SelectTab(WidgetTab::Plugins)
                } else {
                    IslandAction::OpenSettings
                };
                self.draw_pill_btn(c, x + w - 64.0, plug_y + 8.0, 64.0, 24.0, "Open", false, pal, a, act);
            } else {
                let n = enabled_plugs.len();
                let cw = (w - (n as f32 - 1.0) * 8.0) / n as f32;
                for (i, p) in enabled_plugs.iter().enumerate() {
                    let cx = x + i as f32 * (cw + 8.0);
                    let hov = self.is_hovered(cx, plug_y + 4.0, cw, 32.0);
                    draw_glass_card(c, cx, plug_y + 4.0, cw, 32.0, pal, (if hov { 1.0 } else { 0.90 }) * a);
                    let dot = p.accent.as_deref().map(|h| Color::from_hex(h, a)).unwrap_or(accent);
                    draw_status_led(c, cx + 12.0, plug_y + 20.0, 3.0, dot);
                    c.draw_text_font(&pal.ui_font, &p.name, cx + 22.0, plug_y + 4.0, cw - 28.0, 32.0, 11.5, FontWeight::SemiBold, big, TextAlign::Left);
                    if !p.command.is_empty() {
                        self.hits.push(HitTarget {
                            x: cx,
                            y: plug_y + 4.0,
                            w: cw,
                            h: 32.0,
                            action: IslandAction::LaunchPlugin(p.command.clone()),
                            slider: None,
                        });
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_media(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let accent = pal.accent.with_alpha(a);

        let title = if rt.media.active && !rt.media.title.is_empty() {
            rt.media.title.as_str()
        } else {
            "No Media"
        };
        let artist = if rt.media.active && !rt.media.artist.is_empty() {
            rt.media.artist.as_str()
        } else {
            "Idle"
        };

        draw_media_tile(c, x, y + 2.0, 48.0, pal, a);
        if rt.media.active && rt.media.playing {
            draw_spectrum_bars(c, x + 7.0, y + 26.0, 34.0, 24.0, &self.spectrum[..7], accent);
        } else {
            let breath = 0.55 + 0.35 * (self.clock_phase * 0.9).sin().abs();
            icons::draw(c, icons::AUDIO_LINES, x + 13.0, y + 15.0, 22.0, accent.with_alpha(breath * a));
        }
        c.draw_glow_text_font(&pal.ui_font, title, x + 60.0, y + 4.0, w - 64.0, 24.0, 16.0, FontWeight::Bold, big, glow, TextAlign::Left);
        c.draw_text_font(&pal.ui_font, artist, x + 60.0, y + 28.0, w - 64.0, 18.0, 12.0, FontWeight::Medium, small, TextAlign::Left);

        // Seekable progress slider + timestamps
        let bar_y = y + 60.0;
        let prog = if rt.media.duration_secs > 0.0 {
            (rt.media.position_secs as f32 / rt.media.duration_secs as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let media_a = if rt.media.active { a } else { a * 0.45 };
        self.draw_slider(c, x, bar_y, w, prog, 0.0, pal, media_a, SliderKind::MediaSeek, IslandAction::MediaSeek(prog));
        draw_tabular_time(c, &pal.display_font, &fmt_secs(rt.media.position_secs as u32), x, bar_y + 18.0, 60.0, 14.0, 10.0, FontWeight::Medium, small, small, None, 1.0, 1.0, TextAlign::Left);
        draw_tabular_time(c, &pal.display_font, &fmt_secs(rt.media.duration_secs as u32), x + w - 60.0, bar_y + 18.0, 60.0, 14.0, 10.0, FontWeight::Medium, small, small, None, 1.0, 1.0, TextAlign::Right);

        // Centered transport controls
        self.draw_media_transport(c, rt.media.playing, x + (w - 106.0) * 0.5, y + 96.0, pal, media_a);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_battery(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        c.draw_glow_text_font(&pal.display_font, "Battery", x, y, 140.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        if let Some(sys_pct) = rt.pulse.battery_percent {
            let lbl = format!("PC {}%", sys_pct);
            c.draw_text_font(&pal.display_font, &lbl, x + w - 104.0, y, 86.0, 22.0, 11.5, FontWeight::SemiBold, small, TextAlign::Right);
            if rt.pulse.charging {
                icons::draw(c, icons::ZAP, x + w - 16.0, y + 4.0, 13.0, pal.green.with_alpha(a));
            }
        }
        draw_divider(c, x, y + 28.0, w, pal, a);

        if rt.battery_devices.is_empty() {
            if let Some(sys_pct) = rt.pulse.battery_percent {
                let ry = y + 38.0;
                let tone = BarTone::from_pct(sys_pct, rt.pulse.charging);
                let fill_col = match tone {
                    BarTone::Green => pal.green.with_alpha(a),
                    BarTone::Amber => pal.gold.with_alpha(a),
                    BarTone::Danger => pal.danger.with_alpha(a),
                    BarTone::Accent => pal.accent.with_alpha(a),
                };
                let val_glow = if pal.is_dark {
                    glow.map(|(_, inten)| ([fill_col.r, fill_col.g, fill_col.b], inten * 0.65))
                } else {
                    None
                };
                draw_glass_card(c, x, ry, w, 46.0, pal, 0.92 * a);
                draw_peripheral_icon(c, "System", "laptop", x + 10.0, ry + 9.0, 28.0, pal, a);
                c.draw_text_font(&pal.ui_font, "System", x + 46.0, ry + 6.0, w - 188.0, 17.0, 12.5, FontWeight::SemiBold, big, TextAlign::Left);
                c.draw_text_font(&pal.ui_font, if rt.pulse.charging { "Charging" } else { "Battery" }, x + 46.0, ry + 23.0, w - 188.0, 14.0, 10.5, FontWeight::Normal, small, TextAlign::Left);
                let bar_x = x + w - 134.0;
                let bar_w = 72.0;
                let ratio = (sys_pct as f32 / 100.0).clamp(0.0, 1.0);
                draw_progress_bar(c, bar_x, ry + 19.5, bar_w, 6.0, ratio, tone, pal, a);
                c.draw_glow_text_font(&pal.display_font, &format!("{sys_pct}%"), x + w - 56.0, ry + 13.0, 44.0, 20.0, 12.5, FontWeight::Bold, fill_col, val_glow, TextAlign::Right);
                return;
            }
            icons::draw(c, icons::ZAP, x + (w - 20.0) * 0.5, y + 52.0, 20.0, small.with_alpha(0.55 * a));
            c.draw_text_font(&pal.ui_font, "No Devices", x, y + 78.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }

        self.list_max_scroll = rt.battery_devices.len().saturating_sub(3);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, dev) in rt.battery_devices.iter().skip(skip).take(3).enumerate() {
            let ry = y + 36.0 + i as f32 * 52.0;
            let tone = BarTone::from_pct(dev.percent, dev.charging);
            let fill_col = match tone {
                BarTone::Green => pal.green.with_alpha(a),
                BarTone::Amber => pal.gold.with_alpha(a),
                BarTone::Danger => pal.danger.with_alpha(a),
                BarTone::Accent => pal.accent.with_alpha(a),
            };
            let val_glow = if pal.is_dark {
                glow.map(|(_, inten)| ([fill_col.r, fill_col.g, fill_col.b], inten * 0.65))
            } else {
                None
            };
            draw_glass_card(c, x, ry, row_w, 44.0, pal, 0.92 * a);

            // Real BatTray peripheral hardware icon
            draw_peripheral_icon(c, &dev.name, &dev.kind, x + 10.0, ry + 8.0, 28.0, pal, a);

            // Device name + connection/ETA subtitle
            let has_trend = dev.history.len() >= 2
                && dev.history.iter().min() != dev.history.iter().max();
            let text_w = if has_trend { row_w - 212.0 } else { row_w - 170.0 };
            c.draw_text_font(&pal.ui_font, &dev.name, x + 46.0, ry + 6.0, text_w, 17.0, 11.4, FontWeight::SemiBold, big, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, &dev.sub, x + 46.0, ry + 23.0, text_w, 14.0, 10.2, FontWeight::Normal, small, TextAlign::Left);

            // Mini discharge sparkline normalized to observed range
            if has_trend {
                let lo = dev.history.iter().copied().min().unwrap_or(0).saturating_sub(5) as f32;
                let hi = dev.history.iter().copied().max().unwrap_or(100).saturating_add(5).min(100) as f32;
                let span = (hi - lo).max(10.0);
                let hist: Vec<f32> = dev.history.iter().map(|&p| ((p as f32 - lo) / span).clamp(0.0, 1.0)).collect();
                draw_sparkline(c, x + row_w - 160.0, ry + 14.0, 36.0, 16.0, &hist, fill_col, pal.is_dark);
            }

            let bar_x = x + row_w - 116.0;
            let bar_w = 58.0;
            let ratio = (dev.percent as f32 / 100.0).clamp(0.0, 1.0);
            draw_progress_bar(c, bar_x, ry + 18.5, bar_w, 6.0, ratio, tone, pal, a);
            c.draw_glow_text_font(
                &pal.display_font,
                &format!("{}%", dev.percent),
                x + row_w - 54.0,
                ry + 12.0,
                42.0,
                20.0,
                12.0,
                FontWeight::Bold,
                fill_col,
                val_glow,
                TextAlign::Right,
            );
            if dev.charging {
                icons::draw(c, icons::ZAP, x + row_w - 14.0, ry + 16.0, 10.0, fill_col);
            }
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y + 36.0, 148.0, 3, rt.battery_devices.len(), pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_focus(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let accent = pal.accent.with_alpha(a);

        let cx = x + 46.0;
        let cy = y + 52.0;
        let rad = 36.0;
        draw_focus_well(c, cx, cy, rad + 6.0, pal, a);
        let sweep = (rt.focus.progress() * 360.0).max(2.0);
        c.draw_liquid_arc(cx, cy, rad, -90.0, sweep, 4.5, accent);
        let tip_a = (-90.0 + sweep).to_radians();
        draw_focus_tip_orb(c, cx + rad * tip_a.cos(), cy + rad * tip_a.sin(), 8.5, a);
        let breath = if rt.focus.running { 0.65 + 0.35 * (self.clock_phase * 1.3).sin().abs() } else { 0.85 };
        icons::draw(c, icons::SPARKLES, cx - 9.0, cy - 13.0, 18.0, accent.with_alpha(breath * a));
        let cyc_txt = format!("{}/{}", rt.focus.session_index.clamp(1, rt.settings.focus_cycles.max(1)), rt.settings.focus_cycles.max(1));
        c.draw_text_font(&pal.display_font, &cyc_txt, cx - 22.0, cy + 7.0, 44.0, 14.0, 9.5, FontWeight::SemiBold, small, TextAlign::Center);

        let mins = rt.focus.remaining_secs / 60;
        let secs = rt.focus.remaining_secs % 60;
        let phase_lbl = match rt.focus.phase {
            FocusPhase::Idle => "Ready",
            FocusPhase::Work => "Focus",
            FocusPhase::ShortBreak => "Break",
            FocusPhase::LongBreak => "Rest",
        };
        draw_tabular_time(
            c,
            &pal.display_font,
            &format!("{mins:02}:{secs:02}"),
            x + 100.0,
            y + 10.0,
            150.0,
            34.0,
            28.0,
            FontWeight::Bold,
            big,
            accent,
            glow,
            1.0,
            1.0,
            TextAlign::Left,
        );
        c.draw_text_font(&pal.ui_font, phase_lbl, x + 102.0, y + 46.0, 90.0, 18.0, 12.0, FontWeight::Medium, small, TextAlign::Left);
        c.draw_text_font(
            &pal.ui_font,
            &format!("Today: {}", rt.focus.completed_today()),
            x + w - 90.0,
            y + 16.0,
            90.0,
            18.0,
            11.0,
            FontWeight::Medium,
            small,
            TextAlign::Right,
        );

        let by = y + 72.0;
        let start_lbl = if rt.focus.running { "Pause" } else { "Start" };
        self.draw_pill_styled(c, x + 100.0, by, 72.0, 26.0, start_lbl, PillStyle::Primary, pal, a, IslandAction::FocusToggle);
        self.draw_pill_styled(c, x + 180.0, by, 62.0, 26.0, "Reset", PillStyle::Glass, pal, a, IslandAction::FocusReset);
        self.draw_pill_styled(c, x + 250.0, by, 56.0, 26.0, "Skip", PillStyle::Glass, pal, a, IslandAction::FocusSkip);

        let ny = y + 114.0;
        draw_divider(c, x, ny - 6.0, w, pal, a);
        let noises = [
            (AmbientNoise::Off, "Off"),
            (AmbientNoise::White, "White"),
            (AmbientNoise::Pink, "Pink"),
            (AmbientNoise::Brown, "Brown"),
        ];
        let bw = (w - 86.0 - 24.0) / 4.0;
        for (i, (mode, lbl)) in noises.iter().enumerate() {
            let bx = x + i as f32 * (bw + 6.0);
            let st = if rt.focus.noise == *mode { PillStyle::Tinted } else { PillStyle::Glass };
            self.draw_pill_styled(c, bx, ny + 4.0, bw, 26.0, lbl, st, pal, a, IslandAction::SetZenNoise(*mode));
        }
        let dim_st = if rt.focus.dim_screen { PillStyle::Tinted } else { PillStyle::Glass };
        self.draw_pill_styled(c, x + w - 76.0, ny + 4.0, 76.0, 26.0, "Dim", dim_st, pal, a, IslandAction::ToggleZenDim);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_mixer(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);

        let mv = rt.audio.master_volume.clamp(0.0, 1.0);
        draw_speaker_icon(c, x + 10.0, y + 14.0, mv, rt.audio.master_muted, big);
        self.hits.push(HitTarget {
            x,
            y: y + 2.0,
            w: 24.0,
            h: 24.0,
            action: IslandAction::ToggleMute,
            slider: None,
        });
        c.draw_glow_text_font(&pal.ui_font, "Master", x + 30.0, y + 4.0, 92.0, 20.0, 12.5, FontWeight::SemiBold, big, glow, TextAlign::Left);
        self.draw_slider(c, x + 128.0, y + 7.0, w - 208.0, mv, rt.audio.master_peak, pal, a, SliderKind::MasterVol, IslandAction::SetMasterVol(mv));
        c.draw_glow_text_font(
            &pal.display_font,
            &format!("{}%", (mv * 100.0).round() as i32),
            x + w - 74.0,
            y + 4.0,
            38.0,
            20.0,
            12.0,
            FontWeight::SemiBold,
            big,
            glow,
            TextAlign::Right,
        );
        self.draw_mic_btn(c, x + w - 28.0, y, 28.0, rt.audio.mic_muted, pal, a);

        draw_divider(c, x, y + 34.0, w, pal, a);

        if rt.audio.app_sessions.is_empty() {
            c.draw_text_font(&pal.ui_font, "No Active Apps", x, y + 78.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }

        self.list_max_scroll = rt.audio.app_sessions.len().saturating_sub(4);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, app) in rt.audio.app_sessions.iter().skip(skip).take(4).enumerate() {
            let ry = y + 44.0 + i as f32 * 30.0;
            let v = app.volume.clamp(0.0, 1.0);
            draw_speaker_icon(c, x + 10.0, ry + 12.0, v, app.muted, small);
            self.hits.push(HitTarget {
                x,
                y: ry,
                w: 24.0,
                h: 24.0,
                action: IslandAction::ToggleAppMute(app.pid),
                slider: None,
            });
            c.draw_text_font(&pal.ui_font, &app.name, x + 28.0, ry + 2.0, 98.0, 20.0, 11.5, FontWeight::Medium, small, TextAlign::Left);
            self.draw_slider(c, x + 128.0, ry + 5.0, row_w - 208.0, v, app.peak, pal, a, SliderKind::AppVol(app.pid), IslandAction::SetAppVol(app.pid, v));
            c.draw_text_font(
                &pal.display_font,
                &format!("{}%", (v * 100.0).round() as i32),
                x + row_w - 74.0,
                ry + 2.0,
                38.0,
                20.0,
                11.0,
                FontWeight::Medium,
                small,
                TextAlign::Right,
            );
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y + 44.0, 114.0, 4, rt.audio.app_sessions.len(), pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_shelf(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let has_items = !rt.shelf.items.is_empty();
        c.draw_glow_text_font(&pal.display_font, &format!("Shelf ({})", rt.shelf.items.len()), x, y, 160.0, 24.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        if has_items {
            self.draw_pill_btn(c, x + w - 122.0, y, 56.0, 24.0, "Zip", true, pal, a, IslandAction::ShelfZip);
            self.draw_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", false, pal, a, IslandAction::ShelfClear);
        } else {
            draw_glass_pill_btn(c, x + w - 122.0, y, 56.0, 24.0, "Zip", PillStyle::Glass, false, pal, 0.35 * a);
            draw_glass_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", PillStyle::Glass, false, pal, 0.35 * a);
        }
        draw_divider(c, x, y + 32.0, w, pal, a);

        if !has_items {
            draw_dropzone(c, x, y + 42.0, w, 92.0, pal, a);
            icons::draw(c, icons::UPLOAD, x + (w - 20.0) * 0.5, y + 62.0, 20.0, small.with_alpha(0.65 * a));
            c.draw_text_font(&pal.ui_font, "Drop Files", x, y + 90.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
        } else {
            self.list_max_scroll = rt.shelf.items.len().saturating_sub(4);
            let skip = self.list_scroll.min(self.list_max_scroll);
            let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
            for (i, item) in rt.shelf.items.iter().skip(skip).take(4).enumerate() {
                let ry = y + 38.0 + i as f32 * 28.0;
                let hov = self.is_hovered(x, ry, row_w - 28.0, 24.0);
                if hov {
                    draw_row_hover(c, x, ry, row_w - 28.0, 24.0, pal, a);
                }
                icons::draw(
                    c,
                    if item.is_dir { icons::FOLDER } else { icons::FILE },
                    x + 5.0,
                    ry + 5.0,
                    14.0,
                    if item.is_dir { pal.gold.with_alpha(a) } else { pal.accent.with_alpha(a) },
                );
                c.draw_text_font(&pal.ui_font, &item.name, x + 24.0, ry, row_w - 110.0, 24.0, 12.0, FontWeight::Medium, big, TextAlign::Left);
                let sz = if item.is_dir { "Folder".to_string() } else { hi_core::stores::format_bytes(item.size_bytes) };
                c.draw_text_font(&pal.ui_font, &sz, x + row_w - 86.0, ry, 54.0, 24.0, 10.5, FontWeight::Normal, small, TextAlign::Right);
                self.hits.push(HitTarget {
                    x,
                    y: ry,
                    w: row_w - 28.0,
                    h: 24.0,
                    action: IslandAction::ShelfReveal(item.path.clone()),
                    slider: None,
                });
                self.draw_close_x(c, x + row_w - 22.0, ry + 2.0, 20.0, pal, a, IslandAction::ShelfRemove(item.path.clone()));
            }
            if self.list_max_scroll > 0 {
                self.draw_list_scrollbar(c, x + w - 4.0, y + 38.0, 108.0, 4, rt.shelf.items.len(), pal, a);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_clips(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let ordered = rt.clipboard.search("");
        c.draw_glow_text_font(&pal.display_font, "Clips", x, y, 120.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        if ordered.is_empty() {
            draw_glass_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", PillStyle::Glass, false, pal, 0.35 * a);
        } else {
            self.draw_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", false, pal, a, IslandAction::ClearClips);
        }
        draw_divider(c, x, y + 30.0, w, pal, a);

        if ordered.is_empty() {
            icons::draw(c, icons::COPY, x + (w - 20.0) * 0.5, y + 54.0, 20.0, small.with_alpha(0.55 * a));
            c.draw_text_font(&pal.ui_font, "No Clips", x, y + 80.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }
        self.list_max_scroll = ordered.len().saturating_sub(4);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, item) in ordered.iter().skip(skip).take(4).enumerate() {
            let ry = y + 36.0 + i as f32 * 30.0;
            let hov = self.is_hovered(x + 24.0, ry, row_w - 50.0, 26.0);
            if hov {
                draw_row_hover(c, x + 24.0, ry, row_w - 50.0, 26.0, pal, a);
            }
            self.draw_pin_btn(c, x, ry + 3.0, 20.0, item.pinned, pal, a, IslandAction::PinClip(item.id.clone()));
            let txt = item.text.lines().next().unwrap_or("");
            c.draw_text_font(&pal.ui_font, txt, x + 28.0, ry, row_w - 58.0, 26.0, 11.5, FontWeight::Medium, if hov { big } else { small }, TextAlign::Left);
            if let Some(orig_idx) = rt.clipboard.items.iter().position(|c_item| c_item.id == item.id) {
                self.hits.push(HitTarget {
                    x: x + 24.0,
                    y: ry,
                    w: row_w - 50.0,
                    h: 26.0,
                    action: IslandAction::CopyClip(orig_idx),
                    slider: None,
                });
            }
            self.draw_close_x(c, x + row_w - 22.0, ry + 3.0, 20.0, pal, a, IslandAction::RemoveClip(item.id.clone()));
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y + 36.0, 116.0, 4, ordered.len(), pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_notes(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        c.draw_glow_text_font(&pal.display_font, "Notes", x, y, 120.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        self.draw_pill_btn(c, x + w - 122.0, y, 56.0, 24.0, "New", self.note_editing, pal, a, IslandAction::NoteStartEdit);
        self.draw_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Paste", false, pal, a, IslandAction::NotePaste);
        draw_divider(c, x, y + 30.0, w, pal, a);

        let mut list_y = y + 36.0;
        let mut max_rows = 4;
        if self.note_editing {
            draw_input_field(c, x, list_y, w, 28.0, pal, a);
            let caret = if (self.clock_phase * 1.8).sin() >= 0.0 { "|" } else { "" };
            let txt = format!("{}{}", self.note_draft, caret);
            c.draw_text_font(&pal.ui_font, &txt, x + 10.0, list_y, w - 20.0, 28.0, 12.0, FontWeight::Medium, big, TextAlign::Left);
            list_y += 34.0;
            max_rows = 3;
        }

        let ordered = rt.notes.ordered();
        if ordered.is_empty() && !self.note_editing {
            icons::draw(c, icons::MESSAGE_SQUARE, x + (w - 20.0) * 0.5, y + 54.0, 20.0, small.with_alpha(0.55 * a));
            c.draw_text_font(&pal.ui_font, "No Notes", x, y + 80.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }
        self.list_max_scroll = ordered.len().saturating_sub(max_rows);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, n) in ordered.iter().skip(skip).take(max_rows).enumerate() {
            let ry = list_y + i as f32 * 28.0;
            let hov = self.is_hovered(x + 24.0, ry, row_w - 50.0, 24.0);
            if hov {
                draw_row_hover(c, x + 24.0, ry, row_w - 50.0, 24.0, pal, a);
            }
            self.draw_pin_btn(c, x, ry + 2.0, 20.0, n.pinned, pal, a, IslandAction::NotePin(n.id.clone()));
            let line = n.body.lines().next().unwrap_or("");
            c.draw_text_font(&pal.ui_font, line, x + 28.0, ry, row_w - 58.0, 24.0, 12.0, FontWeight::Medium, big, TextAlign::Left);
            self.hits.push(HitTarget {
                x: x + 24.0,
                y: ry,
                w: row_w - 50.0,
                h: 24.0,
                action: IslandAction::NoteCopy(n.body.clone()),
                slider: None,
            });
            self.draw_close_x(c, x + row_w - 22.0, ry + 2.0, 20.0, pal, a, IslandAction::NoteDelete(n.id.clone()));
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, list_y, max_rows as f32 * 28.0 - 4.0, max_rows, ordered.len(), pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_inbox(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let unread = rt.inbox.unread_count();
        let hdr = if unread > 0 { format!("Inbox ({unread})") } else { "Inbox".to_string() };
        c.draw_glow_text_font(&pal.display_font, &hdr, x, y, 140.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        if unread > 0 {
            self.draw_pill_btn(c, x + w - 134.0, y, 68.0, 24.0, "Read All", false, pal, a, IslandAction::InboxReadAll);
        } else {
            draw_glass_pill_btn(c, x + w - 134.0, y, 68.0, 24.0, "Read All", PillStyle::Glass, false, pal, 0.35 * a);
        }
        if rt.inbox.items.is_empty() {
            draw_glass_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", PillStyle::Glass, false, pal, 0.35 * a);
        } else {
            self.draw_pill_btn(c, x + w - 60.0, y, 60.0, 24.0, "Clear", false, pal, a, IslandAction::InboxClear);
        }
        draw_divider(c, x, y + 30.0, w, pal, a);

        if rt.inbox.items.is_empty() {
            icons::draw(c, icons::BELL, x + (w - 20.0) * 0.5, y + 54.0, 20.0, small.with_alpha(0.55 * a));
            c.draw_text_font(&pal.ui_font, "All Clear", x, y + 80.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }
        self.list_max_scroll = rt.inbox.items.len().saturating_sub(4);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, n) in rt.inbox.items.iter().skip(skip).take(4).enumerate() {
            let ry = y + 36.0 + i as f32 * 31.0;
            let row_hov = self.is_hovered(x, ry, row_w - 26.0, 28.0);
            if row_hov {
                draw_row_hover(c, x, ry, row_w - 26.0, 28.0, pal, a);
            }
            if !n.read {
                draw_status_led(c, x + 6.0, ry + 8.0, 2.8, pal.accent.with_alpha(a));
            }
            let title_clean = n.title.replace(['\r', '\n'], " ");
            let body_clean = n.body.replace(['\r', '\n'], " ");
            let age = fmt_rel_age(n.received_at);
            let meta = if n.app_name.is_empty() {
                age
            } else {
                format!("{} · {age}", n.app_name)
            };
            c.draw_text_font(&pal.ui_font, &title_clean, x + 14.0, ry, row_w * 0.52, 16.0, 12.0, FontWeight::SemiBold, big, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, &meta, x + row_w * 0.55, ry, row_w - row_w * 0.55 - 26.0, 16.0, 10.2, FontWeight::Medium, small, TextAlign::Right);
            c.draw_text_font(&pal.ui_font, &body_clean, x + 14.0, ry + 14.0, row_w - 40.0, 14.0, 10.5, FontWeight::Normal, small, TextAlign::Left);
            self.hits.push(HitTarget {
                x,
                y: ry,
                w: row_w - 26.0,
                h: 28.0,
                action: IslandAction::InboxMarkRead(n.id),
                slider: None,
            });
            self.draw_close_x(c, x + row_w - 22.0, ry + 4.0, 20.0, pal, a, IslandAction::InboxDismiss(n.id));
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y + 36.0, 120.0, 4, rt.inbox.items.len(), pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_plugins(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        c.draw_glow_text_font(&pal.display_font, "Add-ons", x, y, 140.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        self.draw_pill_btn(c, x + w - 72.0, y, 72.0, 24.0, "Manage", false, pal, a, IslandAction::OpenSettings);
        draw_divider(c, x, y + 30.0, w, pal, a);

        let acts = rt.hub.activities();
        let enabled_plugs: Vec<_> = rt.settings.plugins.iter().filter(|p| p.enabled).collect();
        if enabled_plugs.is_empty() && acts.is_empty() {
            icons::draw(c, icons::CPU, x + (w - 20.0) * 0.5, y + 54.0, 20.0, small.with_alpha(0.55 * a));
            c.draw_text_font(&pal.ui_font, "None", x, y + 80.0, w, 22.0, 12.5, FontWeight::Medium, small, TextAlign::Center);
            return;
        }
        let total_rows = acts.len() + enabled_plugs.len();
        self.list_max_scroll = total_rows.saturating_sub(3);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        enum AddonRow<'r> {
            Act(&'r hi_core::agents::LiveActivity),
            Plug(&'r hi_core::settings::PluginEntry),
        }
        let mut combined: Vec<AddonRow<'_>> = Vec::with_capacity(total_rows);
        for act in &acts {
            combined.push(AddonRow::Act(act));
        }
        for p in &enabled_plugs {
            combined.push(AddonRow::Plug(p));
        }
        for (row, item) in combined.iter().skip(skip).take(3).enumerate() {
            let ry = y + 36.0 + row as f32 * 38.0;
            match item {
                AddonRow::Act(act) => {
                    draw_glass_card(c, x, ry, row_w, 34.0, pal, 0.90 * a);
                    draw_status_led(c, x + 14.0, ry + 17.0, 3.5, pal.gold.with_alpha(a));
                    c.draw_text_font(&pal.ui_font, &act.label, x + 26.0, ry + 6.0, row_w - 96.0, 22.0, 12.0, FontWeight::SemiBold, big, TextAlign::Left);
                    c.draw_text_font(&pal.display_font, &format!("{}%", (act.progress * 100.0).round() as i32), x + row_w - 64.0, ry + 6.0, 52.0, 22.0, 11.5, FontWeight::Bold, pal.gold.with_alpha(a), TextAlign::Right);
                }
                AddonRow::Plug(p) => {
                    let hov = !p.command.is_empty() && self.is_hovered(x, ry, row_w, 34.0);
                    draw_glass_card(c, x, ry, row_w, 34.0, pal, (if hov { 1.0 } else { 0.90 }) * a);
                    let dot = p.accent.as_deref().map(|h| Color::from_hex(h, a)).unwrap_or(pal.green.with_alpha(a));
                    draw_status_led(c, x + 14.0, ry + 17.0, 3.5, dot);
                    c.draw_text_font(&pal.ui_font, &p.name, x + 26.0, ry + 6.0, row_w - 102.0, 22.0, 12.5, FontWeight::SemiBold, big, TextAlign::Left);
                    if !p.command.is_empty() {
                        self.draw_pill_btn(c, x + row_w - 66.0, ry + 6.0, 56.0, 22.0, "Open", false, pal, a, IslandAction::LaunchPlugin(p.command.clone()));
                        self.hits.push(HitTarget {
                            x,
                            y: ry,
                            w: row_w - 70.0,
                            h: 34.0,
                            action: IslandAction::LaunchPlugin(p.command.clone()),
                            slider: None,
                        });
                    }
                }
            }
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y + 36.0, 110.0, 3, total_rows, pal, a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_tab_clock(
        &mut self,
        c: &mut Canvas<'_>,
        rt: &IslandRuntime,
        pal: &Palette,
        glow: Option<([f32; 3], f32)>,
        x: f32,
        y: f32,
        w: f32,
        _h: f32,
        a: f32,
    ) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let accent = pal.accent.with_alpha(a);
        let now = Local::now();

        draw_watch_dial(c, x + 30.0, y + 34.0, 26.0, now.hour(), now.minute(), self.time_secs, big, accent, pal.is_dark);
        let (hhmm, mer) = format_hm(now.hour(), now.minute(), rt.settings.clock_12h);
        let hms = format!("{hhmm}:{:02}", now.second());
        let tw = draw_tabular_time(
            c,
            &pal.display_font,
            &hms,
            x + 70.0,
            y + 8.0,
            w - 74.0,
            34.0,
            25.0,
            FontWeight::Bold,
            big,
            accent,
            glow,
            self.min_flip,
            self.sec_flip,
            TextAlign::Left,
        );
        if let Some(m) = mer {
            c.draw_glow_text_font(&pal.ui_font, m, x + 70.0 + tw + 6.0, y + 14.0, 28.0, 16.0, 11.0, FontWeight::SemiBold, small, glow, TextAlign::Left);
        }
        c.draw_text_font(
            &pal.ui_font,
            &now.format("%A, %B %d").to_string(),
            x + 72.0,
            y + 44.0,
            w - 76.0,
            18.0,
            12.0,
            FontWeight::Medium,
            small,
            TextAlign::Left,
        );

        let wy = y + 78.0;
        draw_divider(c, x, wy - 6.0, w, pal, a);
        let zones = &rt.settings.world_clocks;
        let n = zones.len().clamp(1, 4);
        let cw = w / n as f32;
        let utc_now = Utc::now();
        for (i, z) in zones.iter().take(4).enumerate() {
            let zx = x + i as f32 * cw;
            let shifted = utc_now + chrono::Duration::minutes(z.offset_minutes as i64);
            let day = (6..19).contains(&shifted.hour());
            let label_w = c.measure_text_width(&pal.ui_font, &z.label, 10.5, FontWeight::Medium);
            let dot_x = zx + (cw - label_w) * 0.5 - 7.0;
            draw_status_led(c, dot_x, wy + 14.0, 2.6, if day { pal.gold.with_alpha(a) } else { small });
            c.draw_text_font(&pal.ui_font, &z.label, zx, wy + 6.0, cw, 16.0, 10.5, FontWeight::Medium, small, TextAlign::Center);
            let (whm, wmer) = format_hm(shifted.hour(), shifted.minute(), rt.settings.clock_12h);
            draw_tabular_time(
                c,
                &pal.display_font,
                &whm,
                zx,
                wy + 24.0,
                cw,
                22.0,
                14.5,
                FontWeight::Bold,
                big,
                accent,
                glow,
                1.0,
                1.0,
                TextAlign::Center,
            );
            if let Some(m) = wmer {
                c.draw_text_font(&pal.ui_font, m, zx, wy + 45.0, cw, 13.0, 9.0, FontWeight::Medium, small, TextAlign::Center);
            }
        }
    }

    fn draw_media_transport(&mut self, c: &mut Canvas<'_>, playing: bool, x: f32, y: f32, pal: &Palette, a: f32) {
        let big = pal.big_text.with_alpha(a);
        let btns = [
            (x, 0u8, false, IslandAction::MediaPrev),
            (x + 36.0, 1u8, true, IslandAction::MediaPlayPause),
            (x + 72.0, 2u8, false, IslandAction::MediaNext),
        ];
        for (bx, kind, primary, act) in btns {
            let hov = self.is_hovered(bx, y, 30.0, 30.0);
            if primary {
                draw_play_disc(c, bx, y, 30.0, hov, pal, a);
            } else {
                draw_circle_glass_btn(c, bx, y, 30.0, hov, pal, a);
            }
            let fg = if primary { Color::rgba(1.0, 0.98, 0.96, a) } else { big };
            let cx = bx + 15.0;
            let cy = y + 15.0;
            match kind {
                0 => icons::draw(c, icons::CHEVRON_LEFT, cx - 7.0, cy - 7.0, 14.0, fg),
                1 => {
                    let ic = if playing { icons::PAUSE } else { icons::PLAY };
                    let ox = if playing { 0.0 } else { 1.0 };
                    icons::draw(c, ic, cx - 6.5 + ox, cy - 6.5, 13.0, fg);
                }
                _ => icons::draw(c, icons::CHEVRON_RIGHT, cx - 7.0, cy - 7.0, 14.0, fg),
            }
            self.hits.push(HitTarget {
                x: bx,
                y,
                w: 30.0,
                h: 30.0,
                action: act,
                slider: None,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_btn(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        pal: &Palette,
        a: f32,
        action: IslandAction,
    ) {
        let st = if active { PillStyle::Primary } else { PillStyle::Glass };
        self.draw_pill_styled(c, x, y, w, h, label, st, pal, a, action);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill_styled(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        style: PillStyle,
        pal: &Palette,
        a: f32,
        action: IslandAction,
    ) {
        let hov = self.is_hovered(x, y, w, h);
        draw_glass_pill_btn(c, x, y, w, h, label, style, hov, pal, a);
        self.hits.push(HitTarget { x, y, w, h, action, slider: None });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_mic_btn(&mut self, c: &mut Canvas<'_>, x: f32, y: f32, d: f32, muted: bool, pal: &Palette, a: f32) {
        let hov = self.is_hovered(x, y, d, d);
        if muted {
            draw_circle_danger_btn(c, x, y, d, pal, a);
        } else {
            draw_circle_glass_btn(c, x, y, d, hov, pal, a);
        }
        let ic = if muted { icons::MIC_OFF } else { icons::MIC };
        let fg = if muted { pal.danger.with_alpha(a) } else { pal.big_text.with_alpha(a) };
        icons::draw(c, ic, x + (d - 14.0) * 0.5, y + (d - 14.0) * 0.5, 14.0, fg);
        self.hits.push(HitTarget {
            x,
            y,
            w: d,
            h: d,
            action: IslandAction::ToggleMicMute,
            slider: None,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        val: f32,
        peak: f32,
        pal: &Palette,
        a: f32,
        kind: SliderKind,
        action: IslandAction,
    ) {
        let h = 16.0;
        let hov = self.is_hovered(x, y - 2.0, w, h + 4.0);
        draw_glass_slider(c, x, y, w, val, peak, hov, pal, a);
        self.hits.push(HitTarget {
            x,
            y: y - 2.0,
            w: w.max(8.0),
            h: h + 4.0,
            action,
            slider: Some(kind),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_list_scrollbar(
        &self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        track_h: f32,
        visible_rows: usize,
        total_rows: usize,
        pal: &Palette,
        a: f32,
    ) {
        let max_scroll = total_rows.saturating_sub(visible_rows).max(1);
        let thumb_h = (track_h * (visible_rows as f32 / total_rows.max(1) as f32)).clamp(18.0, track_h);
        let ratio = (self.list_scroll as f32 / max_scroll as f32).clamp(0.0, 1.0);
        let thumb_y = y + ratio * (track_h - thumb_h);
        draw_scrollbar_thumb(c, x, thumb_y, 3.0, thumb_h, pal, 0.85 * a);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pin_btn(&mut self, c: &mut Canvas<'_>, x: f32, y: f32, s: f32, pinned: bool, pal: &Palette, a: f32, act: IslandAction) {
        let hov = self.is_hovered(x, y, s, s);
        let col = if pinned {
            pal.gold.with_alpha(a)
        } else if hov {
            pal.big_text.with_alpha(0.85 * a)
        } else {
            pal.muted_text.with_alpha(0.45 * a)
        };
        icons::draw(c, if pinned { icons::PIN } else { icons::PIN_OFF }, x + (s - 12.0) * 0.5, y + (s - 12.0) * 0.5, 12.0, col);
        self.hits.push(HitTarget { x, y, w: s, h: s, action: act, slider: None });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_close_x(&mut self, c: &mut Canvas<'_>, x: f32, y: f32, s: f32, pal: &Palette, a: f32, act: IslandAction) {
        let hov = self.is_hovered(x, y, s, s);
        if hov {
            draw_circle_danger_btn(c, x, y, s, pal, a);
        }
        let col = if hov { pal.danger.with_alpha(a) } else { pal.muted_text.with_alpha(0.75 * a) };
        icons::draw(c, icons::X, x + (s - 11.0) * 0.5, y + (s - 11.0) * 0.5, 11.0, col);
        self.hits.push(HitTarget { x, y, w: s, h: s, action: act, slider: None });
    }

    fn is_hovered(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (cx, cy) = self.cursor_css;
        cx >= x && cx <= x + w && cy >= y && cy <= y + h
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_spark_meter(
    c: &mut Canvas<'_>,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    ratio: f32,
    hist: &VecDeque<f32>,
    pal: &Palette,
    glow: Option<([f32; 3], f32)>,
    a: f32,
) {
    let r = ratio.clamp(0.0, 1.0);
    c.draw_text_font(&pal.ui_font, label, x, y + 1.0, 30.0, 14.0, 10.0, FontWeight::SemiBold, pal.small_text.with_alpha(a), TextAlign::Left);
    let samples: Vec<f32> = hist.iter().copied().collect();
    let tone = if r >= 0.72 { BarTone::Danger } else { BarTone::Accent };
    let accent = lerp_color(pal.accent, pal.danger, ((r - 0.72) / 0.28).clamp(0.0, 1.0)).with_alpha(a);
    draw_sparkline(c, x + 32.0, y + 1.0, 40.0, 13.0, &samples, accent, pal.is_dark);
    draw_progress_bar(c, x + 82.0, y + 4.5, w - 116.0, 6.0, r, tone, pal, a);
    c.draw_glow_text_font(
        &pal.display_font,
        &format!("{}%", (r * 100.0).round() as i32),
        x + w - 32.0,
        y + 1.0,
        32.0,
        14.0,
        10.0,
        FontWeight::SemiBold,
        pal.big_text.with_alpha(a),
        glow,
        TextAlign::Right,
    );
}

fn draw_speaker_icon(c: &mut Canvas<'_>, cx: f32, cy: f32, vol: f32, muted: bool, col: Color) {
    let ic = if muted || vol <= 0.01 {
        icons::VOLUME_X
    } else if vol < 0.45 {
        icons::VOLUME_1
    } else {
        icons::VOLUME_2
    };
    icons::draw(c, ic, cx - 7.5, cy - 7.5, 15.0, col);
}

fn fmt_secs(secs: u32) -> String {
    let m = secs / 60;
    let s = secs % 60;
    format!("{m:02}:{s:02}")
}

fn fmt_rel_age(ts: chrono::DateTime<Utc>) -> String {
    let secs = (Utc::now() - ts).num_seconds().max(0);
    if secs < 60 {
        "now".to_string()
    } else if secs < 3600 {
        format!("{}m", secs / 60)
    } else if secs < 86_400 {
        format!("{}h", secs / 3600)
    } else {
        format!("{}d", secs / 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use hi_core::agents::ActivityHub;

    #[test]
    fn tab_scroll_reaches_all_visible_tabs() {
        let tmp = std::env::temp_dir().join(format!("hi-ui-tabs-{}", std::process::id()));
        let rt = IslandRuntime::new(tmp.clone(), Arc::new(ActivityHub::new()));
        let mut ui = IslandUi::new();
        let tabs = rt.enabled_tabs();
        assert!(tabs.len() >= 10);
        assert_eq!(ui.tab_scroll_idx, 0);

        ui.scroll_tabs(&rt, 100);
        assert_eq!(ui.tab_scroll_idx, tabs.len() - MAX_VIS_TABS);

        ui.scroll_tabs(&rt, -100);
        assert_eq!(ui.tab_scroll_idx, 0);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn expanded_width_is_consistent_across_tabs() {
        let tmp = std::env::temp_dir().join(format!("hi-ui-size-{}", std::process::id()));
        let mut rt = IslandRuntime::new(tmp.clone(), Arc::new(ActivityHub::new()));
        let ui = IslandUi::new();
        for &tab in WidgetTab::ALL {
            rt.active_tab = tab;
            let (w, h) = ui.expanded_size(&rt);
            assert_eq!(w, EXPANDED_W);
            assert!((164.0..=274.0).contains(&h));
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
