//! Where the island is: its screen, its spot there, and the window that carries it.
//!
//! Its window is centered on the island's resting place and much larger than it, so the island can stretch
//! while dragged and open in any direction without the window changing size.

use hi_core::dock::{Dims, Dock, Outline, Phase, Rect, Spot};
use hi_core::physics::compact_look;
use hi_core::settings::{ARMS, IslandShape, SIDE_LEN, Settings};
use hi_glass::island_win::Screen;

/// Holds the largest panel opened from a corner, plus its shadow.
pub const WINDOW_W: f32 = 1440.0;
pub const WINDOW_H: f32 = 1000.0;

/// Width of the island while it is carried along.
const TRAVEL_W: f32 = 200.0;
const TRAVEL_W_NO_FACE: f32 = 176.0;

pub struct Place {
    pub screens: Vec<Screen>,
    pub screen: usize,
    pub spot: Spot,
    /// Present while the island is dragged or flies to a spot.
    pub dock: Option<Dock>,
    /// Window center minus island center while moving, so the window never jumps.
    lead: (f32, f32),
    travel_w: f32,
    /// Window corner in physical pixels.
    pub origin: (i32, i32),
}

/// What changed when the island reached a spot.
pub struct Landed {
    pub spot: Spot,
    pub screen: String,
    /// The new screen has another scale, so the window must be sized again.
    pub rescale: bool,
}

/// Size of the island in each kind of spot, from the user's settings.
pub fn dims(s: &Settings) -> Dims {
    let (thick, gap, ..) = compact_look(s.shape);
    let travel = if s.face { TRAVEL_W } else { TRAVEL_W_NO_FACE };
    // An arm too short to hold anything goes away instead of leaving a stub
    let arm = |len: f32| if len < thick + 20.0 { thick } else { len };
    Dims {
        flat: (travel, thick),
        upright: (thick.max(34.0) + 4.0, s.side_len),
        arms: (arm(s.arms.0), arm(s.arms.1)),
        thick,
        gap,
        face: s.face,
        round: crate::theme::max_radius(s),
    }
}

impl Place {
    pub fn new(s: &Settings, screens: Vec<Screen>) -> Self {
        let mut place = Self {
            screens: Vec::new(),
            screen: 0,
            spot: s.spot,
            dock: None,
            lead: (0.0, 0.0),
            travel_w: TRAVEL_W,
            origin: (0, 0),
        };
        place.relayout(s, screens);
        place
    }

    /// Places the island again after the screens or its settings changed.
    pub fn relayout(&mut self, s: &Settings, screens: Vec<Screen>) {
        self.screen = screens.iter().position(|m| !s.screen.is_empty() && m.name == s.screen).unwrap_or(0);
        self.screens = screens;
        self.spot = s.spot;
        self.dock = None;
        self.settle(s.shape);
    }

    pub fn scale(&self) -> f32 {
        self.screens.get(self.screen).map_or(1.0, |s| s.scale)
    }

    /// Every screen in the units the island moves in: CSS px of its current screen.
    fn rects(&self) -> Vec<Rect> {
        let k = self.scale();
        self.screens
            .iter()
            .map(|s| Rect::new(s.rect.0 as f32 / k, s.rect.1 as f32 / k, s.rect.2 as f32 / k, s.rect.3 as f32 / k))
            .collect()
    }

    fn screen_rect(&self) -> Rect {
        self.rects().get(self.screen).copied().unwrap_or(Rect::new(0.0, 0.0, 1920.0, 1080.0))
    }

    /// The window's resting center, which does not depend on what the island shows or how long it is.
    fn anchor(&self, shape: IslandShape, spot: Spot, screen: Rect) -> (f32, f32) {
        let (thick, gap, ..) = compact_look(shape);
        Dims { flat: (TRAVEL_W, thick), upright: (thick.max(34.0) + 4.0, SIDE_LEN), arms: ARMS, thick, gap, face: true, round: 99.0 }.center(spot, screen)
    }

