//! Everything the pointer can do with the island besides plain clicks: carry it, resize it, swipe, and drag
//! things in and out. Also runs the assistant and the live picture.

use std::time::Instant;

use hi_core::ipc::LiveToast;
use hi_core::physics::IslandPose;
use hi_core::settings::NavStyle;
use hi_win::drag::{Dragged, DropEvent};
use hi_win::windows::{ScreenHost, page_address};

use crate::island_ui::{Grip, IslandAction, Press, PressKind};
use crate::pages::{Choice, Drop, Dropped, Field, is_video};
use crate::screen::Source;
use crate::state::{BgUpdate, WidgetTab};
use crate::tandem::{AGENTS, Command};
use crate::{AppState, add_to_shelf, handle_island_action, open_tab};

/// Movement that turns a click into a drag, in CSS px.
const DRAG_AFTER: f32 = 6.0;
/// How far a row must be swiped to remove it, and the panel to change section.
const SWIPE_ROW: f32 = 90.0;
const SWIPE_PAGE: f32 = 46.0;

fn is_flat(app: &AppState) -> bool {
    let spot = app.island_ui.place.spot;
    !spot.is_side() && !spot.is_corner()
}

fn length(app: &AppState) -> f32 {
    if is_flat(app) && app.rt.pose == IslandPose::Compact { app.island_ui.rest.w } else { app.island_ui.flat_len(&app.rt) }
}

/// The left button went down at window position `at`, `px` on screen. Sliders are handled before this.
pub fn press(app: &mut AppState, px: (i32, i32), at: (f32, f32)) {
    let ui = &mut app.island_ui;
    if ui.place.dock.is_some() {
        // Caught in mid-flight
        let now = ui.now();
        ui.place.grab(&app.rt.settings, 0.0, px, now);
        ui.press = Some(Press { at, moved: true, kind: PressKind::Carry });
        return;
    }
    let kind = if let Some(grip) = ui.grip_at(&app.rt, at.0, at.1) {
        PressKind::Resize(grip, ui.grip_size(&app.rt, grip))
    } else if app.rt.pose != IslandPose::Expanded {
        PressKind::Carry
    } else {
        match ui.hit_test(at.0, at.1).map(|h| h.action) {
            Some(IslandAction::ExpandOrCollapse | IslandAction::ScreenHandle) => PressKind::Carry,
            _ if app.rt.showing() => PressKind::Page,
            _ => match ui.row_at(at.1) {
                Some((key, _)) => PressKind::Row(key),
                None => PressKind::Page,
            },
        }
    };
    ui.press = Some(Press { at, moved: false, kind });
}

/// The pointer moved with the button down.
pub fn drag(app: &mut AppState, px: (i32, i32), at: (f32, f32)) {
    let Some(mut p) = app.island_ui.press else { return };
    let d = (at.0 - p.at.0, at.1 - p.at.1);
    let started = !p.moved && d.0.hypot(d.1) > DRAG_AFTER;
    p.moved |= started;
    app.island_ui.press = Some(p);
    if !p.moved {
        return;
    }
    match p.kind {
        PressKind::Carry => {
            let now = app.island_ui.now();
            if started {
                if !app.rt.settings.drag_to_move {
                    return;
                }
                let width = length(app);
                if app.rt.showing() {
                    app.island_ui.start_flight(px);
                } else if app.rt.pose == IslandPose::Expanded {
                    app.rt.pose = IslandPose::Compact;
                    app.island_ui.stop_typing();
                }
                app.island_ui.place.grab(&app.rt.settings, width, px, now);
            }
            app.island_ui.place.drag_to(px, now);
        }
        PressKind::Resize(grip, from) => app.island_ui.resize(&mut app.rt, grip, from, p.at, at.0, at.1),
        PressKind::Row(key) => {
            let zoom = app.rt.settings.panel_zoom;
            app.island_ui.swipe = (d.0.abs() > d.1.abs()).then_some((key, d.0 / zoom));
        }
        PressKind::Page => {
            // A Shelf row is a file: dragging it takes the file along
            if started
                && let Some(IslandAction::ShelfReveal(path)) = app.island_ui.hit_test(p.at.0, p.at.1).map(|h| h.action)
            {
                app.island_ui.press = None;
                app.pending_drag_out = Some(path);
            }
        }
    }
    app.dirty_island = true;
}

