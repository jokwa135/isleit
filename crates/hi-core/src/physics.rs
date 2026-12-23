//! Critically-damped spring physics for liquid notch/island morphing,
//! hover/click expansion, and pull-to-tuck gestures.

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
        let dt = dt.clamp(0.001, 0.05);
        let force = -self.stiffness * (self.value - self.target);
        let damp = -self.damping * self.velocity;
        let accel = force + damp;
        self.velocity += accel * dt;
        self.value += self.velocity * dt;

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
    pub top_gap: Spring,
    pub corner_radius: Spring,
    pub notch_factor: Spring,
    pub opacity: Spring,
}

impl IslandMotion {
    pub fn new(shape: IslandShape) -> Self {
        let (gap, notch, h, r) = match shape {
            IslandShape::Notch => (0.0, 1.0, 34.0, 16.0),
            IslandShape::Floating => (10.0, 0.0, 34.0, 17.0),
            IslandShape::Minimal => (0.0, 1.0, 26.0, 11.0),
            IslandShape::Dock => (8.0, 0.0, 38.0, 13.0),
        };
        Self {
            width: Spring::new(208.0, 440.0, 26.0),
            height: Spring::new(h, 440.0, 26.0),
            top_gap: Spring::new(gap, 380.0, 25.0),
            corner_radius: Spring::new(r, 360.0, 24.0),
            notch_factor: Spring::new(notch, 340.0, 24.0),
            opacity: Spring::new(1.0, 320.0, 26.0),
        }
    }

    /// Gives the island a subtle velocity kick for tactile live notifications or plugin pulses.
    pub fn kick_pulse(&mut self, dx: f32, dy: f32) {
        self.width.velocity += dx;
        self.height.velocity += dy;
    }

    /// Updates spring targets for the desired pose, shape, and tailored expanded dimensions.
    pub fn set_pose_sized(
        &mut self,
        pose: IslandPose,
        shape: IslandShape,
        compact_width: f32,
        expanded_size: (f32, f32),
    ) {
        match pose {
            IslandPose::Tucked => {
                self.width.set_target(84.0);
                self.height.set_target(4.0);
                self.top_gap.set_target(0.0);
                self.corner_radius.set_target(2.0);
                self.notch_factor.set_target(1.0);
                self.opacity.set_target(0.0);
            }
            IslandPose::Compact => {
                match shape {
                    IslandShape::Notch => {
                        self.width.set_target(compact_width.clamp(184.0, 380.0));
                        self.height.set_target(34.0);
                        self.top_gap.set_target(0.0);
                        self.notch_factor.set_target(1.0);
                        self.corner_radius.set_target(16.0);
                    }
                    IslandShape::Floating => {
                        self.width.set_target(compact_width.clamp(184.0, 380.0));
                        self.height.set_target(34.0);
                        self.top_gap.set_target(8.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(17.0);
                    }
                    IslandShape::Minimal => {
                        self.width.set_target((compact_width + 24.0).clamp(210.0, 396.0));
                        self.height.set_target(26.0);
                        self.top_gap.set_target(0.0);
                        self.notch_factor.set_target(1.0);
                        self.corner_radius.set_target(11.0);
                    }
                    IslandShape::Dock => {
                        self.width.set_target((compact_width + 32.0).clamp(220.0, 396.0));
                        self.height.set_target(38.0);
                        self.top_gap.set_target(8.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(13.0);
                    }
                }
                self.opacity.set_target(1.0);
            }
            IslandPose::Expanded => {
                self.width.set_target(expanded_size.0.clamp(360.0, 456.0));
                self.height.set_target(expanded_size.1.clamp(164.0, 276.0));
                match shape {
                    IslandShape::Notch | IslandShape::Minimal => {
                        self.top_gap.set_target(0.0);
                        self.notch_factor.set_target(1.0);
                        self.corner_radius.set_target(24.0);
                    }
                    IslandShape::Floating => {
                        self.top_gap.set_target(10.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(26.0);
                    }
                    IslandShape::Dock => {
                        self.top_gap.set_target(10.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(18.0);
                    }
                }
                self.opacity.set_target(1.0);
            }
        }
    }

    /// Convenience wrapper using default expanded size.
    pub fn set_pose(&mut self, pose: IslandPose, shape: IslandShape, compact_width: f32) {
        self.set_pose_sized(pose, shape, compact_width, (408.0, 224.0));
    }

    pub fn step(&mut self, dt: f32) {
        self.width.step(dt);
        self.height.step(dt);
        self.top_gap.step(dt);
        self.corner_radius.step(dt);
        self.notch_factor.step(dt);
        self.opacity.step(dt);
    }

    pub fn is_settled(&self) -> bool {
        self.width.is_settled()
            && self.height.is_settled()
            && self.top_gap.is_settled()
            && self.corner_radius.is_settled()
            && self.notch_factor.is_settled()
            && self.opacity.is_settled()
    }
}

/// Evaluates vertical drag gestures (pull-to-tuck, pull-to-reveal, and Notch <-> Floating reshape).
pub fn evaluate_vertical_drag(
    pose: IslandPose,
    shape: IslandShape,
    allow_reshape: bool,
    delta_y: f32,
) -> (IslandPose, IslandShape) {
    match pose {
        IslandPose::Tucked => {
            if delta_y > 18.0 {
                (IslandPose::Compact, shape)
            } else {
                (IslandPose::Tucked, shape)
            }
        }
        IslandPose::Compact => {
            if delta_y < -22.0 {
                if allow_reshape && shape == IslandShape::Floating && delta_y > -48.0 {
                    (IslandPose::Compact, IslandShape::Notch)
                } else {
                    (IslandPose::Tucked, shape)
                }
            } else if delta_y > 26.0 {
                if allow_reshape && shape == IslandShape::Notch && delta_y < 60.0 {
                    (IslandPose::Compact, IslandShape::Floating)
                } else {
                    (IslandPose::Expanded, shape)
                }
            } else {
                (IslandPose::Compact, shape)
            }
        }
        IslandPose::Expanded => {
            if delta_y < -36.0 {
                (IslandPose::Compact, shape)
            } else {
                (IslandPose::Expanded, shape)
            }
        }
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
    fn drag_gestures_morph_notch_and_tuck() {
        // Drag notch down slightly -> detaches to floating
        let (p, sh) = evaluate_vertical_drag(IslandPose::Compact, IslandShape::Notch, true, 36.0);
        assert_eq!(p, IslandPose::Compact);
        assert_eq!(sh, IslandShape::Floating);

        // Push floating up slightly -> snaps back to notch
        let (p, sh) = evaluate_vertical_drag(IslandPose::Compact, IslandShape::Floating, true, -30.0);
        assert_eq!(p, IslandPose::Compact);
        assert_eq!(sh, IslandShape::Notch);

        // Pull notch up into top edge -> tucks away
        let (p, _) = evaluate_vertical_drag(IslandPose::Compact, IslandShape::Notch, true, -35.0);
        assert_eq!(p, IslandPose::Tucked);

        // Pull tucked bump down -> reveals compact
        let (p, _) = evaluate_vertical_drag(IslandPose::Tucked, IslandShape::Notch, true, 25.0);
        assert_eq!(p, IslandPose::Compact);
    }
}
