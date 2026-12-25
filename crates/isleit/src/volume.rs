//! The five looks of the volume bar. All of them move with the real loudness of the sound, and the white
//! marker always shows where the volume is set.

use hi_core::settings::VolumeStyle;
use hi_glass::canvas::{Canvas, Color};

use crate::theme::Palette;

/// Frequency bands of the sound that is playing, low to high.
pub const BANDS: usize = hi_win::spectrum::BANDS;

#[derive(Default)]
pub struct VolumeMotion {
    pub style: VolumeStyle,
    phase: f32,
    loud: f32,
    pub bands: [f32; BANDS],
    ripples: Vec<(f32, f32)>,
    since_ripple: f32,
}

impl VolumeMotion {
    /// `loud` is the current peak, 0 to 1. Returns true while it moves.
    pub fn step(&mut self, dt: f32, loud: f32, bands: &[f32; BANDS]) -> bool {
        let rate = if loud > self.loud { 30.0 } else { 9.0 };
        self.loud += (loud - self.loud) * (dt * rate).min(1.0);
        if self.loud < 0.004 {
            self.loud = 0.0;
        }
        self.phase = (self.phase + dt * (3.0 + 6.0 * self.loud)) % (std::f32::consts::TAU * 16.0);
        let real = bands.iter().any(|b| *b > 0.01);
        for (i, b) in self.bands.iter_mut().enumerate() {
            // Without a spectrum the bars still follow the loudness, each at its own pace
            let guess = self.loud * (0.35 + 0.65 * (self.phase * 1.1 + i as f32 * 1.7).sin().abs());
            let goal = if real { bands[i] } else { guess };
            let rate = if goal > *b { 34.0 } else { 11.0 };
            *b += (goal - *b) * (dt * rate).min(1.0);
        }
        self.since_ripple += dt;
        if self.loud > 0.12 && self.since_ripple > 0.48 - 0.22 * self.loud {
            self.since_ripple = 0.0;
            self.ripples.push((0.0, self.loud));
        }
        for r in &mut self.ripples {
            r.0 += dt * 0.95;
        }
        self.ripples.retain(|r| r.0 < 1.0);
        self.loud > 0.0 || !self.ripples.is_empty()
    }
}

/// Colors of a bar: what is set, what is left, and the marker.
struct Ink {
    on: Color,
    dim: Color,
    rail: Color,
    marker: Color,
}

