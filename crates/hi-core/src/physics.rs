//! Critically-damped spring physics for liquid notch/island morphing,
//! hover/click expansion and hiding.

use crate::dock::Spot;
use crate::settings::IslandShape;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        // Long frames are split so a stiff spring stays stable after an idle pause
        let steps = (dt / 0.017).ceil().max(1.0);
        let dt = dt / steps;
        for _ in 0..steps as u32 {
            let force = -self.stiffness * (self.value - self.target);
            let damp = -self.damping * self.velocity;
            self.velocity += (force + damp) * dt;
            self.value += self.velocity * dt;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.08 && self.velocity.abs() < 0.08
    }
}

/// Visual layout mode of the island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandPose {
    /// Tucked into a tiny bump along the top screen edge.
    Tucked,
    /// Compact resting pill (clock, now playing, live progress, privacy dots).
    Compact,
    /// Expanded interactive widget surface.
    Expanded,
}

/// Multi-axis spring rig animating every geometric aspect of the island smoothly.
#[derive(Clone, Debug)]
pub struct IslandMotion {
    pub width: Spring,
    pub height: Spring,
    /// Space between the island and the screen edges it sits on.
    pub gap: Spring,
    pub corner_radius: Spring,
    pub notch_factor: Spring,
    pub opacity: Spring,
    /// Thickness of an L's arms in a corner.
    pub arm: Spring,
    /// How far an L has filled out into a panel, 0 to 1.
    pub fill: Spring,
}

/// Lively height spring for opening and closing the island.
const HEIGHT_DAMPING: f32 = 26.0;
/// Height spring without overshoot, for changing sections while it stays open.
const HEIGHT_DAMPING_CALM: f32 = 42.0;

/// Thickness, edge gap, corner radius and whether it is bonded to the edge.
pub fn compact_look(shape: IslandShape) -> (f32, f32, f32, bool) {
    match shape {
        IslandShape::Notch => (34.0, 0.0, 16.0, true),
        IslandShape::Floating => (34.0, 8.0, 17.0, false),
        IslandShape::Minimal => (26.0, 0.0, 11.0, true),
        IslandShape::Dock => (38.0, 8.0, 13.0, false),
    }
}

impl IslandMotion {
    pub fn new(shape: IslandShape) -> Self {
        let (h, gap, r, bonded) = compact_look(shape);
        Self {
            width: Spring::new(208.0, 440.0, 26.0),
            height: Spring::new(h, 440.0, HEIGHT_DAMPING),
            gap: Spring::new(gap, 380.0, 25.0),
            corner_radius: Spring::new(r, 360.0, 24.0),
            notch_factor: Spring::new(f32::from(bonded), 340.0, 24.0),
            opacity: Spring::new(1.0, 320.0, 26.0),
            arm: Spring::new(h, 440.0, 26.0),
            fill: Spring::new(0.0, 300.0, 34.0),
        }
    }

    /// Gives the island a subtle velocity kick for tactile live notifications or plugin pulses.
    pub fn kick_pulse(&mut self, dx: f32, dy: f32) {
        self.width.velocity += dx;
        self.height.velocity += dy;
    }

    /// Resizes without bounce until the island next leaves the expanded pose.
    pub fn calm_height(&mut self) {
        self.height.damping = HEIGHT_DAMPING_CALM;
    }

    /// Updates spring targets for a pose at a spot. `size` is the outer size there; `panel` is true when
    /// the island is a filled panel rather than its bare compact shape.
    pub fn set_pose(&mut self, pose: IslandPose, shape: IslandShape, spot: Spot, size: (f32, f32), panel: bool, strip: bool) {
        if pose != IslandPose::Expanded {
            self.height.damping = HEIGHT_DAMPING;
        }
        let (thick, gap, radius, bonded) = compact_look(shape);
        self.width.set_target(size.0);
        self.height.set_target(size.1);
        self.arm.set_target(thick);
        self.fill.set_target(f32::from(panel));
        self.gap.set_target(gap);
        self.notch_factor.set_target(f32::from(bonded));
        self.opacity.set_target(1.0);
        self.corner_radius.set_target(match (pose, panel, shape) {
            (IslandPose::Tucked, ..) => 2.0,
            (_, true, IslandShape::Floating) => 26.0,
            (_, true, IslandShape::Dock) => 18.0,
            (_, true, _) => 24.0,
            _ if spot.is_side() => radius.max(size.0 * 0.5).min(19.0),
            _ => radius,
        });
        if pose == IslandPose::Tucked {
            let (long, thin) = if strip { (92.0, 5.0) } else { (84.0, 4.0) };
            let (w, h) = if spot.is_corner() { (44.0, 44.0) } else if spot.is_side() { (thin, long) } else { (long, thin) };
            self.width.set_target(w);
            self.height.set_target(h);
            self.arm.set_target(thin);
            self.gap.set_target(0.0);
            self.notch_factor.set_target(1.0);
            self.opacity.set_target(if strip { 1.0 } else { 0.0 });
        }
    }

    fn springs(&self) -> [&Spring; 8] {
        [&self.width, &self.height, &self.gap, &self.corner_radius, &self.notch_factor, &self.opacity, &self.arm, &self.fill]
    }

    pub fn step(&mut self, dt: f32) {
        for s in [
            &mut self.width,
            &mut self.height,
            &mut self.gap,
            &mut self.corner_radius,
            &mut self.notch_factor,
            &mut self.opacity,
            &mut self.arm,
            &mut self.fill,
        ] {
            s.step(dt);
        }
    }

    pub fn is_settled(&self) -> bool {
        self.springs().iter().all(|s| s.is_settled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::new(100.0, 300.0, 28.0);
        s.set_target(400.0);
        for _ in 0..180 {
            s.step(1.0 / 60.0);
        }
        assert!(s.is_settled());
        assert!((s.value - 400.0).abs() < 0.2);
    }

    #[test]
    fn hiding_leaves_a_strip_along_the_edge_it_sits_on() {
        let target = |spot: Spot, strip: bool| {
            let mut m = IslandMotion::new(IslandShape::Floating);
            m.set_pose(IslandPose::Tucked, IslandShape::Floating, spot, (200.0, 34.0), false, strip);
            (m.width.target, m.height.target, m.gap.target, m.opacity.target)
        };
        assert_eq!(target(Spot::Top, true), (92.0, 5.0, 0.0, 1.0));
        assert_eq!(target(Spot::Left, true), (5.0, 92.0, 0.0, 1.0));
        assert_eq!(target(Spot::Bottom, false).3, 0.0);
    }
}
