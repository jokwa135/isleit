//! Native theme palette mirroring Rustyfiles' active `theme.toml` (e.g. `rafo-ember`)
//! and honoring user overrides for Background, Big Text, Small Text, and Opacity.

use hi_core::settings::{Settings, Theme};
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

/// Largest corner radius of the look, for the island itself and everything in it.
pub fn max_radius(s: &Settings) -> f32 {
    if s.theme == Theme::Retro { 3.0 } else { f32::MAX }
}

fn hsl((h, s, l): (f32, f32, f32)) -> [f32; 3] {
    let k = |n: f32| (n + h * 12.0) % 12.0;
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n| l - a * (k(n) - 3.0).min(9.0 - k(n)).clamp(-1.0, 1.0))
}

fn to_hsl([r, g, b]: [f32; 3]) -> (f32, f32, f32) {
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((hi + lo) * 0.5, hi - lo);
    if d < 1e-4 {
        return (0.0, 0.0, l);
    }
    let h = if hi == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h / 6.0, d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4), l)
}

/// Surface and accent made from the desktop picture's color.
fn from_wallpaper(rgb: [f32; 3], dark: bool) -> ([f32; 3], [f32; 3]) {
    let (h, s, _) = to_hsl(rgb);
    if dark {
        return (hsl((h, (s * 0.7).min(0.42), 0.13)), hsl((h, s.min(0.75), 0.72)));
    }
    let surface = hsl((h, (s * 0.8).min(0.5), 0.93));
    // Yellows and greens look lighter than blues of the same lightness, so the accent darkens until it reads
    let mut l = 0.40;
    while l > 0.15 && contrast(hsl((h, s.min(0.7), l)), surface) < 4.0 {
        l -= 0.02;
    }
    (surface, hsl((h, s.min(0.7), l)))
}

fn luminance(c: [f32; 3]) -> f32 {
    let f = |v: f32| if v <= 0.039_28 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// Contrast ratio of two colors, 1 to 21.
fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

impl Palette {
    /// Unfilled part of bars and sliders.
    pub fn track(&self) -> Color {
        if self.is_dark { Color::rgba(1.0, 1.0, 1.0, 0.19) } else { Color::rgba(0.0, 0.0, 0.0, 0.16) }
    }

    /// Text and icons on the accent color, black or white, whichever reads better.
    pub fn on_accent(&self) -> Color {
        let a = self.accent;
        if 0.299 * a.r + 0.587 * a.g + 0.114 * a.b > 0.45 { Color::rgba(0.0, 0.0, 0.0, 1.0) } else { Color::rgba(1.0, 1.0, 1.0, 1.0) }
    }

    /// Slider markers.
    pub fn knob(&self) -> Color {
        if self.is_dark { Color::rgba(0.98, 0.99, 1.0, 1.0) } else { Color::rgba(0.12, 0.11, 0.10, 1.0) }
    }

    /// Border of the look as `[r, g, b, width]`.
    pub fn border(s: &Settings) -> Option<[f32; 4]> {
        let accent = |w: f32| {
            let a = Self::from_settings(s).accent;
            Some([a.r, a.g, a.b, w])
        };
        match s.theme {
            Theme::Outline => accent(1.4),
            Theme::Paper => Some([0.74, 0.71, 0.63, 1.0]),
            Theme::Retro => Some([0.62, 0.61, 0.56, 1.0]),
            _ => None,
        }
    }

    /// Opaque window color of the solid look, or `None` when the glass theme is on.
    pub fn solid_surface(s: &Settings) -> Option<[f32; 3]> {
        if s.theme == Theme::Glass {
            None
        } else if s.theme == Theme::Paper {
            Some([1.0, 0.988, 0.949])
        } else if s.theme == Theme::Retro {
            Some([0.086, 0.094, 0.098])
        } else if let (Theme::Wallpaper, Some(rgb)) = (s.theme, s.wallpaper) {
            Some(from_wallpaper(rgb, s.dark_mode).0)
        } else if s.active_bg_enabled() {
            Some(s.active_bg_rgb())
        } else if s.dark_mode {
            Some([0.0; 3])
        } else {
            Some([0.965, 0.965, 0.973])
        }
    }

    /// Neutral text and status colors for the solid look; the accent is kept.
    fn neutral(&mut self) {
        let ink = if self.is_dark { Color::rgba(1.0, 1.0, 1.0, 1.0) } else { Color::rgba(0.07, 0.07, 0.08, 1.0) };
        self.big_text = ink.with_alpha(0.96);
        self.small_text = ink.with_alpha(0.66);
        self.muted_text = ink.with_alpha(0.52);
        self.hairline = ink.with_alpha(0.10);
        if self.is_dark {
            self.gold = Color::from_rgba_u32(0xFF9F0AFF);
            self.green = Color::from_rgba_u32(0x30D158FF);
            self.danger = Color::from_rgba_u32(0xFF453AFF);
        }
    }

    pub fn from_settings(s: &Settings) -> Self {
        let mut p = Self::for_mode(s.is_dark());
        let fam = s.effective_font().to_string();
        p.display_font = fam.clone();
        p.ui_font = fam;
        if let Some(st) = s.synced_theme.as_ref().filter(|_| s.takes_colors()) {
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

        if s.theme != Theme::Glass {
            p.neutral();
        }
        match s.theme {
            Theme::Wallpaper => {
                if let Some(rgb) = s.wallpaper {
                    let accent = Color::from_rgb_arr(from_wallpaper(rgb, s.dark_mode).1, 1.0);
                    p.accent = accent;
                    p.accent_soft = accent.with_alpha(0.2);
                }
            }
            Theme::Paper => {
                p.accent = Color::from_rgba_u32(0xB03442FF);
                p.accent_soft = p.accent.with_alpha(0.16);
                p.gold = Color::from_rgba_u32(0x9A6700FF);
                p.green = Color::from_rgba_u32(0x1A7F37FF);
            }
            Theme::Retro => {
                let paper = Color::from_rgba_u32(0xE9E4D0FF);
                p.big_text = paper;
                p.small_text = paper.with_alpha(0.70);
                p.muted_text = paper.with_alpha(0.50);
                p.accent = Color::from_rgba_u32(0xE0606AFF);
                p.display_font = "Consolas".into();
                p.ui_font = "Consolas".into();
            }
            _ => {}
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


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_and_accent_stay_readable_in_every_look() {
        let wallpapers = [[0.9, 0.9, 0.2], [0.1, 0.2, 0.8], [0.5, 0.5, 0.5], [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.1, 0.6, 0.3]];
        for theme in Theme::ALL.into_iter().filter(|t| *t != Theme::Glass) {
            for dark_mode in [true, false] {
                for wallpaper in wallpapers {
                    let s = Settings { theme, dark_mode, wallpaper: Some(wallpaper), ..Settings::default() };
                    let bg = Palette::solid_surface(&s).unwrap();
                    let p = Palette::from_settings(&s);
                    let over = |c: Color| [c.r, c.g, c.b].map(|v| v * c.a).iter().zip(bg).map(|(v, b)| v + b * (1.0 - c.a)).collect::<Vec<_>>();
                    for (name, c, least) in [("text", p.big_text, 7.0), ("small text", p.small_text, 4.5), ("accent", p.accent, 3.0)] {
                        let o = over(c);
                        let got = contrast([o[0], o[1], o[2]], bg);
                        assert!(got >= least, "{theme:?} dark={dark_mode} {wallpaper:?}: {name} {got:.1}");
                    }
                }
            }
        }
    }
}
