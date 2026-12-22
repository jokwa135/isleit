//! Native theme palette mirroring Rustyfiles' active `theme.toml` (e.g. `rafo-ember`)
//! and honoring user overrides for Background, Big Text, Small Text, and Opacity.

use hi_core::settings::Settings;
use hi_glass::canvas::Color;

#[derive(Clone, Debug)]
pub struct Palette {
    pub is_dark: bool,
    pub surface_wash: Color,
    pub sidebar_wash: Color,
    pub card_fill: Color,
    pub tile_fill: Color,
    pub tile_hover: Color,
    pub border: Color,
    pub hairline: Color,
    #[allow(dead_code)]
    pub track_bg: Color,
    #[allow(dead_code)]
    pub glass_rim: Color,
    pub big_text: Color,
    pub small_text: Color,
    pub muted_text: Color,
    pub accent: Color,
    pub accent_text: Color,
    pub accent_soft: Color,
    pub selection_fill: Color,
    pub selection_border: Color,
    pub tab_active: Color,
    pub gold: Color,
    pub green: Color,
    pub danger: Color,
    pub display_font: String,
    pub ui_font: String,
}

impl Palette {
    pub fn from_settings(s: &Settings) -> Self {
        let mut p = Self::for_mode(s.dark_mode);
        let fam = s.effective_font().to_string();
        p.display_font = fam.clone();
        p.ui_font = fam;
        if let Some(st) = &s.synced_theme {
            if let Some(c) = st.window_bg {
                p.surface_wash = Color::from_rgba_u32(c).with_alpha(if s.dark_mode { 0.42 } else { 0.56 });
            }
            if let Some(c) = st.sidebar_bg {
                p.sidebar_wash = Color::from_rgba_u32(c).with_alpha(if s.dark_mode { 0.30 } else { 0.42 });
            }
            if let Some(c) = st.card_bg {
                p.card_fill = Color::from_rgba_u32(c).with_alpha(if s.dark_mode { 0.62 } else { 0.72 });
            }
            if let Some(c) = st.tile_bg {
                p.tile_fill = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.tile_hover {
                p.tile_hover = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.border {
                p.border = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.divider {
                p.hairline = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.text {
                p.big_text = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.text_secondary {
                p.small_text = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.text_tertiary {
                p.muted_text = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.accent {
                let ac = Color::from_rgba_u32(c);
                p.accent = ac;
                p.accent_soft = ac.with_alpha(0.20);
            }
            if let Some(c) = st.accent_text {
                p.accent_text = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.selection {
                p.selection_fill = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.selection_border {
                let sb = Color::from_rgba_u32(c);
                p.selection_border = sb;
                p.gold = sb;
            }
            if let Some(c) = st.tab_active {
                p.tab_active = Color::from_rgba_u32(c);
            }
            if let Some(c) = st.danger {
                p.danger = Color::from_rgba_u32(c);
            }
        }

        // User explicit per-mode color overrides always win
        if s.active_bg_enabled() {
            let bg = Color::from_rgb_arr(s.active_bg_rgb(), if s.dark_mode { 0.48 } else { 0.58 });
            p.surface_wash = bg;
            p.sidebar_wash = bg.with_alpha(0.34);
        }
        if s.active_big_text_enabled() {
            p.big_text = Color::from_rgb_arr(s.active_big_text_rgb(), 0.96);
        }
        if s.active_small_text_enabled() {
            let sm = Color::from_rgb_arr(s.active_small_text_rgb(), 0.86);
            p.small_text = sm;
            p.muted_text = sm.with_alpha(0.62);
        }

        p
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                is_dark: true,
                surface_wash: Color::from_rgba_u32(0x1A1D1E66),
                sidebar_wash: Color::from_rgba_u32(0x1A1D1E44),
                card_fill: Color::from_rgba_u32(0x25292AA0),
                tile_fill: Color::from_rgba_u32(0xCFBC9912),
                tile_hover: Color::from_rgba_u32(0xCFBC9922),
                border: Color::from_rgba_u32(0xCFBC9928),
                hairline: Color::from_rgba_u32(0xCFBC991C),
                track_bg: Color::from_rgba_u32(0xFFFFFF20),
                glass_rim: Color::from_rgba_u32(0xFFFFFF24),
                big_text: Color::from_rgba_u32(0xCFC2A7F5),
                small_text: Color::from_rgba_u32(0xB0A58ED8),
                muted_text: Color::from_rgba_u32(0x8D8472A8),
                accent: Color::from_rgba_u32(0xD36468FF),
                accent_text: Color::from_rgba_u32(0x1A1D1EFF),
                accent_soft: Color::from_rgba_u32(0xD3646830),
                selection_fill: Color::from_rgba_u32(0xF2D08F4D),
                selection_border: Color::from_rgba_u32(0xF2D08FFF),
                tab_active: Color::from_rgba_u32(0xF2D08F2B),
                gold: Color::from_rgba_u32(0xF2D08FFF),
                green: Color::from_rgba_u32(0x4ADE80FF),
                danger: Color::from_rgba_u32(0xE78A4EFF),
                display_font: "Segoe UI Variable Text".to_string(),
                ui_font: "Segoe UI Variable Text".to_string(),
            }
        } else {
            Self {
                is_dark: false,
                surface_wash: Color::from_rgba_u32(0xF3F3F390),
                sidebar_wash: Color::from_rgba_u32(0xEAEAEA66),
                card_fill: Color::from_rgba_u32(0xFFFFFFB8),
                tile_fill: Color::from_rgba_u32(0x1E2A3210),
                tile_hover: Color::from_rgba_u32(0x1E2A321D),
                border: Color::from_rgba_u32(0x1E2A3229),
                hairline: Color::from_rgba_u32(0x1E2A321E),
                track_bg: Color::from_rgba_u32(0x1E2A3220),
                glass_rim: Color::from_rgba_u32(0x0000001C),
                big_text: Color::from_rgba_u32(0x1E2A32F2),
                small_text: Color::from_rgba_u32(0x45505AD8),
                muted_text: Color::from_rgba_u32(0x5F676BB0),
                accent: Color::from_rgba_u32(0xA9434AFF),
                accent_text: Color::from_rgba_u32(0xFFFFFFFF),
                accent_soft: Color::from_rgba_u32(0xA9434A26),
                selection_fill: Color::from_rgba_u32(0xB477092E),
                selection_border: Color::from_rgba_u32(0xB47709FF),
                tab_active: Color::from_rgba_u32(0xB477092B),
                gold: Color::from_rgba_u32(0xB47709FF),
                green: Color::from_rgba_u32(0x15803DFF),
                danger: Color::from_rgba_u32(0x9A4A12FF),
                display_font: "Segoe UI Variable Text".to_string(),
                ui_font: "Segoe UI Variable Text".to_string(),
            }
        }
    }
}

pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::rgba(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}
