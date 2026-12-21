//! HyperIsle Settings window — built with live HyperGlass and Rustyfiles' exact
//! Liquid Glass controls (capsule sliders, capsule switches, translucent sidebar pill,
//! frameless titlebar, and live theme + font sync).

use std::path::PathBuf;

use gpui_kit::assets::IconName as L;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hi_core::settings::{IslandShape, PluginEntry, Settings};
use hi_glass::{GlassOptions, GlassState, LookParams, island_win};

use crate::theme::GlassPalette;

const WIN_W: f32 = 720.0;
const WIN_H: f32 = 540.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsPage {
    Appearance,
    Glow,
    Widgets,
    Behavior,
    Connections,
}

impl SettingsPage {
    const ALL: &'static [Self] = &[
        Self::Appearance,
        Self::Glow,
        Self::Widgets,
        Self::Behavior,
        Self::Connections,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Glow => "Glow",
            Self::Widgets => "Widgets",
            Self::Behavior => "Behavior",
            Self::Connections => "Connections",
        }
    }

    fn icon(self) -> L {
        match self {
            Self::Appearance => L::Palette,
            Self::Glow => L::Sparkles,
            Self::Widgets => L::LayoutGrid,
            Self::Behavior => L::SlidersHorizontal,
            Self::Connections => L::Link,
        }
    }
}

pub struct SettingsView {
    hwnd: isize,
    data_dir: PathBuf,
    settings: Settings,
    page: SettingsPage,
    island_entity: WeakEntity<crate::view::IslandView>,
    dragging_slider: Option<&'static str>,
    status_note: Option<String>,
    glass_attached: bool,
}

impl SettingsView {
    pub fn new(
        hwnd: isize,
        data_dir: PathBuf,
        settings: Settings,
        island_entity: WeakEntity<crate::view::IslandView>,
    ) -> Self {
        let mut view = Self {
            hwnd,
            data_dir,
            settings,
            page: SettingsPage::Appearance,
            island_entity,
            dragging_slider: None,
            status_note: None,
            glass_attached: false,
        };
        view.attach_or_update_glass();
        view
    }

    fn attach_or_update_glass(&mut self) {
        if self.hwnd == 0 {
            return;
        }
        let scale = island_win::dpi_scale(self.hwnd);
        let opts = GlassOptions {
            dark: self.settings.dark_mode,
            scale,
            radius_css: 10.0,
            shape: [0.0, 0.0, WIN_W * scale, WIN_H * scale],
            notch_factor: 0.0,
            opacity: 1.0,
            shadow: None,
            silhouette_glow: None,
        };
        if !self.glass_attached {
            hi_glass::set_look(LookParams {
                frost: self.settings.frost,
                tint: self.settings.tint,
                refraction: self.settings.refraction,
                saturation: self.settings.saturation,
            });
            hi_glass::attach(self.hwnd, opts);
            self.glass_attached = true;
        } else {
            hi_glass::set_options(self.hwnd, opts);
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
        self.attach_or_update_glass();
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
            "hue" => {
                let hex = hsl_to_hex(v * 360.0, 0.78, 0.62);
                self.settings.silhouette_color = hex;
                self.settings.silhouette_enabled = true;
            }
            "sil_intensity" => {
                self.settings.silhouette_intensity = v;
            }
            "font_hue" => {
                let hex = hsl_to_hex(v * 360.0, 0.78, 0.62);
                self.settings.font_glow_color = hex;
                self.settings.font_glow = true;
            }
            "font_intensity" => {
                self.settings.font_glow_intensity = v;
            }
            _ => {}
        }
        self.commit(cx);
    }

