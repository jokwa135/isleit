//! Dedicated native HyperIsle Settings window (`680 x 500`).
//! Opened from the Windows System Tray menu, right-clicking the island pill, or Settings inside the island.

use std::path::PathBuf;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hi_core::settings::{IslandShape, PluginEntry, Settings};
use hi_glass::LookParams;

use crate::theme::GlassPalette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsPage {
    Appearance,
    WidgetsAndPlugins,
    Behavior,
    Integrations,
}

impl SettingsPage {
    const ALL: &'static [Self] = &[
        Self::Appearance,
        Self::WidgetsAndPlugins,
        Self::Behavior,
        Self::Integrations,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance & Glass",
            Self::WidgetsAndPlugins => "Widgets & Plugins",
            Self::Behavior => "Behavior",
            Self::Integrations => "Integrations",
        }
    }

    fn icon(self) -> L {
        match self {
            Self::Appearance => L::Sparkles,
            Self::WidgetsAndPlugins => L::LayoutGrid,
            Self::Behavior => L::SlidersHorizontal,
            Self::Integrations => L::Terminal,
        }
    }
}

pub struct SettingsView {
    data_dir: PathBuf,
    settings: Settings,
    page: SettingsPage,
    island_entity: WeakEntity<crate::view::IslandView>,
    dragging_slider: Option<&'static str>,
    status_note: Option<String>,
}

impl SettingsView {
    pub fn new(
        data_dir: PathBuf,
        settings: Settings,
        island_entity: WeakEntity<crate::view::IslandView>,
    ) -> Self {
        Self {
            data_dir,
            settings,
            page: SettingsPage::Appearance,
            island_entity,
            dragging_slider: None,
            status_note: None,
        }
    }

    fn commit(&mut self, cx: &mut Context<Self>) {
        let _ = self.settings.save(&self.data_dir);
        hi_glass::set_look(LookParams {
            frost: self.settings.frost,
            tint: self.settings.tint,
            refraction: self.settings.refraction,
            saturation: self.settings.saturation,
        });
        let updated = self.settings.clone();
        let _ = self.island_entity.update(cx, |island, cx| {
            island.apply_external_settings(updated, cx);
        });
        cx.notify();
    }

    fn set_slider(&mut self, key: &'static str, frac: f32, cx: &mut Context<Self>) {
        let v = frac.clamp(0.0, 1.0);
        match key {
            "opacity" => self.settings.opacity = v.max(0.1),
            "frost" => {
                self.settings.sync_rustyfiles_glass = false;
                self.settings.frost = v;
            }
            "tint" => {
                self.settings.sync_rustyfiles_glass = false;
                self.settings.tint = v;
            }
            "refraction" => {
                self.settings.sync_rustyfiles_glass = false;
                self.settings.refraction = v;
            }
            "saturation" => {
                self.settings.sync_rustyfiles_glass = false;
                self.settings.saturation = v;
            }
            _ => {}
        }
        self.commit(cx);
    }