/// Draws a bar centered on `cy`. `v` is where the volume is set.
#[allow(clippy::too_many_arguments)]
pub fn draw(c: &mut Canvas<'_>, style: VolumeStyle, m: &VolumeMotion, x: f32, cy: f32, w: f32, v: f32, own_loud: Option<f32>, hovered: bool, pal: &Palette, a: f32) {
    let (x, w) = (x + 7.0, (w - 14.0).max(8.0));
    let v = v.clamp(0.0, 1.0);
    let at = x + w * v;
    let loud = own_loud.unwrap_or(m.loud).clamp(0.0, 1.0);
    let ink = Ink {
        on: pal.accent.with_alpha(a),
        dim: pal.accent.with_alpha(0.45 * a),
        rail: pal.track().with_alpha(pal.track().a * a),
        marker: pal.knob().with_alpha(a),
    };
    let grow = if hovered { 1.0 } else { 0.0 };
    let bar = |c: &mut Canvas<'_>, x: f32, w: f32, h: f32, col: Color| {
        if w > 0.5 {
            c.fill_round_rect(x, cy - h * 0.5, w, h, h * 0.5, col);
        }
    };
    let knob = |c: &mut Canvas<'_>| {
        let r = 6.4 + grow + loud * 0.6;
        c.fill_round_rect(at - r, cy - r, r * 2.0, r * 2.0, r, ink.marker);
    };

    match style {
        VolumeStyle::Tube => {
            bar(c, x, w, 6.0, ink.rail);
            bar(c, x, at - x, 6.0, if loud > 0.004 { ink.dim } else { ink.on });
            if loud > 0.004 {
                bar(c, x, ((at - x) * loud).max(6.0).min(at - x), 6.0, ink.on);
            }
            knob(c);
        }
        VolumeStyle::Wave => {
            bar(c, at, x + w - at, 3.0, ink.rail);
            let span = at - x;
            if span > 3.0 {
                let amp = loud * 8.5;
                let steps = (span / 3.0).ceil().max(2.0) as usize;
                let pts: Vec<(f32, f32)> = (0..=steps)
                    .map(|i| {
                        let t = i as f32 / steps as f32;
                        let ends = (t * std::f32::consts::PI).sin().max(0.0).powf(0.45);
                        let px = t * span;
                        let wave = (px * 0.12 - m.phase * 1.5).sin() * 0.72 + (px * 0.21 - m.phase * 2.3).sin() * 0.28;
                        (x + px, cy + wave * amp * ends)
                    })
                    .collect();
                c.draw_polyline(&pts, 2.4, ink.on);
            }
            knob(c);
        }
        VolumeStyle::Bars => {
            let count = (w / 8.0).floor().max(4.0) as usize;
            let step = w / count as f32;
            for i in 0..count {
                let bx = x + i as f32 * step + (step - 4.4) * 0.5;
                if bx + 2.2 < at - 4.0 {
                    let filled = (((at - x) / step).max(1.0)).min(count as f32);
                    let band = ((i as f32 / filled) * BANDS as f32) as usize;
                    let level = if own_loud.is_some() { loud * (0.4 + 0.6 * m.bands[band.min(BANDS - 1)].min(1.0)) } else { m.bands[band.min(BANDS - 1)] };
                    let h = 4.0 + 15.0 * level.clamp(0.0, 1.0);
                    c.fill_round_rect(bx, cy - h * 0.5, 4.4, h, 2.0, ink.on);
                } else {
                    c.fill_round_rect(bx, cy - 2.2, 4.4, 4.4, 2.0, ink.rail);
                }
            }
            knob(c);
        }
        VolumeStyle::Pulse => {
            bar(c, x, w, 3.0, ink.rail);
            // Heartbeats run along the bar toward the marker
            let span = at - x;
            if span > 4.0 {
                const BEAT: [(f32, f32); 7] = [(-13.0, 0.0), (-8.0, 0.18), (-4.5, -0.35), (0.0, 1.0), (4.0, -0.8), (8.0, 0.22), (12.0, 0.0)];
                let gap = 74.0;
                let mut pts = vec![(x, cy)];
                let mut mid = (m.phase * 14.0) % gap - gap * 0.5;
                while mid < span + 14.0 {
                    let ends = (mid / 16.0).min((span - mid) / 16.0).clamp(0.0, 1.0);
                    for (dx, dy) in BEAT {
                        if (0.0..=span).contains(&(mid + dx)) {
                            pts.push((x + mid + dx, cy - dy * 11.0 * loud * ends));
                        }
                    }
                    mid += gap;
                }
                pts.push((at, cy));
                c.draw_polyline(&pts, 2.4, ink.on);
            }
            knob(c);
        }
        VolumeStyle::Ripple => {
            bar(c, x, w, 4.0, ink.rail);
            bar(c, x, at - x, 4.0, ink.on);
            // Arcs leave the marker and fade as they travel back along the bar
            for &(t, amp) in &m.ripples {
                let amp = if own_loud.is_some() { loud } else { amp };
                let reach = t * 46.0;
                if reach > at - x {
                    continue;
                }
                let h = 5.0 + 6.0 * amp * (t * 3.0).min(1.0);
                let pts: Vec<(f32, f32)> = (0..=10)
                    .map(|i| {
                        let u = i as f32 / 5.0 - 1.0;
                        (at - reach * (1.0 - 0.55 * u * u), cy + u * h)
                    })
                    .collect();
                c.draw_polyline(&pts, 1.7, ink.on.with_alpha(ink.on.a * (1.0 - t) * (0.4 + amp)));
            }
            knob(c);
        }
    }
}
