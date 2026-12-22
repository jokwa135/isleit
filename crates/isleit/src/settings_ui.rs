//! Commercial-grade native D3D11 + HyperGlass Settings window.
//!
//! Zero jargon, zero inline explanations, bare 1-2 word labels,
//! spring-animated sidebar pill & toggle switches, native OS color pickers (zero candy dots),
//! and live HyperGlass preview.

use std::collections::HashMap;

use hi_core::physics::Spring;
use hi_core::settings::{IslandShape, NavStyle, Settings, WORLD_CLOCK_PRESETS};
use hi_glass::canvas::{Canvas, Color, FontWeight, GlassKind, TextAlign};

use crate::components::{
    PillStyle, draw_circle_danger_btn, draw_color_swatch, draw_divider, draw_glass_card,
    draw_glass_card_selected, draw_glass_pill_btn, draw_glass_slider, draw_liquid_switch,
    draw_row_hover, draw_scrollbar_thumb, draw_settings_shell, draw_settings_sidebar,
    draw_shape_preview, draw_sidebar_pill, draw_status_led, icons,
};
use crate::state::WidgetTab;
use crate::theme::Palette;

pub const SETTINGS_W: f32 = 640.0;
pub const SETTINGS_H: f32 = 472.0;
pub const GITHUB_REPO_URL: &str = "https://github.com/jokwa135/isleit";
pub const BUY_ME_A_COFFEE_URL: &str = "https://buymeacoffee.com/jokwa135";

const INFO_SVG: &str = r#"<svg viewBox="0 0 24 24"><path d="M12 2C17.523 2 22 6.477 22 12C22 17.523 17.523 22 12 22C6.477 22 2 17.523 2 12C2 6.477 6.477 2 12 2Z"/><path d="M12 16L12 12"/><path d="M12 8L12.01 8"/></svg>"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Style,
    Colors,
    Widgets,
    Behavior,
    About,
}