    fn slider_row(
        &self,
        key: &'static str,
        label: &'static str,
        value: f32,
        p: &GlassPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pct = (value * 100.0).round() as u32;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_3p5()
            .py_2p5()
            .rounded(px(12.0))
            .bg(p.lens_fill)
            .border_1()
            .border_color(p.hairline)
            .child(
                div()
                    .w(px(120.0))
                    .text_sm()
                    .text_color(p.ink)
                    .child(label),
            )
            .child(
                div()
                    .id(SharedString::from(format!("sl-{key}")))
                    .flex_1()
                    .h(px(22.0))
                    .rounded_full()
                    .bg(p.track_bg)
                    .border_1()
                    .border_color(p.lens_border)
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                        v.dragging_slider = Some(key);
                        let frac = settings_slider_frac(f32::from(ev.position.x));
                        v.set_slider(key, frac, cx);
                    }))
                    .on_mouse_move(cx.listener(move |v, ev: &MouseMoveEvent, _, cx| {
                        if v.dragging_slider == Some(key) && ev.pressed_button == Some(MouseButton::Left) {
                            let frac = settings_slider_frac(f32::from(ev.position.x));
                            v.set_slider(key, frac, cx);
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, _| {
                        v.dragging_slider = None;
                    }))
                    .child(
                        div()
                            .h_full()
                            .w(relative(value.clamp(0.0, 1.0)))
                            .rounded_full()
                            .bg(p.accent_soft),
                    ),
            )
            .child(
                div()
                    .w(px(40.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink_secondary)
                    .child(format!("{pct}%")),
            )
            .into_any_element()
    }

    fn toggle_row(
        &self,
        id: &'static str,
        label: &'static str,
        desc: &'static str,
        on: bool,
        p: &GlassPalette,
        on_press: impl Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3p5()
            .py_2p5()
            .rounded(px(12.0))
            .bg(p.lens_fill)
            .border_1()
            .border_color(p.hairline)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_sm().text_color(p.ink).child(label))
                    .child(div().text_xs().text_color(p.ink_muted).child(desc)),
            )
            .child(
                div()
                    .id(id)
                    .flex_shrink_0()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(if on { p.accent_soft } else { p.track_bg })
                    .border_1()
                    .border_color(if on { p.accent_border } else { p.lens_border })
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if on { p.accent } else { p.ink_secondary })
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(on_press))
                    .child(if on { "On" } else { "Off" }),
            )
            .into_any_element()
    }

    fn render_appearance(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3p5()
                    .py_2p5()
                    .rounded(px(12.0))
                    .bg(p.lens_fill)
                    .border_1()
                    .border_color(p.hairline)
                    .child(div().text_sm().text_color(p.ink).child("Island Shape"))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(mode_pill(
                                "sh-float",
                                "Floating Island",
                                s.shape == IslandShape::Floating,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.settings.shape = IslandShape::Floating;
                                    v.commit(cx);
                                }),
                            ))
                            .child(mode_pill(
                                "sh-notch",
                                "Top Notch",
                                s.shape == IslandShape::Notch,
                                p,
                                cx.listener(|v, _, _, cx| {
                                    v.settings.shape = IslandShape::Notch;
                                    v.commit(cx);
                                }),
                            )),
                    ),
            )
            .child(self.slider_row("opacity", "Opacity", s.opacity, p, cx))
            .child(self.slider_row("frost", "Frost Blur", s.frost, p, cx))
            .child(self.slider_row("tint", "Glass Tint", s.tint, p, cx))
            .child(self.slider_row("refraction", "Refraction", s.refraction, p, cx))
            .child(self.slider_row("saturation", "Saturation", s.saturation, p, cx))
            .child(self.toggle_row(
                "st-rf-sync",
                "Sync HyperGlass with Rustyfiles",
                "Mirror Rustyfiles' frost, tint, refraction, and saturation sliders automatically",
                s.sync_rustyfiles_glass,
                p,
                |v, _, _, cx| {
                    v.settings.sync_rustyfiles_glass = !v.settings.sync_rustyfiles_glass;
                    if v.settings.sync_rustyfiles_glass {
                        v.settings.apply_rustyfiles_glass_sync();
                    }
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.toggle_row(
                "st-adapt",
                "Adaptive Text Tone",
                "Automatically switch light/dark text based on what's behind the glass",
                s.adaptive_tone,
                p,
                |v, _, _, cx| {
                    v.settings.adaptive_tone = !v.settings.adaptive_tone;
                    v.commit(cx);
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_widgets_and_plugins(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let builtins = [
            ("media", "Now Playing"),
            ("inbox", "Notification Inbox"),
            ("focus", "Focus & Zen Noise"),
            ("clipboard", "Clipboard History"),
            ("notes", "Quick Notes"),
            ("mixer", "Volume Mixer"),
            ("shelf", "File Shelf"),
            ("agents", "Coding Agents"),
            ("clock", "World Clock"),
        ];

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.ink_secondary).child("Built-in Widgets (toggle to show or hide in island)"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(builtins.into_iter().map(|(key, label)| {
                        let on = self.settings.is_widget_enabled(key);
                        mode_pill(
                            SharedString::from(format!("wg-{key}")),
                            label,
                            on,
                            p,
                            cx.listener(move |v, _, _, cx| {
                                v.settings.toggle_widget(key);
                                v.commit(cx);
                            }),
                        )
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pt_2()
                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.ink_secondary).child(format!("Custom Plugins ({})", self.settings.plugins.len())))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(mode_pill("pl-add", "+ Add Plugin", true, p, cx.listener(|v, _, _, cx| {
                                let dir = v.data_dir.join("plugins");
                                let _ = std::fs::create_dir_all(&dir);
                                let idx = v.settings.plugins.len() + 1;
                                let entry = PluginEntry {
                                    id: format!("custom-plugin-{idx}"),
                                    name: format!("Custom Plugin {idx}"),
                                    description: "Edit this JSON file in the plugins folder to customize command or URL".into(),
                                    command: "https://github.com/jokwa135/hyperisle".into(),
                                    enabled: true,
                                };
                                let path = dir.join(format!("{}.json", entry.id));
                                let _ = std::fs::write(&path, serde_json::to_vec_pretty(&entry).unwrap_or_default());
                                v.settings.plugins.push(entry);
                                v.status_note = Some(format!("Added plugin manifest at {}", path.display()));
                                v.commit(cx);
                            })))
                            .child(mode_pill("pl-dir", "Open Plugins Folder", false, p, cx.listener(|v, _, _, _| {
                                let dir = v.data_dir.join("plugins");
                                let _ = std::fs::create_dir_all(&dir);
                                hi_win::system::shell_open(&dir.display().to_string());
                            }))),
                    ),
            )
            .child(if self.settings.plugins.is_empty() {
                div()
                    .px_3p5()
                    .py_3()
                    .rounded(px(12.0))
                    .bg(p.lens_fill)
                    .border_1()
                    .border_color(p.hairline)
                    .text_xs()
                    .text_color(p.ink_muted)
                    .child("No custom plugins installed yet. Click '+ Add Plugin' or drop JSON plugin manifests into the plugins folder.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .children(self.settings.plugins.iter().cloned().map(|pl| {
                        let pid = pl.id.clone();
                        let pid_rm = pl.id.clone();
                        let cmd = pl.command.clone();
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .px_3()
                            .py_2()
                            .rounded(px(10.0))
                            .bg(p.lens_fill)
                            .border_1()
                            .border_color(p.hairline)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(pl.name))
                                    .child(div().text_xs().text_color(p.ink_muted).child(pl.description)),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .flex()
                                    .gap_1p5()
                                    .when(!cmd.is_empty(), |el| {
                                        el.child(mode_pill(
                                            SharedString::from(format!("pl-run-{pid}")),
                                            "Run",
                                            false,
                                            p,
                                            cx.listener(move |_, _, _, _| hi_win::system::shell_open(&cmd)),
                                        ))
                                    })
                                    .child(mode_pill(
                                        SharedString::from(format!("pl-rm-{pid_rm}")),
                                        "Remove",
                                        false,
                                        p,
                                        cx.listener(move |v, _, _, cx| {
                                            v.settings.plugins.retain(|x| x.id != pid_rm);
                                            let _ = std::fs::remove_file(v.data_dir.join("plugins").join(format!("{pid_rm}.json")));
                                            v.commit(cx);
                                        }),
                                    )),
                            )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_behavior(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(self.toggle_row(
                "bh-startup",
                "Start with Windows",
                "Launch HyperIsle automatically when you sign in",
                s.start_with_windows,
                p,
                |v, _, _, cx| {
                    v.settings.start_with_windows = !v.settings.start_with_windows;
                    hi_win::system::set_start_with_windows(v.settings.start_with_windows);
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.toggle_row(
                "bh-fs",
                "Auto-Tuck in Fullscreen",
                "Hide cleanly into a minimal top-edge bump over fullscreen games and videos",
                s.tuck_in_fullscreen,
                p,
                |v, _, _, cx| {
                    v.settings.tuck_in_fullscreen = !v.settings.tuck_in_fullscreen;
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.toggle_row(
                "bh-drag",
                "Change Shape by Dragging",
                "Drag the top notch down to detach as a Floating Island, or push up to dock",
                s.allow_drag_reshape,
                p,
                |v, _, _, cx| {
                    v.settings.allow_drag_reshape = !v.settings.allow_drag_reshape;
                    v.commit(cx);
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_integrations(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_2p5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3p5()
                    .py_3()
                    .rounded(px(12.0))
                    .bg(p.lens_fill)
                    .border_1()
                    .border_color(p.hairline)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child("Rustyfiles Add-on Bridge"))
                            .child(div().text_xs().text_color(p.ink_muted).child("Local JSON-RPC active (rpc.json) for Shelf handoff, live transfers, and glass sync")),
                    )
                    .child(div().px_2p5().py_1().rounded_full().bg(p.accent_soft).text_xs().text_color(p.accent).child("Connected")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3p5()
                    .py_3()
                    .rounded(px(12.0))
                    .bg(p.lens_fill)
                    .border_1()
                    .border_color(p.hairline)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child("Coding Agent Hooks"))
                            .child(div().text_xs().text_color(p.ink_muted).child("Pipes: HyperIsle.AgentEvents.v1 & HyperIsle.AgentAsks.v1")),
                    )
                    .child(mode_pill("int-hook", "Export Hook Script", true, p, cx.listener(|v, _, _, cx| {
                        let dir = v.data_dir.join("hooks");
                        let _ = std::fs::create_dir_all(&dir);
                        let script = dir.join("send-event.ps1");
                        let body = r#"param([string]$Session="claude",[string]$Status="working",[string]$Detail="Running")
$pipe = New-Object System.IO.Pipes.NamedPipeClientStream(".", "HyperIsle.AgentEvents.v1", [System.IO.Pipes.PipeDirection]::Out)
$pipe.Connect(500)
$sw = New-Object System.IO.StreamWriter($pipe)
$sw.WriteLine((@{session_id=$Session;kind="claude_code";status=$Status;detail=$Detail} | ConvertTo-Json -Compress))
$sw.Flush(); $pipe.Dispose()
"#;
                        let _ = std::fs::write(&script, body);
                        v.status_note = Some(format!("Exported hook helper to {}", script.display()));
                        hi_win::system::shell_open(&dir.display().to_string());
                        cx.notify();
                    }))),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = GlassPalette::for_mode(self.settings.dark_mode);
        let content = match self.page {
            SettingsPage::Appearance => self.render_appearance(&p, cx),
            SettingsPage::WidgetsAndPlugins => self.render_widgets_and_plugins(&p, cx),
            SettingsPage::Behavior => self.render_behavior(&p, cx),
            SettingsPage::Integrations => self.render_integrations(&p, cx),
        };

        div()
            .flex()
            .w_full()
            .h_full()
            .bg(p.surface_fallback)
            .text_color(p.ink)
            .child(
                // Left sidebar
                div()
                    .w(px(196.0))
                    .h_full()
                    .p_3()
                    .border_r_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .px_2p5()
                            .py_2()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.ink)
                            .child("HyperIsle"),
                    )
                    .children(SettingsPage::ALL.iter().copied().map(|pg| {
                        let sel = pg == self.page;
                        div()
                            .id(SharedString::from(format!("sp-{}", pg.label())))
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .px_2p5()
                            .py_2()
                            .rounded(px(10.0))
                            .bg(if sel { p.accent_soft } else { rgba(0x00000000).into() })
                            .hover(|s| s.bg(p.lens_hover))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                                v.page = pg;
                                cx.notify();
                            }))
                            .child(Icon::new(pg.icon()).size(px(15.0)).text_color(if sel { p.accent } else { p.ink_secondary }))
                            .child(div().text_xs().font_weight(if sel { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).text_color(if sel { p.ink } else { p.ink_secondary }).child(pg.label()))
                    })),
            )
            .child(
                // Main page body
                div()
                    .flex_1()
                    .h_full()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .overflow_hidden()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.ink)
                            .child(self.page.label()),
                    )
                    .child(content)
                    .when_some(self.status_note.clone(), |el, note| {
                        el.child(div().pt_1().text_xs().text_color(p.accent).child(note))
                    }),
            )
    }
}

fn mode_pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .px_3()
        .py_1()
        .rounded_full()
        .bg(if active { p.accent_soft } else { p.track_bg })
        .border_1()
        .border_color(if active { p.accent_border } else { p.lens_border })
        .hover(|s| s.bg(p.lens_hover))
        .text_xs()
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(if active { p.accent } else { p.ink_secondary })
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, on_press)
        .child(label.into())
        .into_any_element()
}

fn settings_slider_frac(win_x: f32) -> f32 {
    // Sidebar 196px + p_5 20px + px_3p5 14px + label 120px + gap 16px = 366px left, ~250px track width
    let left = 366.0f32;
    let width = 250.0f32;
    ((win_x - left) / width).clamp(0.0, 1.0)
}

/// Opens (or focuses) the dedicated native HyperIsle Settings window.
pub fn open_settings_window(
    data_dir: PathBuf,
    settings: Settings,
    island_entity: WeakEntity<crate::view::IslandView>,
    cx: &mut App,
) {
    let bounds = Bounds::centered(None, size(px(700.0), px(590.0)), cx);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("HyperIsle Settings".into()),
            ..Default::default()
        }),
        focus: true,
        show: true,
        is_resizable: false,
        ..Default::default()
    };
    match cx.open_window(opts, move |_, cx| {
        cx.new(|_| SettingsView::new(data_dir, settings, island_entity))
    }) {
        Ok(_) => log::info!("HyperIsle Settings window opened"),
        Err(e) => log::error!("HyperIsle Settings window failed: {e:#}"),
    }
}
