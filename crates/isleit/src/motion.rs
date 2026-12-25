//! Short, interruptible transitions for section changes and list rows.

use hi_core::physics::Spring;

/// Longest step fed to a transition, so the first frame after an idle pause does not skip it.
pub const MAX_STEP: f32 = 0.02;

/// Spring units per section, so the shared settle threshold is far below a pixel.
const PAGE: f32 = 100.0;

/// A section on its way out.
#[derive(Debug)]
pub struct Leaving<T, S> {
    pub page: T,
    /// Whatever the section needs to keep drawing itself.
    pub state: S,
    /// Position in the strip, counted in sections from the current one.
    slot: f32,
}

/// Slides sections past like one long strip, in the direction of navigation.
/// Offsets are in panel lengths: 0 is in place, 1 is just out of view.
#[derive(Debug)]
pub struct PageSwitch<T, S = ()> {
    pub leaving: Vec<Leaving<T, S>>,
    away: Spring,
}

impl<T, S> Default for PageSwitch<T, S> {
    fn default() -> Self {
        Self { leaving: Vec::new(), away: Spring::new(0.0, 300.0, 34.0) }
    }
}

impl<T, S> PageSwitch<T, S> {
    /// Call when `old` stops being the current section. Works mid-slide too; the strip just keeps going.
    pub fn start(&mut self, old: T, state: S, dir: f32) {
        for l in &mut self.leaving {
            l.slot -= dir;
        }
        // The new section takes this place, for example when going straight back
        self.leaving.retain(|l| l.slot != 0.0);
        self.leaving.push(Leaving { page: old, state, slot: -dir });
        self.away.value += dir * PAGE;
    }

    pub fn cancel(&mut self) {
        self.leaving.clear();
        self.away.snap(0.0);
    }

    pub fn step(&mut self, dt: f32) {
        self.away.step(dt.min(MAX_STEP));
        let offset = self.offset();
        self.leaving.retain(|l| (offset + l.slot).abs() < 1.0 || (offset + l.slot) * l.slot < 0.0);
        if self.away.is_settled() {
            self.leaving.clear();
        }
    }

    pub fn is_active(&self) -> bool {
        !self.away.is_settled()
    }

    /// Offset of the current section.
    pub fn offset(&self) -> f32 {
        self.away.value / PAGE
    }

    pub fn offset_of(&self, leaving: &Leaving<T, S>) -> f32 {
        self.offset() + leaving.slot
    }

    /// Sections dim a little towards the edge.
    pub fn alpha(offset: f32) -> f32 {
        (1.0 - 0.6 * offset.abs()).clamp(0.0, 1.0)
    }
}

const ROW_OUT_SECS: f32 = 0.12;
const ROW_IN_SECS: f32 = 0.16;
const ROW_STAGGER_SECS: f32 = 0.025;
/// Rows below a removed one wait this long, so they do not slide over it while it fades.
const ROW_HOLD_SECS: f32 = 0.07;
const ROW_SLIDE: f32 = 18.0;
const GLIDE_RATE: f32 = 20.0;
const SCROLLBAR_INSET: f32 = 8.0;

#[derive(Debug)]
pub struct Row<D> {
    key: u64,
    pub data: D,
    pub x: f32,
    pub y: f32,
    /// Resting position; clicks are tested here so quick repeated deletes land on the next row.
    pub target_y: f32,
    alpha: f32,
    delay: f32,
    pub leaving: bool,
}

impl<D> Row<D> {
    pub fn key(&self) -> u64 {
        self.key
    }

    pub fn alpha(&self) -> f32 {
        self.alpha.clamp(0.0, 1.0)
    }
}

/// Keeps list rows on screen while they leave and glides the others to their new place.
#[derive(Debug)]
pub struct ListMotion<D> {
    pub rows: Vec<Row<D>>,
    order: Vec<u64>,
    scroll: usize,
    hold: f32,
    primed: bool,
    active: bool,
    /// Width taken by the scrollbar.
    pub inset: f32,
    /// Scrollbar thumb offset and length.
    pub thumb: (f32, f32),
    /// Alpha of the "nothing here" placeholder.
    pub empty_alpha: f32,
}

