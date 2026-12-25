//! The assistant and screen sections, and the tray that opens when something is dropped on the island.

use std::path::PathBuf;

use hi_core::dock::Rect;
use hi_glass::canvas::{Canvas, Color, FontWeight, TextAlign};

use crate::compact::Glow;
use crate::components::{
    draw_circle_glass_btn, draw_divider, draw_glass_card, draw_input_field, draw_row_hover, draw_status_led, icons,
};
use crate::island_ui::{HitTarget, IslandAction, IslandUi};
use crate::screen::{APPS, site_name};
use crate::state::IslandRuntime;
use crate::tandem::{AGENTS, Voice};
use crate::theme::Palette;

/// Text field that has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Note,
    Ask,
    Link,
}

/// What is being dropped.
#[derive(Clone, Debug, PartialEq)]
pub enum Dropped {
    Files(Vec<PathBuf>),
    Link(String),
    Text(String),
}

/// What to do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Ask,
    Keep,
    Watch,
    Shrink,
    Zip,
    CopyPath,
    CopyText,
    Note,
}

impl Choice {
    fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask Tandem",
            Self::Keep => "Keep here",
            Self::Watch => "Watch here",
            Self::Shrink => "Shrink",
            Self::Zip => "Zip",
            Self::CopyPath => "Copy path",
            Self::CopyText => "Copy",
            Self::Note => "Save note",
        }
    }

    fn icon(self) -> icons::IconDef {
        match self {
            Self::Ask => icons::MESSAGE_SQUARE,
            Self::Keep => icons::PIN,
            Self::Watch => icons::PLAY,
            Self::Shrink => icons::CHEVRON_DOWN,
            Self::Zip => icons::LAYERS,
            Self::CopyPath | Self::CopyText => icons::COPY,
            Self::Note => icons::FILE,
        }
    }
}

fn has_ext(p: &std::path::Path, list: &[&str]) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub fn is_video(p: &std::path::Path) -> bool {
    has_ext(p, &["mp4", "webm", "mov", "m4v", "mkv", "ogv"])
}

pub fn is_picture(p: &std::path::Path) -> bool {
    has_ext(p, &["png", "jpg", "jpeg", "bmp"])
}

impl Dropped {
    pub fn choices(&self, tandem: bool) -> Vec<Choice> {
        let mut v = match self {
            Self::Files(f) => match f.as_slice() {
                [one] if is_video(one) => vec![Choice::Watch, Choice::Keep, Choice::CopyPath],
                [one] if is_picture(one) => vec![Choice::Keep, Choice::Shrink, Choice::CopyPath],
                [_] => vec![Choice::Keep, Choice::CopyPath],
                _ => vec![Choice::Keep, Choice::Zip],
            },
            Self::Link(_) => vec![Choice::Watch, Choice::Note, Choice::CopyText],
            Self::Text(_) => vec![Choice::Note, Choice::CopyText],
        };
        if tandem {
            v.insert(0, Choice::Ask);
        }
        v
    }

    fn label(&self) -> (String, String) {
        let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match self {
            Self::Files(f) => match f.as_slice() {
                [one] => {
                    let size = std::fs::metadata(one).ok().filter(|m| m.is_file()).map(|m| hi_core::stores::format_bytes(m.len()));
                    (name(one), size.unwrap_or_else(|| "Folder".into()))
                }
                many => (format!("{} files", many.len()), many.iter().take(3).map(name).collect::<Vec<_>>().join(", ")),
            },
            Self::Link(url) => ("Link".into(), url.trim_start_matches("https://").trim_start_matches("http://").to_string()),
            Self::Text(t) => ("Text".into(), t.split_whitespace().take(24).collect::<Vec<_>>().join(" ")),
        }
    }
}

/// Something held over the island, or just dropped on it.
#[derive(Clone, Debug)]
pub struct Drop {
    pub what: Dropped,
    label: (String, String),
    pub choices: Vec<Choice>,
}

impl Drop {
    pub fn new(what: Dropped, tandem: bool) -> Self {
        Self { label: what.label(), choices: what.choices(tandem), what }
    }
}