    fn center_window(&mut self, at: (f32, f32)) {
        let k = self.scale();
        self.origin = (
            (at.0 * k).round() as i32 - (WINDOW_W * k * 0.5) as i32,
            (at.1 * k).round() as i32 - (WINDOW_H * k * 0.5) as i32,
        );
    }

    fn settle(&mut self, shape: IslandShape) {
        let at = self.anchor(shape, self.spot, self.screen_rect());
        self.center_window(at);
    }

    /// Window corner in CSS px.
    fn corner(&self) -> (f32, f32) {
        let k = self.scale();
        (self.origin.0 as f32 / k, self.origin.1 as f32 / k)
    }

    /// The island's screen, in window coordinates.
    pub fn area(&self) -> Rect {
        let (r, o) = (self.screen_rect(), self.corner());
        Rect::new(r.x - o.0, r.y - o.1, r.w, r.h)
    }

    /// A point given in physical pixels, in window coordinates.
    pub fn to_window(&self, px: (i32, i32)) -> (f32, f32) {
        let k = self.scale();
        ((px.0 - self.origin.0) as f32 / k, (px.1 - self.origin.1) as f32 / k)
    }

    fn hand(&self, px: (i32, i32)) -> (f32, f32) {
        let k = self.scale();
        (px.0 as f32 / k, px.1 as f32 / k)
    }

    /// The box of the given size resting at the island's spot, in window coordinates.
    pub fn rest_rect(&self, w: f32, h: f32, gap: f32) -> Rect {
        let a = self.area();
        let (wx, wy) = self.spot.walls();
        let along = |wall: f32, start: f32, len: f32, size: f32| match wall {
            v if v < 0.0 => start + gap,
            v if v > 0.0 => start + len - gap - size,
            _ => start + (len - size) * 0.5,
        };
        Rect::new(along(wx, a.x, a.w, w), along(wy, a.y, a.h, h), w, h)
    }

    /// Where a box of the given size will rest once the island lands, in physical pixels.
    pub fn landing(&self, s: &Settings, w: f32, h: f32) -> (f32, f32) {
        let (screen, spot) = self.dock.as_ref().map_or((self.screen, self.spot), |d| (d.place.screen, d.place.spot));
        let Some(m) = self.screens.get(screen) else { return (0.0, 0.0) };
        let (_, gap, ..) = compact_look(s.shape);
        let (wx, wy) = spot.walls();
        let along = |wall: f32, start: i32, len: i32, size: f32| match wall {
            v if v < 0.0 => start as f32 + gap * m.scale,
            v if v > 0.0 => (start + len) as f32 - (gap + size) * m.scale,
            _ => start as f32 + (len as f32 - size * m.scale) * 0.5,
        };
        (along(wx, m.rect.0, m.rect.2, w), along(wy, m.rect.1, m.rect.3, h))
    }

    /// Strip along the edge that brings a hidden island back.
    pub fn wakes(&self, x: f32, y: f32) -> bool {
        const DEEP: f32 = 16.0;
        const LONG: f32 = 260.0;
        let a = self.area();
        if !a.contains(x, y) {
            return false;
        }
        let (wx, wy) = self.spot.walls();
        let from = |wall: f32, v: f32, start: f32, len: f32| if wall < 0.0 { v - start } else { start + len - v };
        let (dx, dy) = (from(wx, x, a.x, a.w), from(wy, y, a.y, a.h));
        let mid = |v: f32, start: f32, len: f32| (v - start - len * 0.5).abs() <= LONG * 0.5;
        match (wx != 0.0, wy != 0.0) {
            (true, true) => (dx <= DEEP && dy <= 110.0) || (dy <= DEEP && dx <= 110.0),
            (true, false) => dx <= DEEP && mid(y, a.y, a.h),
            _ => dy <= DEEP && mid(x, a.x, a.w),
        }
    }

    pub fn is_held(&self) -> bool {
        self.dock.as_ref().is_some_and(|d| d.phase == Phase::Held)
    }