/// The button came up. Returns true when that is not a click: it ended a drag, or the press was interrupted.
pub fn release(app: &mut AppState, px: (i32, i32), at: (f32, f32)) -> bool {
    let Some(p) = app.island_ui.press.take() else { return true };
    let swipe = app.island_ui.swipe.take();
    if !p.moved {
        return matches!(p.kind, PressKind::Resize(..));
    }
    app.dirty_island = true;
    match p.kind {
        PressKind::Carry => {
            let now = app.island_ui.now();
            if app.island_ui.place.release(px, now) {
                app.island_ui.place.dock = None;
                app.island_ui.place.relayout(&app.rt.settings, hi_glass::island_win::screens());
                app.rt.pose = IslandPose::Tucked;
                app.island_ui.hidden_at = Some(Instant::now());
                app.island_ui.wait_for_leave = true;
            }
        }
        PressKind::Resize(..) => save(app),
        PressKind::Row(key) => {
            if let Some((_, dx)) = swipe
                && dx.abs() > SWIPE_ROW
                && let Some((_, remove)) = app.island_ui.row_at(p.at.1).filter(|r| r.0 == key)
            {
                handle_island_action(app, remove);
            } else if swipe.is_none() {
                swipe_page(app, at.0 - p.at.0, at.1 - p.at.1);
            }
        }
        PressKind::Page => swipe_page(app, at.0 - p.at.0, at.1 - p.at.1),
    }
    true
}

/// The press was taken away, for example by another window.
pub fn cancel(app: &mut AppState) {
    if app.island_ui.place.is_held()
        && let Some(px) = hi_win::system::cursor_pos()
    {
        let now = app.island_ui.now();
        app.island_ui.place.release(px, now);
    }
    app.island_ui.press = None;
    app.island_ui.swipe = None;
}

/// Changes section when the panel is pushed along the way its sections move.
fn swipe_page(app: &mut AppState, dx: f32, dy: f32) {
    if app.rt.showing() {
        return;
    }
    let vertical = app.rt.settings.nav_style == NavStyle::Dots;
    let d = if dx.abs() > dy.abs() { dx } else if vertical { dy } else { 0.0 };
    if d.abs() < SWIPE_PAGE {
        return;
    }
    let tabs = app.rt.enabled_tabs();
    let at = tabs.iter().position(|&t| t == app.rt.active_tab).unwrap_or(0);
    let next = if d < 0.0 { at + 1 } else { at.wrapping_sub(1) };
    if let Some(&tab) = tabs.get(next) {
        app.island_ui.switch_tab(&mut app.rt, tab, if d < 0.0 { 1.0 } else { -1.0 });
    }
}

pub fn cursor_for(grip: Grip, above: bool) -> windows_core::PCWSTR {
    use windows::Win32::UI::WindowsAndMessaging::{IDC_SIZENESW, IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE};
    match grip {
        Grip::Along => IDC_SIZEWE,
        Grip::Down => IDC_SIZENS,
        Grip::Panel(true) => if above { IDC_SIZENESW } else { IDC_SIZENWSE },
        Grip::Panel(false) => if above { IDC_SIZENWSE } else { IDC_SIZENESW },
    }
}

pub fn save(app: &AppState) {
    app.rt.settings.save(&app.rt.data_dir);
}

fn dropped(d: Dragged) -> Dropped {
    match d {
        Dragged::Files(f) => Dropped::Files(f),
        Dragged::Link(l) => Dropped::Link(l),
        Dragged::Text(t) => Dropped::Text(t),
    }
}

/// Something is dragged over the island or dropped on it.
pub fn on_drop(app: &mut AppState, e: DropEvent) {
    if let Some(px) = hi_win::system::cursor_pos() {
        app.island_ui.cursor_css = app.island_ui.place.to_window(px);
    }
    app.island_ui.last_active_at = Instant::now();
    app.dirty_island = true;
    match e {
        DropEvent::Enter(what) => {
            let what = dropped(what);
            // Its own Shelf files passing over it are on their way out
            if app.dragging_out {
                return;
            }
            app.rt.pose = IslandPose::Compact;
            app.rt.drop = Some(Drop::new(what, app.rt.assist.online));
        }
        DropEvent::Over => {}
        DropEvent::Leave => app.rt.drop = None,
        DropEvent::Drop(what) => {
            let Some(tray) = app.rt.drop.take() else { return };
            let (x, y) = app.island_ui.cursor_css;
            let choice = match app.island_ui.hit_test(x, y).map(|h| h.action) {
                Some(IslandAction::DropTo(c)) if tray.choices.contains(&c) => c,
                // Dropped beside the choices: keep it
                _ => if matches!(tray.what, Dropped::Files(_)) { Choice::Keep } else { Choice::Note },
            };
            choose(app, dropped(what), choice);
        }
    }
}