impl IslandUi {
    pub fn draw_drop(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, r: Rect, alpha: f32) {
        let Some(drop) = &rt.drop else { return };
        let big = pal.big_text.with_alpha(pal.big_text.a * alpha);
        let small = pal.small_text.with_alpha(pal.small_text.a * alpha);
        let tx = if rt.assist.online { r.x + 66.0 } else { r.x + 18.0 };
        if rt.assist.online {
            self.avatar.draw(c, r.x + 34.0, r.y + 30.0, 1.45, alpha);
        }
        c.draw_text_font(&pal.ui_font, &drop.label.0, tx, r.y + 11.0, r.w - 84.0, 20.0, 13.0, FontWeight::SemiBold, big, TextAlign::Left);
        c.draw_text_font(&pal.ui_font, &drop.label.1, tx, r.y + 29.0, r.w - 84.0, 18.0, 11.0, FontWeight::Medium, small, TextAlign::Left);
        let n = drop.choices.len() as f32;
        let gap = 7.0;
        let w = (r.w - 28.0 - gap * (n - 1.0)) / n;
        let y = r.y + 58.0;
        for (i, choice) in drop.choices.iter().enumerate() {
            let x = r.x + 14.0 + i as f32 * (w + gap);
            let hov = self.is_hovered(x - gap * 0.5, y - 4.0, w + gap, 58.0);
            let (fill, ink) = if hov {
                (pal.accent.with_alpha(alpha), pal.on_accent().with_alpha(alpha))
            } else {
                (pal.big_text.with_alpha(0.11 * alpha), big)
            };
            c.fill_round_rect(x, y, w, 50.0, 12.0, fill);
            icons::draw(c, choice.icon(), x + (w - 15.0) * 0.5, y + 8.0, 15.0, if hov { ink } else { pal.accent.with_alpha(alpha) });
            c.draw_text_font(&pal.ui_font, choice.label(), x + 2.0, y + 26.0, w - 4.0, 18.0, 10.5, FontWeight::SemiBold, ink, TextAlign::Center);
            self.hits.push(HitTarget { x: x - gap * 0.5, y: y - 4.0, w: w + gap, h: 58.0, action: IslandAction::DropTo(*choice), slider: None });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_field(&mut self, c: &mut Canvas<'_>, field: Field, hint: &str, x: f32, y: f32, w: f32, pal: &Palette, a: f32, focus: IslandAction, send: IslandAction) {
        const H: f32 = 30.0;
        draw_input_field(c, x, y, w, H, pal, a);
        let active = self.typing == Some(field);
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let room = w - 50.0;
        c.push_clip_rect(x + 8.0, y, room + 4.0, H);
        if active {
            // The end of the text stays in view while typing
            let full = c.measure_text_width(&pal.ui_font, &self.draft, 12.0, FontWeight::Medium);
            let shift = (full - room + 6.0).max(0.0);
            c.draw_text_font(&pal.ui_font, &self.draft, x + 11.0 - shift, y, full + 20.0, H, 12.0, FontWeight::Medium, big, TextAlign::Left);
            if (self.clock_phase * 1.8).sin() >= -0.2 {
                c.fill_round_rect(x + 12.0 - shift + full, y + 8.0, 1.6, H - 16.0, 0.8, pal.accent.with_alpha(a));
            }
        } else {
            let small = pal.small_text.with_alpha(pal.small_text.a * a);
            c.draw_text_font(&pal.ui_font, hint, x + 11.0, y, room, H, 12.0, FontWeight::Medium, small, TextAlign::Left);
        }
        c.pop_clip_rect();
        self.hits.push(HitTarget { x, y, w, h: H, action: focus, slider: None });
        let ready = active && !self.draft.trim().is_empty();
        let bx = x + w - H + 2.0;
        let fill = if ready { pal.accent.with_alpha(a) } else { pal.big_text.with_alpha(0.12 * a) };
        c.fill_round_rect(bx, y + 2.0, H - 4.0, H - 4.0, (H - 4.0) * 0.5, fill);
        let ink = if ready { pal.on_accent().with_alpha(a) } else { pal.muted_text.with_alpha(pal.muted_text.a * a) };
        icons::draw(c, icons::CHEVRON_UP, bx + 6.0, y + 7.5, 14.0, ink);
        if ready {
            self.hits.push(HitTarget { x: bx - 2.0, y, w: H, h: H, action: send, slider: None });
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_tab_tandem(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, glow: Glow, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        let t = &rt.assist;
        // No agent is there while Tandem is closed
        let tx = if t.online { x + 56.0 } else { x + 2.0 };
        if t.online {
            self.avatar.draw(c, x + 23.0, y + 21.0, 1.6, a);
        }
        let status = match (t.online, t.voice) {
            (false, _) if !t.installed => "Not installed".to_string(),
            (false, _) => "Not running".to_string(),
            (_, Voice::Connecting) => "Connecting".into(),
            (_, Voice::Listening) if t.muted => "Muted".into(),
            (_, Voice::Listening) => "Listening".into(),
            (_, Voice::Thinking) => "Thinking".into(),
            (_, Voice::Speaking) => "Talking".into(),
            _ => match t.busy.first() {
                Some(b) => {
                    let s = b.since.elapsed().as_secs();
                    format!("{} is working, {}:{:02}", b.agent, s / 60, s % 60)
                }
                None => "Ready".into(),
            },
        };
        c.draw_glow_text_font(&pal.display_font, "Tandem", tx, y + 2.0, 130.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        c.draw_text_font(&pal.ui_font, &status, tx, y + 23.0, w - 200.0, 17.0, 11.0, FontWeight::Medium, small, TextAlign::Left);

        if !t.online {
            if t.installed {
                self.draw_pill_btn(c, x + w - 64.0, y + 8.0, 64.0, 26.0, "Start", true, pal, a, IslandAction::AssistOpen);
            }
        } else if t.voice != Voice::Off {
            self.draw_pill_btn(c, x + w - 124.0, y + 8.0, 58.0, 26.0, if t.muted { "Unmute" } else { "Mute" }, t.muted, pal, a, IslandAction::AssistMute);
            self.draw_pill_btn(c, x + w - 60.0, y + 8.0, 60.0, 26.0, "End", false, pal, a, IslandAction::AssistTalk(false));
        } else {
            if !t.busy.is_empty() {
                self.draw_stop(c, pal, x + w - 132.0, y + 9.0, a);
            }
            self.draw_pill_btn(c, x + w - 60.0, y + 8.0, 60.0, 26.0, "Talk", true, pal, a, IslandAction::AssistTalk(true));
        }
        draw_divider(c, x, y + 50.0, w, pal, a);

        let field_y = y + h - 34.0;
        let body_y = y + 58.0;
        if let Some(ask) = t.approvals.first() {
            draw_glass_card(c, x, body_y, w, field_y - body_y - 8.0, pal, a);
            c.draw_text_font(&pal.ui_font, &format!("{}: {}", ask.agent, ask.title), x + 12.0, body_y + 6.0, w - 24.0, 18.0, 11.0, FontWeight::Medium, small, TextAlign::Left);
            let whole = self.draw_wrapped(c, &pal.ui_font, &ask.detail, x + 12.0, body_y + 24.0, w - 172.0, 11.0, 14.0, 5, big);
            self.draw_decision(c, pal, x + w - 152.0, field_y - 46.0, &ask.id, whole, a);
        } else if t.lines.is_empty() {
            let hint = if t.online { "Say something or type below" } else { "Tandem talks and types here once it runs" };
            c.draw_text_font(&pal.ui_font, hint, x, body_y, w, field_y - body_y - 6.0, 12.0, FontWeight::Medium, small, TextAlign::Center);
        } else {
            // Newest at the bottom; a click copies the line
            let pitch = 34.0;
            let rows = ((field_y - body_y - 2.0) / pitch).floor().max(1.0) as usize;
            for (i, line) in t.lines.iter().rev().take(rows).enumerate() {
                let ry = field_y - 6.0 - (i as f32 + 1.0) * pitch;
                if self.is_hovered(x - 4.0, ry, w + 8.0, pitch - 2.0) {
                    draw_row_hover(c, x - 4.0, ry, w + 8.0, pitch - 2.0, pal, a);
                }
                let who = if line.mine { small } else { pal.accent.with_alpha(a) };
                c.draw_text_font(&pal.ui_font, &line.who, x + 2.0, ry + 1.0, 100.0, 14.0, 10.0, FontWeight::SemiBold, who, TextAlign::Left);
                c.draw_text_font(&pal.ui_font, &line.text, x + 2.0, ry + 14.0, w - 6.0, 17.0, 11.5, FontWeight::Medium, big, TextAlign::Left);
                self.hits.push(HitTarget { x: x - 4.0, y: ry, w: w + 8.0, h: pitch - 2.0, action: IslandAction::NoteCopy(line.text.clone()), slider: None });
            }
        }

        if t.online {
            let agent = AGENTS[t.target % AGENTS.len()];
            self.draw_pill_btn(c, x, field_y + 1.0, 72.0, 28.0, agent, false, pal, a, IslandAction::AssistNextAgent);
            self.draw_field(c, Field::Ask, "Type a message", x + 80.0, field_y, w - 80.0, pal, a, IslandAction::Type(Field::Ask), IslandAction::Submit);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_tab_screen(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, glow: Glow, x: f32, y: f32, w: f32, h: f32, a: f32) {
        let big = pal.big_text.with_alpha(pal.big_text.a * a);
        let small = pal.small_text.with_alpha(pal.small_text.a * a);
        if let Some(source) = &rt.screen.source {
            draw_status_led(c, x + 6.0, y + 9.0, 3.4, pal.accent.with_alpha(a));
            let mut buttons = vec![(icons::UPLOAD, IslandAction::ScreenOpen), (icons::X, IslandAction::ScreenClose)];
            if let Some(at) = &rt.screen.address {
                let pinned = rt.settings.screen_sites.contains(at);
                buttons.insert(0, (if pinned { icons::PIN_OFF } else { icons::PIN }, IslandAction::ScreenPin));
                buttons.insert(0, (icons::CHEVRON_LEFT, IslandAction::ScreenBack));
            }
            c.draw_text_font(&pal.ui_font, source.title(), x + 18.0, y - 1.0, w - 30.0 - buttons.len() as f32 * 30.0, 20.0, 12.5, FontWeight::SemiBold, big, TextAlign::Left);
            let first = x + w + 6.0 - buttons.len() as f32 * 30.0;
            for (i, (icon, action)) in buttons.into_iter().enumerate() {
                let bx = first + i as f32 * 30.0;
                let hov = self.is_hovered(bx, y - 3.0, 24.0, 24.0);
                if hov {
                    draw_circle_glass_btn(c, bx, y - 3.0, 24.0, true, pal, a);
                }
                icons::draw(c, icon, bx + 6.0, y + 3.0, 12.0, if hov { big } else { small });
                self.hits.push(HitTarget { x: bx - 2.0, y: y - 5.0, w: 28.0, h: 28.0, action, slider: None });
            }
            // The live picture is a window of its own, laid exactly over this area
            let body = Rect::new(x, y + 26.0, w, (h - 26.0).max(20.0));
            c.fill_round_rect(body.x, body.y, body.w, body.h, 4.0, Color::rgba(0.0, 0.0, 0.0, a));
            self.screen_body = Some(body);
            return;
        }

        c.draw_glow_text_font(&pal.display_font, "Screen", x, y, 120.0, 22.0, 15.0, FontWeight::Bold, big, glow, TextAlign::Left);
        self.draw_pill_btn(c, x + w - 84.0, y, 84.0, 24.0, "Open video", false, pal, a, IslandAction::ScreenPickFile);
        self.draw_field(c, Field::Link, "Paste or type a link", x, y + 32.0, w, pal, a, IslandAction::Type(Field::Link), IslandAction::Submit);
        let label = if rt.screen.show_windows { "Apps" } else { "Windows" };
        self.draw_pill_btn(c, x + w - 164.0, y, 74.0, 24.0, label, false, pal, a, IslandAction::ScreenList);
        let list_y = y + 72.0;
        if !rt.screen.show_windows {
            self.draw_screen_apps(c, rt, pal, x, list_y, w, y + h - list_y, a);
            return;
        }
        let rows = ((y + h - list_y) / 27.0).floor().max(1.0) as usize;
        let wins = &rt.screen.windows;
        if wins.is_empty() {
            c.draw_text_font(&pal.ui_font, "No open windows", x, list_y + 14.0, w, 20.0, 12.0, FontWeight::Medium, small, TextAlign::Center);
            return;
        }
        self.list_max_scroll = wins.len().saturating_sub(rows);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let row_w = if self.list_max_scroll > 0 { w - 8.0 } else { w };
        for (i, win) in wins.iter().skip(skip).take(rows).enumerate() {
            let ry = list_y + i as f32 * 27.0;
            let hov = self.is_hovered(x, ry, row_w, 25.0);
            if hov {
                draw_row_hover(c, x, ry, row_w, 25.0, pal, a);
            }
            icons::draw(c, icons::PLAY, x + 8.0, ry + 7.0, 11.0, pal.accent.with_alpha(if hov { 1.0 } else { 0.6 } * a));
            c.draw_text_font(&pal.ui_font, &win.title, x + 28.0, ry, row_w - 36.0, 25.0, 11.5, FontWeight::Medium, if hov { big } else { small }, TextAlign::Left);
            self.hits.push(HitTarget { x, y: ry, w: row_w, h: 25.0, action: IslandAction::ScreenShow(win.hwnd), slider: None });
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, list_y, rows as f32 * 27.0 - 4.0, rows, wins.len(), pal, a);
        }
    }
}

impl IslandUi {
    /// The pinned pages, then the built-in apps.
    #[allow(clippy::too_many_arguments)]
    fn draw_screen_apps(&mut self, c: &mut Canvas<'_>, rt: &IslandRuntime, pal: &Palette, x: f32, y: f32, w: f32, h: f32, a: f32) {
        const PER_ROW: usize = 5;
        const TILE: f32 = 38.0;
        const ROW: f32 = 62.0;
        let pinned = rt.settings.screen_sites.iter().map(|u| (site_name(u), u.as_str(), [pal.accent.r, pal.accent.g, pal.accent.b]));
        let apps: Vec<_> = pinned.chain(APPS.iter().map(|&(n, u, col)| (n.to_string(), u, col))).collect();
        let (rows, shown) = (apps.len().div_ceil(PER_ROW), ((h / ROW).floor() as usize).max(1));
        self.list_max_scroll = rows.saturating_sub(shown);
        let skip = self.list_scroll.min(self.list_max_scroll);
        let pitch = (w - 8.0) / PER_ROW as f32;
        for (i, (name, url, rgb)) in apps.iter().skip(skip * PER_ROW).take(shown * PER_ROW).enumerate() {
            let (tx, ty) = (x + (i % PER_ROW) as f32 * pitch, y + (i / PER_ROW) as f32 * ROW);
            let hov = self.is_hovered(tx, ty, pitch, ROW - 4.0);
            // The tile grows a little under the pointer
            let s = if hov { TILE + 4.0 } else { TILE };
            let (bx, by) = (tx + (pitch - s) * 0.5, ty + (TILE - s) * 0.5 + 2.0);
            c.fill_round_rect(bx, by, s, s, s * 0.28, Color::from_rgb_arr(*rgb, a));
            let white = Color::rgba(1.0, 1.0, 1.0, a);
            if *url == APPS[0].1 {
                let (cx, cy, r) = (bx + s * 0.53, by + s * 0.5, s * 0.2);
                c.fill_polygon(&[(cx - r * 0.8, cy - r), (cx + r, cy), (cx - r * 0.8, cy + r)], white);
            } else {
                let letter: String = name.chars().take(1).collect();
                c.draw_text_font(&pal.display_font, &letter, bx, by, s, s, 17.0, FontWeight::Bold, white, TextAlign::Center);
            }
            let label = if hov { pal.big_text } else { pal.small_text };
            c.draw_text_font(&pal.ui_font, name, tx + 2.0, ty + TILE + 5.0, pitch - 4.0, 15.0, 10.5, FontWeight::Medium, label.with_alpha(label.a * a), TextAlign::Center);
            self.hits.push(HitTarget { x: tx, y: ty, w: pitch, h: ROW - 4.0, action: IslandAction::ScreenGo(url.to_string()), slider: None });
        }
        if self.list_max_scroll > 0 {
            self.draw_list_scrollbar(c, x + w - 4.0, y, shown as f32 * ROW - 4.0, shown, rows, pal, a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_things_offer_what_fits_them() {
        let files = |names: &[&str]| Dropped::Files(names.iter().map(PathBuf::from).collect());
        assert_eq!(files(&["a.MP4"]).choices(false)[0], Choice::Watch);
        assert!(files(&["a.png"]).choices(false).contains(&Choice::Shrink));
        assert!(files(&["a.txt", "b.txt"]).choices(false).contains(&Choice::Zip));
        assert_eq!(Dropped::Text("hi".into()).choices(true)[0], Choice::Ask);
        for d in [files(&["a.mp4"]), files(&["a.png"]), Dropped::Link("https://x.y".into())] {
            assert!(d.choices(true).len() <= 4);
        }
    }
}
