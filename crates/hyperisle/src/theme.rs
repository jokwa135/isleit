//! Native Windows 11 Fluent monochrome palette matching Rustyfiles.
//! Neutral charcoal/porcelain surfaces, crisp hairlines, and clean white/graphite contrast
//! with zero blue-slate tints or synthetic neon accents.

use gpui_kit::{Hsla, rgba};

pub const FONT_UI: &str = "Segoe UI Variable Text";
pub const FONT_DISPLAY: &str = "Segoe UI Variable Display";

#[derive(Clone, Copy, Debug)]
pub struct GlassPalette {
    pub window_bg: Hsla,
    pub sidebar_bg: Hsla,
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

impl GlassPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                window_bg: rgba(0x1C1C1CFF).into(),
                sidebar_bg: rgba(0x171717FF).into(),
                surface_fallback: rgba(0x1C1C1CEB).into(),
                lens_fill: rgba(0xFFFFFF0D).into(),
                lens_hover: rgba(0xFFFFFF16).into(),
                lens_border: rgba(0xFFFFFF14).into(),
                track_bg: rgba(0xFFFFFF1A).into(),
                hairline: rgba(0xFFFFFF12).into(),
                ink: rgba(0xFFFFFFF0).into(),
                ink_secondary: rgba(0xFFFFFFB3).into(),
                ink_muted: rgba(0xFFFFFF75).into(),
                accent: rgba(0xF5F5F5FF).into(),
                accent_text: rgba(0x141414FF).into(),
                accent_soft: rgba(0xFFFFFF1A).into(),
                accent_border: rgba(0xFFFFFF30).into(),
                green: rgba(0x4ADE80FF).into(),
                amber: rgba(0xFBBF24FF).into(),
                red: rgba(0xF87171FF).into(),
            }
        } else {
            Self {
                window_bg: rgba(0xF3F3F3FF).into(),
                sidebar_bg: rgba(0xECECECFF).into(),
                surface_fallback: rgba(0xF5F5F5EB).into(),
                lens_fill: rgba(0x0000000A).into(),
                lens_hover: rgba(0x00000012).into(),
                lens_border: rgba(0x00000014).into(),
                track_bg: rgba(0x00000016).into(),
                hairline: rgba(0x00000012).into(),
                ink: rgba(0x000000E6).into(),
                ink_secondary: rgba(0x0000009E).into(),
                ink_muted: rgba(0x00000073).into(),
                accent: rgba(0x1A1A1AFF).into(),
                accent_text: rgba(0xFFFFFFFF).into(),
                accent_soft: rgba(0x00000014).into(),
                accent_border: rgba(0x00000028).into(),
                green: rgba(0x15803DFF).into(),
                amber: rgba(0xB45309FF).into(),
                red: rgba(0xDC2626FF).into(),
            }
        }
    }
}