    /// Rustyfiles Liquid Glass slider: 4px accent-filled track + 22x14px pure white capsule thumb.
    fn slider_row(
        &self,
        key: &'static str,
        label: &'static str,
        value: f32,
        divider: bool,
        p: &GlassPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let clamped = value.clamp(0.0, 1.0);
        let pct = (clamped * 100.0).round() as u32;
        let track_w = 248.0f32;
        let thumb_w = 22.0f32;
        let thumb_left = (clamped * (track_w - thumb_w)).clamp(0.0, track_w - thumb_w);
        let fill_w = thumb_left + thumb_w * 0.5;

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .h(px(48.0))
            .px_4()
            .when(divider, |el| el.border_t_1().border_color(p.hairline))
            .child(
                div()
                    .w(px(128.0))
                    .flex_shrink_0()
                    .text_size(px(13.0))
                    .text_color(p.ink)
                    .child(label),
            )
            .child(
                div()
                    .id(SharedString::from(format!("sl-{key}")))
                    .relative()
                    .w(px(track_w))
                    .h(px(24.0))
                    .flex()
                    .items_center()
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
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(p.track_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(px(fill_w))
                                    .rounded_full()
                                    .bg(p.accent),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(thumb_left))
                            .top(px(5.0))
                            .w(px(thumb_w))
                            .h(px(14.0))
                            .rounded_full()
                            .bg(rgba(0xFFFFFFFF)),
                    ),
            )
            .child(
                div()
                    .w(px(36.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(12.5))
                    .text_color(p.ink_secondary)
                    .child(format!("{pct}")),
            )
            .into_any_element()
    }

