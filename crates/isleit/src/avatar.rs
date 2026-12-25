//! The agent's portrait, as Tandem shows it: a layered picture that breathes, blinks, looks around and moves its
//! mouth while it talks, or a short scene of what the agent is doing. The numbers follow Tandem's `portraits.js`.

use hi_glass::canvas::{Canvas, Color};

/// What an agent is doing, shown as a looping scene instead of its portrait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Working,
    Thinking,
    Searching,
    Offline,
}

/// Who is on the island and what they are doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    /// Index in `tandem::AGENTS`.
    pub agent: usize,
    pub scene: Option<Scene>,
    pub speaking: bool,
    /// Waits for a yes or no, so it keeps looking at the pointer.
    pub waiting: bool,
}

type Art = (&'static str, &'static [u8]);

struct Pictures {
    back: Art,
    body: Art,
    head: Art,
    blink: Art,
    talk: Art,
    hair: Art,
    headphones: Art,
    glasses: Art,
    /// In the order of `Scene`.
    scenes: [Art; 4],
}

macro_rules! art {
    ($id:literal, $file:literal) => {
        (concat!($id, $file), include_bytes!(concat!("../assets/avatars/", $id, $file)).as_slice())
    };
}
macro_rules! pictures {
    ($id:literal) => {
        Pictures {
            back: art!($id, "/back.png"),
            body: art!($id, "/body.png"),
            head: art!($id, "/head.png"),
            blink: art!($id, "/blink.png"),
            talk: art!($id, "/talk.png"),
            hair: art!($id, "/hair.png"),
            headphones: art!($id, "/headphones.png"),
            glasses: art!($id, "/glasses.png"),
            scenes: [
                art!($id, "/working.jpg"),
                art!($id, "/thinking.jpg"),
                art!($id, "/searching.jpg"),
                art!($id, "/offline.jpg"),
            ],
        }
    };
}

/// In the order of `tandem::AGENTS`.
static AGENTS: [Pictures; 4] = [pictures!("claude"), pictures!("codex"), pictures!("hermes"), pictures!("antigravity")];

/// Each agent's color in Tandem.
const TINTS: [[f32; 3]; 4] = [[1.0, 0.6, 0.447], [0.443, 0.839, 1.0], [1.0, 0.835, 0.478], [0.58, 0.729, 1.0]];

/// Diameter at normal size, in px.
pub const SIZE: f32 = 28.0;
/// A scene is a sheet of 8 by 7 pictures, the last one a repeat.
const SHEET_W: usize = 8;
const SHEET_H: usize = 7;
const FRAMES: usize = 55;
const SCENE_FPS: f32 = 12.0;
const FADE_SECS: f32 = 0.25;
/// Loudness from which the mouth is open.
const MOUTH: f32 = 0.15;

fn damp(from: f32, to: f32, speed: f32, dt: f32) -> f32 {
    to + (from - to) * (-speed * dt).exp()
}

pub struct Avatar {
    shown: Shown,
    /// What it shows until the change has faded in, and how much of it is left.
    before: Option<(Shown, f32)>,
    time: f32,
    scene_time: f32,
    next_blink: f32,
    next_glance: f32,
    seed: u32,
    yaw: f32,
    pitch: f32,
    turn: f32,
    tilt: f32,
    level: f32,
    /// Time since it was last drawn, and what that drawing showed.
    since: f32,
    drawn: (u8, usize),
}

impl Default for Avatar {
    fn default() -> Self {
        Self {
            shown: Shown::default(),
            before: None,
            time: 0.0,
            scene_time: 0.0,
            next_blink: 2.0,
            next_glance: 1.5,
            seed: 7,
            yaw: 0.0,
            pitch: 0.0,
            turn: 0.0,
            tilt: 0.0,
            level: 0.0,
            since: 0.0,
            drawn: (0, 0),
        }
    }
}