impl<D> Default for ListMotion<D> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            order: Vec::new(),
            scroll: 0,
            hold: 0.0,
            primed: false,
            active: false,
            inset: 0.0,
            thumb: (0.0, 0.0),
            empty_alpha: 0.0,
        }
    }
}

/// Moves `value` toward `target`; returns true while it is still on the way.
fn glide(value: &mut f32, target: f32, dt: f32) -> bool {
    *value += (target - *value) * (1.0 - (-dt * GLIDE_RATE).exp());
    if (*value - target).abs() < 0.15 {
        *value = target;
    }
    *value != target
}

impl<D> ListMotion<D> {
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// `order` holds the key of every item, `data` clones the item at an index.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        order: Vec<u64>,
        scroll: usize,
        visible: usize,
        pitch: f32,
        track_h: f32,
        dt: f32,
        data: impl Fn(usize) -> D,
    ) {
        let place = |index: usize, scroll: usize| (index as f32 - scroll as f32) * pitch;
        let shown = scroll..(scroll + visible).min(order.len());
        let overflow = order.len() > visible;
        let inset = if overflow { SCROLLBAR_INSET } else { 0.0 };
        let thumb = if overflow {
            let len = (track_h * visible as f32 / order.len() as f32).clamp(18.0, track_h);
            (scroll as f32 / (order.len() - visible) as f32 * (track_h - len), len)
        } else {
            self.thumb
        };

        if !self.primed {
            self.rows = shown
                .map(|i| {
                    let y = place(i, scroll);
                    Row { key: order[i], data: data(i), x: 0.0, y, target_y: y, alpha: 1.0, delay: 0.0, leaving: false }
                })
                .collect();
            self.inset = inset;
            self.thumb = thumb;
            self.empty_alpha = if order.is_empty() { 1.0 } else { 0.0 };
            self.primed = true;
            self.order = order;
            self.scroll = scroll;
            return;
        }

        let mut newly_leaving = 0;
        for row in &mut self.rows {
            match order.iter().position(|&k| k == row.key) {
                Some(i) => {
                    row.leaving = false;
                    row.x = 0.0;
                    row.target_y = place(i, scroll);
                    if shown.contains(&i) {
                        row.data = data(i);
                    }
                }
                None if !row.leaving => {
                    row.leaving = true;
                    row.alpha = row.alpha();
                    row.delay = newly_leaving as f32 * ROW_STAGGER_SECS;
                    newly_leaving += 1;
                }
                None => {}
            }
        }
        if newly_leaving > 0 {
            self.hold = ROW_HOLD_SECS;
        }
        for i in shown.clone() {
            if self.rows.iter().any(|r| r.key == order[i]) {
                continue;
            }
            let target_y = place(i, scroll);
            // Known items come in from where they were before the change, new ones fade in place
            let (y, alpha) = match self.order.iter().position(|&k| k == order[i]) {
                Some(old) => (place(old, self.scroll).clamp(-pitch, visible as f32 * pitch), 1.0),
                None => (target_y, -0.4),
            };
            self.rows.push(Row { key: order[i], data: data(i), x: 0.0, y, target_y, alpha, delay: 0.0, leaving: false });
        }

        let holding = self.hold > 0.0;
        self.hold = (self.hold - dt).max(0.0);
        let mut moving = holding;
        for row in &mut self.rows {
            if row.leaving {
                row.delay -= dt;
                if row.delay <= 0.0 {
                    row.alpha -= dt / ROW_OUT_SECS;
                    let gone = 1.0 - row.alpha();
                    row.x = ROW_SLIDE * gone * gone;
                }
                moving = true;
            } else {
                if !holding {
                    moving |= glide(&mut row.y, row.target_y, dt);
                }
                if row.alpha < 1.0 {
                    row.alpha = (row.alpha + dt / ROW_IN_SECS).min(1.0);
                    moving = true;
                }
            }
        }
        let end = visible as f32 * pitch;
        self.rows.retain(|r| {
            if r.leaving {
                r.alpha > 0.0
            } else {
                let inside = |y: f32| y > -pitch && y < end;
                inside(r.y) || inside(r.target_y)
            }
        });

        moving |= glide(&mut self.inset, inset, dt);
        moving |= glide(&mut self.thumb.0, thumb.0, dt);
        moving |= glide(&mut self.thumb.1, thumb.1, dt);
        if !order.is_empty() {
            self.empty_alpha = 0.0;
        } else if self.empty_alpha < 1.0 {
            if self.rows.is_empty() {
                self.empty_alpha = (self.empty_alpha + dt / ROW_IN_SECS).min(1.0);
            }
            moving = true;
        }
        self.active = moving;
        self.order = order;
        self.scroll = scroll;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(list: &mut ListMotion<u64>, order: &[u64], scroll: usize, frames: usize) {
        for _ in 0..frames {
            list.update(order.to_vec(), scroll, 4, 30.0, 116.0, 1.0 / 60.0, |i| order[i]);
        }
    }

    fn settled_rows(list: &ListMotion<u64>) -> Vec<(u64, f32)> {
        let mut rows: Vec<_> = list.rows.iter().map(|r| (r.data, r.y)).collect();
        rows.sort_by(|a, b| a.1.total_cmp(&b.1));
        rows
    }

    #[test]
    fn removed_row_fades_while_the_rest_close_the_gap() {
        let mut list = ListMotion::default();
        run(&mut list, &[1, 2, 3, 4, 5], 0, 1);
        assert!(!list.is_active());

        run(&mut list, &[1, 3, 4, 5], 0, 2);
        assert!(list.is_active());
        assert!(list.rows.iter().any(|r| r.data == 2 && r.leaving));
        assert!(list.rows.iter().any(|r| r.data == 5 && r.y > 90.0 && r.target_y == 90.0));

        run(&mut list, &[1, 3, 4, 5], 0, 40);
        assert!(!list.is_active());
        assert_eq!(settled_rows(&list), [(1, 0.0), (3, 30.0), (4, 60.0), (5, 90.0)]);
    }

    #[test]
    fn clearing_shows_the_placeholder_only_after_the_rows_left() {
        let mut list = ListMotion::default();
        run(&mut list, &[1, 2, 3], 0, 1);
        run(&mut list, &[], 0, 3);
        assert_eq!((list.rows.len(), list.empty_alpha), (3, 0.0));
        run(&mut list, &[], 0, 40);
        assert_eq!((list.rows.len(), list.empty_alpha, list.is_active()), (0, 1.0, false));
    }

    fn offsets(page: &PageSwitch<char>) -> Vec<(char, f32)> {
        page.leaving.iter().map(|l| (l.page, (page.offset_of(l) * 100.0).round() / 100.0)).collect()
    }

    #[test]
    fn sections_slide_as_one_strip() {
        let mut page = PageSwitch::default();
        page.start('a', (), 1.0);
        assert_eq!((page.offset(), offsets(&page)), (1.0, vec![('a', 0.0)]));
        for _ in 0..6 {
            page.step(0.016);
        }
        let (b, a) = (page.offset(), page.offset_of(&page.leaving[0]));
        assert!(b > 0.0 && b < 1.0 && (b - a - 1.0).abs() < 1e-4);

        // On to c: nothing jumps, b leaves from where it is
        page.start('b', (), 1.0);
        assert!((page.offset_of(&page.leaving[0]) - a).abs() < 1e-4);
        assert!((page.offset_of(&page.leaving[1]) - b).abs() < 1e-4);
        for _ in 0..60 {
            page.step(0.016);
        }
        assert!(!page.is_active() && page.leaving.is_empty() && page.offset() == 0.0);
    }

    #[test]
    fn going_straight_back_reverses_the_slide() {
        let mut page = PageSwitch::default();
        page.start('a', (), 1.0);
        for _ in 0..6 {
            page.step(0.016);
        }
        let a = page.offset_of(&page.leaving[0]);
        page.start('b', (), -1.0);
        assert!((page.offset() - a).abs() < 1e-4, "a turns around where it was");
        assert_eq!(page.leaving.len(), 1);
    }
}