fn choose(app: &mut AppState, what: Dropped, choice: Choice) {
    let text = match &what {
        Dropped::Files(f) => f.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\r\n"),
        Dropped::Link(t) | Dropped::Text(t) => t.clone(),
    };
    let files = if let Dropped::Files(f) = &what { f.clone() } else { Vec::new() };
    match choice {
        Choice::Ask => {
            open_tab(app, WidgetTab::Tandem);
            type_in(app, Field::Ask);
            // The question itself is the user's to finish and send
            app.island_ui.draft = format!("{} ", text.replace("\r\n", " "));
        }
        Choice::Keep => add_to_shelf(app, &files),
        Choice::Watch => {
            if let Some(url) = page_address(&text) {
                watch_page(app, url);
            }
        }
        Choice::Shrink => {
            let tx = app.rt.bg_tx.clone();
            app.island_ui.set_feedback("Shrinking");
            std::thread::spawn(move || {
                let made = files.first().and_then(|p| hi_win::picture::shrink(p));
                if let Some(p) = &made {
                    hi_win::system::reveal_in_folder(p);
                }
                let _ = tx.send(BgUpdate::Done(if made.is_some() { "Shrunk" } else { "Couldn't shrink it" }));
            });
        }
        Choice::Zip => {
            add_to_shelf(app, &files);
            handle_island_action(app, IslandAction::ShelfZip);
        }
        Choice::CopyPath | Choice::CopyText => {
            hi_win::clipboard::write_clipboard_text(&text);
            toast(app, "Copied", "");
        }
        Choice::Note => {
            app.rt.notes.add(text);
            toast(app, "Note saved", "");
        }
    }
}

/// Shows a short message on the closed island.
pub fn toast(app: &mut AppState, title: &str, value: &str) {
    const MS: u32 = 2200;
    app.rt.active_toast = Some((
        LiveToast { title: title.into(), value: value.into(), accent: None, duration_ms: MS },
        Instant::now() + std::time::Duration::from_millis(MS as u64),
    ));
    app.rt.active_toast_tab = None;
    app.dirty_island = true;
}

pub fn type_in(app: &mut AppState, field: Field) {
    if app.island_ui.typing != Some(field) {
        app.island_ui.stop_typing();
        app.island_ui.typing = Some(field);
        app.pending_focus_island = true;
    }
}

/// Sends or saves what was typed.
pub fn submit(app: &mut AppState) {
    let text = app.island_ui.draft.trim().to_string();
    let Some(field) = app.island_ui.typing else { return };
    if text.is_empty() {
        app.island_ui.stop_typing();
        return;
    }
    match field {
        Field::Note => {
            app.rt.notes.add(text);
            app.island_ui.set_feedback("Saved");
            app.island_ui.stop_typing();
        }
        Field::Ask => {
            let _ = app.assist.send(Command::Send { to: app.rt.assist.target, text });
            // Stay in the field for the next message
            app.island_ui.draft.clear();
        }
    }
}

fn host(app: &mut AppState) -> Option<&mut ScreenHost> {
    if app.host.is_none() {
        app.host = ScreenHost::new();
        if let Some(h) = &app.host
            && !app.allow_capture
        {
            hi_glass::island_win::set_exclude_from_capture(h.window(), true);
        }
    }
    app.host.as_mut()
}

pub fn watch_page(app: &mut AppState, url: String) {
    let dir = match app.rt.settings.web_cache_dir.trim() {
        "" => app.rt.data_dir.join("webview"),
        dir => dir.into(),
    };
    let ok = host(app).map(|h| h.show_page(&url, &dir)).is_some();
    start_screen(app, ok, Source::page(url), 16.0 / 9.0);
}

pub fn watch_window(app: &mut AppState, hwnd: isize) {
    let title = hi_win::windows::list_open().into_iter().find(|w| w.hwnd == hwnd).map(|w| w.title).unwrap_or_default();
    let ok = host(app).map(|h| h.show_window(hwnd)).is_some();
    start_screen(app, ok, Source::Window { hwnd, title }, hi_win::windows::shape_of(hwnd).unwrap_or(16.0 / 9.0));
}

/// Turns the island into a screen.
fn start_screen(app: &mut AppState, ok: bool, source: Source, aspect: f32) {
    if !ok {
        close_screen(app);
        toast(app, "Can't show it", "");
        return;
    }
    app.rt.screen.aspect = aspect;
    app.rt.screen.loading = matches!(source, Source::Page { .. });
    app.rt.screen.source = Some(source);
    app.rt.screen.address = None;
    app.island_ui.stop_typing();
    app.island_ui.fly = None;
    show_screen(app);
}

/// Brings the picture back after the user looked at the island's sections.
pub fn show_screen(app: &mut AppState) {
    app.rt.screen.aside = false;
    app.rt.pose = IslandPose::Expanded;
    app.island_ui.manually_hidden = false;
    app.island_ui.hidden_at = None;
    app.island_ui.unhovered_at = None;
    app.island_ui.last_active_at = Instant::now();
    hi_glass::island_win::set_visible(app.island_hwnd, true);
    app.dirty_island = true;
}

