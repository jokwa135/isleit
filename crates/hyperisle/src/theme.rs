//! Live theme palette that automatically mirrors Rustyfiles' active theme (`theme.toml`)
//! and font (`settings.toml`), falling back to neutral Windows 11 Fluent surfaces when
//! Rustyfiles is not installed.

use gpui_kit::{Hsla, rgba};
use hi_core::settings::Settings;

#[derive(Clone, Copy, Debug)]
pub struct GlassPalette {
    pub window_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub content_wash: Hsla,
    pub surface_fallback: Hsla,
    pub lens_fill: Hsla,
    pub lens_hover: Hsla,
    pub lens_border: Hsla,
    pub track_bg: Hsla,
    pub hairline: Hsla,
    pub ink: Hsla,
    pub ink_secondary: Hsla,
    pub ink_muted: Hsla,
    pub accent: Hsla,
    pub accent_text: Hsla,
    pub accent_soft: Hsla,
    pub accent_border: Hsla,
    pub green: Hsla,
    pub amber: Hsla,
    pub red: Hsla,
}

fn with_alpha(mut c: Hsla, a: f32) -> Hsla {
    c.a = a;
    c
}

impl GlassPalette {
    pub fn from_settings(dark: bool, settings: &Settings) -> Self {
        let mut p = Self::for_mode(dark);
        if let Some(st) = &settings.synced_theme {
            if let Some(c) = st.window_bg {
                let h: Hsla = rgba(c).into();
                p.window_bg = h;
                p.surface_fallback = with_alpha(h, 0.92);
                p.content_wash = with_alpha(h, if dark { 0.62 } else { 0.66 });
            }
            if let Some(c) = st.sidebar_bg {
                p.sidebar_bg = rgba(c).into();
            }
            if let Some(c) = st.tile_bg {
                p.lens_fill = rgba(c).into();
            }
            if let Some(c) = st.tile_hover {
                p.lens_hover = rgba(c).into();
            }
            if let Some(c) = st.border {
                p.lens_border = rgba(c).into();
            }
            if let Some(c) = st.divider {
                p.hairline = rgba(c).into();
            }
            if let Some(c) = st.text {
                p.ink = rgba(c).into();
            }
            if let Some(c) = st.text_secondary {
                p.ink_secondary = rgba(c).into();
            }
            if let Some(c) = st.text_tertiary {
                p.ink_muted = rgba(c).into();
            }
            if let Some(c) = st.accent {
                let ac: Hsla = rgba(c).into();
                p.accent = ac;
                p.accent_soft = with_alpha(ac, 0.18);
                p.accent_border = with_alpha(ac, 0.45);
            }
            if let Some(c) = st.accent_text {
                p.accent_text = rgba(c).into();
            }
            if let Some(c) = st.danger {
                p.red = rgba(c).into();
            }
        }
        p
    }

    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                window_bg: rgba(0x1C1C1CFF).into(),
                sidebar_bg: rgba(0x18181840).into(),
                content_wash: rgba(0x18181899).into(),
                surface_fallback: rgba(0x1C1C1CEB).into(),
                lens_fill: rgba(0xFFFFFF0F).into(),
                lens_hover: rgba(0xFFFFFF1A).into(),
                lens_border: rgba(0xFFFFFF1C).into(),
                track_bg: rgba(0xFFFFFF22).into(),
                hairline: rgba(0xFFFFFF16).into(),
                ink: rgba(0xFFFFFFF0).into(),
                ink_secondary: rgba(0xFFFFFFB3).into(),
                ink_muted: rgba(0xFFFFFF75).into(),
                accent: rgba(0xD36468FF).into(),
                accent_text: rgba(0x181818FF).into(),
                accent_soft: rgba(0xD364682E).into(),
                accent_border: rgba(0xD3646866).into(),
                green: rgba(0x4ADE80FF).into(),
                amber: rgba(0xFBBF24FF).into(),
                red: rgba(0xE78A4EFF).into(),
            }
        } else {
            Self {
                window_bg: rgba(0xF3F3F3FF).into(),
                sidebar_bg: rgba(0xEAEAEA40).into(),
                content_wash: rgba(0xF5F5F599).into(),
                surface_fallback: rgba(0xF5F5F5EB).into(),
                lens_fill: rgba(0x0000000A).into(),
                lens_hover: rgba(0x00000014).into(),
                lens_border: rgba(0x00000018).into(),
                track_bg: rgba(0x0000001A).into(),
                hairline: rgba(0x00000014).into(),
                ink: rgba(0x000000E6).into(),
                ink_secondary: rgba(0x0000009E).into(),
                ink_muted: rgba(0x00000073).into(),
                accent: rgba(0xA9434AFF).into(),
                accent_text: rgba(0xFFFFFFFF).into(),
                accent_soft: rgba(0xA9434A22).into(),
                accent_border: rgba(0xA9434A55).into(),
                green: rgba(0x15803DFF).into(),
                amber: rgba(0xB45309FF).into(),
                red: rgba(0xDC2626FF).into(),
            }
        }
    }
}