impl SettingsPage {
    pub const ALL: [Self; 5] = [
        Self::Style,
        Self::Colors,
        Self::Widgets,
        Self::Behavior,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Style => "Style",
            Self::Colors => "Colors",
            Self::Widgets => "Widgets",
            Self::Behavior => "Behavior",
            Self::About => "About",
        }
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "style" | "glass" => Some(Self::Style),
            "colors" | "color" | "glow" => Some(Self::Colors),
            "widgets" | "tabs" | "plugins" | "addons" => Some(Self::Widgets),
            "behavior" | "general" => Some(Self::Behavior),
            "about" | "info" | "support" => Some(Self::About),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsSlider {
    Opacity,
    Frost,
    Tint,
    Refraction,
    Saturation,
    RimIntensity,
    TextGlowIntensity,
    HideDelay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorTarget {
    Background,
    BigText,
    SmallText,
    RimGlow,
    TextGlow,
}

#[derive(Clone, Debug)]
pub enum SettingsAction {
    Close,
    SelectPage(SettingsPage),
    SetShape(IslandShape),
    SetNavStyle(NavStyle),
    ToggleSync,
    ToggleDark,
    ToggleBgColor,
    ToggleBigTextColor,
    ToggleSmallTextColor,
    ToggleRimGlow,
    ToggleFontGlow,
    PickNativeColor(ColorTarget),
    ToggleWidget(&'static str),
    TogglePlugin(String),
    LaunchPlugin(String),
    OpenPluginsFolder,
    ReloadPlugins,
    ToggleStartup,
    ToggleAutoHide,
    ToggleFullscreen,
    ToggleDragReshape,
    ToggleClock12h,
    ToggleWorldClock(&'static str, &'static str, i32),
    ToggleHideIsland,
    OpenUrl(&'static str),
    QuitApp,
    Slider(SettingsSlider),
}

#[derive(Clone, Debug)]
pub struct SettingsHit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub action: SettingsAction,
}

pub struct SettingsUi {
    pub page: SettingsPage,
    pub cursor: (f32, f32),
    pub active_slider: Option<(SettingsSlider, f32, f32)>,
    pub hits: Vec<SettingsHit>,
    pub sidebar_pill_y: Spring,
    pub page_slide: Spring,
    pub switches: HashMap<String, Spring>,
    pub widgets_scroll: f32,
    pub widgets_max_scroll: f32,
}

impl SettingsUi {
    pub fn new() -> Self {
        Self {
            page: SettingsPage::Style,
            cursor: (-100.0, -100.0),
            active_slider: None,
            hits: Vec::with_capacity(64),
            sidebar_pill_y: Spring::new(62.0, 440.0, 42.0),
            page_slide: Spring::new(0.0, 420.0, 28.0),
            switches: HashMap::new(),
            widgets_scroll: 0.0,
            widgets_max_scroll: 0.0,
        }
    }

    pub fn select_page(&mut self, page: SettingsPage) {
        if self.page != page {
            let old_idx = SettingsPage::ALL.iter().position(|&p| p == self.page).unwrap_or(0) as f32;
            let new_idx = SettingsPage::ALL.iter().position(|&p| p == page).unwrap_or(0) as f32;
            let dir = if new_idx >= old_idx { 1.0 } else { -1.0 };
            self.page = page;
            self.sidebar_pill_y.set_target(62.0 + new_idx * 38.0);
            self.page_slide.value = dir * 16.0;
            self.page_slide.target = 0.0;
            self.page_slide.velocity = -dir * 40.0;
        }
    }

    pub fn is_settled(&self) -> bool {
        self.sidebar_pill_y.is_settled()
            && self.page_slide.is_settled()
            && self.switches.values().all(Spring::is_settled)
    }

    pub fn step(&mut self, s: &Settings, dt: f32) -> bool {
        let was = self.is_settled();
        let idx = SettingsPage::ALL.iter().position(|&p| p == self.page).unwrap_or(0) as f32;
        self.sidebar_pill_y.set_target(62.0 + idx * 38.0);
        self.sidebar_pill_y.step(dt);
        self.page_slide.step(dt);

        self.set_sw_target("sync", s.sync_rustyfiles_glass);
        self.set_sw_target("dark", s.dark_mode);
        self.set_sw_target("bg_col", s.active_bg_enabled());
        self.set_sw_target("big_col", s.active_big_text_enabled());
        self.set_sw_target("small_col", s.active_small_text_enabled());
        self.set_sw_target("rim", s.silhouette_enabled);
        self.set_sw_target("glow", s.font_glow);
        self.set_sw_target("startup", s.start_with_windows);
        self.set_sw_target("autohide", s.auto_hide);
        self.set_sw_target("fullscreen", s.tuck_in_fullscreen);
        self.set_sw_target("reshape", s.allow_drag_reshape);
        for tab in WidgetTab::ALL {
            self.set_sw_target(&format!("w:{}", tab.key()), s.is_widget_enabled(tab.key()));
        }
        for p in &s.plugins {
            self.set_sw_target(&format!("p:{}", p.id), p.enabled);
        }

        for sw in self.switches.values_mut() {
            sw.step(dt);
        }
        let now = self.is_settled();
        !was || !now
    }

    fn set_sw_target(&mut self, key: &str, on: bool) {
        let target = if on { 1.0 } else { 0.0 };
        if let Some(sp) = self.switches.get_mut(key) {
            sp.set_target(target);
        } else {
            self.switches
                .insert(key.to_string(), Spring::new(target, 480.0, 28.0));
        }
    }

    fn sw_val(&self, key: &str, fallback: bool) -> f32 {
        self.switches
            .get(key)
            .map(|s| s.value.clamp(0.0, 1.0))
            .unwrap_or(if fallback { 1.0 } else { 0.0 })
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<SettingsHit> {
        for h in self.hits.iter().rev() {
            if x >= h.x && x <= h.x + h.w && y >= h.y && y <= h.y + h.h {
                return Some(h.clone());
            }
        }
        None
    }

    pub fn draw(&mut self, c: &mut Canvas<'_>, s: &Settings, island_hidden: bool) {
        self.hits.clear();
        let pal = Palette::from_settings(s);
        let w = SETTINGS_W;
        let h = SETTINGS_H;
        let sb_w = 148.0;

        c.push_clip_round_rect(0.0, 0.0, w, h, 18.0);

        // FigCraft translucent shell + sidebar so HyperGlass breathes through cleanly
        draw_settings_shell(c, w, h, &pal, 1.0);
        draw_settings_sidebar(c, sb_w, h, &pal, 1.0);

        // Subtle cursor sheen inside settings surface
        let (cx_pos, cy_pos) = self.cursor;
        if cx_pos >= 0.0 && cx_pos <= w && cy_pos >= 0.0 && cy_pos <= h {
            c.fill_radial_glow(cx_pos, cy_pos, 110.0, pal.accent.with_alpha(0.06));
        }

        // Sidebar title + gliding selection pill
        c.draw_text_font(
            &pal.display_font,
            "ISLEit",
            18.0,
            18.0,
            sb_w - 28.0,
            26.0,
            16.5,
            FontWeight::Bold,
            pal.big_text,
            TextAlign::Left,
        );

        let pill_y = self.sidebar_pill_y.value;
        draw_sidebar_pill(c, 12.0, pill_y, sb_w - 24.0, 32.0, &pal, 1.0);

        for (i, page) in SettingsPage::ALL.iter().enumerate() {
            let py = 62.0 + i as f32 * 38.0;
            let active = *page == self.page;
            let hov = self.is_hov(12.0, py, sb_w - 24.0, 32.0);
            if !active && hov {
                draw_row_hover(c, 12.0, py, sb_w - 24.0, 32.0, &pal, 0.85);
            }
            let fg = if active { pal.big_text } else { pal.small_text };
            let ic_col = if active { pal.accent } else { pal.small_text };
            match page {
                SettingsPage::Style => icons::draw(c, icons::SLIDERS, 22.0, py + 9.0, 14.0, ic_col),
                SettingsPage::Colors => icons::draw(c, icons::SPARKLES, 22.0, py + 9.0, 14.0, ic_col),
                SettingsPage::Widgets => icons::draw(c, icons::LAYERS, 22.0, py + 9.0, 14.0, ic_col),
                SettingsPage::Behavior => icons::draw(c, icons::ACTIVITY, 22.0, py + 9.0, 14.0, ic_col),
                SettingsPage::About => c.draw_svg_icon("svg/info", INFO_SVG, 22.0, py + 9.0, 14.0, 1.15, ic_col),
            }
            c.draw_text_font(
                &pal.ui_font,
                page.label(),
                42.0,
                py,
                sb_w - 58.0,
                32.0,
                12.5,
                if active { FontWeight::SemiBold } else { FontWeight::Medium },
                fg,
                TextAlign::Left,
            );
            self.hits.push(SettingsHit {
                x: 12.0,
                y: py,
                w: sb_w - 24.0,
                h: 32.0,
                action: SettingsAction::SelectPage(*page),
            });
        }

        // Sidebar footer: Hide/Show Island + Quit
        let hide_lbl = if island_hidden { "Show" } else { "Hide" };
        self.draw_pill(c, 14.0, h - 76.0, sb_w - 28.0, 28.0, hide_lbl, island_hidden, &pal, SettingsAction::ToggleHideIsland);
        let q_hov = self.is_hov(14.0, h - 42.0, sb_w - 28.0, 28.0);
        let q_st = if q_hov { PillStyle::DangerHover } else { PillStyle::Glass };
        draw_glass_pill_btn(c, 14.0, h - 42.0, sb_w - 28.0, 28.0, "Quit", q_st, q_hov, &pal, 1.0);
        self.hits.push(SettingsHit {
            x: 14.0,
            y: h - 42.0,
            w: sb_w - 28.0,
            h: 28.0,
            action: SettingsAction::QuitApp,
        });

        // Top close button (FigCraft Lucide X inside circular glass hit target)
        let cx = w - 38.0;
        let cy = 14.0;
        let c_hov = self.is_hov(cx, cy, 24.0, 24.0);
        if c_hov {
            draw_circle_danger_btn(c, cx, cy, 24.0, &pal, 1.0);
        }
        icons::draw(c, icons::X, cx + 5.0, cy + 5.0, 14.0, if c_hov { pal.danger } else { pal.small_text });
        self.hits.push(SettingsHit {
            x: cx,
            y: cy,
            w: 24.0,
            h: 24.0,
            action: SettingsAction::Close,
        });

        // Page header
        let px = sb_w + 26.0;
        let pw = w - sb_w - 52.0;
        c.draw_text_font(
            &pal.display_font,
            self.page.label(),
            px,
            18.0,
            pw - 40.0,
            28.0,
            18.0,
            FontWeight::Bold,
            pal.big_text,
            TextAlign::Left,
        );
        draw_divider(c, px, 52.0, pw, &pal, 1.0);

        let body_y = 66.0 + self.page_slide.value * 0.45;
        let slide_x = px + self.page_slide.value * 0.65;
        let clip_top = 54.0;
        let clip_bot = h - 10.0;
        c.push_clip_rect(sb_w + 1.0, clip_top, w - sb_w - 1.0, clip_bot - clip_top);
        match self.page {
            SettingsPage::Style => self.draw_style(c, s, &pal, slide_x, body_y, pw),
            SettingsPage::Colors => self.draw_colors(c, s, &pal, slide_x, body_y, pw),
            SettingsPage::Widgets => {
                let hit_start = self.hits.len();
                self.draw_widgets(c, s, &pal, slide_x, body_y, pw, clip_bot - body_y);
                let mut idx = hit_start;
                while idx < self.hits.len() {
                    let top = self.hits[idx].y.max(clip_top);
                    let bot = (self.hits[idx].y + self.hits[idx].h).min(clip_bot);
                    if bot - top < 4.0 {
                        self.hits.remove(idx);
                    } else {
                        self.hits[idx].y = top;
                        self.hits[idx].h = bot - top;
                        idx += 1;
                    }
                }
            }
            SettingsPage::Behavior => self.draw_behavior(c, s, &pal, slide_x, body_y, pw),
            SettingsPage::About => self.draw_about(c, &pal, slide_x, body_y, pw),
        }
        c.pop_clip_rect();
        c.pop_clip();
    }

    fn draw_style(&mut self, c: &mut Canvas<'_>, s: &Settings, pal: &Palette, x: f32, y: f32, w: f32) {
        c.draw_text_font(&pal.ui_font, "Shape", x, y, 100.0, 20.0, 12.0, FontWeight::SemiBold, pal.small_text, TextAlign::Left);
        let sy = y + 24.0;
        let gap = 10.0;
        let cw = (w - gap * 3.0) / 4.0;
        for (i, shape) in IslandShape::ALL.iter().enumerate() {
            let bx = x + i as f32 * (cw + gap);
            let active = s.shape == *shape;
            let hov = self.is_hov(bx, sy, cw, 56.0);
            if active {
                draw_glass_card_selected(c, bx, sy, cw, 56.0, pal, 1.0);
            } else {
                draw_glass_card(c, bx, sy, cw, 56.0, pal, if hov { 1.0 } else { 0.86 });
            }
            draw_shape_preview(c, *shape, bx, sy + 7.0, cw, active, pal, 1.0);
            c.draw_text_font(
                &pal.ui_font,
                shape.label(),
                bx,
                sy + 32.0,
                cw,
                20.0,
                11.5,
                if active { FontWeight::SemiBold } else { FontWeight::Medium },
                if active { pal.big_text } else { pal.small_text },
                TextAlign::Center,
            );
            self.hits.push(SettingsHit {
                x: bx,
                y: sy,
                w: cw,
                h: 56.0,
                action: SettingsAction::SetShape(*shape),
            });
        }

        let mut ry = sy + 72.0;
        let op_norm = ((s.opacity - 0.15) / 0.85).clamp(0.0, 1.0);
        self.draw_slider_row(c, x, ry, w, "Opacity", op_norm, &format!("{}%", (s.opacity * 100.0).round() as i32), pal, SettingsSlider::Opacity);
        ry += 38.0;
        self.draw_slider_row(c, x, ry, w, "Frost", s.frost, &format!("{}%", (s.frost * 100.0).round() as i32), pal, SettingsSlider::Frost);
        ry += 38.0;
        self.draw_slider_row(c, x, ry, w, "Tint", s.tint, &format!("{}%", (s.tint * 100.0).round() as i32), pal, SettingsSlider::Tint);
        ry += 38.0;
        self.draw_slider_row(c, x, ry, w, "Refraction", s.refraction, &format!("{}%", (s.refraction * 100.0).round() as i32), pal, SettingsSlider::Refraction);
        ry += 38.0;
        self.draw_slider_row(c, x, ry, w, "Saturation", s.saturation, &format!("{}%", (s.saturation * 100.0).round() as i32), pal, SettingsSlider::Saturation);
        ry += 44.0;

        draw_divider(c, x, ry - 8.0, w, pal, 1.0);
        let half = (w - 16.0) * 0.5;
        self.draw_switch_row(c, x, ry + 4.0, half, "Theme Sync", "sync", s.sync_rustyfiles_glass, pal, SettingsAction::ToggleSync);
        self.draw_switch_row(c, x + half + 16.0, ry + 4.0, half, "Dark Mode", "dark", s.dark_mode, pal, SettingsAction::ToggleDark);

        ry += 42.0;
        c.draw_text_font(&pal.ui_font, "Navigation", x, ry + 4.0, 120.0, 22.0, 12.5, FontWeight::Medium, pal.big_text, TextAlign::Left);
        for (i, nav) in NavStyle::ALL.iter().enumerate() {
            let nx = x + w - 134.0 + i as f32 * 70.0;
            self.draw_pill(c, nx, ry + 2.0, 64.0, 26.0, nav.label(), s.nav_style == *nav, pal, SettingsAction::SetNavStyle(*nav));
        }
    }

    fn draw_colors(&mut self, c: &mut Canvas<'_>, s: &Settings, pal: &Palette, x: f32, y: f32, w: f32) {
        let mut ry = y;
        self.draw_color_row(c, x, ry, w, "Background", "bg_col", s.active_bg_enabled(), s.active_bg_color(), pal, ColorTarget::Background, SettingsAction::ToggleBgColor);
        ry += 48.0;
        self.draw_color_row(c, x, ry, w, "Big Text", "big_col", s.active_big_text_enabled(), s.active_big_text_color(), pal, ColorTarget::BigText, SettingsAction::ToggleBigTextColor);
        ry += 48.0;
        self.draw_color_row(c, x, ry, w, "Small Text", "small_col", s.active_small_text_enabled(), s.active_small_text_color(), pal, ColorTarget::SmallText, SettingsAction::ToggleSmallTextColor);
        ry += 52.0;

        draw_divider(c, x, ry - 6.0, w, pal, 1.0);
        ry += 8.0;
        self.draw_color_row(c, x, ry, w, "Rim Glow", "rim", s.silhouette_enabled, &s.silhouette_color, pal, ColorTarget::RimGlow, SettingsAction::ToggleRimGlow);
        ry += 44.0;
        self.draw_slider_row(c, x, ry, w, "Rim Power", s.silhouette_intensity, &format!("{}%", (s.silhouette_intensity * 100.0).round() as i32), pal, SettingsSlider::RimIntensity);
        ry += 44.0;
        self.draw_color_row(c, x, ry, w, "Text Glow", "glow", s.font_glow, &s.font_glow_color, pal, ColorTarget::TextGlow, SettingsAction::ToggleFontGlow);
        ry += 44.0;
        self.draw_slider_row(c, x, ry, w, "Glow Power", s.font_glow_intensity, &format!("{}%", (s.font_glow_intensity * 100.0).round() as i32), pal, SettingsSlider::TextGlowIntensity);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_widgets(&mut self, c: &mut Canvas<'_>, s: &Settings, pal: &Palette, x: f32, y: f32, w: f32, view_h: f32) {
        let builtin: Vec<WidgetTab> = WidgetTab::ALL
            .iter()
            .copied()
            .filter(|&t| t != WidgetTab::Plugins)
            .collect();
        let builtin_rows = builtin.len().div_ceil(2) as f32;
        let addon_rows = s.plugins.len().max(1) as f32;
        let total_h = 26.0 + builtin_rows * 34.0 + 48.0 + addon_rows * 38.0 + 8.0;
        self.widgets_max_scroll = (total_h - view_h).max(0.0);
        self.widgets_scroll = self.widgets_scroll.clamp(0.0, self.widgets_max_scroll);

        let sy = y - self.widgets_scroll;
        let content_w = if self.widgets_max_scroll > 1.0 { w - 10.0 } else { w };

        c.draw_text_font(&pal.ui_font, "Built-in", x, sy, 120.0, 18.0, 12.0, FontWeight::SemiBold, pal.small_text, TextAlign::Left);
        let col_w = (content_w - 24.0) * 0.5;
        for (i, tab) in builtin.iter().enumerate() {
            let col = i % 2;
            let row = i / 2;
            let tx = x + col as f32 * (col_w + 24.0);
            let ty = sy + 24.0 + row as f32 * 34.0;
            let on = s.is_widget_enabled(tab.key());
            let key = format!("w:{}", tab.key());
            self.draw_switch_row(c, tx, ty, col_w, tab.label(), &key, on, pal, SettingsAction::ToggleWidget(tab.key()));
        }

        let ay = sy + 24.0 + builtin_rows * 34.0 + 8.0;
        draw_divider(c, x, ay, content_w, pal, 1.0);
        c.draw_text_font(&pal.ui_font, "Add-ons", x, ay + 12.0, 140.0, 22.0, 12.0, FontWeight::SemiBold, pal.small_text, TextAlign::Left);
        self.draw_pill(c, x + content_w - 172.0, ay + 10.0, 94.0, 24.0, "Open Folder", false, pal, SettingsAction::OpenPluginsFolder);
        self.draw_pill(c, x + content_w - 72.0, ay + 10.0, 72.0, 24.0, "Reload", false, pal, SettingsAction::ReloadPlugins);

        let list_y = ay + 44.0;
        if s.plugins.is_empty() {
            c.draw_text_font(&pal.ui_font, "None", x, list_y + 10.0, content_w, 22.0, 12.5, FontWeight::Medium, pal.small_text, TextAlign::Center);
        } else {
            for (i, p) in s.plugins.iter().enumerate() {
                let ry = list_y + i as f32 * 38.0;
                let dot = p.accent.as_deref().map(|h| Color::from_hex(h, 1.0)).unwrap_or(if p.enabled { pal.green } else { pal.muted_text });
                draw_status_led(c, x + 8.0, ry + 15.0, 3.8, dot);
                c.draw_text_font(&pal.ui_font, &p.name, x + 22.0, ry + 3.0, content_w - 140.0, 24.0, 12.5, FontWeight::SemiBold, pal.big_text, TextAlign::Left);
                if !p.command.is_empty() {
                    self.draw_pill(c, x + content_w - 114.0, ry + 3.0, 56.0, 24.0, "Open", false, pal, SettingsAction::LaunchPlugin(p.command.clone()));
                }
                self.draw_switch(c, x + content_w - 44.0, ry + 4.0, &format!("p:{}", p.id), p.enabled, pal, SettingsAction::TogglePlugin(p.id.clone()));
            }
        }

        if self.widgets_max_scroll > 1.0 {
            let track_h = view_h - 8.0;
            let thumb_h = (track_h * (view_h / total_h)).clamp(24.0, track_h);
            let thumb_y = y + (self.widgets_scroll / self.widgets_max_scroll) * (track_h - thumb_h);
            draw_scrollbar_thumb(c, x + w - 4.0, thumb_y, 3.0, thumb_h, pal, 0.85);
        }
    }

    fn draw_behavior(&mut self, c: &mut Canvas<'_>, s: &Settings, pal: &Palette, x: f32, y: f32, w: f32) {
        let mut ry = y;
        self.draw_switch_row(c, x, ry, w, "Startup", "startup", s.start_with_windows, pal, SettingsAction::ToggleStartup);
        ry += 38.0;
        self.draw_switch_row(c, x, ry, w, "Auto-hide", "autohide", s.auto_hide, pal, SettingsAction::ToggleAutoHide);
        ry += 38.0;
        self.draw_switch_row(c, x, ry, w, "Fullscreen", "fullscreen", s.tuck_in_fullscreen, pal, SettingsAction::ToggleFullscreen);
        ry += 38.0;
        self.draw_switch_row(c, x, ry, w, "Drag Shape", "reshape", s.allow_drag_reshape, pal, SettingsAction::ToggleDragReshape);
        ry += 38.0;
        self.draw_switch_row(c, x, ry, w, "12-Hour", "clock12h", s.clock_12h, pal, SettingsAction::ToggleClock12h);
        ry += 42.0;
        draw_divider(c, x, ry - 6.0, w, pal, 1.0);
        let delay_norm = ((s.auto_rehide_secs.clamp(1, 15) as f32 - 1.0) / 14.0).clamp(0.0, 1.0);
        if s.auto_hide {
            self.draw_slider_row(c, x, ry + 2.0, w, "Hide Delay", delay_norm, &format!("{}s", s.auto_rehide_secs), pal, SettingsSlider::HideDelay);
        } else {
            let mut dim_pal = pal.clone();
            dim_pal.big_text = dim_pal.big_text.with_alpha(dim_pal.big_text.a * 0.42);
            dim_pal.small_text = dim_pal.small_text.with_alpha(dim_pal.small_text.a * 0.42);
            dim_pal.accent = dim_pal.accent.with_alpha(dim_pal.accent.a * 0.42);
            c.draw_text_font(&dim_pal.ui_font, "Hide Delay", x, ry + 4.0, 96.0, 22.0, 12.5, FontWeight::Medium, dim_pal.small_text, TextAlign::Left);
            draw_glass_slider(c, x + 100.0, ry + 7.0, w - 148.0, delay_norm, 0.0, false, &dim_pal, 0.42);
            c.draw_text_font(&dim_pal.display_font, &format!("{}s", s.auto_rehide_secs), x + w - 44.0, ry + 4.0, 44.0, 22.0, 12.0, FontWeight::SemiBold, dim_pal.big_text, TextAlign::Right);
        }

        ry += 40.0;
        draw_divider(c, x, ry - 4.0, w, pal, 1.0);
        c.draw_text_font(&pal.ui_font, "World Clocks", x, ry + 4.0, 140.0, 18.0, 12.0, FontWeight::SemiBold, pal.small_text, TextAlign::Left);
        let gy = ry + 26.0;
        let gap = 8.0;
        let cw = (w - gap * 3.0) / 4.0;
        for (i, &(label, abbr, offset)) in WORLD_CLOCK_PRESETS.iter().enumerate() {
            let col = i % 4;
            let row = i / 4;
            let bx = x + col as f32 * (cw + gap);
            let by = gy + row as f32 * 28.0;
            let active = s.has_world_clock(label);
            self.draw_pill(c, bx, by, cw, 23.0, label, active, pal, SettingsAction::ToggleWorldClock(label, abbr, offset));
        }
    }

    fn draw_about(&mut self, c: &mut Canvas<'_>, pal: &Palette, x: f32, y: f32, w: f32) {
        let hero_h = 92.0;
        draw_glass_card(c, x, y, w, hero_h, pal, 0.94);

        // Native GPU Dynamic Island vector emblem synced to the live theme
        let ex = x + 22.0;
        let ey = y + 26.0;
        let ew = 76.0;
        let eh = 40.0;
        let housing = if pal.is_dark {
            Color::rgba(0.06, 0.07, 0.08, 0.96)
        } else {
            Color::rgba(0.90, 0.89, 0.86, 0.96)
        };
        c.draw_liquid_glass_box(ex, ey, ew, eh, eh * 0.5, housing, GlassKind::Concave, 0.0, pal.is_dark, 0.58);
        c.draw_liquid_glass_box(ex + 13.0, ey + 14.0, 26.0, 12.0, 6.0, pal.accent, GlassKind::Jewel, 0.65, pal.is_dark, 0.82);
        c.draw_liquid_orb(ex + 50.0, ey + 20.0, 4.0, pal.gold, true, 0.45, pal.is_dark);
        c.draw_liquid_orb(ex + 62.0, ey + 20.0, 2.8, pal.big_text.with_alpha(0.75), false, 0.25, pal.is_dark);

        c.draw_text_font(
            &pal.display_font,
            "ISLEit",
            x + 118.0,
            y + 18.0,
            w - 138.0,
            30.0,
            22.0,
            FontWeight::Bold,
            pal.big_text,
            TextAlign::Left,
        );
        c.draw_text_font(
            &pal.ui_font,
            concat!("v", env!("CARGO_PKG_VERSION")),
            x + 120.0,
            y + 50.0,
            w - 140.0,
            20.0,
            12.0,
            FontWeight::Medium,
            pal.small_text,
            TextAlign::Left,
        );

        let mut ry = y + hero_h + 24.0;
        let rows: [(&str, &str); 4] = [
            ("Version", concat!("v", env!("CARGO_PKG_VERSION"))),
            ("Author", "Joshua Santillan"),
            ("License", "MIT"),
            ("Source", "github.com/jokwa135/isleit"),
        ];
        for (idx, &(label, value)) in rows.iter().enumerate() {
            c.draw_text_font(&pal.ui_font, label, x, ry + 2.0, 110.0, 22.0, 12.5, FontWeight::Medium, pal.small_text, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, value, x + 116.0, ry + 2.0, w - 116.0, 22.0, 12.5, FontWeight::SemiBold, pal.big_text, TextAlign::Right);
            if idx + 1 < rows.len() {
                draw_divider(c, x, ry + 32.0, w, pal, 0.72);
            }
            ry += 40.0;
        }

        draw_divider(c, x, ry + 4.0, w, pal, 1.0);

        let by = ry + 26.0;
        let bh = 40.0;
        let gap = 12.0;
        let bw = (w - gap) * 0.5;
        self.draw_about_btn(c, x, by, bw, bh, "Star on GitHub", AboutGlyph::Star, pal, SettingsAction::OpenUrl(GITHUB_REPO_URL));
        self.draw_about_btn(c, x + bw + gap, by, bw, bh, "Buy Me a Coffee", AboutGlyph::Coffee, pal, SettingsAction::OpenUrl(BUY_ME_A_COFFEE_URL));
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_about_btn(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        glyph: AboutGlyph,
        pal: &Palette,
        action: SettingsAction,
    ) {
        let hov = self.is_hov(x, y, w, h);
        let r = h * 0.5;
        let (fg, ic_col) = if hov {
            c.draw_liquid_glass_box(x, y, w, h, r, pal.accent, GlassKind::Jewel, 1.0, pal.is_dark, 0.76);
            let white = Color::rgba(1.0, 0.99, 0.98, 1.0);
            (white, white)
        } else {
            let tint = if pal.is_dark {
                Color::rgba(0.18, 0.19, 0.21, 1.0)
            } else {
                Color::rgba(0.97, 0.96, 0.94, 1.0)
            };
            c.draw_liquid_glass_box(x, y, w, h, r, tint, GlassKind::Convex, 0.0, pal.is_dark, if pal.is_dark { 0.34 } else { 0.58 });
            let ic = match glyph {
                AboutGlyph::Star => pal.accent,
                AboutGlyph::Coffee => pal.gold,
            };
            (pal.big_text, ic)
        };
        let font_sz = 11.2;
        let label_w = c.measure_text_width(&pal.ui_font, label, font_sz, FontWeight::SemiBold);
        let icon_span = 14.0;
        let gap = 8.0;
        let start_x = x + (w - (icon_span + gap + label_w)).max(12.0) * 0.5;
        let cy = y + h * 0.5;
        match glyph {
            AboutGlyph::Star => draw_star_glyph(c, start_x + 7.0, cy, 5.8, ic_col),
            AboutGlyph::Coffee => draw_coffee_glyph(c, start_x + 7.0, cy + 0.5, ic_col),
        }
        c.draw_text_font(
            &pal.ui_font,
            label,
            start_x + icon_span + gap,
            y,
            (w - (start_x - x) - icon_span - gap - 6.0).max(20.0),
            h,
            font_sz,
            FontWeight::SemiBold,
            fg,
            TextAlign::Left,
        );
        self.hits.push(SettingsHit { x, y, w, h, action });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_color_row(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        sw_key: &str,
        enabled: bool,
        hex: &str,
        pal: &Palette,
        target: ColorTarget,
        toggle_act: SettingsAction,
    ) {
        c.draw_text_font(&pal.ui_font, label, x, y + 4.0, 120.0, 24.0, 12.5, FontWeight::SemiBold, pal.big_text, TextAlign::Left);

        // Clean native OS color picker pill (Liquid Glass card + swatch + #RRGGBB, zero preset candy dots)
        let px = x + w - 174.0;
        let hov = self.is_hov(px, y + 2.0, 114.0, 28.0);
        draw_glass_card(c, px, y + 2.0, 114.0, 28.0, pal, if hov { 1.0 } else { 0.88 });
        let col = Color::from_hex(hex, 1.0);
        draw_color_swatch(c, px + 7.0, y + 7.0, 18.0, col, pal, 1.0);
        c.draw_text_font(&pal.ui_font, hex, px + 31.0, y + 2.0, 77.0, 28.0, 10.0, FontWeight::SemiBold, pal.big_text, TextAlign::Left);
        self.hits.push(SettingsHit {
            x: px,
            y: y + 2.0,
            w: 114.0,
            h: 28.0,
            action: SettingsAction::PickNativeColor(target),
        });

        self.draw_switch(c, x + w - 44.0, y + 5.0, sw_key, enabled, pal, toggle_act);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider_row(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        val: f32,
        val_txt: &str,
        pal: &Palette,
        slider: SettingsSlider,
    ) {
        c.draw_text_font(&pal.ui_font, label, x, y + 2.0, 96.0, 22.0, 12.5, FontWeight::Medium, pal.small_text, TextAlign::Left);
        let sx = x + 100.0;
        let sw = w - 148.0;
        let hov = self.is_hov(sx, y, sw, 26.0);
        draw_glass_slider(c, sx, y + 5.0, sw, val, 0.0, hov, pal, 1.0);
        c.draw_text_font(&pal.display_font, val_txt, x + w - 44.0, y + 2.0, 44.0, 22.0, 12.0, FontWeight::SemiBold, pal.big_text, TextAlign::Right);
        self.hits.push(SettingsHit {
            x: sx + 7.0,
            y,
            w: (sw - 14.0).max(8.0),
            h: 26.0,
            action: SettingsAction::Slider(slider),
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_switch_row(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        sw_key: &str,
        on: bool,
        pal: &Palette,
        action: SettingsAction,
    ) {
        c.draw_text_font(&pal.ui_font, label, x, y + 2.0, w - 54.0, 24.0, 12.5, FontWeight::Medium, pal.big_text, TextAlign::Left);
        self.draw_switch(c, x + w - 44.0, y + 3.0, sw_key, on, pal, action);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_switch(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        sw_key: &str,
        on: bool,
        pal: &Palette,
        action: SettingsAction,
    ) {
        let t = self.sw_val(sw_key, on);
        draw_liquid_switch(c, x, y, t, pal);
        self.hits.push(SettingsHit { x, y, w: 42.0, h: 22.0, action });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pill(
        &mut self,
        c: &mut Canvas<'_>,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        pal: &Palette,
        action: SettingsAction,
    ) {
        let hov = self.is_hov(x, y, w, h);
        let st = if active { PillStyle::Primary } else { PillStyle::Glass };
        draw_glass_pill_btn(c, x, y, w, h, label, st, hov, pal, 1.0);
        self.hits.push(SettingsHit { x, y, w, h, action });
    }

    fn is_hov(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (cx, cy) = self.cursor;
        cx >= x && cx <= x + w && cy >= y && cy <= y + h
    }
}

#[derive(Clone, Copy)]
enum AboutGlyph {
    Star,
    Coffee,
}

fn draw_star_glyph(c: &mut Canvas<'_>, cx: f32, cy: f32, r: f32, col: Color) {
    let ri = r * 0.42;
    let mut pts = Vec::with_capacity(10);
    for i in 0..5 {
        let a_outer = (-90.0_f32 + i as f32 * 72.0).to_radians();
        let a_inner = (-90.0_f32 + i as f32 * 72.0 + 36.0).to_radians();
        pts.push((cx + r * a_outer.cos(), cy + r * a_outer.sin()));
        pts.push((cx + ri * a_inner.cos(), cy + ri * a_inner.sin()));
    }
    for i in 0..10 {
        let p0 = pts[i];
        let p1 = pts[(i + 1) % 10];
        c.fill_polygon(&[(cx, cy), p0, p1], col);
    }
}

fn draw_coffee_glyph(c: &mut Canvas<'_>, cx: f32, cy: f32, col: Color) {
    // Mug body (open top + rounded lower corners)
    c.draw_line(cx - 5.2, cy - 2.6, cx + 2.8, cy - 2.6, 1.35, col);
    c.draw_line(cx - 5.2, cy - 2.6, cx - 5.2, cy + 2.4, 1.35, col);
    c.draw_line(cx + 2.8, cy - 2.6, cx + 2.8, cy + 2.4, 1.35, col);
    c.draw_line(cx - 3.6, cy + 3.8, cx + 1.2, cy + 3.8, 1.35, col);
    c.draw_arc(cx - 3.6, cy + 2.2, 1.6, 90.0, 90.0, 1.35, col);
    c.draw_arc(cx + 1.2, cy + 2.2, 1.6, 0.0, 90.0, 1.35, col);
    // Handle arc
    c.draw_arc(cx + 2.8, cy + 0.3, 2.1, -80.0, 160.0, 1.25, col);
    // Saucer
    c.draw_line(cx - 6.0, cy + 5.7, cx + 3.8, cy + 5.7, 1.35, col);
    // Steam wisps
    c.draw_line(cx - 2.6, cy - 4.3, cx - 2.0, cy - 6.1, 1.15, col);
    c.draw_line(cx + 0.2, cy - 4.3, cx + 0.8, cy - 6.1, 1.15, col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_page_switching_updates_targets() {
        let mut ui = SettingsUi::new();
        ui.select_page(SettingsPage::Colors);
        assert_eq!(ui.page, SettingsPage::Colors);
        assert!((ui.sidebar_pill_y.target - 100.0).abs() < 0.01);
        assert!(!ui.is_settled());

        ui.select_page(SettingsPage::About);
        assert_eq!(ui.page, SettingsPage::About);
        assert_eq!(SettingsPage::from_name("about"), Some(SettingsPage::About));
        assert!((ui.sidebar_pill_y.target - 214.0).abs() < 0.01);
    }
}