    fn switch_row(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        divider: bool,
        p: &GlassPalette,
        on_press: impl Fn(&mut Self, &MouseDownEvent, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .h(px(48.0))
            .px_4()
            .when(divider, |el| el.border_t_1().border_color(p.hairline))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.0))
                    .text_color(p.ink)
                    .child(label),
            )
            .child(liquid_switch(id, on, p, cx.listener(on_press)))
            .into_any_element()
    }

    fn render_appearance(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        div()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                group_box(p)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .h(px(48.0))
                            .px_4()
                            .child(div().text_size(px(13.0)).text_color(p.ink).child("Style"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .p(px(3.0))
                                    .rounded_full()
                                    .bg(p.track_bg)
                                    .child(segment_btn(
                                        "sh-float",
                                        "Floating",
                                        s.shape == IslandShape::Floating,
                                        p,
                                        cx.listener(|v, _, _, cx| {
                                            v.settings.shape = IslandShape::Floating;
                                            v.commit(cx);
                                        }),
                                    ))
                                    .child(segment_btn(
                                        "sh-notch",
                                        "Notch",
                                        s.shape == IslandShape::Notch,
                                        p,
                                        cx.listener(|v, _, _, cx| {
                                            v.settings.shape = IslandShape::Notch;
                                            v.commit(cx);
                                        }),
                                    )),
                            ),
                    )
                    .child(self.slider_row("opacity", "Opacity", s.opacity, true, p, cx))
                    .child(self.slider_row("frost", "Frost", s.frost, true, p, cx))
                    .child(self.slider_row("tint", "Tint", s.tint, true, p, cx))
                    .child(self.slider_row("refraction", "Edge refraction", s.refraction, true, p, cx))
                    .child(self.slider_row("saturation", "Colour saturation", s.saturation, true, p, cx)),
            )
            .child(
                group_box(p)
                    .child(self.switch_row(
                        "st-rf-sync",
                        "Sync with Rustyfiles",
                        s.sync_rustyfiles_glass,
                        false,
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
                    .child(self.switch_row(
                        "st-adapt",
                        "Adaptive text",
                        s.adaptive_tone,
                        true,
                        p,
                        |v, _, _, cx| {
                            v.settings.adaptive_tone = !v.settings.adaptive_tone;
                            v.commit(cx);
                        },
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn color_picker_row(
        &self,
        prefix: &'static str,
        hue_key: &'static str,
        current_hex: &str,
        rgb: [f32; 3],
        p: &GlassPalette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let swatches: [(&str, u32); 7] = [
            ("#D36468", 0xD36468FF),
            ("#F2D08F", 0xF2D08FFF),
            ("#4ADE80", 0x4ADE80FF),
            ("#60A5FA", 0x60A5FAFF),
            ("#A78BFA", 0xA78BFAFF),
            ("#F472B6", 0xF472B6FF),
            ("#FFFFFF", 0xFFFFFFFF),
        ];
        let [sr, sg, sb] = rgb;
        let hue_frac = rgb_to_hue_frac(sr, sg, sb);
        let cur_col: Hsla = rgba(rgb_f32_to_u32(sr, sg, sb)).into();
        let track_w = 132.0f32;
        let thumb_w = 20.0f32;
        let thumb_left = (hue_frac * (track_w - thumb_w)).clamp(0.0, track_w - thumb_w);
        let is_font = hue_key == "font_hue";
        let cur_hex_str = current_hex.to_uppercase();
        let cur_hex_for_dlg = cur_hex_str.clone();
        let owner_hwnd = self.hwnd;

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2p5()
            .h(px(46.0))
            .px_4()
            .border_t_1()
            .border_color(p.hairline)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .children(swatches.into_iter().map(|(hex, rgba_u32)| {
                        let active = current_hex.eq_ignore_ascii_case(hex);
                        let hex_s = hex.to_string();
                        div()
                            .id(SharedString::from(format!("{prefix}-{hex}")))
                            .size(px(18.0))
                            .rounded_full()
                            .bg(rgba(rgba_u32))
                            .border_2()
                            .border_color(if active { p.ink } else { rgba(0x00000033).into() })
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                                if is_font {
                                    v.settings.font_glow_color = hex_s.clone();
                                } else {
                                    v.settings.silhouette_color = hex_s.clone();
                                }
                                v.commit(cx);
                            }))
                    })),
            )
            .child(
                div()
                    .id(SharedString::from(format!("sl-{hue_key}")))
                    .relative()
                    .w(px(track_w))
                    .h(px(24.0))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |v, ev: &MouseDownEvent, _, cx| {
                        v.dragging_slider = Some(hue_key);
                        let frac = hue_slider_frac(f32::from(ev.position.x));
                        v.set_slider(hue_key, frac, cx);
                    }))
                    .on_mouse_move(cx.listener(move |v, ev: &MouseMoveEvent, _, cx| {
                        if v.dragging_slider == Some(hue_key) && ev.pressed_button == Some(MouseButton::Left) {
                            let frac = hue_slider_frac(f32::from(ev.position.x));
                            v.set_slider(hue_key, frac, cx);
                        }
                    }))
                    .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, _| {
                        v.dragging_slider = None;
                    }))
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(p.track_bg)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(px(thumb_left + thumb_w * 0.5))
                                    .rounded_full()
                                    .bg(cur_col),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(thumb_left))
                            .top(px(5.0))
                            .w(px(thumb_w))
                            .h(px(14.0))
                            .rounded_full()
                            .bg(cur_col)
                            .border_2()
                            .border_color(rgba(0xFFFFFFFF)),
                    ),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{prefix}-pick")))
                    .flex_shrink_0()
                    .h(px(26.0))
                    .px_2p5()
                    .rounded_full()
                    .bg(p.lens_fill)
                    .border_1()
                    .border_color(p.lens_border)
                    .hover(|s| s.bg(p.lens_hover))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, cx.listener(move |_v, _, _, cx| {
                        let init = cur_hex_for_dlg.clone();
                        let weak = cx.entity().downgrade();
                        cx.spawn(async move |_, cx| {
                            let chosen = cx
                                .background_executor()
                                .spawn(async move { hi_win::system::pick_color_dialog(owner_hwnd, &init) })
                                .await;
                            if let Some(hex) = chosen {
                                let _ = weak.update(cx, |v, cx| {
                                    if is_font {
                                        v.settings.font_glow_color = hex;
                                        v.settings.font_glow = true;
                                    } else {
                                        v.settings.silhouette_color = hex;
                                        v.settings.silhouette_enabled = true;
                                    }
                                    v.commit(cx);
                                });
                            }
                        })
                        .detach();
                    }))
                    .child(div().size(px(10.0)).rounded_full().bg(cur_col))
                    .child(div().text_size(px(11.0)).text_color(p.ink).child(cur_hex_str)),
            )
            .into_any_element()
    }

    fn render_glow(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        div()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                group_box(p)
                    .child(self.switch_row(
                        "st-sil",
                        "Color silhouette",
                        s.silhouette_enabled,
                        false,
                        p,
                        |v, _, _, cx| {
                            v.settings.silhouette_enabled = !v.settings.silhouette_enabled;
                            v.commit(cx);
                        },
                        cx,
                    ))
                    .when(s.silhouette_enabled, |el| {
                        el.child(self.color_picker_row(
                            "sw-sil",
                            "hue",
                            &s.silhouette_color,
                            s.silhouette_rgb(),
                            p,
                            cx,
                        ))
                        .child(self.slider_row(
                            "sil_intensity",
                            "Intensity",
                            s.silhouette_intensity,
                            true,
                            p,
                            cx,
                        ))
                    }),
            )
            .child(
                group_box(p)
                    .child(self.switch_row(
                        "st-glow",
                        "Font glow",
                        s.font_glow,
                        false,
                        p,
                        |v, _, _, cx| {
                            v.settings.font_glow = !v.settings.font_glow;
                            v.commit(cx);
                        },
                        cx,
                    ))
                    .when(s.font_glow, |el| {
                        el.child(self.color_picker_row(
                            "sw-font",
                            "font_hue",
                            &s.font_glow_color,
                            s.font_glow_rgb(),
                            p,
                            cx,
                        ))
                        .child(self.slider_row(
                            "font_intensity",
                            "Intensity",
                            s.font_glow_intensity,
                            true,
                            p,
                            cx,
                        ))
                    }),
            )
            .into_any_element()
    }

    fn render_widgets(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let builtins: [(&str, &str); 9] = [
            ("media", "Now Playing"),
            ("inbox", "Notifications"),
            ("focus", "Focus"),
            ("clipboard", "Clipboard"),
            ("notes", "Notes"),
            ("mixer", "Volume"),
            ("shelf", "File Shelf"),
            ("agents", "Agents"),
            ("clock", "World Clock"),
        ];

        div()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(builtins.into_iter().map(|(key, label)| {
                        let on = self.settings.is_widget_enabled(key);
                        div()
                            .w(px(230.0))
                            .h(px(40.0))
                            .px_3p5()
                            .rounded(px(10.0))
                            .bg(p.lens_fill)
                            .border_1()
                            .border_color(p.hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(12.5)).text_color(p.ink).child(label))
                            .child(liquid_switch(
                                SharedString::from(format!("wg-{key}")),
                                on,
                                p,
                                cx.listener(move |v, _, _, cx| {
                                    v.settings.toggle_widget(key);
                                    v.commit(cx);
                                }),
                            ))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink_secondary).child("Plugins"))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(action_btn(
                                        "pl-add",
                                        "Add Plugin",
                                        true,
                                        p,
                                        cx.listener(|v, _, _, cx| {
                                            let dir = v.data_dir.join("plugins");
                                            let _ = std::fs::create_dir_all(&dir);
                                            let idx = v.settings.plugins.len() + 1;
                                            let entry = PluginEntry {
                                                id: format!("custom-plugin-{idx}"),
                                                name: format!("Custom Plugin {idx}"),
                                                description: "Custom command or link".into(),
                                                command: "https://github.com/jokwa135/hyperisle".into(),
                                                enabled: true,
                                            };
                                            let path = dir.join(format!("{}.json", entry.id));
                                            let _ = std::fs::write(
                                                &path,
                                                serde_json::to_vec_pretty(&entry).unwrap_or_default(),
                                            );
                                            v.settings.plugins.push(entry);
                                            v.status_note = Some(format!("Added Custom Plugin {idx}"));
                                            v.commit(cx);
                                        }),
                                    ))
                                    .child(action_btn(
                                        "pl-dir",
                                        "Open Folder",
                                        false,
                                        p,
                                        cx.listener(|v, _, _, _| {
                                            let dir = v.data_dir.join("plugins");
                                            let _ = std::fs::create_dir_all(&dir);
                                            hi_win::system::shell_open(&dir.display().to_string());
                                        }),
                                    )),
                            ),
                    )
                    .child(if self.settings.plugins.is_empty() {
                        group_box(p)
                            .child(
                                div()
                                    .h(px(44.0))
                                    .px_4()
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.5))
                                    .text_color(p.ink_muted)
                                    .child("No plugins installed."),
                            )
                            .into_any_element()
                    } else {
                        group_box(p)
                            .children(self.settings.plugins.iter().cloned().enumerate().map(|(i, pl)| {
                                let pid = pl.id.clone();
                                let pid_rm = pl.id.clone();
                                let cmd = pl.command.clone();
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .h(px(44.0))
                                    .px_4()
                                    .when(i > 0, |el| el.border_t_1().border_color(p.hairline))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_size(px(12.5))
                                            .text_color(p.ink)
                                            .child(pl.name),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .when(!cmd.is_empty(), |el| {
                                                el.child(action_btn(
                                                    SharedString::from(format!("pl-run-{pid}")),
                                                    "Run",
                                                    false,
                                                    p,
                                                    cx.listener(move |_, _, _, _| {
                                                        hi_win::system::shell_open(&cmd);
                                                    }),
                                                ))
                                            })
                                            .child(action_btn(
                                                SharedString::from(format!("pl-rm-{pid_rm}")),
                                                "Remove",
                                                false,
                                                p,
                                                cx.listener(move |v, _, _, cx| {
                                                    v.settings.plugins.retain(|x| x.id != pid_rm);
                                                    let _ = std::fs::remove_file(
                                                        v.data_dir.join("plugins").join(format!("{pid_rm}.json")),
                                                    );
                                                    v.commit(cx);
                                                }),
                                            )),
                                    )
                            }))
                            .into_any_element()
                    }),
            )
            .into_any_element()
    }

    fn render_behavior(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.settings;
        group_box(p)
            .child(self.switch_row(
                "bh-startup",
                "Start with Windows",
                s.start_with_windows,
                false,
                p,
                |v, _, _, cx| {
                    v.settings.start_with_windows = !v.settings.start_with_windows;
                    hi_win::system::set_start_with_windows(v.settings.start_with_windows);
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.switch_row(
                "bh-autohide",
                "Auto-hide when idle",
                s.auto_hide,
                true,
                p,
                |v, _, _, cx| {
                    v.settings.auto_hide = !v.settings.auto_hide;
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.switch_row(
                "bh-fs",
                "Hide in fullscreen",
                s.tuck_in_fullscreen,
                true,
                p,
                |v, _, _, cx| {
                    v.settings.tuck_in_fullscreen = !v.settings.tuck_in_fullscreen;
                    v.commit(cx);
                },
                cx,
            ))
            .child(self.switch_row(
                "bh-drag",
                "Drag to reshape",
                s.allow_drag_reshape,
                true,
                p,
                |v, _, _, cx| {
                    v.settings.allow_drag_reshape = !v.settings.allow_drag_reshape;
                    v.commit(cx);
                },
                cx,
            ))
            .into_any_element()
    }

    fn render_connections(&self, p: &GlassPalette, cx: &mut Context<Self>) -> AnyElement {
        group_box(p)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .h(px(50.0))
                    .px_4()
                    .child(div().text_size(px(13.0)).text_color(p.ink).child("Rustyfiles"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(div().size(px(7.0)).rounded_full().bg(p.green))
                            .child(div().text_size(px(12.0)).text_color(p.ink_secondary).child("Connected")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .h(px(50.0))
                    .px_4()
                    .border_t_1()
                    .border_color(p.hairline)
                    .child(div().text_size(px(13.0)).text_color(p.ink).child("Coding Agents"))
                    .child(action_btn(
                        "int-hook",
                        "Export Hook",
                        false,
                        p,
                        cx.listener(|v, _, _, cx| {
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
                            v.status_note = Some("Hook script exported.".into());
                            hi_win::system::shell_open(&dir.display().to_string());
                            cx.notify();
                        }),
                    )),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = GlassPalette::from_settings(self.settings.dark_mode, &self.settings);
        let font = self.settings.effective_font().to_string();
        let glass_live = hi_glass::state(self.hwnd) == GlassState::Running;
        let root_bg: Hsla = if glass_live { rgba(0x00000000).into() } else { p.window_bg };
        let content_bg: Hsla = if glass_live { p.content_wash } else { p.window_bg };

        let content = match self.page {
            SettingsPage::Appearance => self.render_appearance(&p, cx),
            SettingsPage::Glow => self.render_glow(&p, cx),
            SettingsPage::Widgets => self.render_widgets(&p, cx),
            SettingsPage::Behavior => self.render_behavior(&p, cx),
            SettingsPage::Connections => self.render_connections(&p, cx),
        };

        div()
            .flex()
            .w_full()
            .h_full()
            .font_family(font)
            .bg(root_bg)
            .text_color(p.ink)
            .child(
                // Translucent HyperGlass sidebar matching Rustyfiles
                div()
                    .w(px(192.0))
                    .h_full()
                    .bg(p.sidebar_bg)
                    .px_3()
                    .py_5()
                    .border_r_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .px_3()
                            .pb_3()
                            .text_size(px(17.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.ink)
                            .child("Settings"),
                    )
                    .children(SettingsPage::ALL.iter().copied().map(|pg| {
                        let sel = pg == self.page;
                        div()
                            .id(SharedString::from(format!("sp-{}", pg.label())))
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .h(px(34.0))
                            .px_3p5()
                            .rounded_full()
                            .when(sel, |el| {
                                el.bg(p.lens_hover)
                                    .border_1()
                                    .border_color(p.lens_border)
                            })
                            .when(!sel, |el| el.hover(|s| s.bg(p.lens_fill)))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, cx.listener(move |v, _, _, cx| {
                                v.page = pg;
                                v.status_note = None;
                                cx.notify();
                            }))
                            .child(
                                Icon::new(pg.icon())
                                    .size(px(15.0))
                                    .text_color(if sel { p.accent } else { p.ink_secondary }),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(if sel { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                    .text_color(if sel { p.ink } else { p.ink_secondary })
                                    .child(pg.label()),
                            )
                    })),
            )
            .child(
                // Translucent content surface over live HyperGlass
                div()
                    .flex_1()
                    .h_full()
                    .bg(content_bg)
                    .px_6()
                    .py_4()
                    .flex()
                    .flex_col()
                    .gap_3p5()
                    .overflow_hidden()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.ink)
                                    .child(self.page.label()),
                            )
                            .child(
                                div()
                                    .id("st-close")
                                    .size(px(28.0))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(p.lens_hover))
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, cx.listener(|v, _, window, _| {
                                        if v.glass_attached {
                                            hi_glass::detach(v.hwnd);
                                            v.glass_attached = false;
                                        }
                                        window.remove_window();
                                    }))
                                    .child(Icon::new(L::X).size(px(14.0)).text_color(p.ink_secondary)),
                            ),
                    )
                    .child(content)
                    .when_some(self.status_note.clone(), |el, note| {
                        el.child(div().text_size(px(12.0)).text_color(p.ink_secondary).child(note))
                    }),
            )
    }
}

fn group_box(p: &GlassPalette) -> Div {
    div()
        .w_full()
        .rounded(px(12.0))
        .bg(p.lens_fill)
        .border_1()
        .border_color(p.hairline)
        .overflow_hidden()
        .flex()
        .flex_col()
}

/// Rustyfiles Liquid Glass switch: 46x20px accent track + 26x18px pure white capsule thumb.
fn liquid_switch(
    id: impl Into<ElementId>,
    on: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_shrink_0()
        .w(px(46.0))
        .h(px(20.0))
        .px(px(1.5))
        .rounded_full()
        .flex()
        .items_center()
        .cursor_pointer()
        .when(on, |d| d.bg(p.accent).justify_end())
        .when(!on, |d| d.bg(p.track_bg).hover(|s| s.bg(p.lens_hover)))
        .on_mouse_down(MouseButton::Left, on_press)
        .child(
            div()
                .w(px(25.0))
                .h(px(17.0))
                .rounded_full()
                .bg(rgba(0xFFFFFFFF)),
        )
        .into_any_element()
}

fn segment_btn(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .h(px(26.0))
        .px_3p5()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(if active { p.accent } else { rgba(0x00000000).into() })
        .when(!active, |el| el.hover(|s| s.bg(p.lens_hover)))
        .text_size(px(12.0))
        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
        .text_color(if active { p.accent_text } else { p.ink_secondary })
        .on_mouse_down(MouseButton::Left, on_press)
        .child(label)
        .into_any_element()
}

fn action_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    p: &GlassPalette,
    on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_shrink_0()
        .h(px(28.0))
        .px_3p5()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(primary, |el| {
            el.bg(p.accent)
                .text_color(p.accent_text)
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!primary, |el| {
            el.bg(p.lens_fill)
                .border_1()
                .border_color(p.lens_border)
                .hover(|s| s.bg(p.lens_hover))
                .text_color(p.ink)
        })
        .text_size(px(12.0))
        .on_mouse_down(MouseButton::Left, on_press)
        .child(label.into())
        .into_any_element()
}

fn settings_slider_frac(win_x: f32) -> f32 {
    // Sidebar 192 + px_6 (24) + px_4 (16) + label 128 + gap_4 (16) = 376px left, 248px track width
    let left = 376.0f32;
    let width = 248.0f32;
    ((win_x - left) / width).clamp(0.0, 1.0)
}

fn hue_slider_frac(win_x: f32) -> f32 {
    // Track sits between the 7 swatches and the right-side #RRGGBB picker pill (~90px wide)
    let left = 446.0f32;
    let width = 132.0f32;
    ((win_x - left) / width).clamp(0.0, 1.0)
}

fn rgb_f32_to_u32(r: f32, g: f32, b: f32) -> u32 {
    let rb = (r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let gb = (g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let bb = (b.clamp(0.0, 1.0) * 255.0).round() as u32;
    (rb << 24) | (gb << 16) | (bb << 8) | 0xFF
}

fn rgb_to_hue_frac(r: f32, g: f32, b: f32) -> f32 {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    if d < 1e-4 {
        return 0.0;
    }
    let h = if (max - r).abs() < 1e-4 {
        ((g - b) / d).rem_euclid(6.0)
    } else if (max - g).abs() < 1e-4 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0).clamp(0.0, 1.0)
}

fn hsl_to_hex(h_deg: f32, s: f32, l: f32) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h_deg.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
    let (r1, g1, b1) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c * 0.5;
    let r = ((r1 + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = ((g1 + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = ((b1 + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Opens the live HyperGlass HyperIsle Settings window.
pub fn open_settings_window(
    data_dir: PathBuf,
    settings: Settings,
    island_entity: WeakEntity<crate::view::IslandView>,
    cx: &mut App,
) {
    let bounds = Bounds::centered(None, size(px(WIN_W), px(WIN_H)), cx);
    let opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("Settings".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Transparent,
        focus: true,
        show: true,
        is_resizable: false,
        ..Default::default()
    };
    match cx.open_window(opts, move |window, cx| {
        let hwnd = crate::native_hwnd(window);
        cx.new(|_| SettingsView::new(hwnd, data_dir, settings, island_entity))
    }) {
        Ok(_) => log::info!("HyperIsle Settings window opened"),
        Err(e) => log::error!("HyperIsle Settings window failed: {e:#}"),
    }
}
