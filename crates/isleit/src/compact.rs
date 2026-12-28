//! The closed island: what it shows at each length and in each kind of spot.

use hi_core::dock::{Dock, Mark, Placed, Rect};
use hi_core::physics::{IslandPose, compact_look};
use hi_glass::canvas::{Canvas, Color, FontWeight, TextAlign};
use jiff::ZonedDateTime;

use crate::avatar;
use crate::components::{
    BarTone, draw_focus_ring_mini, draw_mini_clock, draw_progress_bar, draw_spectrum_bars, draw_status_led, draw_tabular_time, icons,
};
use crate::island_ui::{HitTarget, IslandAction, IslandUi, format_hm};
use crate::place::dims;
use crate::state::{IslandRuntime, WidgetTab};
use crate::tandem::{Approval, Voice};
use crate::theme::Palette;

pub type Glow = Option<([f32; 3], f32)>;

/// Something going on that the closed island shows, most important first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    Assistant,
    Media,
    Focus,
}

/// A message that takes over the closed island for a while.
pub enum Say<'a> {
    Approval(&'a Approval),
    Drop,
    Toast,
    /// What Tandem is saying.
    Caption(&'a str),
    Listening,
    Working(&'a str, u64),
}

/// Parts of the flat island, by how early they give way as it gets shorter.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Parts {
    face: bool,
    date: bool,
    time: bool,
    meridiem: bool,
    badge: bool,
    status: bool,
}

const PAD: f32 = 12.0;
const FACE_W: f32 = 32.0;
const DATE_W: f32 = 50.0;
const TIME_W: f32 = 64.0;
const MERIDIEM_W: f32 = 22.0;

impl IslandUi {
    /// What is going on, most important first. Whatever comes second moves into the bubble.
    pub fn lives(&self, rt: &IslandRuntime) -> Vec<Live> {
        let mut v = Vec::with_capacity(3);
        if rt.assist.is_active() {
            v.push(Live::Assistant);
        }
        if rt.media.active && rt.media.playing {
            v.push(Live::Media);
        }
        if rt.focus.running {
            v.push(Live::Focus);
        }
        v
    }

    pub fn say<'a>(&self, rt: &'a IslandRuntime) -> Option<Say<'a>> {
        if rt.drop.is_some() {
            return Some(Say::Drop);
        }
        if let Some(a) = rt.assist.approvals.first() {
            return Some(Say::Approval(a));
        }
        if rt.active_toast.is_some() {
            return Some(Say::Toast);
        }
        match rt.assist.voice {
            Voice::Speaking if !rt.assist.caption.is_empty() => return Some(Say::Caption(&rt.assist.caption)),
            Voice::Listening | Voice::Connecting => return Some(Say::Listening),
            _ => {}
        }
        rt.assist.busy.first().map(|b| Say::Working(&b.agent, b.since.elapsed().as_secs()))
    }

    fn status_w(&self, rt: &IslandRuntime) -> f32 {
        match self.lives(rt).first() {
            Some(Live::Media) => 30.0,
            Some(Live::Focus) => 60.0,
            _ => match rt.live_cards.first() {
                Some(card) if !card.value.is_empty() => 48.0,
                Some(_) => 14.0,
                None if !rt.hub.is_empty() => 46.0,
                None if rt.audio.master_peak > 0.02 => 28.0,
                None => 0.0,
            },
        }
    }

    fn badge_w(rt: &IslandRuntime) -> f32 {
        match rt.inbox.unread_count() {
            0 => 0.0,
            1..=9 => 38.0,
            10..=99 => 44.0,
            _ => 50.0,
        }
    }

    fn all_parts(rt: &IslandRuntime) -> Parts {
        Parts { face: true, date: true, time: true, meridiem: rt.settings.clock_12h, badge: true, status: true }
    }

    fn sides(&self, rt: &IslandRuntime, p: Parts) -> (f32, f32, f32) {
        let on = |b: bool, w: f32| if b { w } else { 0.0 };
        let privacy = on(p.date && (rt.privacy.mic_in_use || rt.privacy.cam_in_use), 10.0);
        let left = on(p.face, FACE_W) + on(p.date, DATE_W) + privacy;
        let mid = on(p.time, TIME_W) + on(p.time && p.meridiem, MERIDIEM_W);
        let right = on(p.badge, Self::badge_w(rt)) + on(p.status, self.status_w(rt));
        (left, mid, right)
    }

    /// Length that shows everything.
    pub fn natural_width(&self, rt: &IslandRuntime) -> f32 {
        let (l, m, r) = self.sides(rt, Self::all_parts(rt));
        (l + m + r + PAD * 2.0 + 14.0).clamp(150.0, 380.0)
    }

    /// Drops details one by one until the rest fits.
    fn parts_for(&self, rt: &IslandRuntime, w: f32) -> Parts {
        let mut p = Self::all_parts(rt);
        let fits = |p: Parts| {
            let (l, m, r) = self.sides(rt, p);
            let gaps = [l, m, r].iter().filter(|v| **v > 0.0).count().saturating_sub(1) as f32 * 5.0;
            l + m + r + gaps + PAD * 2.0 <= w + 0.5
        };
        for drop in [
            |p: &mut Parts| p.date = false,
            |p: &mut Parts| p.meridiem = false,
            |p: &mut Parts| p.status = false,
            |p: &mut Parts| p.badge = false,
            |p: &mut Parts| p.face = false,
        ] {
            if fits(p) {
                return p;
            }
            drop(&mut p);
        }
        if fits(p) { p } else { Parts { face: true, ..Parts::default() } }
    }

    /// Size of the closed island and whether it is a filled panel instead of its usual shape.
    pub fn compact_size(&self, rt: &IslandRuntime) -> (f32, f32, bool) {
        let (thick, ..) = compact_look(rt.settings.shape);
        let spot = self.place.spot;
        let flat = !spot.is_side() && !spot.is_corner();
        if let Some(say) = self.say(rt) {
            let text = |s: &str, max: f32| (s.chars().count() as f32 * 7.6 + 66.0).clamp(150.0, max);
            match say {
                Say::Drop => return (380.0, 122.0, true),
                Say::Approval(_) => return if flat { (440.0, 66.0, true) } else { (300.0, 104.0, true) },
                Say::Toast if flat => return (360.0, thick, false),
                Say::Caption(s) if flat => return (text(s, 440.0), thick, false),
                Say::Listening if flat => return (236.0, thick, false),
                Say::Working(..) if flat => return (296.0, thick, false),
                Say::Toast => return (270.0, 60.0, true),
                Say::Caption(s) => return (text(s, 300.0).max(220.0), 60.0, true),
                Say::Listening | Say::Working(..) => {}
            }
        }
        let d = dims(&rt.settings);
        if spot.is_corner() {
            (d.arms.0, d.arms.1, false)
        } else if spot.is_side() {
            (d.upright.0, d.upright.1, false)
        } else {
            (self.flat_len(rt), thick, false)
        }
    }

    /// Length of the flat island: the one the user dragged it to, or whatever its contents need.
    pub fn flat_len(&self, rt: &IslandRuntime) -> f32 {
        let set = rt.settings.compact_len;
        if set > 0.0 { set } else { self.natural_width(rt) }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_compact(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, glow: Glow, r: Rect, alpha: f32) {
        let spot = self.place.spot;
        if self.place.dock.is_some() {
            let travel = self.travel.clamp(0.0, 1.0);
            let flat = !spot.is_side() && !spot.is_corner();
            // Taking it from a flat spot, the full layout gives way to the few marks it travels with
            let still = if flat { (1.0 - travel * 1.7).max(0.0) } else { 0.0 };
            let marks = if flat { ((travel - 0.35) / 0.65).max(0.0) } else { 1.0 };
            if still > 0.01 {
                self.draw_flat(c, rt, pal, glow, r, alpha * still);
                self.hits.clear();
            }
            if marks > 0.01 {
                for m in [Mark::Day, Mark::Date, Mark::Dot, Mark::Hour, Mark::Colon, Mark::Minute, Mark::Face] {
                    if let Some(p) = self.place.mark(m) {
                        self.draw_mark(c, rt, pal, m, p, alpha * marks);
                    }
                }
            }
            return;
        }
        match self.say(rt) {
            Some(Say::Drop) => return self.draw_drop(c, rt, pal, r, alpha),
            Some(Say::Approval(a)) => return self.draw_approval(c, pal, a, r, alpha),
            Some(Say::Toast) => return self.draw_toast(c, rt, pal, glow, r, alpha),
            Some(Say::Caption(s)) => return self.draw_caption(c, pal, s, r, alpha),
            Some(Say::Listening) if !spot.is_side() && !spot.is_corner() => return self.draw_listening(c, rt, pal, r, alpha),
            Some(Say::Working(who, secs)) if !spot.is_side() && !spot.is_corner() => {
                return self.draw_working(c, rt, pal, who, secs, r, alpha);
            }
            _ => {}
        }
        if spot.is_side() || spot.is_corner() {
            self.draw_bent(c, rt, pal, r, alpha);
        } else {
            self.draw_flat(c, rt, pal, glow, r, alpha);
        }
    }

    fn whole(&mut self, r: Rect, action: IslandAction) {
        self.hits.push(HitTarget { x: r.x, y: r.y, w: r.w, h: r.h, action, slider: None });
    }

    fn draw_face(&mut self, c: &mut Canvas<'_>, cx: f32, cy: f32, k: f32, alpha: f32) {
        self.face_at = (cx, cy);
        self.avatar.draw(c, cx, cy, k, alpha);
    }

    /// Side and corner spots. The face sits at the bend, or at the foot of the upright island.
    fn draw_bent(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, r: Rect, alpha: f32) {
        let spot = self.place.spot;
        let d = dims(&rt.settings);
        self.whole(r, IslandAction::ExpandOrCollapse);
        let (wx, wy) = spot.walls();
        let arm = compact_look(rt.settings.shape).0;
        let bend = (
            if wx > 0.0 { r.x + r.w - arm * 0.5 } else { r.x + arm * 0.5 },
            if wy > 0.0 { r.y + r.h - arm * 0.5 } else { r.y + arm * 0.5 },
        );
        let listening = matches!(rt.assist.voice, Voice::Listening | Voice::Connecting);
        let marks = Dock::resting_marks(&d, spot);
        // Marks are placed around the island's center of mass; its bounding box gives that back
        let center = if spot.is_corner() {
            let face = marks[Mark::Face as usize];
            (bend.0 - face.x, bend.1 - face.y)
        } else {
            (r.x + r.w * 0.5, r.y + r.h * 0.5)
        };
        let show = |m: Mark| match m {
            Mark::Face | Mark::Dot => true,
            Mark::Day | Mark::Date => !listening && (!spot.is_corner() || r.h >= arm + 44.0),
            _ if listening => false,
            // Short arms keep only the face
            _ if spot.is_corner() => r.w >= arm + 62.0,
            _ => r.h >= 84.0,
        };
        for m in [Mark::Day, Mark::Date, Mark::Dot, Mark::Hour, Mark::Colon, Mark::Minute, Mark::Face] {
            if show(m) {
                let mut p = marks[m as usize];
                if spot.is_side() && r.h < 84.0 && matches!(m, Mark::Face | Mark::Dot) {
                    p.y = 0.0;
                }
                self.draw_mark(c, rt, pal, m, Placed { x: p.x + center.0, y: p.y + center.1, ..p }, alpha);
            }
        }
        if listening {
            let level = rt.assist.level;
            let col = pal.accent.with_alpha(alpha);
            let bar = |i: usize| 3.0 + 14.0 * level.max(0.08) * (i as f32 * 1.3 + self.clock_phase * 5.0).sin().abs();
            if spot.is_corner() {
                let n = ((r.w - arm - 10.0) / 7.0).max(0.0) as usize;
                for i in 0..n {
                    let x = bend.0 - wx * (arm * 0.5 + 7.0 + i as f32 * 7.0);
                    c.fill_round_rect(x - 1.5, bend.1 - bar(i) * 0.5, 3.0, bar(i), 1.5, col);
                }
            }
            let n = ((r.h - arm - 10.0) / 7.0).max(0.0) as usize;
            for i in 0..n {
                let y = if spot.is_corner() { bend.1 - wy * (arm * 0.5 + 7.0 + i as f32 * 7.0) } else { r.y + 14.0 + i as f32 * 7.0 };
                c.fill_round_rect(r.x.max(bend.0 - arm * 0.5) + arm * 0.5 - bar(i + 3) * 0.5, y - 1.5, bar(i + 3), 3.0, 1.5, col);
            }
        }
        // The face opens Tandem; a dot on it says something is unread
        let face = marks[if d.face { Mark::Face } else { Mark::Dot } as usize];
        let (fx, fy) = if spot.is_side() && r.h < 84.0 { center } else { (face.x + center.0, face.y + center.1) };
        if rt.inbox.unread_count() > 0 {
            draw_status_led(c, fx + 11.0, fy - 9.5, 2.8, pal.accent.with_alpha(alpha));
        } else if rt.privacy.mic_in_use || rt.privacy.cam_in_use {
            draw_status_led(c, fx + 11.0, fy - 9.5, 2.6, if rt.privacy.cam_in_use { pal.green } else { pal.danger }.with_alpha(alpha));
        }
        if rt.assist.online {
            self.hits.push(HitTarget { x: fx - 15.0, y: fy - 15.0, w: 30.0, h: 30.0, action: IslandAction::FaceClicked, slider: None });
        }
    }

    fn draw_mark(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, mark: Mark, p: Placed, alpha: f32) {
        let a = alpha * p.alpha;
        if a < 0.01 {
            return;
        }
        if mark == Mark::Face && !rt.assist.online {
            let now = ZonedDateTime::now();
            let (big, accent) = (pal.big_text.with_alpha(pal.big_text.a * a), pal.accent.with_alpha(a));
            draw_mini_clock(c, p.x, p.y, 6.8 * p.scale, now.hour(), now.minute(), self.time_secs, big, accent, pal.is_dark);
            return;
        }
        if mark == Mark::Face {
            self.draw_face(c, p.x, p.y, p.scale * ((compact_look(rt.settings.shape).0 - 5.0) / avatar::SIZE).min(1.0), a);
            return;
        }
        c.set_warp(p.x, p.y, p.warp);
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let now = ZonedDateTime::now();
        let (hhmm, _) = format_hm(now.hour(), now.minute(), rt.settings.clock_12h);
        let size = if p.scale > 0.95 { 13.5 } else { 11.75 };
        let digits = |c: &mut Canvas<'_>, s: &str| {
            draw_tabular_time(c, &pal.display_font, s, p.x - 30.0, p.y - 12.0, 60.0, 24.0, size, FontWeight::Bold, big, big, None, 1.0, 1.0, TextAlign::Center);
        };
        match mark {
            Mark::Hour => digits(c, &hhmm[..2]),
            Mark::Minute => digits(c, &hhmm[3..5]),
            Mark::Colon => digits(c, ":"),
            Mark::Dot => draw_status_led(c, p.x, p.y, 3.4 * p.scale, pal.accent.with_alpha(a)),
            Mark::Day => {
                let s = now.strftime("%a").to_string();
                c.draw_text_font(&pal.ui_font, &s, p.x - 20.0, p.y - 10.0, 40.0, 20.0, 10.5, FontWeight::Medium, small, TextAlign::Center);
            }
            Mark::Date => {
                let s = now.strftime("%d").to_string();
                c.draw_text_font(&pal.ui_font, &s, p.x - 20.0, p.y - 10.0, 40.0, 20.0, 11.0, FontWeight::SemiBold, big, TextAlign::Center);
            }
            Mark::Face => {}
        }
        c.reset_transform();
    }

    fn draw_flat(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, glow: Glow, r: Rect, alpha: f32) {
        let (px, py, pw, ph) = (r.x, r.y, r.w, r.h);
        let cy = py + ph * 0.5;
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        let accent = pal.accent.with_alpha(alpha);
        let now = ZonedDateTime::now();
        let (hhmm, mer) = format_hm(now.hour(), now.minute(), rt.settings.clock_12h);
        let parts = self.parts_for(rt, pw);
        self.whole(r, IslandAction::ExpandOrCollapse);

        let mut left = px + PAD;
        if parts.face {
            let fx = if parts.time { left + 13.0 } else { px + pw * 0.5 };
            if rt.settings.face && rt.assist.online {
                self.draw_face(c, fx, cy, ((ph - 5.0) / avatar::SIZE).min(1.0), alpha);
            } else {
                draw_mini_clock(c, fx, cy, 6.8, now.hour(), now.minute(), self.time_secs, big, accent, pal.is_dark);
            }
            if rt.assist.online {
                self.hits.push(HitTarget { x: fx - 16.0, y: py, w: 32.0, h: ph, action: IslandAction::FaceClicked, slider: None });
            }
            left += FACE_W;
        }
        if parts.date {
            if rt.privacy.mic_in_use || rt.privacy.cam_in_use {
                let col = if rt.privacy.cam_in_use { pal.green } else { pal.danger };
                draw_status_led(c, left + 3.0, cy, 2.8, col.with_alpha(alpha));
                left += 10.0;
            }
            let date = now.strftime("%a %d").to_string();
            c.draw_text_font(&pal.ui_font, &date, left, py, DATE_W + 4.0, ph, 11.0, FontWeight::Medium, small, TextAlign::Left);
            left += DATE_W;
        }

        let mut right = px + pw - PAD - 2.0;
        if parts.status {
            right -= self.draw_status(c, rt, pal, right, py, ph, alpha);
        }
        let badge = if parts.badge { Self::badge_w(rt) } else { 0.0 };
        let badge_x = right - badge + 2.0;
        right -= badge;

        if parts.time {
            let w = TIME_W + if parts.meridiem { MERIDIEM_W } else { 0.0 };
            // Centered, unless a side needs the room
            let x = (px + (pw - w) * 0.5).max(left + 2.0).min((right - w - 2.0).max(left + 2.0));
            let colon = (0.38 + 0.62 * (0.5 + 0.5 * self.clock_phase.cos())) * alpha;
            let tw = draw_tabular_time(
                c,
                &pal.display_font,
                &hhmm,
                x,
                py,
                TIME_W,
                ph,
                13.5,
                FontWeight::Bold,
                big,
                accent.with_alpha(colon),
                glow,
                self.min_flip,
                1.0,
                TextAlign::Center,
            );
            if let Some(m) = mer.filter(|_| parts.meridiem) {
                let mx = x + (TIME_W + tw) * 0.5 + 3.0;
                c.draw_text_font(&pal.ui_font, m, mx, py + 1.0, 22.0, ph, 9.0, FontWeight::SemiBold, small, TextAlign::Left);
            }
        }
        if badge > 0.0 {
            self.draw_badge(c, rt, pal, badge_x, py, badge - 4.0, ph, alpha);
        }
    }

    /// The live status at the right end. Returns the width it took.
    #[allow(clippy::too_many_arguments)]
    fn draw_status(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, right: f32, py: f32, ph: f32, alpha: f32) -> f32 {
        let cy = py + ph * 0.5;
        let accent = pal.accent.with_alpha(alpha);
        let used = self.status_w(rt);
        match self.lives(rt).first() {
            Some(Live::Media) => draw_spectrum_bars(c, right - 24.0, cy, 24.0, 13.0, &self.spectrum[..5], accent),
            Some(Live::Focus) => {
                draw_focus_ring_mini(c, right - 7.0, cy, 6.0, pal, alpha);
                c.draw_liquid_arc(right - 7.0, cy, 6.0, -90.0, rt.focus.progress() * 360.0, 1.8, accent);
                let left = rt.focus.formatted_remaining();
                let big = pal.big_text.with_alpha(alpha);
                draw_tabular_time(c, &pal.display_font, &left, right - 58.0, py, 42.0, ph, 10.5, FontWeight::SemiBold, big, accent, None, 1.0, 1.0, TextAlign::Right);
            }
            _ => {
                if let Some(card) = rt.live_cards.first() {
                    let ac = card.accent.as_deref().map(|h| Color::from_hex(h, alpha)).unwrap_or_else(|| pal.gold.with_alpha(alpha));
                    draw_status_led(c, right - 4.0, cy, 3.2, ac);
                    let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
                    c.draw_text_font(&pal.display_font, &card.value, right - 56.0, py, 46.0, ph, 10.5, FontWeight::SemiBold, small, TextAlign::Right);
                } else if let Some(act) = rt.hub.activities().first() {
                    let gold = pal.gold.with_alpha(alpha);
                    draw_status_led(c, right - 4.0, cy, 3.2, gold);
                    let pct = format!("{}%", (act.progress * 100.0).round() as i32);
                    let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
                    c.draw_text_font(&pal.display_font, &pct, right - 50.0, py, 40.0, ph, 10.5, FontWeight::SemiBold, small, TextAlign::Right);
                } else if used > 0.0 {
                    draw_spectrum_bars(c, right - 22.0, cy, 22.0, 12.0, &self.spectrum[..4], accent);
                }
            }
        }
        used
    }

    /// Unread notifications; a click opens the Inbox.
    #[allow(clippy::too_many_arguments)]
    fn draw_badge(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, x: f32, py: f32, w: f32, ph: f32, alpha: f32) {
        use hi_glass::canvas::GlassKind;
        let unread = rt.inbox.unread_count();
        let text = if unread > 99 { "99+".to_string() } else { unread.to_string() };
        let y = py + (ph - 18.0) * 0.5;
        let hov = self.is_hovered(x, y, w, 18.0);
        c.draw_liquid_glass_box(x, y, w, 18.0, 9.0, pal.accent, GlassKind::Jewel, if hov { 0.75 } else { 0.45 }, pal.is_dark, if hov { 0.72 } else { 0.52 } * alpha);
        let ink = pal.on_accent().with_alpha(alpha);
        icons::draw(c, icons::BELL, x + 5.0, y + 3.0, 12.0, ink);
        c.draw_text_font(&pal.display_font, &text, x + 17.0, y, w - 21.0, 18.0, 9.5, FontWeight::Bold, ink, TextAlign::Center);
        self.hits.push(HitTarget { x: x - 2.0, y: py, w: w + 4.0, h: ph, action: IslandAction::OpenTab(WidgetTab::Inbox), slider: None });
    }

    fn draw_toast(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, glow: Glow, r: Rect, alpha: f32) {
        let Some((toast, expires)) = &rt.active_toast else { return };
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        let tint = toast.accent.as_deref().filter(|_| rt.settings.takes_colors()).map(|h| Color::from_hex(h, alpha)).unwrap_or(pal.accent.with_alpha(alpha));
        let tall = r.h > 48.0;
        let cy = if tall { r.y + 20.0 } else { r.y + r.h * 0.5 };
        if rt.active_toast_tab == Some(WidgetTab::Inbox) {
            icons::draw(c, icons::BELL, r.x + 13.0, (cy - 6.5).round(), 13.0, tint);
        } else {
            draw_status_led(c, r.x + 18.0, cy, 4.2 * (0.72 + 0.28 * (self.clock_phase * 1.6).sin().abs()), tint);
        }
        let has_value = !toast.value.trim().is_empty();
        if tall {
            c.draw_glow_text_font(&pal.display_font, &toast.title, r.x + 32.0, r.y + 9.0, r.w - 46.0, 20.0, 12.0, FontWeight::SemiBold, big, glow, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, &toast.value, r.x + 32.0, r.y + 28.0, r.w - 46.0, 18.0, 11.0, FontWeight::Medium, small, TextAlign::Left);
        } else {
            let title_w = if has_value { r.w * 0.40 } else { r.w - 44.0 };
            c.draw_glow_text_font(&pal.display_font, &toast.title, r.x + 30.0, r.y, title_w, r.h, 11.8, FontWeight::SemiBold, big, glow, TextAlign::Left);
            c.draw_text_font(&pal.ui_font, &toast.value, r.x + 34.0 + title_w, r.y, r.w - 48.0 - title_w, r.h, 11.0, FontWeight::Medium, small, TextAlign::Right);
        }
        let left = expires.saturating_duration_since(std::time::Instant::now()).as_secs_f32();
        let ratio = (left / (toast.duration_ms.max(1) as f32 / 1000.0)).clamp(0.0, 1.0);
        draw_progress_bar(c, r.x + 20.0, r.y + r.h - 5.0, r.w - 40.0, 2.5, ratio, BarTone::Accent, pal, alpha);
        self.whole(r, IslandAction::ToastClicked);
    }

    fn draw_caption(&mut self, c: &mut Canvas<'_>, pal: &Palette, text: &str, r: Rect, alpha: f32) {
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        self.whole(r, IslandAction::OpenTab(WidgetTab::Tandem));
        self.draw_face(c, r.x + 27.0, r.y + r.h * 0.5, ((r.h - 5.0) / avatar::SIZE).min(1.25), alpha);
        if r.h > 48.0 {
            c.push_clip_rect(r.x, r.y + 6.0, r.w, r.h - 12.0);
            self.draw_wrapped(c, &pal.ui_font, text, r.x + 52.0, r.y + 11.0, r.w - 66.0, 12.0, 18.0, 2, big);
            c.pop_clip_rect();
        } else {
            c.draw_text_font(&pal.ui_font, text, r.x + 52.0, r.y, r.w - 66.0, r.h, 12.0, FontWeight::SemiBold, big, TextAlign::Left);
        }
    }

    fn draw_listening(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, r: Rect, alpha: f32) {
        self.whole(r, IslandAction::FaceClicked);
        let cy = r.y + r.h * 0.5;
        self.draw_face(c, r.x + 27.0, cy, ((r.h - 5.0) / avatar::SIZE).min(1.25), alpha);
        let level = if rt.assist.muted { 0.0 } else { rt.assist.level.max(0.05) };
        let (x, w) = (r.x + 54.0, r.w - 96.0);
        let n = (w / 7.0) as usize;
        for i in 0..n {
            let arch = (std::f32::consts::PI * (i as f32 + 0.5) / n as f32).sin();
            let h = 3.0 + 15.0 * level * arch * (i as f32 * 0.9 + self.clock_phase * 6.0).sin().abs();
            c.fill_round_rect(x + i as f32 * 7.0, cy - h * 0.5, 3.0, h, 1.5, pal.accent.with_alpha(alpha));
        }
        let icon = if rt.assist.muted { icons::MIC_OFF } else { icons::MIC };
        icons::draw(c, icon, r.x + r.w - 30.0, cy - 7.0, 14.0, pal.small_text.with_alpha(alpha));
        self.hits.push(HitTarget { x: r.x + r.w - 38.0, y: r.y, w: 34.0, h: r.h, action: IslandAction::AssistMute, slider: None });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_working(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, who: &str, secs: u64, r: Rect, alpha: f32) {
        self.whole(r, IslandAction::OpenTab(WidgetTab::Tandem));
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        self.draw_face(c, r.x + 27.0, r.y + r.h * 0.5, ((r.h - 5.0) / avatar::SIZE).min(1.25), alpha);
        let name = if rt.assist.busy.len() > 1 { format!("{who} +{}", rt.assist.busy.len() - 1) } else { who.to_string() };
        let nw = c.measure_text_width(&pal.ui_font, &name, 12.0, FontWeight::SemiBold).min(90.0);
        c.draw_text_font(&pal.ui_font, &name, r.x + 52.0, r.y, 94.0, r.h, 12.0, FontWeight::SemiBold, big, TextAlign::Left);
        let time = format!("{}:{:02}", secs / 60, secs % 60);
        c.draw_text_font(&pal.ui_font, &time, r.x + 60.0 + nw, r.y, 60.0, r.h, 11.5, FontWeight::Medium, small, TextAlign::Left);
        self.draw_stop(c, pal, r.x + r.w - 72.0, r.y + (r.h - 24.0) * 0.5, alpha);
    }

    pub fn draw_stop(&mut self, c: &mut Canvas<'_>, pal: &Palette, x: f32, y: f32, alpha: f32) {
        let hov = self.is_hovered(x, y, 64.0, 24.0);
        c.fill_round_rect(x, y, 64.0, 24.0, 12.0, pal.accent.with_alpha(if hov { 0.34 } else { 0.22 } * alpha));
        c.fill_round_rect(x + 12.0, y + 8.0, 8.0, 8.0, 2.0, pal.accent.with_alpha(alpha));
        c.draw_text_font(&pal.ui_font, "Stop", x + 25.0, y, 36.0, 24.0, 11.0, FontWeight::SemiBold, pal.accent.with_alpha(alpha), TextAlign::Left);
        self.hits.push(HitTarget { x, y: y - 2.0, w: 64.0, h: 28.0, action: IslandAction::AssistStop, slider: None });
    }

    fn draw_approval(&mut self, c: &mut Canvas<'_>, pal: &Palette, a: &Approval, r: Rect, alpha: f32) {
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        self.whole(r, IslandAction::OpenTab(WidgetTab::Tandem));
        let wide = r.w > 380.0;
        let face_y = if wide { r.y + r.h * 0.5 } else { r.y + 32.0 };
        self.draw_face(c, r.x + 33.0, face_y, 1.5, alpha);
        let text_w = if wide { r.w - 62.0 - 158.0 } else { r.w - 76.0 };
        let y = if wide { r.y + r.h * 0.5 - 26.0 } else { r.y + 9.0 };
        c.draw_text_font(&pal.ui_font, &format!("{}: {}", a.agent, a.title), r.x + 62.0, y, text_w, 18.0, 11.0, FontWeight::Medium, small, TextAlign::Left);
        let whole = self.draw_wrapped(c, &pal.ui_font, &a.detail, r.x + 62.0, y + 18.0, text_w, 11.5, 15.0, 2, big);
        let (bx, by) = if wide { (r.x + r.w - 154.0, r.y + (r.h - 30.0) * 0.5) } else { (r.x + r.w - 154.0, r.y + r.h - 42.0) };
        self.draw_decision(c, pal, bx, by, &a.id, whole, alpha);
    }

    /// Deny and Allow, 142 px wide together. Unless the `whole` request is on screen, the second button opens
    /// more of it instead of allowing it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_decision(&mut self, c: &mut Canvas<'_>, pal: &Palette, x: f32, y: f32, id: &str, whole: bool, alpha: f32) {
        for (i, (label, allow)) in [("Deny", false), (if whole { "Allow" } else { "Details" }, true)].into_iter().enumerate() {
            let bx = x + i as f32 * 73.0;
            let hov = self.is_hovered(bx, y, 68.0, 30.0);
            let (fill, ink) = if allow {
                (pal.accent.with_alpha(if hov { 1.0 } else { 0.88 } * alpha), pal.on_accent().with_alpha(alpha))
            } else {
                (pal.big_text.with_alpha(if hov { 0.24 } else { 0.15 } * alpha), pal.big_text.with_alpha(alpha))
            };
            c.fill_round_rect(bx, y, 68.0, 30.0, 15.0, fill);
            c.draw_text_font(&pal.ui_font, label, bx, y, 68.0, 30.0, 11.5, FontWeight::SemiBold, ink, TextAlign::Center);
            let action = if allow && !whole { IslandAction::AssistReview } else { IslandAction::AssistDecide(id.to_string(), allow) };
            self.hits.push(HitTarget { x: bx, y, w: 68.0, h: 30.0, action, slider: None });
        }
    }

    /// Draws at most `lines` lines of `text`, broken between words where it can be. What does not fit ends in
    /// an ellipsis; returns true when everything did.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wrapped(&self, c: &mut Canvas<'_>, font: &str, text: &str, x: f32, y: f32, w: f32, size: f32, pitch: f32, lines: usize, col: Color) -> bool {
        let rows = wrap(text, lines, |s| c.measure_text_width(font, s, size, FontWeight::Medium) <= w);
        for (i, row) in rows.0.iter().enumerate() {
            c.draw_text_font(font, row, x, y + i as f32 * pitch, w + 6.0, pitch, size, FontWeight::Medium, col, TextAlign::Left);
        }
        rows.1
    }

    /// Where the bubble with the second live thing goes when it is fully out, and its size.
    pub fn bubble_rect(&self, rt: &IslandRuntime) -> Option<Rect> {
        let out = self.bubble.value.clamp(0.0, 1.0);
        if out < 0.02 || self.place.dock.is_some() {
            return None;
        }
        let r = self.rest;
        let spot = self.place.spot;
        let d = compact_look(rt.settings.shape).0;
        let (wx, _) = spot.walls();
        let size = d * (0.5 + 0.5 * out);
        let (cx, cy) = if spot.is_side() {
            (r.x + r.w * 0.5, r.y + r.h - d * 0.5 + (d + 8.0) * out)
        } else {
            let far = if wx > 0.0 { r.x + d * 0.5 - (d + 8.0) * out } else { r.x + r.w - d * 0.5 + (d + 8.0) * out };
            let y = if spot.walls().1 > 0.0 { r.y + r.h - d * 0.5 } else { r.y + d * 0.5 };
            (far, y)
        };
        Some(Rect::new(cx - size * 0.5, cy - size * 0.5, size, size))
    }

    pub fn wants_bubble(&self, rt: &IslandRuntime) -> bool {
        rt.pose == IslandPose::Compact
            && self.place.dock.is_none()
            && self.lives(rt).len() > 1
            && !matches!(self.say(rt), Some(Say::Drop | Say::Approval(_) | Say::Toast | Say::Caption(_)))
    }

    pub fn draw_bubble(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, surface: Color, alpha: f32) {
        let Some(b) = self.bubble_rect(rt) else { return };
        let Some(live) = self.bubble_shows else { return };
        let (cx, cy, r) = (b.x + b.w * 0.5, b.y + b.h * 0.5, b.w * 0.5);
        c.fill_round_rect(b.x, b.y, b.w, b.h, r, surface);
        if let Some([br, bg, bb, w]) = Palette::border(&rt.settings) {
            c.draw_arc(cx, cy, r - w * 0.5, 0.0, 359.8, w, Color::rgba(br, bg, bb, alpha));
        }
        let accent = pal.accent.with_alpha(alpha);
        match live {
            Live::Focus => {
                let ring = r - 4.5;
                c.draw_arc(cx, cy, ring, 0.0, 359.8, 2.4, pal.track().with_alpha(pal.track().a * alpha));
                c.draw_arc(cx, cy, ring, -90.0, (rt.focus.progress() * 360.0).clamp(1.0, 359.8), 2.4, accent);
                let mins = rt.focus.formatted_remaining();
                let mins = mins.split(':').next().unwrap_or("").to_string();
                c.draw_text_font(&pal.display_font, &mins, b.x, b.y, b.w, b.h, 10.5, FontWeight::Bold, pal.big_text.with_alpha(alpha), TextAlign::Center);
            }
            Live::Media => draw_spectrum_bars(c, cx - 8.0, cy, 16.0, 14.0, &self.spectrum[..3], accent),
            Live::Assistant => self.draw_face(c, cx, cy, (r * 2.0 - 4.0) / avatar::SIZE, alpha),
        }
        let tab = match live {
            Live::Focus => WidgetTab::Focus,
            Live::Media => WidgetTab::Media,
            Live::Assistant => WidgetTab::Tandem,
        };
        self.hits.push(HitTarget { x: b.x, y: b.y, w: b.w, h: b.h, action: IslandAction::OpenTab(tab), slider: None });
    }
}

