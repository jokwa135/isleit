//! Adaptive HyperGlass liquid palette matching Rustyfiles' aesthetic.

use gpui_kit::{Hsla, hsla, rgba};

#[derive(Clone, Copy, Debug)]
pub struct GlassPalette {
    pub surface_fallback: Hsla,
    pub surface_wash: Hsla,
    pub card_bg: Hsla,
    pub card_hover: Hsla,
    pub pill_bg: Hsla,
    pub pill_active: Hsla,
    pub border_hairline: Hsla,
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub green: Hsla,
    pub amber: Hsla,
    pub red: Hsla,
}

impl GlassPalette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                surface_fallback: rgba(0x111419EE).into(),
                surface_wash: rgba(0x0E111748).into(),
                card_bg: rgba(0xFFFFFF12).into(),
                card_hover: rgba(0xFFFFFF1E).into(),
                pill_bg: rgba(0xFFFFFF16).into(),
                pill_active: rgba(0xFFFFFF2E).into(),
                border_hairline: rgba(0xFFFFFF24).into(),
                text_primary: rgba(0xF5F7FAFF).into(),
                text_secondary: rgba(0xC2CBD6E0).into(),
                text_muted: rgba(0x8E9AA8C0).into(),
                accent: hsla(0.58, 0.90, 0.64, 1.0),
                accent_soft: hsla(0.58, 0.90, 0.64, 0.22),
                green: hsla(0.39, 0.78, 0.54, 1.0),
                amber: hsla(0.10, 0.92, 0.58, 1.0),
                red: hsla(0.98, 0.84, 0.60, 1.0),
            }
        } else {
            Self {
                surface_fallback: rgba(0xF4F6FAEE).into(),
                surface_wash: rgba(0xFFFFFF55).into(),
                card_bg: rgba(0x0000000C).into(),
                card_hover: rgba(0x00000016).into(),
                pill_bg: rgba(0x0000000F).into(),
                pill_active: rgba(0x00000022).into(),
                border_hairline: rgba(0x0000001C).into(),
                text_primary: rgba(0x11151CFF).into(),
                text_secondary: rgba(0x3B4554E0).into(),
                text_muted: rgba(0x647082C0).into(),
                accent: hsla(0.59, 0.85, 0.46, 1.0),
                accent_soft: hsla(0.59, 0.85, 0.46, 0.16),
                green: hsla(0.39, 0.75, 0.38, 1.0),
                amber: hsla(0.09, 0.88, 0.45, 1.0),
                red: hsla(0.98, 0.80, 0.48, 1.0),
            }
        }
    }
}
