//! Bespoke animated vector components inspired by 21st.dev Dynamic Island,
//! Audio Visualizer, Apple Watch Activity Ring, and reactive Volume icons.
//! Rendered natively via GPUI `canvas()` + `PathBuilder` (zero static placeholders).

use chrono::{Local, Timelike};
use gpui_kit::*;

use crate::theme::GlassPalette;

/// Real animated analog watch icon with rotating hour, minute, and smooth sweeping second hands.
pub fn animated_clock_icon(size_px: f32, p: &GlassPalette) -> AnyElement {
    let now = Local::now();
    let secs = now.second() as f32 + (now.nanosecond() as f32 / 1_000_000_000.0);
    let mins = now.minute() as f32 + secs / 60.0;
    let hrs = (now.hour() % 12) as f32 + mins / 60.0;

    let sec_a = (secs / 60.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let min_a = (mins / 60.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let hr_a = (hrs / 12.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;

    let ring_col = p.lens_border;
    let hand_col = p.ink;
    let sec_col = p.accent;

    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let r = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.44;

            // Outer watch bezel circle (24-segment smooth ring)
            let mut ring = PathBuilder::stroke(px(1.15));
            for i in 0..=24 {
                let a = (i as f32 / 24.0) * std::f32::consts::TAU;
                let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                if i == 0 {
                    ring.move_to(pt);
                } else {
                    ring.line_to(pt);
                }
            }
            if let Ok(path) = ring.build() {
                window.paint_path(path, ring_col);
            }

            // Hour hand
            let mut h = PathBuilder::stroke(px(1.4));
            h.move_to(point(px(cx), px(cy)));
            h.line_to(point(px(cx + r * 0.50 * hr_a.cos()), px(cy + r * 0.50 * hr_a.sin())));
            if let Ok(path) = h.build() {
                window.paint_path(path, hand_col);
            }

            // Minute hand
            let mut m = PathBuilder::stroke(px(1.15));
            m.move_to(point(px(cx), px(cy)));
            m.line_to(point(px(cx + r * 0.74 * min_a.cos()), px(cy + r * 0.74 * min_a.sin())));
            if let Ok(path) = m.build() {
                window.paint_path(path, hand_col);
            }

            // Smooth sweeping second hand (accent color)
            let mut s = PathBuilder::stroke(px(0.9));
            s.move_to(point(px(cx), px(cy)));
            s.line_to(point(px(cx + r * 0.80 * sec_a.cos()), px(cy + r * 0.80 * sec_a.sin())));
            if let Ok(path) = s.build() {
                window.paint_path(path, sec_col);
            }
        },
    )
    .size(px(size_px))
    .flex_shrink_0()
    .into_any_element()
}

/// 21st.dev-style multi-harmonic animated audio spectrum visualizer with smooth resting baseline.
pub fn spectrum_visualizer(phase: f32, playing: bool, bars: usize, height_px: f32, p: &GlassPalette) -> AnyElement {
    div()
        .flex()
        .items_end()
        .gap(px(2.5))
        .h(px(height_px))
        .children((0..bars).map(|i| {
            let fi = i as f32;
            let amp = if playing {
                let w1 = (phase * 1.1 + fi * 0.95).sin() * 0.5 + 0.5;
                let w2 = (phase * 1.85 - fi * 1.35).cos() * 0.5 + 0.5;
                let center_env = 1.0 - ((fi / (bars.max(2) - 1) as f32) - 0.5).abs() * 0.55;
                ((w1 * 0.62 + w2 * 0.38) * center_env).clamp(0.18, 1.0)
            } else {
                0.20 + 0.08 * ((fi * 0.8).sin() * 0.5 + 0.5)
            };
            let col = if i % 2 == 0 { p.accent } else { p.ink };
            div()
                .w(px(2.5))
                .h(px((height_px * amp).max(3.0)))
                .rounded_full()
                .bg(col)
        }))
        .into_any_element()
}

/// 21st.dev / Apple Watch-style circular GPU progress ring with glowing leading tip.
pub fn focus_progress_ring(progress: f32, size_px: f32, p: &GlassPalette) -> AnyElement {
    let frac = progress.clamp(0.0, 1.0);
    let track_col = p.track_bg;
    let arc_col = p.accent;
    let tip_col = p.ink;

    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let cx = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * 0.5;
            let cy = f32::from(bounds.origin.y) + f32::from(bounds.size.height) * 0.5;
            let r = f32::from(bounds.size.width).min(f32::from(bounds.size.height)) * 0.42;

            // Background ring
            let mut bg = PathBuilder::stroke(px(3.0));
            for i in 0..=36 {
                let a = (i as f32 / 36.0) * std::f32::consts::TAU;
                let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                if i == 0 {
                    bg.move_to(pt);
                } else {
                    bg.line_to(pt);
                }
            }
            if let Ok(path) = bg.build() {
                window.paint_path(path, track_col);
            }

            // Active progress arc starting at 12 o'clock
            let steps = ((frac * 36.0).ceil() as usize).max(1);
            if frac > 0.005 {
                let mut fg = PathBuilder::stroke(px(3.2));
                for i in 0..=steps {
                    let t = (i as f32 / steps as f32) * frac;
                    let a = t * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let pt = point(px(cx + r * a.cos()), px(cy + r * a.sin()));
                    if i == 0 {
                        fg.move_to(pt);
                    } else {
                        fg.line_to(pt);
                    }
                }
                if let Ok(path) = fg.build() {
                    window.paint_path(path, arc_col);
                }

                // Bright leading dot
                let end_a = frac * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                let ex = cx + r * end_a.cos();
                let ey = cy + r * end_a.sin();
                let mut dot = PathBuilder::stroke(px(3.8));
                dot.move_to(point(px(ex - 0.5), px(ey)));
                dot.line_to(point(px(ex + 0.5), px(ey)));
                if let Ok(path) = dot.build() {
                    window.paint_path(path, tip_col);
                }
            }
        },
    )
    .size(px(size_px))
    .flex_shrink_0()
    .into_any_element()
}

