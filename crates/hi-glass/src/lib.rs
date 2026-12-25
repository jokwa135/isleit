//! `hi-glass`: HyperGlass optical liquid-glass backdrop engine & frameless island windowing.
//!
//! Renders a real-time refracted, frosted, specular-rimmed liquid glass surface behind
//! a transparent Win32 window using Direct3D 11 + DirectComposition + DXGI capture.

pub mod canvas;
pub mod gpu;
pub mod island_win;

/// Outer drop shadow parameters in CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub opacity: f32,
    pub offset_y_css: f32,
    pub spread_css: f32,
}

impl Shadow {
    pub const SOFT: Self = Self {
        opacity: 0.34,
        offset_y_css: 8.0,
        spread_css: 18.0,
    };
}

/// Visual optics parameters (0.0..=1.0), synced with Rustyfiles' HyperGlass settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookParams {
    pub frost: f32,
    pub tint: f32,
    pub refraction: f32,
    pub saturation: f32,
}

impl Default for LookParams {
    fn default() -> Self {
        Self {
            frost: 0.42,
            tint: 0.32,
            refraction: 0.55,
            saturation: 0.60,
        }
    }
}

/// Per-window geometry and appearance options.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassOptions {
    pub dark: bool,
    pub scale: f32,
    /// Corner radius in CSS px.
    pub radius_css: f32,
    /// Island glass rectangle `[x, y, w, h]` inside the window, in device px.
    pub shape: [f32; 4],
    /// `0.0` = floating (all corners rounded), `1.0` = bonded to the screen edges in `walls`.
    pub notch_factor: f32,
    /// Screen edges it sits on: -1 for left or top, 1 for right or bottom, 0 for none.
    pub walls: (f32, f32),
    /// Overall glass opacity (0.0..=1.0).
    pub opacity: f32,
    /// Optional soft outer drop shadow.
    pub shadow: Option<Shadow>,
    /// Optional luminous colored silhouette rim `[r, g, b, intensity]` (`0.0..=1.0`).
    pub silhouette_glow: Option<[f32; 4]>,
    /// Optional custom glass background tint color `[r, g, b]` (`0.0..=1.0`).
    pub bg_color: Option<[f32; 3]>,
    /// Opaque surface color `[r, g, b]` for the flat look; `None` renders glass.
    pub solid: Option<[f32; 3]>,
    /// Border of the flat look `[r, g, b, width in CSS px]`; `None` draws a faint hairline.
    pub border: Option<[f32; 4]>,
    /// Traveling Border Beam normalized phase (`0.0..1.0`).
    pub beam_phase: f32,
    /// Traveling Border Beam intensity (`0.0..=1.0`).
    pub beam_strength: f32,
}

impl Default for GlassOptions {
    fn default() -> Self {
        Self {
            dark: true,
            scale: 1.0,
            radius_css: 20.0,
            shape: [0.0; 4],
            notch_factor: 1.0,
            walls: (0.0, -1.0),
            opacity: 1.0,
            shadow: Some(Shadow::SOFT),
            silhouette_glow: None,
            bg_color: None,
            solid: None,
            border: None,
            beam_phase: 0.0,
            beam_strength: 0.0,
        }
    }
}