    fn dock(&mut self, s: &Settings, width: f32) -> &mut Dock {
        let mut d = dims(s);
        self.travel_w = d.flat.0;
        if !self.spot.is_side() && !self.spot.is_corner() {
            d.flat.0 = width;
        }
        let anchor = self.anchor(s.shape, self.spot, self.screen_rect());
        let dock = Dock::new(d, &self.rects(), self.screen, self.spot);
        self.lead = (anchor.0 - dock.pos.0, anchor.1 - dock.pos.1);
        self.dock.insert(dock)
    }

    /// Picks the island up. `width` is its current length if it lies flat.
    pub fn grab(&mut self, s: &Settings, width: f32, px: (i32, i32), now: f32) {
        let hand = self.hand(px);
        if self.dock.is_none() {
            self.dock(s, width);
        }
        if let Some(d) = &mut self.dock {
            d.grab(hand, now);
        }
    }

    pub fn drag_to(&mut self, px: (i32, i32), now: f32) {
        let hand = self.hand(px);
        if let Some(d) = &mut self.dock {
            d.drag_to(hand, now);
        }
    }

    /// Lets go. Returns true when it was pushed into the edge it already sat on, which hides it.
    pub fn release(&mut self, px: (i32, i32), now: f32) -> bool {
        let hand = self.hand(px);
        let r = self.screen_rect();
        let (wx, wy) = self.spot.walls();
        let at_edge = |wall: f32, v: f32, start: f32, len: f32| (wall < 0.0 && v <= start + 2.0) || (wall > 0.0 && v >= start + len - 3.0);
        let pushed = at_edge(wx, hand.0, r.x, r.w) || at_edge(wy, hand.1, r.y, r.h);
        let Some(d) = &mut self.dock else { return false };
        d.release(now);
        pushed && d.place.spot == self.spot && d.place.screen == self.screen
    }

    /// Sends the island to a spot on its screen.
    pub fn send(&mut self, s: &Settings, width: f32, spot: Spot) {
        let screen = self.screen;
        if self.dock.is_none() {
            self.dock(s, width);
        }
        if let Some(d) = &mut self.dock
            && let Some(p) = d.place_at(screen, spot)
        {
            d.send(p);
        }
    }

    /// Advances a move. `rest_w` is how long the island gets when it lies flat.
    pub fn step(&mut self, s: &Settings, rest_w: f32, dt: f32) -> Option<Landed> {
        let dock = self.dock.as_mut()?;
        let ease = |tau: f32| 1.0 - (-dt / tau).exp();
        let flat = !dock.place.spot.is_side() && !dock.place.spot.is_corner();
        // It gathers itself up when taken and spreads out again as it lands
        let goal = if dock.phase == Phase::Landing && flat { rest_w } else { self.travel_w };
        if dock.phase != Phase::Falling {
            dock.set_flat_width(dock.flat_width() + (goal - dock.flat_width()) * ease(0.05));
        }
        let landed = dock.step(dt);
        let (phase, pos, to) = (dock.phase, dock.pos, dock.place);
        let screens = self.rects();
        let target = if phase == Phase::Held {
            (0.0, 0.0)
        } else {
            let a = self.anchor(s.shape, to.spot, screens[to.screen]);
            (a.0 - to.center.0, a.1 - to.center.1)
        };
        let k = if phase == Phase::Landing { 1.0 } else { ease(0.06) };
        self.lead = (self.lead.0 + (target.0 - self.lead.0) * k, self.lead.1 + (target.1 - self.lead.1) * k);
        let old = self.scale();
        self.center_window((pos.0 + self.lead.0, pos.1 + self.lead.1));
        if landed {
            self.spot = to.spot;
            self.screen = to.screen;
        }
        let rescale = self.scale() != old;
        if phase == Phase::Rest {
            self.dock = None;
        } else if rescale {
            // The motion counts in the old screen's units, so it ends here instead of rebounding
            self.dock = None;
            self.settle(s.shape);
        }
        landed.then(|| Landed { spot: to.spot, screen: self.screens[to.screen].name.clone(), rescale })
    }

    /// The moving island's edge, in window coordinates.
    pub fn outline(&self) -> Option<Outline> {
        let o = self.corner();
        self.dock.as_ref().map(|d| d.outline().map(|p| [p[0] - o.0, p[1] - o.1]))
    }