/// Opens the island, or closes it. A picture that plays comes first when it opens.
pub fn toggle(app: &mut AppState) {
    if app.rt.showing() {
        app.rt.screen.aside = true;
        app.rt.pose = IslandPose::Compact;
    } else if app.rt.pose == IslandPose::Expanded {
        app.rt.pose = IslandPose::Compact;
    } else if app.rt.screen.source.is_some() {
        show_screen(app);
    } else {
        app.rt.pose = IslandPose::Expanded;
    }
}

pub fn close_screen(app: &mut AppState) {
    if let Some(h) = &mut app.host {
        h.clear();
    }
    if app.rt.showing() {
        app.rt.pose = IslandPose::Compact;
        app.island_ui.last_active_at = Instant::now();
    }
    app.island_ui.fly = None;
    app.rt.screen.source = None;
    app.rt.screen.address = None;
    app.rt.screen.aside = false;
    app.dirty_island = true;
}

/// Asks for a video file and shows it.
pub fn pick_video(app: &AppState) {
    let (tx, owner) = (app.rt.bg_tx.clone(), app.island_hwnd);
    std::thread::spawn(move || {
        if let Some(p) = hi_win::system::pick_video(owner) {
            let _ = tx.send(BgUpdate::Watch(p.to_string_lossy().into_owned()));
        }
    });
}

/// The copied text, if it is a link that can be shown.
pub fn copied_link() -> Option<String> {
    match hi_win::clipboard::read_clipboard() {
        Some(hi_win::clipboard::ClipboardPayload::Text(t)) => page_address(&t).filter(|u| u.starts_with("http")),
        _ => None,
    }
}

/// The assistant and screen buttons.
pub fn act(app: &mut AppState, action: IslandAction) {
    match action {
        IslandAction::FaceClicked => {
            open_tab(app, WidgetTab::Tandem);
            if app.rt.assist.online {
                type_in(app, Field::Ask);
            }
        }
        IslandAction::AssistOpen => {
            let _ = app.assist.send(Command::Open);
            app.island_ui.set_feedback("Starting");
        }
        IslandAction::AssistTalk(on) => {
            let _ = app.assist.send(Command::Talk(on));
        }
        IslandAction::AssistMute => {
            let _ = app.assist.send(Command::Mute(!app.rt.assist.muted));
        }
        IslandAction::AssistStop => {
            let _ = app.assist.send(Command::Stop);
            app.island_ui.set_feedback("Stopping");
        }
        // An agent can fake a click on this PC, and must not be able to allow itself something
        IslandAction::AssistDecide(_, true) if !app.real_click => {
            let _ = app.assist.send(Command::Open);
            app.island_ui.set_feedback("Allow it in Tandem");
        }
        IslandAction::AssistDecide(id, allow) => {
            app.rt.assist.approvals.retain(|a| a.id != id);
            let _ = app.assist.send(Command::Decide { id, allow });
            app.island_ui.set_feedback(if allow { "Allowed" } else { "Denied" });
        }
        IslandAction::AssistReview => {
            if app.rt.pose == IslandPose::Expanded && app.rt.active_tab == WidgetTab::Tandem {
                // Even the open panel cannot hold it, so it is read and answered in Tandem
                let _ = app.assist.send(Command::Open);
            } else {
                open_tab(app, WidgetTab::Tandem);
            }
        }
        IslandAction::AssistNextAgent => app.rt.assist.target = (app.rt.assist.target + 1) % AGENTS.len(),
        IslandAction::Type(field) => type_in(app, field),
        IslandAction::Submit => submit(app),
        IslandAction::ScreenOpen => match app.rt.screen.source.clone() {
            Some(Source::Window { hwnd, .. }) => hi_win::windows::bring_forward(hwnd),
            Some(Source::Page { url, .. }) => {
                hi_win::system::shell_open(app.rt.screen.address.as_ref().unwrap_or(&url));
                close_screen(app);
            }
            None => {}
        },
        IslandAction::ScreenClose => close_screen(app),
        IslandAction::ScreenBack => {
            if let Some(h) = &app.host {
                h.go_back();
            }
        }
        IslandAction::ScreenAside => {
            let tab = app.rt.active_tab;
            open_tab(app, tab);
        }
        _ => {}
    }
}

/// What `isleit.screen` may open over the local connection: a link or a video file.
pub fn watchable(text: &str) -> Option<String> {
    let url = page_address(text)?;
    (!url.starts_with("file:") || is_video(std::path::Path::new(text.trim()))).then_some(url)
}
