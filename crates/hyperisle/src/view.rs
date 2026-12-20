//! Interactive HyperGlass GPUI Island View.
//! Handles liquid morph animations, hover/click/scroll/drag gestures, compact pill modes,
//! and all 9 expanded widgets + Settings.

use std::time::{Duration, Instant};

use chrono::{FixedOffset, Local, Utc};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hi_core::agents::AgentStatus;
use hi_core::focus::FocusPhase;
use hi_core::ipc::IpcCommand;
use hi_core::physics::{IslandPose, evaluate_vertical_drag};
use hi_core::settings::{AmbientNoise, IslandShape};
use hi_core::stores::{format_bytes, relative_age};
use hi_glass::{GlassOptions, GlassState, LookParams, Shadow, island_win};
use hi_win::media::MediaAction;

use crate::state::{BgUpdate, IslandRuntime, WidgetTab};
use crate::theme::GlassPalette;

/// Outer transparent GPUI window dimensions (gives headroom for soft HyperGlass shadows).
pub const WINDOW_W: f32 = 620.0;
pub const WINDOW_H: f32 = 360.0;

pub struct IslandView {
    pub rt: IslandRuntime,
    hwnd: isize,
    drag_start_y: Option<f32>,
    last_frame: Instant,
    last_second_tick: Instant,
    last_glass_sync: Instant,
    hovered: bool,
    glass_attached: bool,
}

impl IslandView {
    pub fn new(rt: IslandRuntime, hwnd: isize, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            rt,
            hwnd,
            drag_start_y: None,
            last_frame: Instant::now(),
            last_second_tick: Instant::now(),
            last_glass_sync: Instant::now(),
            hovered: false,
            glass_attached: false,
        };
        view.attach_or_update_glass();

        // 60 FPS animation + background update pump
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