    /// Position of a mark on the moving island, in window coordinates.
    pub fn mark(&self, mark: hi_core::dock::Mark) -> Option<hi_core::dock::Placed> {
        let o = self.corner();
        self.dock.as_ref().map(|d| {
            let m = d.mark(mark);
            hi_core::dock::Placed { x: m.x - o.0, y: m.y - o.1, ..m }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Screen> {
        vec![
            Screen { name: "A".into(), rect: (0, 0, 1920, 1080), scale: 1.0 },
            Screen { name: "B".into(), rect: (1920, -122, 1080, 1920), scale: 1.5 },
        ]
    }

    #[test]
    fn the_island_rests_against_its_edge_on_any_screen_and_scale() {
        for screen in ["A", "B"] {
            for spot in Spot::ALL {
                let s = Settings { spot, screen: screen.into(), ..Settings::default() };
                let p = Place::new(&s, screens());
                let m = &p.screens[p.screen];
                let r = p.rest_rect(100.0, 60.0, 8.0);
                let px = |v: f32, o: i32| v * m.scale + o as f32;
                let (l, t) = (px(r.x, p.origin.0), px(r.y, p.origin.1));
                let (rt, b) = (px(r.x + r.w, p.origin.0), px(r.y + r.h, p.origin.1));
                let (wx, wy) = spot.walls();
                let gap = 8.0 * m.scale;
                if wx < 0.0 { assert!((l - m.rect.0 as f32 - gap).abs() < 1.0) }
                if wx > 0.0 { assert!(((m.rect.0 + m.rect.2) as f32 - rt - gap).abs() < 1.0) }
                if wy < 0.0 { assert!((t - m.rect.1 as f32 - gap).abs() < 1.0) }
                if wy > 0.0 { assert!(((m.rect.1 + m.rect.3) as f32 - b - gap).abs() < 1.0) }
                // The largest panel and its shadow fit in the window
                let at = p.landing(&s, 100.0, 60.0);
                assert!((at.0 - (p.rest_rect(100.0, 60.0, compact_look(s.shape).1).x * m.scale + p.origin.0 as f32)).abs() < 1.0);
                let big = p.rest_rect(684.0, 460.0, 10.0);
                assert!(big.x > 24.0 && big.y > 24.0 && big.x + big.w < WINDOW_W - 24.0 && big.y + big.h < WINDOW_H - 24.0, "{spot:?} {big:?}");
            }
        }
    }

    #[test]
    fn dragging_to_another_screen_moves_the_window_smoothly() {
        let s = Settings::default();
        let mut p = Place::new(&s, screens());
        p.grab(&s, 300.0, (960, 20), 0.0);
        let center = |p: &Place| (p.origin.0 + (WINDOW_W * p.scale() * 0.5) as i32, p.origin.1 + (WINDOW_H * p.scale() * 0.5) as i32);
        let mut last = center(&p);
        let mut landed = None;
        for i in 0..400 {
            let t = i as f32 / 120.0;
            if i < 120 {
                p.drag_to((960 + i * 13, 20 + i * 4), t);
            } else if i == 120 {
                assert!(!p.release((960 + 120 * 13, 500), t));
            }
            landed = p.step(&s, 300.0, 1.0 / 120.0).or(landed);
            let at = center(&p);
            let step = (at.0 - last.0).abs().max((at.1 - last.1).abs());
            assert!(step < 130, "frame {i} jumped {step} px");
            last = at;
        }
        let landed = landed.expect("it lands");
        assert_eq!(landed.screen, "B");
        assert!(p.dock.is_none());
    }

    #[test]
    fn pushing_it_into_its_own_edge_hides_it() {
        let s = Settings::default();
        let mut p = Place::new(&s, screens());
        p.grab(&s, 300.0, (960, 20), 0.0);
        p.drag_to((960, 0), 0.1);
        p.step(&s, 300.0, 0.01);
        assert!(p.release((960, 0), 0.12));
    }
}