/// Splits `text` into at most `lines` rows that satisfy `fits`, and whether all of it is there.
fn wrap(text: &str, lines: usize, mut fits: impl FnMut(&str) -> bool) -> (Vec<String>, bool) {
    let mut rows = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() && rows.len() < lines {
        if fits(rest) {
            rows.push(rest.to_string());
            return (rows, true);
        }
        let last = rows.len() + 1 == lines;
        let mut end = 0;
        let mut space = 0;
        for (at, ch) in rest.char_indices() {
            let next = at + ch.len_utf8();
            let row = if last { format!("{}\u{2026}", &rest[..next]) } else { rest[..next].trim_end().to_string() };
            if !fits(&row) {
                break;
            }
            end = next;
            if ch.is_whitespace() {
                space = at;
            }
        }
        if last {
            rows.push(format!("{}\u{2026}", rest[..end].trim_end()));
            return (rows, false);
        }
        // A word longer than the row is split
        let cut = if rest[end..].starts_with(char::is_whitespace) { end } else if space > 0 { space } else { end.max(rest.chars().next().map_or(1, char::len_utf8)) };
        rows.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    let done = rest.is_empty();
    (rows, done)
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn long_requests_are_never_cut_without_saying_so() {
        let ten = |s: &str| s.chars().count() <= 10;
        assert_eq!(wrap("git status", 2, ten), (vec!["git status".into()], true));
        assert_eq!(wrap("git push origin main", 2, ten), (vec!["git push".into(), "origin ma\u{2026}".into()], false));
        assert_eq!(wrap("git push origin main", 3, ten), (vec!["git push".into(), "origin".into(), "main".into()], true));
        assert_eq!(wrap("abcdefghijklmno", 2, ten), (vec!["abcdefghij".into(), "klmno".into()], true));
        let (rows, whole) = wrap("rm -rf /some/very/long/path && echo done", 2, ten);
        assert!(!whole && rows.iter().all(|r| ten(r)) && rows[1].ends_with('\u{2026}'), "{rows:?}");
    }
}