    fn attach_or_update_glass(&mut self) {
        if self.hwnd == 0 {
            return;
        }
        let scale = island_win::dpi_scale(self.hwnd);
        let w = self.rt.motion.width.value;
        let h = self.rt.motion.height.value;
        let top_gap = self.rt.motion.top_gap.value;
        let left_css = (WINDOW_W - w) * 0.5;
        let shape_dev = [
            left_css * scale,
            top_gap * scale,
            w * scale,
            h * scale,
        ];

        // Update Win32 hit-test region so transparent margins click straight through
        island_win::set_hit_region(
            self.hwnd,
            shape_dev[0] as i32,
            shape_dev[1] as i32,
            shape_dev[2] as i32,
            shape_dev[3] as i32,
            (self.rt.motion.corner_radius.value * scale) as i32,
        );

        let opts = GlassOptions {
            dark: self.effective_dark(),
            scale,
            radius_css: self.rt.motion.corner_radius.value,
            shape: shape_dev,
            notch_factor: self.rt.motion.notch_factor.value,
            opacity: if self.rt.settings.glass_enabled {
                self.rt.motion.opacity.value * self.rt.settings.opacity
            } else {
                0.0
            },
            shadow: Some(Shadow::SOFT),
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

        // Drain background system & IPC updates
        while let Ok(msg) = self.rt.bg_rx.try_recv() {
            dirty = true;
            match msg {
                BgUpdate::Media(m) => self.rt.media = m,
                BgUpdate::Audio(a) => {
                    if self.rt.last_master_vol >= 0.0
                        && (a.master_volume - self.rt.last_master_vol).abs() > 0.015
                    {
                        self.rt.volume_hud_ticks = 90; // ~1.5s volume pill HUD
                    }
                    self.rt.last_master_vol = a.master_volume;
                    self.rt.audio = a;
                }
                BgUpdate::Privacy(p) => self.rt.privacy = p,
                BgUpdate::Pulse(p) => self.rt.pulse = p,
                BgUpdate::Foreground(fg) => {
                    if self.rt.settings.tuck_in_fullscreen
                        && fg.is_fullscreen
                        && self.rt.pose == IslandPose::Compact
                        && !self.hovered
                    {
                        self.rt.pose = IslandPose::Tucked;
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
                BgUpdate::Ipc(cmd) => self.handle_ipc(cmd),
            }
        }

        if self.rt.volume_hud_ticks > 0 {
            self.rt.volume_hud_ticks -= 1;
            dirty = true;
        }

        // 1-second timer tick (Focus Pomodoro + clock refresh)
        if self.last_second_tick.elapsed() >= Duration::from_secs(1) {
            self.last_second_tick = Instant::now();
            if let Some(done) = self.rt.focus.tick_second(&self.rt.data_dir) {
                self.rt.status_banner = Some(match done {
                    FocusPhase::Work => "Focus session complete! Take a break.".into(),
                    _ => "Break finished. Ready to focus.".into(),
                });
            }
            dirty = true;
        }

        // Periodic Rustyfiles HyperGlass settings sync (every 3s)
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

        // Advance liquid spring physics
        let dt = self.last_frame.elapsed().as_secs_f32();
        self.last_frame = Instant::now();
        let compact_w = self.rt.desired_compact_width();
        self.rt
            .motion
            .set_pose(self.rt.pose, self.rt.settings.shape, compact_w);
        let was_settled = self.rt.motion.is_settled();
        self.rt.motion.step(dt);
        if !was_settled || !self.rt.motion.is_settled() {
            dirty = true;
        }

        if dirty {
            self.attach_or_update_glass();
            cx.notify();
        }
    }

    fn handle_ipc(&mut self, cmd: IpcCommand) {
        match cmd {
            IpcCommand::Show => {
                if self.rt.pose == IslandPose::Tucked {
                    self.rt.pose = IslandPose::Compact;
                }
            }
            IpcCommand::Hide => self.rt.pose = IslandPose::Tucked,
            IpcCommand::Toggle => {
                self.rt.pose = match self.rt.pose {
                    IslandPose::Expanded => IslandPose::Compact,
                    _ => IslandPose::Expanded,
                };
            }
            IpcCommand::SetWidget(w) => {
                if let Some(tab) = WidgetTab::from_name(&w) {
                    self.rt.active_tab = tab;
                    self.rt.pose = IslandPose::Expanded;
                }
            }
            IpcCommand::ShelfAdd(paths) => {
                let n = self.rt.shelf.add_paths(&paths);
                if n > 0 {
                    self.rt.active_tab = WidgetTab::Shelf;
                    self.rt.pose = IslandPose::Expanded;
                    self.rt.status_banner = Some(format!("Added {n} item(s) to HyperIsle Shelf"));
                }
            }
            IpcCommand::ActivityUpdate(act) => {
                self.rt.hub.upsert_activity(act);
            }
            IpcCommand::ActivityClear(id) => {
                self.rt.hub.remove_activity(&id);
            }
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
            IpcCommand::AgentEvent(ev) => {
                self.rt.hub.record_event(ev);
            }
        }
    }

    fn save_settings(&self) {
        let _ = self.rt.settings.save(&self.rt.data_dir);
    }

    // ----------------------------------------------------------------------- Compact Pill UI

    fn render_compact(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let activities = self.rt.hub.activities();
        let active_agent = self.rt.hub.active_agent();

        // Priority 1: Live Rustyfiles / HyperDownload transfer progress pill
        if let Some(act) = activities.first() {
            let pct = (act.progress.clamp(0.0, 1.0) * 100.0) as u32;
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_4()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(p.accent))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(truncate(&act.label, 24)),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.accent)
                        .font_weight(FontWeight::BOLD)
                        .child(format!("{pct}%")),
                )
                .into_any_element();
        }

        // Priority 2: Coding Agent active / waiting for input
        if let Some(agent) = active_agent {
            let dot = match agent.status {
                AgentStatus::WaitingForInput => p.amber,
                AgentStatus::Working => p.accent,
                AgentStatus::Error => p.red,
                _ => p.green,
            };
            let badge = match agent.status {
                AgentStatus::WaitingForInput => "Needs input",
                AgentStatus::Working => "Working",
                _ => "Ready",
            };
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_4()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(format!("{}: {}", agent.kind.display_name(), truncate(&agent.detail, 18))),
                        ),
                )
                .child(
                    div()
                        .px_2()
                        .py(px(2.0))
                        .rounded_full()
                        .bg(p.pill_bg)
                        .text_xs()
                        .text_color(dot)
                        .child(badge),
                )
                .into_any_element();
        }

        // Priority 3: Volume HUD flash
        if self.rt.volume_hud_ticks > 0 {
            let pct = (self.rt.audio.master_volume * 100.0).round() as u32;
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_4()
                .gap_3()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text_primary)
                        .child(if self.rt.audio.master_muted { "Muted" } else { "Volume" }),
                )
                .child(
                    div()
                        .flex_1()
                        .h(px(5.0))
                        .rounded_full()
                        .bg(p.pill_bg)
                        .child(
                            div()
                                .h_full()
                                .w(relative(self.rt.audio.master_volume.clamp(0.0, 1.0)))
                                .rounded_full()
                                .bg(p.accent),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(p.text_secondary)
                        .child(format!("{pct}%")),
                )
                .into_any_element();
        }

        // Priority 4: Active Focus Timer
        if self.rt.focus.running {
            return div()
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
                        .gap_2()
                        .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(p.green))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(if self.rt.focus.zen_active { "Zen Focus" } else { "Focus" }),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.text_primary)
                        .child(self.rt.focus.formatted_remaining()),
                )
                .into_any_element();
        }

        // Priority 5: Now Playing compact pill
        if self.rt.media.active && self.rt.media.playing {
            return div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .h_full()
                .px_4()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(p.green))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.text_primary)
                                .child(truncate(&self.rt.media.title, 22)),
                        ),
                )
                .child(
                    div()
                        .id("compact-pp")
                        .px_2()
                        .py(px(2.0))
                        .rounded_full()
                        .bg(p.pill_bg)
                        .hover(|s| s.bg(p.pill_active))
                        .text_xs()
                        .text_color(p.text_primary)
                        .cursor_pointer()
                        .on_click(cx.listener(|_, _, _, _| {
                            std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::PlayPause));
                        }))
                        .child("||"),
                )
                .into_any_element();
        }

        // Default resting pill: Local Clock + Privacy Dots + System Pulse + Unread Badge
        let time_str = Local::now().format("%H:%M").to_string();
        let unread = self.rt.inbox.unread_count();
        div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h_full()
            .px_4()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_primary)
                            .child(time_str),
                    )
                    .when(self.rt.privacy.cam_in_use, |el| {
                        el.child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(p.green))
                    })
                    .when(self.rt.privacy.mic_in_use, |el| {
                        el.child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(p.amber))
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(self.rt.settings.show_system_pulse, |el| {
                        el.child(
                            div()
                                .text_xs()
                                .text_color(p.text_secondary)
                                .child(format!(
                                    "CPU {}% · RAM {}%",
                                    self.rt.pulse.cpu_percent, self.rt.pulse.ram_percent
                                )),
                        )
                    })
                    .when(unread > 0, |el| {
                        el.child(
                            div()
                                .px_1p5()
                                .py(px(1.0))
                                .rounded_full()
                                .bg(p.accent)
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgba(0x0B0E14FF))
                                .child(format!("{unread}")),
                        )
                    }),
            )
            .into_any_element()
    }

    // ----------------------------------------------------------------------- Expanded Deck UI

    fn render_expanded(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let active = self.rt.active_tab;

        let tab_bar = div()
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .px_3()
            .pt_2()
            .pb_1()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .children(WidgetTab::ALL.iter().copied().map(|tab| {
                        let is_sel = tab == active;
                        div()
                            .id(SharedString::from(format!("tab-{}", tab.label())))
                            .px_1p5()
                            .py(px(3.0))
                            .rounded_full()
                            .text_xs()
                            .font_weight(if is_sel { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .bg(if is_sel { p.pill_active } else { rgba(0x00000000).into() })
                            .text_color(if is_sel { p.text_primary } else { p.text_secondary })
                            .hover(|s| s.bg(p.pill_bg))
                            .cursor_pointer()
                            .on_click(cx.listener(move |v, _, _, cx| {
                                v.rt.active_tab = tab;
                                if tab == WidgetTab::Inbox {
                                    v.rt.inbox.mark_all_read();
                                }
                                cx.notify();
                            }))
                            .child(tab.label())
                    })),
            )
            .child(
                div()
                    .id("collapse-btn")
                    .px_2()
                    .py(px(2.0))
                    .rounded_full()
                    .bg(p.pill_bg)
                    .hover(|s| s.bg(p.pill_active))
                    .text_xs()
                    .text_color(p.text_secondary)
                    .cursor_pointer()
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.rt.pose = IslandPose::Compact;
                        cx.notify();
                    }))
                    .child("×"),
            );

        let body = match active {
            WidgetTab::Media => self.render_media_widget(p, cx),
            WidgetTab::Inbox => self.render_inbox_widget(p, cx),
            WidgetTab::Focus => self.render_focus_widget(p, cx),
            WidgetTab::Clipboard => self.render_clipboard_widget(p, cx),
            WidgetTab::Notes => self.render_notes_widget(p, cx),
            WidgetTab::Mixer => self.render_mixer_widget(p, cx),
            WidgetTab::Shelf => self.render_shelf_widget(p, cx),
            WidgetTab::Agents => self.render_agents_widget(p, cx),
            WidgetTab::Clock => self.render_clock_widget(p),
            WidgetTab::Settings => self.render_settings_widget(p, cx),
        };

        div()
            .flex()
            .flex_col()
            .w_full()
            .h_full()
            .child(tab_bar)
            .child(div().w_full().h(px(1.0)).bg(p.border_hairline))
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .p_3()
                    .overflow_hidden()
                    .child(body),
            )
            .into_any_element()
    }

    fn render_media_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let m = &self.rt.media;
        let ratio = if m.duration_secs > 1.0 {
            (m.position_secs / m.duration_secs).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let pos = fmt_mmss(m.position_secs as u32);
        let dur = fmt_mmss(m.duration_secs as u32);

        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .w(px(64.0))
                            .h(px(64.0))
                            .rounded(px(14.0))
                            .bg(p.accent_soft)
                            .border_1()
                            .border_color(p.border_hairline)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_lg()
                            .text_color(p.accent)
                            .child("♪"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child(if m.active {
                                        truncate(&m.title, 38)
                                    } else {
                                        "Nothing Playing".into()
                                    }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(if m.active {
                                        format!("{} {}", m.artist, if m.album.is_empty() { String::new() } else { format!("· {}", m.album) })
                                    } else {
                                        "Play audio in Spotify, YouTube, or any Windows media app".into()
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded_full()
                            .bg(p.pill_bg)
                            .child(div().h_full().w(relative(ratio)).rounded_full().bg(p.accent)),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_xs()
                            .text_color(p.text_muted)
                            .child(pos)
                            .child(dur),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .child(pill_btn("media-prev", "⏮ Prev", p, cx.listener(|_, _, _, _| {
                        std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::Prev));
                    })))
                    .child(pill_btn(
                        "media-pp",
                        if m.playing { "⏸ Pause" } else { "▶ Play" },
                        p,
                        cx.listener(|_, _, _, _| {
                            std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::PlayPause));
                        }),
                    ))
                    .child(pill_btn("media-next", "Next ⏭", p, cx.listener(|_, _, _, _| {
                        std::thread::spawn(|| hi_win::media::send_media_action(MediaAction::Next));
                    }))),
            )
            .into_any_element()
    }

    fn render_inbox_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.inbox.items.iter().take(5).cloned().collect();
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
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .child(format!("Notification Inbox ({})", self.rt.inbox.items.len())),
                    )
                    .child(pill_btn("inbox-clear", "Clear All", p, cx.listener(|v, _, _, cx| {
                        v.rt.inbox.clear();
                        cx.notify();
                    }))),
            )
            .child(if items.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("All caught up — incoming Windows notifications appear here.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(items.into_iter().map(|n| {
                        let id = n.id;
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(format!("{} · {}", n.app_name, truncate(&n.title, 34))),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child(truncate(&n.body, 52)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(relative_age(n.received_at)),
                                    )
                                    .child(pill_btn(
                                        SharedString::from(format!("notif-rm-{id}")),
                                        "×",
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

    fn render_focus_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let f = &self.rt.focus;
        let phase_label = match f.phase {
            FocusPhase::Idle => format!("Ready · Session {} of {}", f.session_index, f.cycles),
            FocusPhase::Work => format!("Focus · Session {} of {}", f.session_index, f.cycles),
            FocusPhase::ShortBreak => "Short Break".into(),
            FocusPhase::LongBreak => "Long Break".into(),
        };

        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_2xl()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child(f.formatted_remaining()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_secondary)
                                    .child(format!("{phase_label} · {} done today", f.completed_today())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(pill_btn(
                                "focus-toggle",
                                if f.running { "Pause" } else { "Start" },
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.toggle_start_pause();
                                    cx.notify();
                                }),
                            ))
                            .child(pill_btn("focus-skip", "Skip", p, cx.listener(|v, _, _, cx| {
                                v.rt.focus.skip_phase();
                                cx.notify();
                            })))
                            .child(pill_btn("focus-reset", "Reset", p, cx.listener(|v, _, _, cx| {
                                v.rt.focus.reset();
                                cx.notify();
                            }))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.0))
                    .rounded_full()
                    .bg(p.pill_bg)
                    .child(div().h_full().w(relative(f.progress().clamp(0.0, 1.0))).rounded_full().bg(p.green)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .rounded(px(12.0))
                    .bg(p.card_bg)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(pill_btn(
                                "zen-toggle",
                                if f.zen_active { "Zen: ON" } else { "Zen: OFF" },
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.rt.focus.zen_active = !v.rt.focus.zen_active;
                                    v.rt.sync_zen_outputs();
                                    cx.notify();
                                }),
                            ))
                            .child(pill_btn(
                                "zen-dim",
                                if f.dim_screen { "Dim: ON" } else { "Dim: OFF" },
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
                                    (AmbientNoise::Off, "Mute"),
                                    (AmbientNoise::White, "White"),
                                    (AmbientNoise::Pink, "Pink"),
                                    (AmbientNoise::Brown, "Brown"),
                                ]
                                .into_iter()
                                .map(|(noise, lbl)| {
                                    let sel = f.noise == noise;
                                    div()
                                        .id(SharedString::from(format!("noise-{lbl}")))
                                        .px_2()
                                        .py(px(3.0))
                                        .rounded_full()
                                        .bg(if sel { p.accent_soft } else { p.pill_bg })
                                        .text_xs()
                                        .text_color(if sel { p.accent } else { p.text_secondary })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            v.rt.focus.noise = noise;
                                            v.rt.settings.zen_noise = noise;
                                            v.rt.sync_zen_outputs();
                                            v.save_settings();
                                            cx.notify();
                                        }))
                                        .child(lbl)
                                }),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_clipboard_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.clipboard.search("").into_iter().take(5).cloned().collect();
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .h_full()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child(format!("Clipboard History ({}) · Click to copy", self.rt.clipboard.items.len())),
            )
            .child(if items.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Copy any text or files and they will appear here locally.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(items.into_iter().map(|c| {
                        let id = c.id.clone();
                        let id_rm = c.id.clone();
                        let text_copy = c.text.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_2p5()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .hover(|s| s.bg(p.card_hover))
                            .child(
                                div()
                                    .id(SharedString::from(format!("clip-cp-{}", c.id)))
                                    .flex_1()
                                    .cursor_pointer()
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        hi_win::clipboard::write_clipboard_text(&text_copy);
                                    }))
                                    .child(truncate(&c.text.replace('\n', " "), 46)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(pill_btn(
                                        SharedString::from(format!("clip-pin-{id}")),
                                        if c.pinned { "★" } else { "☆" },
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.clipboard.toggle_pin(&id);
                                            cx.notify();
                                        }),
                                    ))
                                    .child(pill_btn(
                                        SharedString::from(format!("clip-rm-{id_rm}")),
                                        "×",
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

    fn render_notes_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.notes.ordered().into_iter().take(4).cloned().collect();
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
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .child(format!("Quick Notes ({})", self.rt.notes.items.len())),
                    )
                    .child(pill_btn(
                        "note-from-clip",
                        "+ Save Clipboard as Note",
                        p,
                        cx.listener(|v, _, _, cx| {
                            if let Some(hi_win::clipboard::ClipboardPayload::Text(t)) =
                                hi_win::clipboard::read_clipboard()
                            {
                                v.rt.notes.add(t);
                            } else {
                                v.rt.notes.add(format!(
                                    "Quick note ({})",
                                    Local::now().format("%H:%M")
                                ));
                            }
                            cx.notify();
                        }),
                    )),
            )
            .child(if items.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Click '+ Save Clipboard as Note' to capture an auto-saved scratchpad note.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(items.into_iter().map(|n| {
                        let id_p = n.id.clone();
                        let id_d = n.id.clone();
                        let body_cp = n.body.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .child(
                                div()
                                    .id(SharedString::from(format!("note-cp-{}", n.id)))
                                    .flex()
                                    .flex_col()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        hi_win::clipboard::write_clipboard_text(&body_cp);
                                    }))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_primary)
                                            .child(truncate(&n.body.replace('\n', " "), 44)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(format!("Edited {}", relative_age(n.updated_at))),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(pill_btn(
                                        SharedString::from(format!("note-pin-{id_p}")),
                                        if n.pinned { "★" } else { "☆" },
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.rt.notes.toggle_pin(&id_p);
                                            cx.notify();
                                        }),
                                    ))
                                    .child(pill_btn(
                                        SharedString::from(format!("note-rm-{id_d}")),
                                        "×",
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

    fn render_mixer_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let a = &self.rt.audio;
        let master_pct = (a.master_volume * 100.0).round() as u32;
        let apps: Vec<_> = a.app_sessions.iter().take(4).cloned().collect();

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
                    .px_3()
                    .py_2()
                    .rounded(px(12.0))
                    .bg(p.card_bg)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.text_primary)
                                    .child(format!("Master {master_pct}%")),
                            )
                            .child(pill_btn("vol-dn", "-", p, cx.listener(|v, _, _, _| {
                                let next = (v.rt.audio.master_volume - 0.1).clamp(0.0, 1.0);
                                std::thread::spawn(move || hi_win::audio::set_master_volume(next));
                            })))
                            .child(pill_btn("vol-up", "+", p, cx.listener(|v, _, _, _| {
                                let next = (v.rt.audio.master_volume + 0.1).clamp(0.0, 1.0);
                                std::thread::spawn(move || hi_win::audio::set_master_volume(next));
                            }))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(pill_btn(
                                "master-mute",
                                if a.master_muted { "Unmute" } else { "Mute" },
                                p,
                                cx.listener(|_, _, _, _| {
                                    std::thread::spawn(hi_win::audio::toggle_master_mute);
                                }),
                            ))
                            .child(pill_btn(
                                "mic-mute",
                                if a.mic_muted { "Mic: OFF" } else { "Mic: ON" },
                                p,
                                cx.listener(|_, _, _, _| {
                                    std::thread::spawn(hi_win::audio::toggle_mic_mute);
                                }),
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children(apps.into_iter().map(|s| {
                        let pid = s.pid;
                        let vol = s.volume;
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_3()
                            .py_1()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_primary)
                                    .child(truncate(&s.name, 22)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(pill_btn(
                                        SharedString::from(format!("app-dn-{pid}")),
                                        "-",
                                        p,
                                        cx.listener(move |_, _, _, _| {
                                            std::thread::spawn(move || {
                                                hi_win::audio::set_app_volume(pid, (vol - 0.1).clamp(0.0, 1.0));
                                            });
                                        }),
                                    ))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_secondary)
                                            .child(format!("{}%", (vol * 100.0).round() as u32)),
                                    )
                                    .child(pill_btn(
                                        SharedString::from(format!("app-up-{pid}")),
                                        "+",
                                        p,
                                        cx.listener(move |_, _, _, _| {
                                            std::thread::spawn(move || {
                                                hi_win::audio::set_app_volume(pid, (vol + 0.1).clamp(0.0, 1.0));
                                            });
                                        }),
                                    )),
                            )
                    })),
            )
            .into_any_element()
    }

    fn render_shelf_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let items: Vec<_> = self.rt.shelf.items.iter().take(4).cloned().collect();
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
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text_secondary)
                            .child(format!("File Shelf ({}) · Rustyfiles Synced", self.rt.shelf.items.len())),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_1p5()
                            .child(pill_btn("shelf-zip", "Quick Zip", p, cx.listener(|v, _, _, cx| {
                                if let Some(dl) = dirs::download_dir() {
                                    let out = dl.join(format!(
                                        "HyperIsle-Shelf-{}.zip",
                                        Local::now().format("%Y%m%d-%H%M%S")
                                    ));
                                    if let Ok(n) = v.rt.shelf.quick_zip(&out) {
                                        v.rt.status_banner = Some(format!("Zipped {n} file(s) to {}", out.display()));
                                        cx.notify();
                                    }
                                }
                            })))
                            .child(pill_btn("shelf-clear", "Clear", p, cx.listener(|v, _, _, cx| {
                                v.rt.shelf.clear();
                                cx.notify();
                            }))),
                    ),
            )
            .child(if items.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Right-click files in Rustyfiles -> 'Send to HyperIsle Shelf' to stash them here.")
                    .into_any_element()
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
                            .px_3()
                            .py_1p5()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.text_primary)
                                            .child(truncate(&it.name, 36)),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(if it.is_dir { "Folder".into() } else { format_bytes(it.size_bytes) }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(pill_btn(
                                        SharedString::from(format!("sh-open-{}", it.name)),
                                        "Open",
                                        p,
                                        cx.listener(move |_, _, _, _| {
                                            hi_win::system::shell_open(&open_p);
                                        }),
                                    ))
                                    .child(pill_btn(
                                        SharedString::from(format!("sh-rm-{}", it.name)),
                                        "×",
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

    fn render_agents_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let sessions = self.rt.hub.sessions();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .h_full()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_secondary)
                    .child(format!("Coding Agents ({}) · Pipe: HyperIsle.AgentEvents.v1", sessions.len())),
            )
            .child(if sessions.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(p.text_muted)
                    .child("Connect Claude Code, Codex, Cursor, or Antigravity via HyperIsle named pipes or RPC.")
                    .into_any_element()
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
                        let question = s.pending_question.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .px_3()
                            .py_2()
                            .rounded(px(12.0))
                            .bg(p.card_bg)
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
                                            .child(div().w(px(8.0)).h(px(8.0)).rounded_full().bg(dot))
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(p.text_primary)
                                                    .child(format!("{} · {}", s.kind.display_name(), truncate(&s.detail, 32))),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(p.text_muted)
                                            .child(relative_age(s.updated_at)),
                                    ),
                            )
                            .when_some(question, |el, q| {
                                let ask_id = q.ask_id.clone();
                                el.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .children(q.options.into_iter().map(|opt| {
                                            let aid = ask_id.clone();
                                            let ans = opt.clone();
                                            pill_btn(
                                                SharedString::from(format!("ask-{aid}-{opt}")),
                                                opt,
                                                p,
                                                cx.listener(move |v, _, _, cx| {
                                                    v.rt.hub.answer_question(&aid, ans.clone());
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

    fn render_clock_widget(&self, p: &GlassPalette) -> AnyElement {
        let now_local = Local::now();
        let now_utc = Utc::now();
        let batt = self
            .rt
            .pulse
            .battery_percent
            .map(|b| format!(" · Battery {b}%{}", if self.rt.pulse.charging { " ⚡" } else { "" }))
            .unwrap_or_default();

        div()
            .flex()
            .flex_col()
            .justify_between()
            .h_full()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text_primary)
                            .child(now_local.format("%H:%M:%S").to_string()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_secondary)
                            .child(now_local.format("%A, %b %d").to_string()),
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
                        let ztime = now_utc.with_timezone(&offset).format("%H:%M").to_string();
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .p_2()
                            .rounded(px(10.0))
                            .bg(p.card_bg)
                            .child(div().text_xs().text_color(p.text_muted).child(z.label.clone()))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.text_primary)
                                    .child(ztime),
                            )
                            .child(div().text_xs().text_color(p.text_secondary).child(z.abbr.clone()))
                    })),
            )
            .child(
                div()
                    .px_3()
                    .py_1p5()
                    .rounded(px(10.0))
                    .bg(p.card_bg)
                    .text_xs()
                    .text_color(p.text_secondary)
                    .child(format!(
                        "System Pulse: CPU {}% · RAM {}%{batt}",
                        self.rt.pulse.cpu_percent, self.rt.pulse.ram_percent
                    )),
            )
            .into_any_element()
    }

    fn render_settings_widget(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.rt.settings;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .h_full()
            .child(setting_row(
                "Shape (drag notch up/down to morph)",
                p,
                pill_btn(
                    "cfg-shape",
                    match s.shape {
                        IslandShape::Notch => "Notch",
                        IslandShape::Floating => "Floating Island",
                    },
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
            .child(setting_row(
                "HyperGlass Sync with Rustyfiles",
                p,
                pill_btn(
                    "cfg-sync",
                    if s.sync_rustyfiles_glass { "Synced" } else { "Custom" },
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
            .child(setting_row(
                "Fullscreen Auto-Tuck (games & video)",
                p,
                pill_btn(
                    "cfg-tuck",
                    if s.tuck_in_fullscreen { "Enabled" } else { "Off" },
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.rt.settings.tuck_in_fullscreen = !v.rt.settings.tuck_in_fullscreen;
                        v.save_settings();
                        cx.notify();
                    }),
                ),
            ))
            .child(setting_row(
                "Compact Pill System Pulse",
                p,
                pill_btn(
                    "cfg-pulse",
                    if s.show_system_pulse { "Shown" } else { "Hidden" },
                    p,
                    cx.listener(|v, _, _, cx| {
                        v.rt.settings.show_system_pulse = !v.rt.settings.show_system_pulse;
                        v.save_settings();
                        cx.notify();
                    }),
                ),
            ))
            .into_any_element()
    }
}

impl Render for IslandView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.effective_dark();
        let p = GlassPalette::for_mode(dark);
        let glass_live = self.rt.settings.glass_enabled && hi_glass::state(self.hwnd) == GlassState::Running;
        let bg = if glass_live { p.surface_wash } else { p.surface_fallback };

        let w = self.rt.motion.width.value;
        let h = self.rt.motion.height.value;
        let top_gap = self.rt.motion.top_gap.value;
        let r = self.rt.motion.corner_radius.value;
        let notch_top_r = r * (1.0 - self.rt.motion.notch_factor.value).max(0.0);

        let content: AnyElement = match self.rt.pose {
            IslandPose::Tucked => div()
                .w_full()
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .child(div().w(px(36.0)).h(px(3.0)).rounded_full().bg(p.text_muted))
                .into_any_element(),
            IslandPose::Compact => self.render_compact(&p, cx),
            IslandPose::Expanded => self.render_expanded(&p, cx),
        };

        div()
            .w(px(WINDOW_W))
            .h(px(WINDOW_H))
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
                    .border_1()
                    .border_color(p.border_hairline)
                    .rounded_tl(px(notch_top_r))
                    .rounded_tr(px(notch_top_r))
                    .rounded_bl(px(r))
                    .rounded_br(px(r))
                    .overflow_hidden()
                    .on_hover(cx.listener(|v, hovered, _, cx| {
                        v.hovered = *hovered;
                        if *hovered && v.rt.pose == IslandPose::Tucked {
                            v.rt.pose = IslandPose::Compact;
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(|v, ev: &MouseDownEvent, _, _| {
                        v.drag_start_y = Some(f32::from(ev.position.y));
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|v, ev: &MouseUpEvent, _, cx| {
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
                        if dy.abs() > 0.5 {
                            v.rt.active_tab = v.rt.active_tab.cycle(if dy < 0.0 { 1 } else { -1 });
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

fn pill_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    p: &GlassPalette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_2p5()
        .py(px(4.0))
        .rounded_full()
        .bg(p.pill_bg)
        .hover(|s| s.bg(p.pill_active))
        .border_1()
        .border_color(p.border_hairline)
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text_primary)
        .cursor_pointer()
        .on_click(on_click)
        .child(label.into())
        .into_any_element()
}

fn setting_row(label: &str, p: &GlassPalette, control: AnyElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_1p5()
        .rounded(px(10.0))
        .bg(p.card_bg)
        .child(div().text_xs().text_color(p.text_primary).child(label.to_string()))
        .child(control)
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
