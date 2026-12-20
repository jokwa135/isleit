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
        let (gap, notch) = match shape {
            IslandShape::Notch => (0.0, 1.0),
            IslandShape::Floating => (10.0, 0.0),
        };
        Self {
            width: Spring::new(240.0, 340.0, 30.0),
            height: Spring::new(36.0, 340.0, 30.0),
            top_gap: Spring::new(gap, 300.0, 28.0),
            corner_radius: Spring::new(18.0, 300.0, 28.0),
            notch_factor: Spring::new(notch, 260.0, 26.0),
            opacity: Spring::new(1.0, 280.0, 28.0),
        }
    }

    /// Updates spring targets for the desired pose, shape, and optional compact width boost.
    pub fn set_pose(&mut self, pose: IslandPose, shape: IslandShape, compact_width: f32) {
        match pose {
            IslandPose::Tucked => {
                self.width.set_target(96.0);
                self.height.set_target(10.0);
                self.top_gap.set_target(0.0);
                self.corner_radius.set_target(6.0);
                self.notch_factor.set_target(1.0);
                self.opacity.set_target(0.85);
            }
            IslandPose::Compact => {
                self.width.set_target(compact_width.clamp(210.0, 420.0));
                self.height.set_target(38.0);
                match shape {
                    IslandShape::Notch => {
                        self.top_gap.set_target(0.0);
                        self.notch_factor.set_target(1.0);
                        self.corner_radius.set_target(18.0);
                    }
                    IslandShape::Floating => {
                        self.top_gap.set_target(10.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(19.0);
                    }
                }
                self.opacity.set_target(1.0);
            }
            IslandPose::Expanded => {
                self.width.set_target(568.0);
                self.height.set_target(304.0);
                match shape {
                    IslandShape::Notch => {
                        self.top_gap.set_target(0.0);
                        self.notch_factor.set_target(1.0);
                        self.corner_radius.set_target(24.0);
                    }
                    IslandShape::Floating => {
                        self.top_gap.set_target(12.0);
                        self.notch_factor.set_target(0.0);
                        self.corner_radius.set_target(24.0);
                    }
                }
                self.opacity.set_target(1.0);
            }
        }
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
