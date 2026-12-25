//! Dragging the island between eight fixed spots per screen.
//!
//! While it is held, a nearby spot stretches the island's leading edge toward it and pinches its waist,
//! and the held end resists with a small tremor. On release the island is sucked in, speeds up toward the
//! end, slams into the edge and rebounds. In a corner it bends into an L that hugs both edges.
//!
//! Lengths are CSS pixels in one shared space for every screen; time is in seconds.

use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// Points in an outline.
pub const N: usize = 160;

pub type Outline = [[f32; 2]; N];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spot {
    TopLeft,
    #[default]
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Spot {
    pub const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
    ];

    /// The walls it touches: -1 for left or top, 1 for right or bottom, 0 for none.
    pub fn walls(self) -> (f32, f32) {
        match self {
            Self::TopLeft => (-1.0, -1.0),
            Self::Top => (0.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::Bottom => (0.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }

    pub fn is_corner(self) -> bool {
        let (x, y) = self.walls();
        x != 0.0 && y != 0.0
    }

    /// Left and right, where the island stands upright.
    pub fn is_side(self) -> bool {
        self.walls().1 == 0.0
    }

    pub fn from_name(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().replace(['-', ' '], "_").as_str() {
            "top_left" => Some(Self::TopLeft),
            "top" => Some(Self::Top),
            "top_right" => Some(Self::TopRight),
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "bottom_left" => Some(Self::BottomLeft),
            "bottom" => Some(Self::Bottom),
            "bottom_right" => Some(Self::BottomRight),
            _ => None,
        }
    }

    fn shape(self) -> usize {
        match self {
            Self::Top | Self::Bottom => FLAT,
            Self::Left | Self::Right => UPRIGHT,
            Self::TopLeft => 2,
            Self::TopRight => 3,
            Self::BottomLeft => 4,
            Self::BottomRight => 5,
        }
    }
}

const FLAT: usize = 0;
const UPRIGHT: usize = 1;
const SHAPES: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// Size of the island while it travels and in each kind of spot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dims {
    pub flat: (f32, f32),
    pub upright: (f32, f32),
    /// Length of an L's arms along the top or bottom and along the side.
    pub arms: (f32, f32),
    /// Thickness of an L's arms.
    pub thick: f32,
    /// Space between the island and the edge of the screen.
    pub gap: f32,
    /// Whether the island has a face; the dot takes its place otherwise.
    pub face: bool,
    /// Largest corner radius.
    pub round: f32,
}

impl Dims {
    /// Center of mass of the L, measured from its outer corner.
    fn bend_center(&self) -> (f32, f32) {
        let ((w, h), t) = (self.arms, self.thick);
        let (a, b) = (w * t, t * (h - t));
        ((a * w * 0.5 + b * t * 0.5) / (a + b), (a * t * 0.5 + b * (t + (h - t) * 0.5)) / (a + b))
    }

    /// Where the island's center rests for a spot on a screen.
    pub fn center(&self, spot: Spot, screen: Rect) -> (f32, f32) {
        let (wx, wy) = spot.walls();
        let inset = if spot.is_corner() {
            self.bend_center()
        } else {
            (self.upright.0 * 0.5, self.flat.1 * 0.5)
        };
        let along = |wall: f32, start: f32, len: f32, inset: f32| match wall {
            w if w < 0.0 => start + self.gap + inset,
            w if w > 0.0 => start + len - self.gap - inset,
            _ => start + len * 0.5,
        };
        (along(wx, screen.x, screen.w, inset.0), along(wy, screen.y, screen.h, inset.1))
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn ease(dt: f32, tau: f32) -> f32 {
    1.0 - (-dt / tau).exp()
}

/// Lets `v` pass a limit by at most `allow`, more and more slowly.
fn soft_limit(v: f32, lo: f32, hi: f32, allow: f32) -> f32 {
    if v < lo {
        lo - allow * (1.0 - (-(lo - v) / allow).exp())
    } else if v > hi {
        hi + allow * (1.0 - (-(v - hi) / allow).exp())
    } else {
        v
    }
}

fn hypot(v: (f32, f32)) -> f32 {
    v.0.hypot(v.1)
}

/// Clockwise outline of a right-angled polygon with rounded corners; radius 0 keeps a corner sharp.
pub fn rounded_outline(verts: &[[f32; 2]], radii: &[f32]) -> Outline {
    struct Corner {
        enter: [f32; 2],
        leave: [f32; 2],
        /// Center, radius, start angle and sweep.
        arc: Option<([f32; 2], f32, f32, f32)>,
    }
    enum Piece {
        Line([f32; 2], [f32; 2]),
        Arc([f32; 2], f32, f32, f32),
    }
    let m = verts.len();
    let corners: Vec<Corner> = (0..m)
        .map(|i| {
            let (prev, cur, next) = (verts[(i + m - 1) % m], verts[i], verts[(i + 1) % m]);
            let unit = |a: [f32; 2], b: [f32; 2]| {
                let len = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-4);
                ([(b[0] - a[0]) / len, (b[1] - a[1]) / len], len)
            };
            let (u1, len1) = unit(prev, cur);
            let (u2, len2) = unit(cur, next);
            let r = radii[i].min(len1 * 0.499).min(len2 * 0.499);
            if r < 0.05 {
                return Corner { enter: cur, leave: cur, arc: None };
            }
            let enter = [cur[0] - u1[0] * r, cur[1] - u1[1] * r];
            let leave = [cur[0] + u2[0] * r, cur[1] + u2[1] * r];
            let turn = if u1[0] * u2[1] - u1[1] * u2[0] >= 0.0 { 1.0 } else { -1.0 };
            let center = [enter[0] - u1[1] * turn * r, enter[1] + u1[0] * turn * r];
            let start = (enter[1] - center[1]).atan2(enter[0] - center[0]);
            Corner { enter, leave, arc: Some((center, r, start, turn * PI * 0.5)) }
        })
        .collect();

    let mut pieces: Vec<(f32, f32, Piece)> = Vec::with_capacity(m * 2);
    let mut sharp: Vec<(f32, [f32; 2])> = Vec::new();
    let mut total = 0.0;
    for (i, c) in corners.iter().enumerate() {
        if let Some((center, r, start, sweep)) = c.arc {
            let len = sweep.abs() * r;
            pieces.push((total, len, Piece::Arc(center, r, start, sweep)));
            total += len;
        } else {
            sharp.push((total, c.enter));
        }
        let next = corners[(i + 1) % m].enter;
        let len = (next[0] - c.leave[0]).hypot(next[1] - c.leave[1]);
        if len > 1e-4 {
            pieces.push((total, len, Piece::Line(c.leave, next)));
            total += len;
        }
    }

    let mut out = [[0.0; 2]; N];
    let mut at = 0;
    for (i, p) in out.iter_mut().enumerate() {
        let s = i as f32 / N as f32 * total;
        while at + 1 < pieces.len() && s > pieces[at].0 + pieces[at].1 {
            at += 1;
        }
        let (from, len, piece) = &pieces[at];
        let u = ((s - from) / len).clamp(0.0, 1.0);
        *p = match piece {
            Piece::Line(a, b) => [lerp(a[0], b[0], u), lerp(a[1], b[1], u)],
            Piece::Arc(c, r, start, sweep) => {
                let (sin, cos) = (start + sweep * u).sin_cos();
                [c[0] + cos * r, c[1] + sin * r]
            }
        };
    }
    for (s, v) in sharp {
        out[(s / total * N as f32).round() as usize % N] = v;
    }
    out
}

/// The island in a corner, filling `rect`: arms of thickness `arm.1` along the top or bottom and `arm.0`
/// along the side. Arms as thick as the rectangle make it a plain panel.
pub fn corner_outline(spot: Spot, rect: Rect, arm: (f32, f32), bend: f32, end: f32) -> Outline {
    let (wx, wy) = spot.walls();
    let (w, h) = (rect.w, rect.h);
    let (ax, ay) = (arm.0.min(w), arm.1.min(h));
    // Drawn for the top left corner, then mirrored. Each end's radius fits the arm that is left to round.
    let inner = 0.0;
    let mut verts = vec![[0.0, 0.0], [w, 0.0], [w, ay], [ax, ay], [ax, h], [0.0, h]];
    let mut radii = vec![bend, end, end, inner, end, end];
    if w - ax < 1.0 || h - ay < 1.0 {
        verts = vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
        radii = vec![bend, end, end, end];
    }
    for v in &mut verts {
        v[0] = rect.x + if wx > 0.0 { w - v[0] } else { v[0] };
        v[1] = rect.y + if wy > 0.0 { h - v[1] } else { v[1] };
    }
    if (wx > 0.0) != (wy > 0.0) {
        verts.reverse();
        radii.reverse();
    }
    rounded_outline(&verts, &radii)
}

/// Reorders `to` so that morphing `from` into it does not twist.
fn aligned(from: &Outline, to: &Outline) -> Outline {
    let cost = |shift: usize| -> f32 {
        (0..N)
            .step_by(2)
            .map(|i| {
                let (a, b) = (from[i], to[(i + shift) % N]);
                (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)
            })
            .sum()
    };
    let best = (0..N).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap_or(0);
    std::array::from_fn(|i| to[(i + best) % N])
}

/// What travels with the island.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Day,
    Date,
    Dot,
    Hour,
    Colon,
    Minute,
    Face,
}

/// Where one mark is drawn, and how the bending island distorts it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Placed {
    pub x: f32,
    pub y: f32,
    pub alpha: f32,
    pub scale: f32,
    /// Stretch and shear `[xx, xy, yx, yy]`, without `scale`.
    pub warp: [f32; 4],
}

#[derive(Clone, Copy, Default)]
struct Mk {
    x: f32,
    y: f32,
    alpha: f32,
    scale: f32,
}

type Marks = [Mk; 7];

fn marks_for(shape: usize, d: &Dims) -> Marks {
    let at = |x, y| Mk { x, y, alpha: 1.0, scale: 1.0 };
    let gone = |x, y| Mk { x, y, alpha: 0.0, scale: 0.5 };
    // Away from the flat shape the face and the dot share one place
    let shared = |x, y| if d.face { (gone(x, y), at(x, y)) } else { (at(x, y), gone(x, y)) };
    match shape {
        FLAT => {
            let half = d.flat.0 * 0.5;
            let left = -half + if d.face { 47.0 } else { 26.0 };
            let time = half - 58.0;
            let face = if d.face { at(-half + 20.0, 0.0) } else { gone(-half + 20.0, 0.0) };
            [at(left, 0.0), at(left + 24.0, 0.0), at(half - 14.0, 0.0), at(time - 16.5, 0.0), at(time, 0.0), at(time + 16.5, 0.0), face]
        }
        UPRIGHT => {
            let half = d.upright.1 * 0.5;
            let (dot, face) = shared(0.0, half - 23.0);
            [gone(0.0, 10.0), gone(0.0, 22.0), dot, at(0.0, -half + 23.0), gone(0.0, -12.5), at(0.0, -half + 41.0), face]
        }
        _ => {
            let (sx, sy) = (if shape == 3 || shape == 5 { -1.0 } else { 1.0 }, if shape >= 4 { -1.0 } else { 1.0 });
            let (cx, cy) = d.bend_center();
            let half = d.thick * 0.5;
            let bend = ((half - cx) * sx, (half - cy) * sy);
            let time = ((d.thick + (d.arms.0 - d.thick) * 0.5 - 3.0) - cx) * sx;
            let small = |x, y| Mk { x, y, alpha: 1.0, scale: 0.87 };
            let (dot, face) = shared(bend.0, bend.1);
            let day = ((d.thick + (d.arms.1 - d.thick) * 0.5 - 2.0) - cy) * sy;
            [at(bend.0, day - 7.5), at(bend.0, day + 7.5), dot, small(time - 14.5, bend.1), small(time, bend.1), small(time + 14.5, bend.1), face]
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub spot: Spot,
    /// Index of its screen.
    pub screen: usize,
    pub center: (f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Rest,
    Held,
    /// Released and being pulled in.
    Falling,
    /// At its spot, rebounding.
    Landing,
}

/// Stretches and squashes applied to the whole island this frame.
#[derive(Clone, Copy, Default)]
struct Warp {
    speed: f32,
    speed_dir: (f32, f32),
    pull: f32,
    pull_dir: (f32, f32),
    reach: f32,
    extent: (f32, f32),
    tremor: (f32, f32),
    fall: f32,
    fall_dir: (f32, f32),
    tail: f32,
    slam: f32,
    walls: bool,
}

/// Pill around the origin.
fn boxed((w, h): (f32, f32), round: f32) -> Outline {
    let (x, y) = (w * 0.5, h * 0.5);
    rounded_outline(&[[-x, -y], [x, -y], [x, y], [-x, y]], &[x.min(y).min(round); 4])
}

pub struct Dock {
    pub phase: Phase,
    pub pos: (f32, f32),
    /// Where it rests, or is heading.
    pub place: Place,
    places: Vec<Place>,
    screens: Vec<Rect>,
    dims: Dims,
    shapes: [Outline; SHAPES],
    weights: [f32; SHAPES],
    warp: Warp,
    local: Outline,
    marks: Marks,
    hand: (f32, f32),
    grab: (f32, f32),
    velocity: (f32, f32),
    samples: Vec<(f32, f32, f32)>,
    pull: f32,
    pull_vec: (f32, f32),
    pull_to: usize,
    clock: f32,
    from: (f32, f32),
    from_outline: Outline,
    to_outline: Outline,
    from_marks: Marks,
    fling: (f32, f32),
    distance: f32,
    duration: f32,
    energy: f32,
    leftover: f32,
}

impl Dock {
    pub fn new(dims: Dims, screens: &[Rect], screen: usize, spot: Spot) -> Self {
        let screen = screen.min(screens.len().saturating_sub(1));
        let places: Vec<Place> = screens
            .iter()
            .enumerate()
            .flat_map(|(i, r)| Spot::ALL.map(|spot| Place { spot, screen: i, center: dims.center(spot, *r) }))
            .collect();
        let place = places
            .iter()
            .copied()
            .find(|p| p.spot == spot && p.screen == screen)
            .unwrap_or(Place { spot, screen, center: (0.0, 0.0) });

        let flat = boxed(dims.flat, dims.round);
        let (cx, cy) = dims.bend_center();
        let bent = |spot: Spot| {
            let (wx, wy) = spot.walls();
            let (w, h) = dims.arms;
            let rect = Rect::new(if wx < 0.0 { -cx } else { cx - w }, if wy < 0.0 { -cy } else { cy - h }, w, h);
            aligned(&flat, &corner_outline(spot, rect, (dims.thick, dims.thick), BEND_RADIUS.min(dims.round), END_RADIUS.min(dims.round)))
        };
        let shapes = [
            flat,
            aligned(&flat, &boxed(dims.upright, dims.round)),
            bent(Spot::TopLeft),
            bent(Spot::TopRight),
            bent(Spot::BottomLeft),
            bent(Spot::BottomRight),
        ];
        let mut dock = Self {
            phase: Phase::Rest,
            pos: place.center,
            place,
            places,
            screens: screens.to_vec(),
            dims,
            shapes,
            weights: [0.0; SHAPES],
            warp: Warp::default(),
            local: flat,
            marks: Marks::default(),
            hand: (0.0, 0.0),
            grab: (0.0, 0.0),
            velocity: (0.0, 0.0),
            samples: Vec::with_capacity(9),
            pull: 0.0,
            pull_vec: (0.0, 0.0),
            pull_to: 0,
            clock: 0.0,
            from: place.center,
            from_outline: flat,
            to_outline: flat,
            from_marks: Marks::default(),
            fling: (0.0, 0.0),
            distance: 0.0,
            duration: 0.0,
            energy: 0.0,
            leftover: 0.0,
        };
        dock.rest(place);
        dock
    }

    /// Moves it to a spot at once.
    pub fn rest(&mut self, place: Place) {
        self.phase = Phase::Rest;
        self.place = place;
        self.pos = place.center;
        self.warp = Warp::default();
        self.only(place.spot.shape());
    }

    pub fn flat_width(&self) -> f32 {
        self.dims.flat.0
    }

    /// Changes how long the island is while it lies flat.
    pub fn set_flat_width(&mut self, w: f32) {
        if (w - self.dims.flat.0).abs() < 0.05 {
            return;
        }
        self.dims.flat.0 = w;
        self.shapes[FLAT] = boxed(self.dims.flat, self.dims.round);
        if self.place.spot.shape() == FLAT && matches!(self.phase, Phase::Rest | Phase::Landing) {
            self.only(FLAT);
        }
    }

    pub fn resting_marks(dims: &Dims, spot: Spot) -> [Placed; 7] {
        marks_for(spot.shape(), dims).map(|m| Placed { x: m.x, y: m.y, alpha: m.alpha, scale: m.scale, warp: [1.0, 0.0, 0.0, 1.0] })
    }

    pub fn place_at(&self, screen: usize, spot: Spot) -> Option<Place> {
        self.places.iter().copied().find(|p| p.screen == screen && p.spot == spot)
    }

    /// The spot it would go to if released now.
    pub fn nearest(&self) -> Place {
        self.places[self.nearest_to(self.pos, None).0]
    }

    fn only(&mut self, shape: usize) {
        self.weights = [0.0; SHAPES];
        self.weights[shape] = 1.0;
        self.local = self.shapes[shape];
        self.marks = marks_for(shape, &self.dims);
    }

    /// `(index, distance, distance to the second nearest)`; `prefer` wins near ties so the pull does not flicker.
    fn nearest_to(&self, at: (f32, f32), prefer: Option<usize>) -> (usize, f32, f32) {
        let dist = |p: &Place| hypot((at.0 - p.center.0, at.1 - p.center.1));
        let best = (0..self.places.len())
            .min_by(|&a, &b| {
                let d = |i: usize| dist(&self.places[i]) - if prefer == Some(i) { 7.0 } else { 0.0 };
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        let second = self.places.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, p)| dist(p)).fold(f32::MAX, f32::min);
        (best, dist(&self.places[best]), second)
    }

    fn screen_at(&self, at: (f32, f32)) -> Rect {
        let away = |r: &Rect| {
            let dx = (r.x - at.0).max(at.0 - r.x - r.w).max(0.0);
            let dy = (r.y - at.1).max(at.1 - r.y - r.h).max(0.0);
            dx.hypot(dy)
        };
        self.screens.iter().copied().min_by(|a, b| away(a).total_cmp(&away(b))).unwrap_or(Rect::new(0.0, 0.0, 1920.0, 1080.0))
    }

    /// Takes hold of the island at `hand`, from rest or in mid-flight.
    pub fn grab(&mut self, hand: (f32, f32), now: f32) {
        if matches!(self.phase, Phase::Rest | Phase::Landing) {
            self.only(self.place.spot.shape());
        }
        self.hand = hand;
        self.grab = (self.pos.0 - hand.0, self.pos.1 - hand.1);
        self.pull = 0.0;
        self.pull_vec = (0.0, 0.0);
        self.pull_to = self.nearest_to(self.pos, None).0;
        self.velocity = (0.0, 0.0);
        self.samples.clear();
        self.samples.push((hand.0, hand.1, now));
        self.warp = Warp::default();
        self.phase = Phase::Held;
    }

    pub fn drag_to(&mut self, hand: (f32, f32), now: f32) {
        if self.phase != Phase::Held {
            return;
        }
        if let Some(&(x, y, t)) = self.samples.last() {
            let dt = (now - t).max(0.004);
            let k = ease(dt, 0.03);
            self.velocity.0 = lerp(self.velocity.0, ((hand.0 - x) / dt).clamp(-2400.0, 2400.0), k);
            self.velocity.1 = lerp(self.velocity.1, ((hand.1 - y) / dt).clamp(-2400.0, 2400.0), k);
        }
        self.hand = hand;
        self.samples.push((hand.0, hand.1, now));
        while self.samples.len() > 8 || (self.samples.len() > 2 && self.samples[0].2 < now - 0.065) {
            self.samples.remove(0);
        }
    }

    /// Lets go: the nearest spot sucks it in.
    pub fn release(&mut self, now: f32) {
        if self.phase != Phase::Held {
            return;
        }
        let fling = match (self.samples.first(), self.samples.last()) {
            (Some(a), Some(b)) if b.2 - a.2 >= 0.003 && now - b.2 <= 0.07 => ((b.0 - a.0) / (b.2 - a.2), (b.1 - a.1) / (b.2 - a.2)),
            _ => (0.0, 0.0),
        };
        self.fall_to(self.nearest(), fling);
    }

    /// Sends it to a spot from where it is.
    pub fn send(&mut self, place: Place) {
        let d = (place.center.0 - self.pos.0, place.center.1 - self.pos.1);
        let len = hypot(d).max(1.0);
        self.fall_to(place, (d.0 / len * 120.0, d.1 / len * 120.0));
    }

    fn fall_to(&mut self, place: Place, fling: (f32, f32)) {
        let outline = self.outline();
        self.from_outline = outline.map(|p| [p[0] - self.pos.0, p[1] - self.pos.1]);
        self.to_outline = aligned(&self.from_outline, &self.shapes[place.spot.shape()]);
        self.from_marks = self.marks.map(|m| {
            let p = self.bend(m.x, m.y, true);
            Mk { x: p[0] - self.pos.0, y: p[1] - self.pos.1, ..m }
        });
        self.from = self.pos;
        self.place = place;
        let speed = hypot(fling);
        let k = (MAX_FLING / speed.max(1.0)).min(1.0);
        self.fling = (fling.0 * k, fling.1 * k);
        let d = (place.center.0 - self.pos.0, place.center.1 - self.pos.1);
        self.distance = hypot(d);
        self.clock = 0.0;
        self.warp = Warp::default();
        if self.distance < 2.0 && speed < 40.0 {
            self.pos = place.center;
            self.energy = 0.25;
            self.leftover = 0.0;
            self.only(place.spot.shape());
            self.phase = Phase::Landing;
            return;
        }
        self.duration = (0.135 + self.distance * 0.00046).clamp(0.135, 0.38);
        self.leftover = 0.0;
        self.warp.fall_dir = if self.distance > 1.0 { (d.0 / self.distance, d.1 / self.distance) } else { (0.0, 1.0) };
        self.phase = Phase::Falling;
    }

    /// Advances the motion. Returns true on the frame it reaches its spot.
    pub fn step(&mut self, dt: f32) -> bool {
        let dt = dt.clamp(0.0005, 0.05);
        match self.phase {
            Phase::Rest => false,
            Phase::Held => {
                self.step_held(dt);
                false
            }
            Phase::Falling => self.step_falling(dt),
            Phase::Landing => {
                self.clock += dt;
                let ring = -(-10.5 * self.clock).exp() * (26.0 * self.clock).sin() * 1.48 * self.energy;
                self.warp.slam = ring;
                self.warp.fall = self.leftover * (-self.clock / 0.019).exp();
                self.warp.tail = 0.0;
                if self.clock > 0.42 && ring.abs() < 0.015 {
                    self.rest(self.place);
                }
                false
            }
        }
    }

    fn step_held(&mut self, dt: f32) {
        self.clock += dt;
        let (flat, up) = (self.weights[FLAT], self.weights[UPRIGHT]);
        let bent = (1.0 - flat - up).clamp(0.0, 1.0);
        // The held point stays under the hand, moving onto the island where its shape no longer reaches
        let reach_x = flat * self.dims.flat.0 * 0.33 + up * 16.0 + bent * 58.0;
        let reach_y = flat * 13.0 + up * 42.0 + bent * 54.0;
        let k = ease(dt, 0.065);
        self.grab.0 = lerp(self.grab.0, self.grab.0.clamp(-reach_x, reach_x), k);
        self.grab.1 = lerp(self.grab.1, self.grab.1.clamp(-reach_y, reach_y), k);
        let s = self.screen_at(self.hand);
        let held = (
            (self.hand.0 + self.grab.0).clamp(s.x + 24.0, s.x + s.w - 24.0),
            (self.hand.1 + self.grab.1).clamp(s.y + 22.0, s.y + s.h - 22.0),
        );

        let (idx, dist, second) = self.nearest_to(held, Some(self.pull_to));
        self.pull_to = idx;
        let target = self.places[idx];
        let field = (s.w.min(s.h) * 0.28).clamp(112.0, 300.0);
        let near = (1.0 - dist / field).clamp(0.0, 1.0);
        // Halfway between two spots neither pulls, so changing over is smooth
        let ridge = smoothstep(2.0, field * 0.34, second - dist);
        self.pull = lerp(self.pull, near.powf(1.32) * ridge, ease(dt, 0.045));

        let d = (target.center.0 - held.0, target.center.1 - held.1);
        let len = hypot(d);
        let strength = smoothstep(2.0, 22.0, len);
        let goal = if len > 0.5 { (d.0 / len * strength, d.1 / len * strength) } else { (0.0, 0.0) };
        let k = ease(dt, 0.035);
        self.pull_vec = (lerp(self.pull_vec.0, goal.0, k), lerp(self.pull_vec.1, goal.1, k));
        let sure = hypot(self.pull_vec);
        let u = if sure > 0.001 { (self.pull_vec.0 / sure, self.pull_vec.1 / sure) } else { (0.0, 0.0) };
        let lean = self.pull * (len * 0.25).min(22.0) * sure;
        self.pos = (held.0 + u.0 * lean, held.1 + u.1 * lean);

        // It already starts to take the shape of the spot
        let hint = (near.powf(0.95) * (0.25 + 0.75 * ridge)).clamp(0.0, 1.0) * 0.88;
        let shape = target.spot.shape();
        let k = ease(dt, 0.055);
        for (i, w) in self.weights.iter_mut().enumerate() {
            let goal = match (i == shape, i == FLAT) {
                (true, true) => 1.0,
                (true, false) => hint,
                (false, true) => 1.0 - hint,
                _ => 0.0,
            };
            *w = lerp(*w, goal, k);
        }
        let sum: f32 = self.weights.iter().sum();
        self.weights.iter_mut().for_each(|w| *w /= sum.max(1e-4));
        self.blend();

        let mut extent = (20.0f32, 20.0f32);
        for p in self.local.iter().step_by(4) {
            extent.0 = extent.0.max((p[0] * u.0 + p[1] * u.1).abs());
            extent.1 = extent.1.max((p[1] * u.0 - p[0] * u.1).abs());
        }
        let speed = hypot(self.velocity);
        let pull = self.pull * sure;
        let mut tremor = (0.0, 0.0);
        if self.pull > 0.3 && sure > 0.2 {
            let amp = 2.1 * ((self.pull - 0.3) / 0.7).clamp(0.0, 1.0).powf(1.3) * sure;
            let t = self.clock;
            let across = ((t * 51.0).sin() * 0.62 + (t * 79.3).sin() * 0.38) * amp;
            let along = ((t * 63.7).cos() * 0.55 + (t * 97.1).sin() * 0.45) * 0.45 * amp;
            tremor = (-u.1 * across + u.0 * along, u.0 * across + u.1 * along);
        }
        self.warp = Warp {
            speed: (speed / 1900.0).clamp(0.0, 0.16) * (1.0 - self.pull * 0.75),
            speed_dir: if speed > 1.0 { (self.velocity.0 / speed, self.velocity.1 / speed) } else { (1.0, 0.0) },
            pull,
            pull_dir: u,
            reach: pull * (len * 0.68 + 14.0 * self.pull).min(54.0),
            extent,
            tremor,
            walls: true,
            ..Warp::default()
        };
        let decay = (-dt / 0.055).exp();
        self.velocity = (self.velocity.0 * decay, self.velocity.1 * decay);
    }

    fn step_falling(&mut self, dt: f32) -> bool {
        self.clock += dt;
        let u = (self.clock / self.duration).clamp(0.0, 1.0);
        let to = self.place.center;
        // Slow to start and about 14 times faster at the wall
        let g = 0.16 * u + 0.84 * u.powf(2.85);
        let g_rate = (0.16 + 0.84 * 2.85 * u.powf(1.85)) / self.duration;
        // The flick bends the path, then gives way to the pull
        let left = (1.0 - u).powf(2.3);
        let arc = 0.36 * self.duration * u * left;
        let arc_rate = 0.36 * (left - 2.3 * u * (1.0 - u).powf(1.3));
        let d = (to.0 - self.from.0, to.1 - self.from.1);
        self.pos = (self.from.0 + d.0 * g + self.fling.0 * arc, self.from.1 + d.1 * g + self.fling.1 * arc);
        let v = (d.0 * g_rate + self.fling.0 * arc_rate, d.1 * g_rate + self.fling.1 * arc_rate);
        let speed = hypot(v);
        if speed > 5.0 {
            self.warp.fall_dir = (v.0 / speed, v.1 / speed);
        }

        let morph = smoothstep(0.08, 0.96, u);
        for i in 0..N {
            self.local[i] = [
                lerp(self.from_outline[i][0], self.to_outline[i][0], morph),
                lerp(self.from_outline[i][1], self.to_outline[i][1], morph),
            ];
        }
        let shape = self.place.spot.shape();
        self.weights = [0.0; SHAPES];
        self.weights[shape] = morph;
        self.weights[FLAT] += 1.0 - morph;
        let goal = marks_for(shape, &self.dims);
        let t = smoothstep(0.15, 0.92, u);
        for ((m, a), b) in self.marks.iter_mut().zip(&self.from_marks).zip(&goal) {
            *m = Mk { x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), alpha: lerp(a.alpha, b.alpha, t), scale: lerp(a.scale, b.scale, t) };
        }

        let swell = (u * PI * 0.86).sin();
        let fast = (speed / 1450.0).clamp(0.0, 1.15);
        self.warp.fall = (swell * (0.20 + 0.42 * fast) * (self.distance / 90.0).clamp(0.35, 1.0)).clamp(0.0, 0.56);
        self.warp.tail = u;
        self.warp.walls = u > 0.65;
        if u < 1.0 {
            return false;
        }
        self.pos = to;
        self.energy = (0.42 + self.distance / 250.0 + hypot(self.fling) / 2200.0).clamp(0.42, 1.15);
        self.leftover = self.warp.fall * 0.85;
        self.clock = 0.0;
        self.only(shape);
        self.warp = Warp { fall_dir: self.warp.fall_dir, ..Warp::default() };
        self.phase = Phase::Landing;
        true
    }

    fn blend(&mut self) {
        self.local = [[0.0; 2]; N];
        self.marks = Marks::default();
        for (shape, &w) in self.weights.iter().enumerate() {
            if w < 1e-4 {
                continue;
            }
            for (p, s) in self.local.iter_mut().zip(&self.shapes[shape]) {
                p[0] += s[0] * w;
                p[1] += s[1] * w;
            }
            for (m, s) in self.marks.iter_mut().zip(marks_for(shape, &self.dims)) {
                m.x += s.x * w;
                m.y += s.y * w;
                m.alpha += s.alpha * w;
                m.scale += s.scale * w;
            }
        }
    }

    /// Bends one point of the island, given from its center, into its place on screen.
    /// `inside` is for what the island carries, which bends a little less than its edge.
    fn bend(&self, x: f32, y: f32, inside: bool) -> [f32; 2] {
        let w = &self.warp;
        let (mut x, mut y) = (x, y);
        let split = |x: f32, y: f32, u: (f32, f32)| (x * u.0 + y * u.1, y * u.0 - x * u.1);
        let join = |a: f32, c: f32, u: (f32, f32)| (a * u.0 - c * u.1, a * u.1 + c * u.0);
        let less = |outside: f32, within: f32| if inside { within } else { outside };

        if w.speed > 0.001 {
            let (a, c) = split(x, y, w.speed_dir);
            let s = w.speed * less(1.0, 0.65);
            let drag = if a < 0.0 { a * s * 0.35 } else { 0.0 };
            (x, y) = join(a * (1.0 + s) + drag, c / (1.0 + s * 0.55), w.speed_dir);
        }
        if w.pull > 0.001 && w.reach > 0.05 {
            let (a, c) = split(x, y, w.pull_dir);
            let na = (a / w.extent.0).clamp(-1.0, 1.0);
            let nc = c / w.extent.1.max(20.0);
            let nose = smoothstep(-0.42, 1.0, na).powf(1.25);
            let focus = 0.68 + 0.46 * (-nc * nc * 1.3).exp();
            // Falls to 0 at the held end
            let tail = 1.0 - smoothstep(-1.0, 0.05, na);
            let a2 = a + nose * focus * w.reach * less(1.0, 0.78) - tail * w.pull * less(4.5, 2.5);
            let waist = (-((na - 0.28) / 0.56).powi(2)).exp();
            let c2 = c * (1.0 - less(0.36, 0.18) * w.pull * waist + tail * 0.14 * w.pull);
            let shake = (0.35 + 0.65 * nose) * less(1.0, 0.7);
            (x, y) = join(a2, c2, w.pull_dir);
            x += w.tremor.0 * shake;
            y += w.tremor.1 * shake;
        }
        if w.fall > 0.001 {
            let (a, c) = split(x, y, w.fall_dir);
            let s = w.fall * less(1.0, 0.62);
            let end = 1.0 + w.tail * if a < 0.0 { 0.55 } else { 0.25 };
            (x, y) = join(a * (1.0 + s * end), c / (1.0 + s * less(0.68, 0.42)), w.fall_dir);
        }
        if w.slam.abs() > 0.0005 {
            let q = w.slam * less(1.0, 0.82);
            let (wx, wy) = self.place.spot.walls();
            if self.place.spot.is_corner() {
                // The arms get thinner and run out along both walls; the inner corner stays sharp
                let (cx, cy) = self.dims.bend_center();
                let t = self.dims.thick;
                let run = |v: f32| {
                    if v <= t { v * (1.0 + 0.21 * q) } else { t * (1.0 + 0.21 * q) + (v - t) * (1.0 - 0.24 * q) }
                };
                x = wx * cx - wx * run((x - wx * cx) * -wx) - wx * 2.8 * q;
                y = wy * cy - wy * run((y - wy * cy) * -wy) - wy * 2.8 * q;
            } else if wy != 0.0 {
                y = y * (1.0 + 0.28 * q) - wy * 3.4 * q;
                x *= 1.0 - 0.16 * q;
            } else {
                x = x * (1.0 + 0.26 * q) - wx * 3.4 * q;
                y *= 1.0 - 0.17 * q;
            }
        }
        let (mut x, mut y) = (self.pos.0 + x, self.pos.1 + y);
        if w.walls {
            let s = self.screen_at(self.pos);
            let pad = self.dims.gap + less(0.0, 5.0);
            let give = less(3.5, 2.0);
            x = soft_limit(x, s.x + pad, s.x + s.w - pad, give);
            y = soft_limit(y, s.y + pad, s.y + s.h - pad, give);
        }
        [x, y]
    }

    /// The island's edge on screen.
    pub fn outline(&self) -> Outline {
        self.local.map(|p| self.bend(p[0], p[1], false))
    }

    /// Where a mark is on screen.
    pub fn mark(&self, mark: Mark) -> Placed {
        const EPS: f32 = 2.0;
        let m = self.marks[mark as usize];
        let c = self.bend(m.x, m.y, true);
        let (px, py) = (self.bend(m.x + EPS, m.y, true), self.bend(m.x, m.y + EPS, true));
        let keep = if mark == Mark::Dot { 0.9 } else { 0.68 };
        let main = |v: f32| lerp(1.0, (v / EPS).clamp(0.65, 1.42), keep);
        let skew = |v: f32| (v / EPS).clamp(-0.35, 0.35) * keep;
        Placed {
            x: c[0],
            y: c[1],
            alpha: m.alpha.clamp(0.0, 1.0),
            scale: m.scale,
            warp: [main(px[0] - c[0]), skew(px[1] - c[1]), skew(py[0] - c[0]), main(py[1] - c[1])],
        }
    }
}

/// Outer radius at the bend of an L.
pub const BEND_RADIUS: f32 = 8.0;
/// Radius of an L's ends.
pub const END_RADIUS: f32 = 13.0;
const MAX_FLING: f32 = 1350.0;

/// Whether a point is inside an outline.
pub fn outline_contains(outline: &Outline, x: f32, y: f32) -> bool {
    let mut turns = 0.0;
    for i in 0..N {
        let (a, b) = (outline[i], outline[(i + 1) % N]);
        let mut d = (b[1] - y).atan2(b[0] - x) - (a[1] - y).atan2(a[0] - x);
        if d > PI {
            d -= TAU;
        } else if d < -PI {
            d += TAU;
        }
        turns += d;
    }
    turns.abs() > PI
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIMS: Dims = Dims { flat: (164.0, 34.0), upright: (38.0, 98.0), arms: (104.0, 94.0), thick: 34.0, gap: 8.0, face: true, round: 99.0 };
    const SCREENS: [Rect; 2] = [Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1080.0 }, Rect { x: -900.0, y: 57.0, w: 900.0, h: 1600.0 }];

    fn bounds(o: &Outline) -> Rect {
        let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in o {
            (l, t, r, b) = (l.min(p[0]), t.min(p[1]), r.max(p[0]), b.max(p[1]));
        }
        Rect::new(l, t, r - l, b - t)
    }

    fn run(dock: &mut Dock, secs: f32) {
        for _ in 0..(secs * 120.0) as usize {
            dock.step(1.0 / 120.0);
        }
    }

    #[test]
    fn a_release_near_any_spot_lands_exactly_there() {
        for (screen, area) in SCREENS.iter().enumerate() {
            for spot in Spot::ALL {
                let mut dock = Dock::new(DIMS, &SCREENS, 0, Spot::Top);
                let start = dock.pos;
                dock.grab(start, 0.0);
                let to = DIMS.center(spot, *area);
                let near = (lerp(to.0, area.x + area.w * 0.5, 0.12), lerp(to.1, area.y + area.h * 0.5, 0.12));
                for i in 1..=60 {
                    let t = i as f32 / 60.0;
                    dock.drag_to((lerp(start.0, near.0, t), lerp(start.1, near.1, t)), t * 0.5);
                    dock.step(1.0 / 120.0);
                }
                run(&mut dock, 0.3);
                dock.release(1.0);
                run(&mut dock, 1.5);
                assert_eq!((dock.phase, dock.place.spot, dock.place.screen), (Phase::Rest, spot, screen));
                let b = bounds(&dock.outline());
                let size = if spot.is_corner() { DIMS.arms } else if spot.is_side() { DIMS.upright } else { DIMS.flat };
                assert!((b.w - size.0).abs() < 0.6 && (b.h - size.1).abs() < 0.6, "{spot:?}: {b:?}");
                let (wx, wy) = spot.walls();
                let gap_x = if wx < 0.0 { b.x - area.x } else { area.x + area.w - b.x - b.w };
                let gap_y = if wy < 0.0 { b.y - area.y } else { area.y + area.h - b.y - b.h };
                assert!(wx == 0.0 || (gap_x - DIMS.gap).abs() < 0.6, "{spot:?}: {gap_x}");
                assert!(wy == 0.0 || (gap_y - DIMS.gap).abs() < 0.6, "{spot:?}: {gap_y}");
            }
        }
    }

    #[test]
    fn holding_near_a_spot_stretches_toward_it_and_resists() {
        let mut dock = Dock::new(DIMS, &SCREENS[..1], 0, Spot::Top);
        dock.grab(dock.pos, 0.0);
        let to = DIMS.center(Spot::Bottom, SCREENS[0]);
        let hold = (to.0, to.1 - 90.0);
        dock.drag_to(hold, 0.2);
        run(&mut dock, 0.6);
        let b = bounds(&dock.outline());
        assert!(b.y + b.h > hold.1 + 17.0 + 25.0, "the leading edge reaches out: {b:?}");
        assert!(dock.pos.1 < to.1 - 55.0, "it is not there yet: {:?}", dock.pos);
        assert_eq!(dock.phase, Phase::Held);
    }

    #[test]
    fn quick_grabs_and_flicks_never_leave_it_stuck() {
        let mut dock = Dock::new(DIMS, &SCREENS, 0, Spot::Top);
        let mut now = 0.0;
        for i in 0..40 {
            dock.grab(dock.pos, now);
            for j in 0..4 {
                now += 1.0 / 120.0;
                let a = (i * 7 + j) as f32;
                dock.drag_to((dock.pos.0 + a.sin() * 260.0, dock.pos.1 + (a * 1.7).cos() * 260.0), now);
                dock.step(1.0 / 120.0);
            }
            dock.release(now);
            for _ in 0..(i % 9) * 6 {
                now += 1.0 / 120.0;
                dock.step(1.0 / 120.0);
            }
            assert!(dock.outline().iter().flatten().all(|v| v.is_finite()));
        }
        run(&mut dock, 1.5);
        assert_eq!(dock.phase, Phase::Rest);
        assert!(hypot((dock.pos.0 - dock.place.center.0, dock.pos.1 - dock.place.center.1)) < 0.01);
    }

    #[test]
    fn the_suction_speeds_up_until_it_hits() {
        let mut dock = Dock::new(DIMS, &SCREENS[..1], 0, Spot::Top);
        dock.send(dock.place_at(0, Spot::Bottom).unwrap());
        let mut last = dock.pos.1;
        let mut speeds = Vec::new();
        while dock.phase == Phase::Falling {
            dock.step(1.0 / 240.0);
            speeds.push(dock.pos.1 - last);
            last = dock.pos.1;
        }
        let third = speeds.len() / 3;
        let mean = |s: &[f32]| s.iter().sum::<f32>() / s.len() as f32;
        assert!(mean(&speeds[third * 2..]) > 4.0 * mean(&speeds[..third]));
    }

    #[test]
    fn a_corner_grows_from_an_l_into_a_panel() {
        let rect = Rect::new(8.0, 8.0, 440.0, 240.0);
        for spot in [Spot::TopLeft, Spot::TopRight, Spot::BottomLeft, Spot::BottomRight] {
            let l = corner_outline(spot, rect, (34.0, 34.0), 8.0, 13.0);
            let panel = corner_outline(spot, rect, (440.0, 240.0), 8.0, 13.0);
            assert!(outline_contains(&panel, 228.0, 128.0) && !outline_contains(&l, 228.0, 128.0), "{spot:?}");
            let (wx, wy) = spot.walls();
            assert!(outline_contains(&l, 228.0 + wx * 205.0, 128.0 + wy * 105.0), "{spot:?} keeps its corner");
        }
    }
}