/// 21st.dev-style reactive vector speaker icon with 0/1/2/3 live sound-wave arcs.
pub fn animated_speaker_icon(vol: f32, muted: bool, phase: f32, size_px: f32, p: &GlassPalette) -> AnyElement {
    let col = if muted { p.red } else { p.ink };
    let wave_col = p.accent;
    let level = if muted { 0.0 } else { vol.clamp(0.0, 1.0) };

    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let s = f32::from(bounds.size.width).min(f32::from(bounds.size.height));

            // Speaker body
            let mut body = PathBuilder::stroke(px(1.35));
            body.move_to(point(px(x0 + s * 0.16), px(y0 + s * 0.38)));
            body.line_to(point(px(x0 + s * 0.32), px(y0 + s * 0.38)));
            body.line_to(point(px(x0 + s * 0.52), px(y0 + s * 0.22)));
            body.line_to(point(px(x0 + s * 0.52), px(y0 + s * 0.78)));
            body.line_to(point(px(x0 + s * 0.32), px(y0 + s * 0.62)));
            body.line_to(point(px(x0 + s * 0.16), px(y0 + s * 0.62)));
            body.line_to(point(px(x0 + s * 0.16), px(y0 + s * 0.38)));
            if let Ok(path) = body.build() {
                window.paint_path(path, col);
            }

            if muted || level <= 0.01 {
                let mut x1 = PathBuilder::stroke(px(1.35));
                x1.move_to(point(px(x0 + s * 0.66), px(y0 + s * 0.36)));
                x1.line_to(point(px(x0 + s * 0.88), px(y0 + s * 0.64)));
                if let Ok(path) = x1.build() {
                    window.paint_path(path, col);
                }
                let mut x2 = PathBuilder::stroke(px(1.35));
                x2.move_to(point(px(x0 + s * 0.88), px(y0 + s * 0.36)));
                x2.line_to(point(px(x0 + s * 0.66), px(y0 + s * 0.64)));
                if let Ok(path) = x2.build() {
                    window.paint_path(path, col);
                }
            } else {
                let waves = if level > 0.66 { 3 } else if level > 0.30 { 2 } else { 1 };
                let cx = x0 + s * 0.50;
                let cy = y0 + s * 0.50;
                for w in 0..waves {
                    let pulse = 1.0 + 0.06 * (phase * 1.4 - w as f32 * 0.8).sin();
                    let rad = s * (0.16 + w as f32 * 0.11) * pulse;
                    let mut arc = PathBuilder::stroke(px(1.2));
                    for step in 0..=8 {
                        let a = -0.68 + (step as f32 / 8.0) * 1.36;
                        let pt = point(px(cx + rad * a.cos()), px(cy + rad * a.sin()));
                        if step == 0 {
                            arc.move_to(pt);
                        } else {
                            arc.line_to(pt);
                        }
                    }
                    if let Ok(path) = arc.build() {
                        window.paint_path(path, wave_col);
                    }
                }
            }
        },
    )
    .size(px(size_px))
    .flex_shrink_0()
    .into_any_element()
}