impl Avatar {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 16) as f32 / 65_536.0
    }

    /// 0 is the plain face, 1 a blink, 2 an open mouth.
    fn face(&self) -> u8 {
        if self.level > MOUTH { 2 } else { u8::from(self.time >= self.next_blink) }
    }

    fn frame(&self) -> usize {
        (self.scene_time * SCENE_FPS) as usize % FRAMES
    }

    /// `toward` points from the portrait to the pointer, `loud` is 0 to 1, `fps` is how often its small idle
    /// motion is worth drawing, and `still` turns motion off. Returns true when it has to be drawn again.
    pub fn step(&mut self, dt: f32, shown: Shown, loud: f32, toward: Option<(f32, f32)>, fps: f32, still: bool) -> bool {
        let changed = (shown.agent, shown.scene) != (self.shown.agent, self.shown.scene);
        if changed {
            self.before = (!still).then_some((self.shown, 1.0));
            self.scene_time = 0.0;
        }
        self.shown = shown;
        if still {
            self.level = 0.0;
            return changed;
        }
        if let Some((_, left)) = &mut self.before {
            *left -= dt / FADE_SECS;
            if *left <= 0.0 {
                self.before = None;
            }
        }
        self.time += dt;
        self.scene_time += dt;
        self.since += dt;
        let t = self.time;
        if t > self.next_blink + 0.12 {
            self.next_blink = t + 2.2 + self.random() * 3.0;
        }
        if t >= self.next_glance {
            self.next_glance = t + 2.5 + self.random() * 3.0;
            (self.yaw, self.pitch) = match toward {
                Some((x, y)) => ((x / 120.0).tanh() * 0.12, (y / 100.0).tanh() * 0.07),
                None => (t.sin() * 0.08, 0.05),
            };
        }
        let volume = if shown.speaking { (loud * 4.0).min(1.0) } else { 0.0 };
        self.level = damp(self.level, volume, if volume > 0.0 { 29.0 } else { 17.0 }, dt);
        let look = self.next_glance - t > 2.0 || shown.waiting;
        let (yaw, pitch) = if look { (self.yaw, self.pitch) } else { (0.0, 0.0) };
        self.turn = damp(self.turn, (t * 1.14).sin() * 0.073 + yaw, 5.0, dt);
        self.tilt = damp(self.tilt, pitch + self.level * 0.077, 7.0, dt);

        let now = if shown.scene.is_some() { (3, self.frame()) } else { (self.face(), 0) };
        let moves = shown.scene.is_none() && self.since >= 1.0 / fps;
        let draw = changed || moves || now != self.drawn || self.is_busy();
        if draw {
            self.since = 0.0;
            self.drawn = now;
        }
        draw
    }

    /// Whether it has to be drawn every frame.
    pub fn is_busy(&self) -> bool {
        self.before.is_some() || self.level > 0.02 || (self.shown.speaking && self.shown.scene.is_none())
    }

    /// Draws the portrait around `(cx, cy)`, `k` times its normal size.
    pub fn draw(&self, c: &mut Canvas<'_>, cx: f32, cy: f32, k: f32, alpha: f32) {
        let r = SIZE * 0.5 * k;
        if alpha < 0.01 || r < 1.0 {
            return;
        }
        c.push_clip_round_rect(cx - r, cy - r, r * 2.0, r * 2.0, r);
        self.draw_one(c, &self.shown, cx, cy, r, alpha);
        if let Some((before, left)) = &self.before {
            self.draw_one(c, before, cx, cy, r, alpha * left);
        }
        c.pop_clip();
        // Tandem rings whoever talks; the ring swells with the voice
        if self.shown.speaking && self.shown.scene.is_none() {
            let [red, green, blue] = TINTS[self.shown.agent % TINTS.len()];
            let w = 1.2 + 1.4 * self.level;
            c.draw_arc(cx, cy, r + w * 0.5 - 0.6, 0.0, 359.8, w, Color::rgba(red, green, blue, alpha * (0.45 + 0.55 * self.level)));
        }
    }

    fn draw_one(&self, c: &mut Canvas<'_>, shown: &Shown, cx: f32, cy: f32, r: f32, alpha: f32) {
        let p = &AGENTS[shown.agent % AGENTS.len()];
        let flat = |x: f32, y: f32| (cx + x * r, cy - y * r);
        if let Some(scene) = shown.scene {
            let (id, bytes) = p.scenes[scene as usize];
            let (w, h, i) = (SHEET_W as f32, SHEET_H as f32, self.frame());
            let (u, v) = ((i % SHEET_W) as f32 / w, (i / SHEET_W) as f32 / h);
            // Half a pixel in, so a neighboring picture never shows at the edge
            let (du, dv) = (0.5 / 96.0 / w, 0.5 / 96.0 / h);
            c.draw_picture(id, bytes, [u + du, v + dv, u + 1.0 / w - du, v + 1.0 / h - dv], 1, alpha, flat);
            return;
        }
        const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
        c.draw_picture(p.back.0, p.back.1, WHOLE, 1, alpha, flat);
        let breath = (self.time * 1.8).sin();
        // Layers stand at different depths before a camera 4 away, sized so that at rest they line up
        let see = |x: f32, y: f32, z: f32| flat(x * 4.0 / (4.0 - z), y * 4.0 / (4.0 - z));
        let body = |x: f32, y: f32| {
            let z = -0.24;
            let s = (4.0 - z) / 4.0;
            see(x * s, y * s + breath * 0.009, z)
        };
        c.draw_picture(p.body.0, p.body.1, WHOLE, 1, alpha, body);
        let (sx, cosx) = self.tilt.sin_cos();
        let (sy, cosy) = self.turn.sin_cos();
        let (sz, cosz) = (0.025 * (self.time * 0.94).sin()).sin_cos();
        let (mx, my) = (self.turn * 0.17, 0.017 * breath - 0.028 * self.level);
        let face = [p.head, p.blink, p.talk][self.face() as usize];
        for (art, z) in [(face, 0.0), (p.hair, 0.12), (p.headphones, 0.20), (p.glasses, 0.27)] {
            let s = (4.0 - z) / 4.0;
            c.draw_picture(art.0, art.1, WHOLE, 4, alpha, |x, y| {
                let (x, y) = (x * s * cosz - y * s * sz, x * s * sz + y * s * cosz);
                let (x, z) = (x * cosy + z * sy, z * cosy - x * sy);
                let (y, z) = (y * cosx - z * sx, y * sx + z * cosx);
                see(x + mx, y + my, z)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    #[test]
    fn the_mouth_moves_only_with_its_own_voice() {
        let mut a = Avatar::default();
        let mut open = |speaking, loud| {
            (0..90).filter(|_| { a.step(DT, Shown { speaking, ..Shown::default() }, loud, None, 10.0, false); a.face() == 2 }).count()
        };
        assert_eq!(open(false, 1.0), 0);
        assert!(open(true, 0.3) > 80);
        // Pauses between words close it
        assert!(open(true, 0.0) < 10);
    }

    #[test]
    fn it_rests_when_motion_is_off_and_draws_little_while_idle() {
        let mut a = Avatar::default();
        let mut drawn = |still| (0..600).filter(|_| a.step(DT, Shown::default(), 0.0, None, 10.0, still)).count();
        assert_eq!(drawn(true), 0);
        let n = drawn(false);
        assert!((150..260).contains(&n), "{n} drawings in 20 s");
    }

    #[test]
    fn every_picture_opens_and_scenes_are_whole_sheets() {
        for p in &AGENTS {
            for (id, bytes) in [p.back, p.body, p.head, p.blink, p.talk, p.hair, p.headphones, p.glasses] {
                assert_eq!(hi_glass::canvas::picture_size(bytes), Some((160, 160)), "{id}");
            }
            for (id, bytes) in p.scenes {
                assert_eq!(hi_glass::canvas::picture_size(bytes), Some((96 * SHEET_W as u32, 96 * SHEET_H as u32)), "{id}");
            }
        }
    }
}
