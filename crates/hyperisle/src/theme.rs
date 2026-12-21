//! Luminous Liquid HyperGlass palette for HyperIsle (distinct from flat dark notches).
//! Uses frosted translucent lenses, crisp specular hairlines, and cool crystal-cyan accents
//! that adapt automatically to bright or dark desktop backdrops.

use gpui_kit::{Hsla, hsla, rgba};

#[derive(Clone, Copy, Debug)]
pub struct GlassPalette {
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
                surface_fallback: rgba(0x0E131CE8).into(),
                lens_fill: rgba(0xFFFFFF12).into(),
                lens_hover: rgba(0xFFFFFF1E).into(),
                lens_border: rgba(0xFFFFFF26).into(),
                track_bg: rgba(0xFFFFFF1A).into(),
                hairline: rgba(0xFFFFFF18).into(),
                ink: rgba(0xF8FAFCFF).into(),
                ink_secondary: rgba(0xCBD5E1D8).into(),
                ink_muted: rgba(0x94A3B89E).into(),
                accent: hsla(0.54, 0.92, 0.68, 1.0),
                accent_soft: hsla(0.54, 0.92, 0.68, 0.18),
                accent_border: hsla(0.54, 0.92, 0.68, 0.42),
                green: hsla(0.41, 0.80, 0.58, 1.0),
                amber: hsla(0.10, 0.94, 0.62, 1.0),
                red: hsla(0.98, 0.84, 0.64, 1.0),
            }
        } else {
            Self {
                surface_fallback: rgba(0xF4F7FCEB).into(),
                lens_fill: rgba(0x0F172A0C).into(),
                lens_hover: rgba(0x0F172A16).into(),
                lens_border: rgba(0x0F172A1C).into(),
                track_bg: rgba(0x0F172A16).into(),
                hairline: rgba(0x0F172A14).into(),
                ink: rgba(0x0F172AF5).into(),
                ink_secondary: rgba(0x334155CC).into(),
                ink_muted: rgba(0x64748B9E).into(),
                accent: hsla(0.56, 0.88, 0.44, 1.0),
                accent_soft: hsla(0.56, 0.88, 0.44, 0.14),
                accent_border: hsla(0.56, 0.88, 0.44, 0.36),
                green: hsla(0.41, 0.74, 0.38, 1.0),
                amber: hsla(0.09, 0.88, 0.44, 1.0),
                red: hsla(0.98, 0.80, 0.48, 1.0),
            }
        }
    }
}
