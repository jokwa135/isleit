//! ISLEit - Native Single-Swapchain D3D11 + DirectWrite + DirectComposition
//! Dynamic Live Dashboard & Rustyfiles Add-on.
//!
//! Zero GPUI overhead: ONE GPU device, ONE swapchain per window, glass + UI rendered in the
//! exact same backbuffer & Present, pixel-exact WM_NCHITTEST click-through, ~0% idle GPU/CPU,
//! and full cross-process + external snip reveal compatibility.

#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]

mod avatar;
mod compact;
mod components;
mod gestures;
mod island_ui;
mod motion;
mod pages;
mod place;
mod screen;
mod settings_ui;
mod state;
mod tandem;
mod theme;
mod volume;

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hi_core::dock::Rect;
use hi_core::ipc::{self, IpcCommand, LivePluginCard};
use hi_core::physics::IslandPose;
use hi_core::settings::{PluginEntry, Settings, Theme, default_data_dir};
use hi_glass::gpu::{GpuRenderer, WindowSurface};
use hi_glass::{GlassOptions, LookParams, Shadow, island_win};
use hi_win::tray::{IslandMenuAction, TrayAction};
use hi_win::windows::{Frame, Hole, Shape};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_BACK, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWL_EXSTYLE, GetWindowLongW,
    GetWindowRect, HTCLIENT, HTTRANSPARENT, IDC_ARROW, LoadCursorW, LoadIconW, MSG, PM_REMOVE,
    PeekMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetWindowLongW, SetWindowPos, ShowWindow, TranslateMessage,
    SetCursor, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_MBUTTONUP,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST, WM_RBUTTONUP, WM_SETCURSOR,
    WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER,
};
use windows_core::{PCWSTR, w};

use crate::island_ui::{IslandAction, IslandUi, SliderKind};
use crate::pages::Field;
use crate::place::{Place, WINDOW_H, WINDOW_W};
use crate::settings_ui::{
    ColorTarget, SETTINGS_H, SETTINGS_W, SettingsAction, SettingsSlider, SettingsUi,
};
use crate::state::{BgUpdate, IslandRuntime, WidgetTab};
use crate::theme::Palette;

const MA_ACTIVATE: isize = 1;
const MA_NOACTIVATE: isize = 3;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_CAPTURECHANGED: u32 = 0x0215;

struct AppState {
    rt: IslandRuntime,
    island_hwnd: isize,
    settings_hwnd: isize,
    settings_open: bool,
    island_ui: IslandUi,
    settings_ui: SettingsUi,
    dragging_settings: Option<(i32, i32, i32, i32)>,
    shared_plugins: Arc<Mutex<Vec<PluginEntry>>>,
    battray_enabled: Arc<AtomicBool>,
    dirty_island: bool,
    dirty_settings: bool,
    pending_color_pick: Option<ColorTarget>,
    pending_show_settings: bool,
    pending_hide_settings: bool,
    pending_focus_island: bool,
    last_click_through: Option<bool>,
    last_activatable: bool,
    prev_lbutton_down: bool,
    external_drag: bool,
    /// Shelf file about to be dragged out, and whether that is going on.
    pending_drag_out: Option<PathBuf>,
    dragging_out: bool,
    host: Option<hi_win::windows::ScreenHost>,
    assist: crossbeam_channel::Sender<tandem::Command>,
    tandem_on: Arc<AtomicBool>,
    allow_capture: bool,
    /// The click being handled came from a real device, not from another program.
    real_click: bool,
    zipping: bool,
    inbox_open: bool,
    quit: bool,
    last_frame: Instant,
    last_second_tick: Instant,
}

thread_local! {
    static APP: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

/// How long the island stays see-through after Ctrl is released over it.
const PEEK_LINGER: Duration = Duration::from_millis(1500);

static REVEAL_WAKE: AtomicBool = AtomicBool::new(false);
/// Set when the display layout or DPI changed and the windows must be placed again.
static RELAYOUT: AtomicBool = AtomicBool::new(false);

fn with_app<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    APP.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        guard.as_mut().map(f)
    })
}

fn parse_data_dir(args: &[String]) -> PathBuf {
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--data" && i + 1 < args.len() {
            return PathBuf::from(&args[i + 1]);
        }
        if let Some(val) = args[i].strip_prefix("--data=") {
            return PathBuf::from(val);
        }
        i += 1;
    }
    default_data_dir()
}

fn sync_poller_state(app: &AppState) {
    if let Ok(mut guard) = app.shared_plugins.lock() {
        *guard = app.rt.settings.plugins.clone();
    }
    let bat_on = app
        .rt
        .settings
        .plugins
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case("battray"))
        .is_none_or(|p| p.enabled);
    app.battray_enabled.store(bat_on, Ordering::Relaxed);
}

fn dir_signature(dir: &std::path::Path) -> String {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return String::new();
    };
    let mut items: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_name()?.to_string_lossy().into_owned();
            let mtime = p
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some(format!("{name}:{mtime}"))
        })
        .collect();
    items.sort();
    items.join("|")
}

fn run_plugin_poll_command(p: &PluginEntry) -> Option<LivePluginCard> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let cmd = p.poll_command.trim();
    if cmd.is_empty() {
        return None;
    }
    let mut child = std::process::Command::new("cmd")
        .args(["/C", cmd])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (tx_out, rx_out) = crossbeam_channel::bounded::<Vec<u8>>(1);
    std::thread::spawn(move || {
        use std::io::Read;
        let mut buf = Vec::new();
        let mut s = stdout;
        let _ = s.read_to_end(&mut buf);
        let _ = tx_out.send(buf);
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    if !status.success() {
        return None;
    }
    let out_bytes = rx_out.recv_timeout(Duration::from_millis(250)).ok()?;
    let text = String::from_utf8_lossy(&out_bytes).trim().to_string();
    if text.is_empty() {
        return None;
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
        let title = val
            .get("title")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(&p.name)
            .to_string();
        let value = val.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let sub = val.get("sub").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let progress = val.get("progress").and_then(|v| v.as_f64()).map(|f| f as f32);
        let accent = val
            .get("accent")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| p.accent.clone());
        return Some(LivePluginCard {
            id: format!("plugin:{}", p.id),
            title,
            value,
            sub,
            badge: None,
            progress,
            accent,
            pulse: false,
            command: p.command.clone(),
            pid: None,
            ttl_secs: None,
            updated_at: jiff::Timestamp::now(),
        });
    }
    let first_line = text.lines().next().unwrap_or("").trim().to_string();
    Some(LivePluginCard {
        id: format!("plugin:{}", p.id),
        title: p.name.clone(),
        value: first_line,
        sub: String::new(),
        badge: None,
        progress: None,
        accent: p.accent.clone(),
        pulse: false,
        command: p.command.clone(),
        pid: None,
        ttl_secs: None,
        updated_at: jiff::Timestamp::now(),
    })
}

fn spawn_background_pollers(
    tx: crossbeam_channel::Sender<BgUpdate>,
    island_hwnd: Arc<AtomicIsize>,
    data_dir: PathBuf,
    shared_plugins: Arc<Mutex<Vec<PluginEntry>>>,
    battray_enabled: Arc<AtomicBool>,
) {
    let tx_fast = tx.clone();
    let _ = std::thread::Builder::new()
        .name("hi-poll-fast".into())
        .spawn(move || {
            let mut last_clip_seq = hi_win::clipboard::sequence_number();
            let mut sub = 0u64;
            loop {
                if sub.is_multiple_of(10) {
                    let seq = hi_win::clipboard::sequence_number();
                    if seq != last_clip_seq {
                        last_clip_seq = seq;
                        match hi_win::clipboard::read_clipboard_for_history() {
                            Some(hi_win::clipboard::ClipboardPayload::Text(t)) => {
                                let _ = tx_fast.send(BgUpdate::ClipboardText(t));
                            }
                            Some(hi_win::clipboard::ClipboardPayload::Files(f)) => {
                                let _ = tx_fast.send(BgUpdate::ClipboardFiles(f));
                            }
                            None => {}
                        }
                    }
                    let _ = tx_fast.send(BgUpdate::Media(hi_win::media::poll_media()));
                    let _ = tx_fast.send(BgUpdate::Audio(hi_win::audio::poll_audio()));
                    let _ = tx_fast.send(BgUpdate::Privacy(hi_win::privacy::poll_privacy()));
                } else {
                    let peak = hi_win::audio::poll_master_peak();
                    let _ = tx_fast.send(BgUpdate::AudioPeak(peak));
                }
                sub = sub.wrapping_add(1);
                std::thread::sleep(Duration::from_millis(80));
            }
        });

    let _ = std::thread::Builder::new()
        .name("hi-poll-sys".into())
        .spawn(move || {
            let mut tick = 0u64;
            let mut wallpaper_at = None;
            let mut last_battray_empty = false;
            // Only follows the theme files, to know when they change
            let mut theme = Settings::default();
            let plugins_dir = data_dir.join("plugins");
            let mut last_dir_sig = dir_signature(&plugins_dir);
            let mut last_poll_at: HashMap<String, Instant> = HashMap::new();
            let mut cached_cards: HashMap<String, LivePluginCard> = HashMap::new();

            loop {
                let hwnd = island_hwnd.load(Ordering::Relaxed);
                let _ = tx.send(BgUpdate::Pulse(hi_win::system::poll_system_pulse()));
                let _ = tx.send(BgUpdate::ForegroundFullscreen(hi_win::system::is_foreground_fullscreen(hwnd)));
                let notifs = hi_win::notifications::poll_notifications();
                if !notifs.is_empty() || tick == 0 {
                    let _ = tx.send(BgUpdate::Notifications(notifs));
                }
                if tick.is_multiple_of(20) {
                    if battray_enabled.load(Ordering::Relaxed) {
                        last_battray_empty = false;
                        let devs = hi_win::battray::poll_battray_devices();
                        let _ = tx.send(BgUpdate::BatTray(devs));
                    } else if !last_battray_empty {
                        last_battray_empty = true;
                        let _ = tx.send(BgUpdate::BatTray(Vec::new()));
                    }
                }
                if tick.is_multiple_of(3) && theme.reload_rustyfiles_theme_with_system(false, hi_win::system::system_prefers_dark()) {
                    let _ = tx.send(BgUpdate::ThemeFiles);
                }
                if tick.is_multiple_of(5) {
                    let stamp = hi_win::picture::wallpaper_stamp();
                    if stamp != wallpaper_at {
                        wallpaper_at = stamp;
                        if let Some(rgb) = hi_win::picture::wallpaper_color() {
                            let _ = tx.send(BgUpdate::Wallpaper(rgb));
                        }
                    }
                }
                if tick > 0 && tick.is_multiple_of(4) {
                    let sig = dir_signature(&plugins_dir);
                    if sig != last_dir_sig {
                        last_dir_sig = sig;
                        let mut tmp = Settings::default();
                        if let Ok(cur) = shared_plugins.lock() {
                            tmp.plugins = cur.clone();
                        }
                        tmp.load_plugins_folder(&data_dir);
                        if let Ok(mut cur) = shared_plugins.lock() {
                            *cur = tmp.plugins.clone();
                        }
                        let _ = tx.send(BgUpdate::PluginsReloaded(tmp.plugins));
                    }

                    let snapshot = shared_plugins
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();
                    let mut cards_changed = false;
                    let active_ids: std::collections::HashSet<String> = snapshot
                        .iter()
                        .filter(|p| p.enabled && !p.poll_command.trim().is_empty())
                        .map(|p| p.id.clone())
                        .collect();
                    let before_len = cached_cards.len();
                    cached_cards.retain(|id, _| active_ids.contains(id));
                    if cached_cards.len() != before_len {
                        cards_changed = true;
                    }
                    for p in snapshot {
                        if !p.enabled || p.poll_command.trim().is_empty() {
                            continue;
                        }
                        let interval = Duration::from_secs(p.poll_secs.max(2) as u64);
                        let due = last_poll_at
                            .get(&p.id)
                            .is_none_or(|t| t.elapsed() >= interval);
                        if due {
                            last_poll_at.insert(p.id.clone(), Instant::now());
                            if let Some(card) = run_plugin_poll_command(&p) {
                                cached_cards.insert(p.id.clone(), card);
                                cards_changed = true;
                            }
                        }
                    }
                    if cards_changed {
                        let list: Vec<LivePluginCard> = cached_cards.values().cloned().collect();
                        let _ = tx.send(BgUpdate::PluginCards(list));
                    }
                }
                tick = tick.wrapping_add(1);
                std::thread::sleep(Duration::from_millis(1000));
            }
        });
}

/// Whether the message being handled was made by a mouse, pen or touch screen. Clicks that another program
/// posts or injects are not.
fn is_real_input() -> bool {
    use windows::Win32::UI::Input::{GetCurrentInputMessageSource, IMO_HARDWARE, INPUT_MESSAGE_SOURCE};
    let mut source = INPUT_MESSAGE_SOURCE::default();
    unsafe { GetCurrentInputMessageSource(&mut source) }.is_ok() && source.originId == IMO_HARDWARE
}

fn loword_i16(v: isize) -> f32 {
    (v as i16) as f32
}

fn hiword_i16(v: isize) -> f32 {
    ((v >> 16) as i16) as f32
}

unsafe extern "system" fn island_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => {
            let allow = with_app(|app| app.island_ui.typing.is_some()).unwrap_or(false);
            return LRESULT(if allow { MA_ACTIVATE } else { MA_NOACTIVATE });
        }
        WM_NCCALCSIZE => return LRESULT(0),
        WM_NCHITTEST => {
            let mut pt = POINT {
                x: loword_i16(lp.0) as i32,
                y: hiword_i16(lp.0) as i32,
            };
            let _ = ScreenToClient(hwnd, &mut pt);
            let hit = with_app(|app| {
                let scale = app.island_ui.place.scale();
                app.island_ui.press.is_some() || app.island_ui.covers(&app.rt, pt.x as f32 / scale, pt.y as f32 / scale)
            })
            .unwrap_or(false);
            return LRESULT(if hit { HTCLIENT as isize } else { HTTRANSPARENT as isize });
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            with_app(|app| {
                let scale = app.island_ui.place.scale();
                let (x, y) = (loword_i16(lp.0) / scale, hiword_i16(lp.0) / scale);
                app.island_ui.cursor_css = (x, y);
                app.island_ui.hovered = true;
                app.island_ui.unhovered_at = None;
                app.island_ui.last_active_at = Instant::now();
                if let Some((kind, sx, sw)) = app.island_ui.active_slider {
                    let v = ((x - sx) / sw.max(1.0)).clamp(0.0, 1.0);
                    apply_island_slider(app, kind, v);
                    app.dirty_island = true;
                } else if app.island_ui.press.is_some() {
                    // The window moves with the island, so the hand is read from the screen
                    if let Some(px) = hi_win::system::cursor_pos() {
                        let at = app.island_ui.place.to_window(px);
                        gestures::drag(app, px, at);
                    }
                } else {
                    app.island_ui.grip = app.island_ui.grip_at(&app.rt, x, y);
                    app.dirty_island = true;
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.island_ui.cursor_css = (-100.0, -100.0);
                app.island_ui.grip = None;
                app.island_ui.hovered = false;
                if app.rt.pose == IslandPose::Expanded && app.island_ui.unhovered_at.is_none() {
                    app.island_ui.unhovered_at = Some(Instant::now());
                }
                app.dirty_island = true;
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u16;
            with_app(|app| {
                if app.island_ui.typing.is_none() {
                    if vk == VK_ESCAPE.0 && app.rt.pose == IslandPose::Expanded {
                        app.rt.pose = IslandPose::Compact;
                        app.island_ui.unhovered_at = None;
                        app.island_ui.last_active_at = Instant::now();
                        app.dirty_island = true;
                    }
                    return;
                }
                if vk == VK_ESCAPE.0 {
                    app.island_ui.stop_typing();
                    app.dirty_island = true;
                } else if vk == VK_RETURN.0 {
                    gestures::submit(app);
                    app.dirty_island = true;
                } else if vk == VK_BACK.0 {
                    app.island_ui.draft.pop();
                    app.dirty_island = true;
                }
            });
            return LRESULT(0);
        }
        WM_CHAR => {
            let ch = wp.0 as u32;
            const CTRL_V: u32 = 0x16;
            if ch == CTRL_V
                && let Some(hi_win::clipboard::ClipboardPayload::Text(t)) = hi_win::clipboard::read_clipboard()
            {
                with_app(|app| {
                    if let Some(field) = app.island_ui.typing {
                        let room = draft_limit(field).saturating_sub(app.island_ui.draft.chars().count());
                        app.island_ui.draft.extend(t.chars().map(|c| if c.is_control() { ' ' } else { c }).take(room));
                        app.dirty_island = true;
                    }
                });
            }
            if let Some(c) = char::from_u32(ch)
                && !c.is_control()
            {
                with_app(|app| {
                    if app.island_ui.typing.is_some_and(|f| app.island_ui.draft.chars().count() < draft_limit(f)) {
                        app.island_ui.draft.push(c);
                        app.dirty_island = true;
                    }
                });
            }
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            let grip = with_app(|app| app.island_ui.grip.map(|g| (g, app.island_ui.place.spot.walls().1 > 0.0))).flatten();
            if let Some((grip, above)) = grip
                && let Ok(cursor) = LoadCursorW(None, gestures::cursor_for(grip, above))
            {
                SetCursor(Some(cursor));
                return LRESULT(1);
            }
        }
        WM_MBUTTONUP => {
            with_app(|app| {
                handle_island_action(app, IslandAction::ToggleMicMute);
                let muted = app.rt.audio.mic_muted;
                gestures::toast(app, if muted { "Mic muted" } else { "Mic on" }, "");
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let _ = SetCapture(hwnd);
            with_app(|app| {
                let scale = app.island_ui.place.scale();
                let (x, y) = (loword_i16(lp.0) / scale, hiword_i16(lp.0) / scale);
                app.island_ui.cursor_css = (x, y);
                app.island_ui.pressing = true;
                app.island_ui.last_active_at = Instant::now();
                let slider = app.island_ui.hit_test(x, y).and_then(|hit| hit.slider.map(|kind| (kind, hit.x, hit.w)));
                if let Some((kind, hx, hw)) = slider {
                    let inset = app.island_ui.slider_inset();
                    let (sx, sw) = (hx + inset, (hw - inset * 2.0).max(1.0));
                    app.island_ui.active_slider = Some((kind, sx, sw));
                    apply_island_slider(app, kind, ((x - sx) / sw).clamp(0.0, 1.0));
                } else if let Some(px) = hi_win::system::cursor_pos() {
                    gestures::press(app, px, (x, y));
                }
                app.dirty_island = true;
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let real = is_real_input();
            with_app(|app| {
                app.real_click = real;
                let scale = app.island_ui.place.scale();
                let (x, y) = (loword_i16(lp.0) / scale, hiword_i16(lp.0) / scale);
                app.island_ui.pressing = false;
                if let Some((kind, _, _)) = app.island_ui.active_slider.take() {
                    if matches!(kind, SliderKind::MasterVol)
                        && !app.rt.audio.master_muted
                        && app.rt.audio.master_volume > 0.01
                    {
                        hi_win::audio::play_volume_feedback();
                    }
                    app.dirty_island = true;
                    return;
                }
                if let Some(px) = hi_win::system::cursor_pos()
                    && gestures::release(app, px, (x, y))
                {
                    return;
                }
                if let Some(hit) = app.island_ui.hit_test(x, y) {
                    handle_island_action(app, hit.action);
                    app.dirty_island = true;
                }
            });
            // After the handler: this sends WM_CAPTURECHANGED, which clears the drag state read above
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            let (expanded, on) = with_app(|app| (app.rt.pose == IslandPose::Expanded, app.rt.screen.source.is_some())).unwrap_or_default();
            let link = gestures::copied_link();
            if let Some(act) = hi_win::tray::show_island_context_menu(hwnd.0 as isize, expanded, on, link.is_some()) {
                with_app(|app| {
                    match act {
                        IslandMenuAction::ToggleExpand => {
                            gestures::toggle(app);
                            app.island_ui.last_active_at = Instant::now();
                            app.island_ui.unhovered_at = None;
                        }
                        IslandMenuAction::Hide => {
                            app.island_ui.manually_hidden = true;
                            app.island_ui.hidden_at = Some(Instant::now());
                            app.rt.pose = IslandPose::Tucked;
                            island_win::set_visible(app.island_hwnd, false);
                            app.dirty_settings = true;
                        }
                        IslandMenuAction::ShowLink => {
                            if let Some(url) = link {
                                gestures::watch_page(app, url);
                            }
                        }
                        IslandMenuAction::ShowFile => gestures::pick_video(app),
                        IslandMenuAction::ShowWindow(h) => gestures::watch_window(app, h),
                        IslandMenuAction::StopShowing => gestures::close_screen(app),
                        IslandMenuAction::OpenSettings => open_settings_window(app),
                        IslandMenuAction::Quit => app.quit = true,
                    }
                    app.dirty_island = true;
                });
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                app.island_ui.pressing = false;
                app.island_ui.active_slider = None;
                gestures::cancel(app);
                app.dirty_island = true;
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as i32;
            with_app(|app| {
                if app.rt.pose == IslandPose::Expanded && !app.rt.showing() {
                    let (px, _, pw, _) = app.island_ui.pill_rect;
                    let on_dot_rail = app.rt.settings.nav_style == hi_core::settings::NavStyle::Dots
                        && app.island_ui.cursor_css.0 >= px + pw - 36.0;
                    if app.island_ui.list_max_scroll > 0 && !on_dot_rail {
                        if delta != 0 {
                            app.island_ui.scroll_list(if delta < 0 { 1 } else { -1 });
                            app.dirty_island = true;
                        }
                    } else {
                        let tabs = app.rt.enabled_tabs();
                        if tabs.len() > 1 {
                            let cur = tabs.iter().position(|&t| t == app.rt.active_tab).unwrap_or(0) as isize;
                            let step = if delta < 0 { 1 } else { -1 };
                            let next = ((cur + step) % tabs.len() as isize + tabs.len() as isize) as usize % tabs.len();
                            let next_tab = tabs[next];
                            app.island_ui.switch_tab(&mut app.rt, next_tab, step as f32);
                            app.dirty_island = true;
                        }
                    }
                }
            });
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            RELAYOUT.store(true, Ordering::Release);
            return LRESULT(0);
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => return LRESULT(0),
        WM_DPICHANGED => {
            // Windows passes the window rect already scaled for the new DPI
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            with_app(|app| app.dirty_settings = true);
            return LRESULT(0);
        }
        WM_CLOSE => {
            with_app(|app| {
                app.settings_open = false;
                app.pending_hide_settings = true;
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let scale = island_win::dpi_scale(hwnd.0 as isize);
            let x = loword_i16(lp.0) / scale;
            let y = hiword_i16(lp.0) / scale;
            let drag_move = with_app(|app| {
                app.settings_ui.cursor = (x, y);
                if let Some((sx, sy, wx, wy)) = app.dragging_settings {
                    hi_win::system::cursor_pos().map(|(cx, cy)| (wx + (cx - sx), wy + (cy - sy)))
                } else if let Some((sl, sl_x, sl_w)) = app.settings_ui.active_slider {
                    let v = ((x - sl_x) / sl_w.max(1.0)).clamp(0.0, 1.0);
                    apply_settings_slider(app, sl, v);
                    app.dirty_settings = true;
                    app.dirty_island = true;
                    None
                } else {
                    app.dirty_settings = true;
                    None
                }
            })
            .flatten();
            if let Some((nx, ny)) = drag_move {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    nx,
                    ny,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER,
                );
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.settings_ui.cursor = (-100.0, -100.0);
                app.dirty_settings = true;
            });
            return LRESULT(0);
        }
        WM_LBUTTONDOWN => {
            let scale = island_win::dpi_scale(hwnd.0 as isize);
            let x = loword_i16(lp.0) / scale;
            let y = hiword_i16(lp.0) / scale;
            let _ = SetCapture(hwnd);
            with_app(|app| {
                app.settings_ui.cursor = (x, y);
                if let Some(hit) = app.settings_ui.hit_test(x, y) {
                    if let SettingsAction::Slider(sl) = hit.action {
                        let sx = hit.x + 7.0;
                        let sw = (hit.w - 14.0).max(1.0);
                        app.settings_ui.active_slider = Some((sl, sx, sw));
                        let v = ((x - sx) / sw).clamp(0.0, 1.0);
                        apply_settings_slider(app, sl, v);
                        app.dirty_settings = true;
                        app.dirty_island = true;
                    }
                } else if y <= 52.0 {
                    // Drag frameless settings window by top bar
                    let mut r = RECT::default();
                    let _ = GetWindowRect(hwnd, &mut r);
                    if let Some((cx, cy)) = hi_win::system::cursor_pos() {
                        app.dragging_settings = Some((cx, cy, r.left, r.top));
                    }
                }
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let scale = island_win::dpi_scale(hwnd.0 as isize);
            let x = loword_i16(lp.0) / scale;
            let y = hiword_i16(lp.0) / scale;
            with_app(|app| {
                if app.dragging_settings.take().is_some() {
                    return;
                }
                if app.settings_ui.active_slider.take().is_some() {
                    app.rt.settings.save(&app.rt.data_dir);
                    return;
                }
                if let Some(hit) = app.settings_ui.hit_test(x, y) {
                    handle_settings_action(app, hit.action);
                    app.dirty_settings = true;
                    app.dirty_island = true;
                }
            });
            // After the handler: this sends WM_CAPTURECHANGED, which clears the drag state read above
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                app.dragging_settings = None;
                app.settings_ui.active_slider = None;
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            if wp.0 as u16 == VK_ESCAPE.0 {
                with_app(|app| {
                    app.settings_open = false;
                    app.pending_hide_settings = true;
                });
            }
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) as i16) as i32;
            with_app(|app| {
                let ui = &mut app.settings_ui;
                ui.scroll = (ui.scroll - (delta as f32 / 120.0) * 38.0).clamp(0.0, ui.max_scroll);
                app.dirty_settings = true;
            });
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

fn open_settings_window(app: &mut AppState) {
    if app.settings_hwnd != 0 {
        app.settings_open = true;
        app.dirty_settings = true;
        app.pending_hide_settings = false;
        app.pending_show_settings = true;
    }
}

/// Longest text a field takes.
fn draft_limit(field: Field) -> usize {
    match field {
        Field::Note => 400,
        Field::Ask => 4000,
    }
}

/// Opens the island on a section, bringing it back if it was hidden.
fn open_tab(app: &mut AppState, tab: WidgetTab) {
    app.island_ui.manually_hidden = false;
    app.island_ui.hidden_at = None;
    app.island_ui.last_active_at = Instant::now();
    app.island_ui.unhovered_at = None;
    island_win::set_visible(app.island_hwnd, true);
    app.island_ui.switch_tab(&mut app.rt, tab, 1.0);
    app.rt.screen.aside = true;
    app.rt.pose = IslandPose::Expanded;
    app.dirty_island = true;
}

/// Goes to what a notification is about and gets out of the way.
fn open_note(app: &mut AppState, id: u64) {
    let items = &app.rt.inbox.items;
    let Some(mut n) = items.iter().find(|n| n.id == id).cloned() else { return };
    // Older ones only have the app's name; a newer one from the same app knows the rest
    if n.app_id.is_empty() && let Some(same) = items.iter().find(|o| !o.app_id.is_empty() && o.app_name == n.app_name) {
        n.app_id = same.app_id.clone();
    }
    app.rt.inbox.mark_read(id);
    if n.app_id.is_empty() && n.link.is_empty() {
        app.island_ui.set_feedback("Sender unknown");
        return;
    }
    hi_win::apps::follow(&n.app_id, &n.link, &n.args);
    app.rt.pose = IslandPose::Compact;
    app.island_ui.unhovered_at = None;
    app.island_ui.last_active_at = Instant::now();
}

/// Adds files to the Shelf and shows it, bringing a hidden island back.
fn add_to_shelf(app: &mut AppState, paths: &[PathBuf]) {
    if app.rt.shelf.add_paths(paths) == 0 {
        return;
    }
    open_tab(app, WidgetTab::Shelf);
    island_win::ensure_topmost(app.island_hwnd);
    app.dirty_settings = true;
}

fn apply_island_slider(app: &mut AppState, kind: SliderKind, v: f32) {
    match kind {
        SliderKind::MasterVol => {
            app.rt.audio.master_volume = v;
            app.island_ui.vol_smooth.snap(v);
            hi_win::audio::set_master_volume(v);
        }
        SliderKind::AppVol(pid) => {
            if let Some(a) = app.rt.audio.app_sessions.iter_mut().find(|a| a.pid == pid) {
                a.volume = v;
            }
            hi_win::audio::set_app_volume(pid, v);
        }
        SliderKind::MediaSeek => {
            if app.rt.media.duration_secs > 0.0 {
                let target_secs = v as f64 * app.rt.media.duration_secs;
                app.rt.media.position_secs = target_secs;
                hi_win::media::send_media_action(hi_win::media::MediaAction::Seek(target_secs));
            }
        }
    }
}

fn handle_island_action(app: &mut AppState, act: IslandAction) {
    match act {
        IslandAction::ExpandOrCollapse => {
            gestures::toggle(app);
            app.island_ui.last_active_at = Instant::now();
            app.island_ui.unhovered_at = None;
        }
        IslandAction::ToastClicked => {
            let target_tab = app.rt.active_toast_tab.take();
            app.rt.active_toast = None;
            if target_tab == Some(crate::state::WidgetTab::Inbox) {
                return open_note(app, app.rt.toast_note);
            }
            if let Some(tab) = target_tab {
                app.island_ui.switch_tab(&mut app.rt, tab, 1.0);
                app.rt.screen.aside = true;
            }
            app.rt.pose = IslandPose::Expanded;
            app.island_ui.last_active_at = Instant::now();
            app.island_ui.unhovered_at = None;
        }
        IslandAction::OpenTab(tab) => {
            open_tab(app, tab);
        }
        IslandAction::SelectTab(tab) => {
            let tabs = app.rt.enabled_tabs();
            let old = tabs.iter().position(|&t| t == app.rt.active_tab).unwrap_or(0) as f32;
            let new = tabs.iter().position(|&t| t == tab).unwrap_or(0) as f32;
            app.island_ui.switch_tab(&mut app.rt, tab, if new >= old { 1.0 } else { -1.0 });
        }
        IslandAction::TabScrollPrev => app.island_ui.scroll_tabs(&app.rt, -1),
        IslandAction::TabScrollNext => app.island_ui.scroll_tabs(&app.rt, 1),
        IslandAction::OpenSettings => open_settings_window(app),
        IslandAction::MediaPrev => hi_win::media::send_media_action(hi_win::media::MediaAction::Prev),
        IslandAction::MediaPlayPause => hi_win::media::send_media_action(hi_win::media::MediaAction::PlayPause),
        IslandAction::MediaNext => hi_win::media::send_media_action(hi_win::media::MediaAction::Next),
        IslandAction::MediaSeek(v) => apply_island_slider(app, SliderKind::MediaSeek, v),
        IslandAction::FocusToggle => {
            app.rt.focus.toggle_start_pause();
            app.rt.sync_zen_outputs(app.island_hwnd);
        }
        IslandAction::FocusReset => {
            app.rt.focus.reset();
            app.rt.sync_zen_outputs(app.island_hwnd);
        }
        IslandAction::FocusSkip => {
            app.rt.focus.skip_phase();
            app.rt.sync_zen_outputs(app.island_hwnd);
        }
        IslandAction::SetZenNoise(mode) => {
            app.rt.focus.set_noise(mode);
            app.rt.settings.zen_noise = mode;
            app.rt.sync_zen_outputs(app.island_hwnd);
            app.rt.settings.save(&app.rt.data_dir);
        }
        IslandAction::ToggleZenDim => {
            app.rt.focus.toggle_dim();
            app.rt.settings.zen_dim_screen = app.rt.focus.dim_screen;
            app.rt.sync_zen_outputs(app.island_hwnd);
            app.rt.settings.save(&app.rt.data_dir);
        }
        IslandAction::ToggleMute => {
            app.rt.audio.master_muted = !app.rt.audio.master_muted;
            hi_win::audio::toggle_master_mute();
            if !app.rt.audio.master_muted && app.rt.audio.master_volume > 0.01 {
                hi_win::audio::play_volume_feedback();
            }
        }
        IslandAction::ToggleMicMute => {
            app.rt.audio.mic_muted = !app.rt.audio.mic_muted;
            hi_win::audio::toggle_mic_mute();
        }
        IslandAction::ToggleAppMute(pid) => {
            if let Some(a) = app.rt.audio.app_sessions.iter_mut().find(|a| a.pid == pid) {
                a.muted = !a.muted;
            }
            hi_win::audio::toggle_app_mute(pid);
        }
        IslandAction::SetMasterVol(v) => {
            hi_win::audio::set_master_volume(v);
            if !app.rt.audio.master_muted && v > 0.01 {
                hi_win::audio::play_volume_feedback();
            }
        }
        IslandAction::SetAppVol(pid, v) => hi_win::audio::set_app_volume(pid, v),
        IslandAction::ShelfZip => {
            if !app.rt.shelf.items.is_empty() && !app.zipping {
                let out_dir = dirs::desktop_dir().unwrap_or_else(|| app.rt.data_dir.clone());
                let stamp = jiff::ZonedDateTime::now().strftime("%Y%m%d-%H%M%S").to_string();
                let dest = out_dir.join(format!("ISLEit-Shelf-{stamp}.zip"));
                let shelf = app.rt.shelf.clone();
                let tx = app.rt.bg_tx.clone();
                app.zipping = std::thread::Builder::new()
                    .name("hi-shelf-zip".into())
                    .spawn(move || {
                        let packed = matches!(shelf.quick_zip(&dest), Ok(n) if n > 0);
                        let _ = tx.send(BgUpdate::ShelfZipped(packed.then_some(dest)));
                    })
                    .is_ok();
                app.island_ui.set_feedback("Zipping");
            }
        }
        IslandAction::ShelfClear => {
            if !app.rt.shelf.items.is_empty() {
                app.rt.shelf.clear();
                app.island_ui.set_feedback("Cleared");
            }
        }
        IslandAction::ShelfRemove(path) => app.rt.shelf.remove(&path),
        IslandAction::ShelfReveal(path) => hi_win::system::reveal_in_folder(&path),
        IslandAction::CopyClip(idx) => {
            if let Some(item) = app.rt.clipboard.items.get(idx) {
                let ok = match item.kind {
                    hi_core::stores::ClipKind::Files if !item.files.is_empty() => {
                        hi_win::clipboard::write_clipboard_files(&item.files)
                    }
                    _ => hi_win::clipboard::write_clipboard_text(&item.text),
                };
                if ok {
                    app.island_ui.set_feedback("Copied");
                }
            }
        }
        IslandAction::PinClip(id) => app.rt.clipboard.toggle_pin(&id),
        IslandAction::RemoveClip(id) => app.rt.clipboard.remove(&id),
        IslandAction::ClearClips => {
            if app.rt.clipboard.items.iter().any(|i| !i.pinned) {
                app.rt.clipboard.clear();
                app.island_ui.set_feedback("Cleared");
            }
        }
        IslandAction::NoteStartEdit => {
            if app.island_ui.is_noting() {
                app.island_ui.stop_typing();
            } else {
                gestures::type_in(app, Field::Note);
            }
        }
        IslandAction::NotePaste => {
            if let Some(hi_win::clipboard::ClipboardPayload::Text(t)) = hi_win::clipboard::read_clipboard() {
                let trimmed = t.trim().to_string();
                if !trimmed.is_empty() {
                    app.rt.notes.add(trimmed);
                    app.island_ui.set_feedback("Saved");
                }
            }
        }
        IslandAction::NoteCopy(body) => {
            hi_win::clipboard::write_clipboard_text(&body);
            app.island_ui.set_feedback("Copied");
        }
        IslandAction::NotePin(id) => app.rt.notes.toggle_pin(&id),
        IslandAction::NoteDelete(id) => app.rt.notes.remove(&id),
        IslandAction::InboxReadAll => {
            if app.rt.inbox.unread_count() > 0 {
                app.rt.inbox.mark_all_read();
            }
        }
        IslandAction::InboxClear => {
            if !app.rt.inbox.items.is_empty() {
                app.rt.inbox.clear();
                app.island_ui.set_feedback("Cleared");
            }
        }
        IslandAction::InboxDismiss(id) => app.rt.inbox.dismiss(id),
        IslandAction::InboxOpen(id) => open_note(app, id),
        IslandAction::LaunchPlugin(cmd) => hi_win::system::launch_command(&cmd),
        other => gestures::act(app, other),
    }
}

fn apply_settings_slider(app: &mut AppState, sl: SettingsSlider, v: f32) {
    let s = &mut app.rt.settings;
    match sl {
        SettingsSlider::Opacity => s.opacity = (0.15 + v * 0.85).clamp(0.15, 1.0),
        SettingsSlider::Frost => {
            s.sync_rustyfiles_glass = false;
            s.frost = v;
        }
        SettingsSlider::Tint => {
            s.sync_rustyfiles_glass = false;
            s.tint = v;
        }
        SettingsSlider::Refraction => {
            s.sync_rustyfiles_glass = false;
            s.refraction = v;
        }
        SettingsSlider::Saturation => {
            s.sync_rustyfiles_glass = false;
            s.saturation = v;
        }
        SettingsSlider::RimIntensity => s.silhouette_intensity = v,
        SettingsSlider::TextGlowIntensity => s.font_glow_intensity = v,
        SettingsSlider::HideDelay => s.auto_rehide_secs = (1.0 + v * 14.0).round() as u32,
    }
}

fn set_target_color(s: &mut hi_core::settings::Settings, target: ColorTarget, hex: String) {
    match target {
        ColorTarget::Background => s.set_active_bg(hex),
        ColorTarget::BigText => s.set_active_big_text(hex),
        ColorTarget::SmallText => s.set_active_small_text(hex),
        ColorTarget::RimGlow => {
            s.silhouette_color = hex;
            s.silhouette_enabled = true;
        }
        ColorTarget::TextGlow => {
            s.font_glow_color = hex;
            s.font_glow = true;
        }
    }
}

fn get_target_color(s: &hi_core::settings::Settings, target: ColorTarget) -> &str {
    match target {
        ColorTarget::Background => s.active_bg_color(),
        ColorTarget::BigText => s.active_big_text_color(),
        ColorTarget::SmallText => s.active_small_text_color(),
        ColorTarget::RimGlow => &s.silhouette_color,
        ColorTarget::TextGlow => &s.font_glow_color,
    }
}

fn handle_settings_action(app: &mut AppState, act: SettingsAction) {
    match act {
        SettingsAction::Close => {
            app.settings_open = false;
            app.pending_show_settings = false;
            app.pending_hide_settings = true;
        }
        SettingsAction::SelectPage(p) => app.settings_ui.select_page(p),
        SettingsAction::SetTheme(theme) => app.rt.settings.theme = theme,
        SettingsAction::SetShape(sh) => {
            app.rt.settings.shape = sh;
            app.rt.motion.kick_pulse(24.0, 12.0);
        }
        SettingsAction::SetNavStyle(nav) => {
            app.rt.settings.nav_style = nav;
            app.rt.motion.kick_pulse(12.0, 6.0);
        }
        SettingsAction::ToggleSync => {
            app.rt.settings.sync_rustyfiles_glass = !app.rt.settings.sync_rustyfiles_glass;
            if app.rt.settings.sync_rustyfiles_glass {
                app.rt.settings.sync_rustyfiles_glass_values(true, hi_win::system::system_prefers_dark());
            }
        }
        SettingsAction::ToggleDark => {
            app.rt.settings.dark_mode = !app.rt.settings.dark_mode;
            app.rt.settings.reload_rustyfiles_theme_with_system(false, hi_win::system::system_prefers_dark());
        }
        SettingsAction::ToggleBgColor => {
            app.rt.settings.toggle_active_bg();
        }
        SettingsAction::ToggleBigTextColor => {
            app.rt.settings.toggle_active_big_text();
        }
        SettingsAction::ToggleSmallTextColor => {
            app.rt.settings.toggle_active_small_text();
        }
        SettingsAction::ToggleRimGlow => {
            app.rt.settings.silhouette_enabled = !app.rt.settings.silhouette_enabled;
        }
        SettingsAction::ToggleFontGlow => app.rt.settings.font_glow = !app.rt.settings.font_glow,
        SettingsAction::PickNativeColor(target) => {
            app.pending_color_pick = Some(target);
        }
        SettingsAction::ToggleWidget(key) => app.rt.settings.toggle_widget(key),
        SettingsAction::TogglePlugin(id) => {
            if let Some(p) = app.rt.settings.plugins.iter_mut().find(|p| p.id == id) {
                p.enabled = !p.enabled;
            }
            sync_poller_state(app);
        }
        SettingsAction::LaunchPlugin(cmd) => hi_win::system::launch_command(&cmd),
        SettingsAction::OpenPluginsFolder => {
            let dir = app.rt.data_dir.join("plugins");
            let _ = hi_win::system::open_folder(&dir);
        }
        SettingsAction::ReloadPlugins => {
            app.rt.settings.load_plugins_folder(&app.rt.data_dir);
            sync_poller_state(app);
        }
        SettingsAction::ToggleStartup => {
            let next = !app.rt.settings.start_with_windows;
            if hi_win::system::set_start_with_windows(next) {
                app.rt.settings.start_with_windows = next;
            }
        }
        SettingsAction::ToggleAutoHide => app.rt.settings.auto_hide = !app.rt.settings.auto_hide,
        SettingsAction::ToggleFullscreen => {
            app.rt.settings.tuck_in_fullscreen = !app.rt.settings.tuck_in_fullscreen;
        }
        SettingsAction::ToggleDragMove => app.rt.settings.drag_to_move = !app.rt.settings.drag_to_move,
        SettingsAction::ToggleFace => app.rt.settings.face = !app.rt.settings.face,
        SettingsAction::TogglePeekStrip => app.rt.settings.peek_strip = !app.rt.settings.peek_strip,
        SettingsAction::ToggleTandem => {
            app.rt.settings.tandem = !app.rt.settings.tandem;
            app.tandem_on.store(app.rt.settings.tandem, Ordering::Relaxed);
            if !app.rt.settings.tandem {
                app.rt.assist.apply(tandem::Update::Offline { installed: app.rt.assist.installed });
                if app.rt.active_tab == WidgetTab::Tandem {
                    app.island_ui.switch_tab(&mut app.rt, WidgetTab::Live, -1.0);
                }
            }
        }
        SettingsAction::SetVolumeStyle(v) => app.rt.settings.volume_style = v,
        SettingsAction::SetSpot(spot) => {
            let len = app.island_ui.flat_len(&app.rt);
            app.rt.pose = IslandPose::Compact;
            app.island_ui.place.send(&app.rt.settings, len, spot);
        }
        SettingsAction::ResetSize => {
            let d = Settings::default();
            app.rt.settings.compact_len = d.compact_len;
            app.rt.settings.side_len = d.side_len;
            app.rt.settings.arms = d.arms;
            app.rt.settings.panel_zoom = d.panel_zoom;
        }
        SettingsAction::ToggleClock12h => {
            app.rt.settings.clock_12h = !app.rt.settings.clock_12h;
        }
        SettingsAction::ToggleWorldClock(label, abbr, offset) => {
            app.rt.settings.toggle_world_clock(label, abbr, offset);
        }
        SettingsAction::ToggleHideIsland => {
            app.island_ui.manually_hidden = !app.island_ui.manually_hidden;
            if app.island_ui.manually_hidden {
                app.island_ui.hidden_at = Some(Instant::now());
                app.rt.pose = IslandPose::Tucked;
                island_win::set_visible(app.island_hwnd, false);
            } else {
                app.island_ui.hidden_at = None;
                app.island_ui.last_active_at = Instant::now();
                island_win::set_visible(app.island_hwnd, true);
                app.rt.pose = IslandPose::Compact;
            }
        }
        SettingsAction::OpenUrl(url) => hi_win::system::shell_open(url),
        SettingsAction::QuitApp => app.quit = true,
        SettingsAction::Slider(_) => {}
    }
    app.rt.settings.save(&app.rt.data_dir);
}

fn handle_ipc(app: &mut AppState, cmd: IpcCommand) {
    match cmd {
        IpcCommand::Show => {
            app.island_ui.manually_hidden = false;
            app.island_ui.hidden_at = None;
            app.island_ui.last_active_at = Instant::now();
            island_win::set_visible(app.island_hwnd, true);
            if app.rt.pose == IslandPose::Tucked {
                app.rt.pose = IslandPose::Compact;
            }
            app.dirty_settings = true;
        }
        IpcCommand::Hide => {
            app.island_ui.manually_hidden = true;
            app.island_ui.hidden_at = Some(Instant::now());
            app.rt.pose = IslandPose::Tucked;
            island_win::set_visible(app.island_hwnd, false);
            app.dirty_settings = true;
        }
        IpcCommand::Toggle => {
            app.island_ui.last_active_at = Instant::now();
            if app.island_ui.manually_hidden {
                app.island_ui.manually_hidden = false;
                app.island_ui.hidden_at = None;
                island_win::set_visible(app.island_hwnd, true);
                app.rt.pose = IslandPose::Compact;
                app.dirty_settings = true;
            } else {
                gestures::toggle(app);
            }
        }
        IpcCommand::Expand => {
            app.island_ui.manually_hidden = false;
            app.island_ui.last_active_at = Instant::now();
            app.island_ui.unhovered_at = None;
            island_win::set_visible(app.island_hwnd, true);
            app.rt.pose = IslandPose::Expanded;
        }
        IpcCommand::Compact => {
            app.island_ui.manually_hidden = false;
            app.island_ui.last_active_at = Instant::now();
            app.island_ui.unhovered_at = None;
            island_win::set_visible(app.island_hwnd, true);
            app.rt.pose = IslandPose::Compact;
        }
        IpcCommand::OpenSettings => open_settings_window(app),
        IpcCommand::SetSettingsPage(p) => {
            if let Some(page) = crate::settings_ui::SettingsPage::from_name(&p) {
                app.settings_ui.select_page(page);
            }
            open_settings_window(app);
        }
        IpcCommand::SetDarkMode(dark) => {
            app.rt.settings.dark_mode = dark;
            app.rt.settings.reload_rustyfiles_theme_with_system(false, hi_win::system::system_prefers_dark());
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::SetWidget(w) => {
            if let Some(tab) = crate::state::WidgetTab::from_name(&w) {
                app.island_ui.manually_hidden = false;
                app.island_ui.last_active_at = Instant::now();
                app.island_ui.unhovered_at = None;
                island_win::set_visible(app.island_hwnd, true);
                app.island_ui.switch_tab(&mut app.rt, tab, 1.0);
                app.rt.pose = IslandPose::Expanded;
            }
        }
        IpcCommand::SetShape(sh) => {
            app.rt.settings.shape = sh;
            app.rt.motion.kick_pulse(22.0, 10.0);
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::SetTheme(t) => {
            app.rt.settings.theme = t;
            gestures::save(app);
            app.dirty_settings = true;
        }
        IpcCommand::SetVolumeStyle(v) => {
            app.rt.settings.volume_style = v;
            gestures::save(app);
            app.dirty_settings = true;
        }
        IpcCommand::Move(spot) => handle_settings_action(app, SettingsAction::SetSpot(spot)),
        IpcCommand::Watch(what) => {
            if let Some(url) = gestures::watchable(&what) {
                gestures::watch_page(app, url);
            }
        }
        IpcCommand::SetNavStyle(nav) => {
            app.rt.settings.nav_style = nav;
            app.rt.motion.kick_pulse(12.0, 6.0);
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::SetClock12h(on) => {
            app.rt.settings.clock_12h = on;
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::SetOpacity(op) => {
            app.rt.settings.opacity = op.clamp(0.15, 1.0);
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::ShelfAdd(paths) => {
            add_to_shelf(app, &paths);
        }
        IpcCommand::ActivityUpdate(act) => app.rt.hub.upsert_activity(act),
        IpcCommand::ActivityClear(id) => app.rt.hub.remove_activity(&id),
        IpcCommand::RegisterPlugin(plugin) => {
            if hi_core::settings::is_own_id(&plugin.id) {
                return;
            }
            if let Some(existing) = app.rt.settings.plugins.iter_mut().find(|p| p.id.eq_ignore_ascii_case(&plugin.id)) {
                let enabled = existing.enabled;
                *existing = plugin;
                existing.enabled = enabled;
            } else {
                app.rt.settings.plugins.push(plugin);
            }
            sync_poller_state(app);
            app.rt.settings.save(&app.rt.data_dir);
            app.dirty_settings = true;
        }
        IpcCommand::PushWidget(card) => {
            let pulse = card.pulse;
            app.rt.upsert_live_card(card);
            if pulse {
                app.island_ui.last_active_at = Instant::now();
                if app.rt.pose == IslandPose::Tucked && !app.island_ui.manually_hidden {
                    app.rt.pose = IslandPose::Compact;
                }
                app.rt.motion.kick_pulse(32.0, 14.0);
            }
        }
        IpcCommand::RemoveWidget(id) => app.rt.remove_live_card(&id),
        IpcCommand::Toast(toast) => {
            let dur = Duration::from_millis(toast.duration_ms as u64);
            app.rt.active_toast = Some((toast, Instant::now() + dur));
            app.rt.active_toast_tab = None;
            app.island_ui.last_active_at = Instant::now();
            if app.rt.pose == IslandPose::Tucked && !app.island_ui.manually_hidden && !app.island_ui.fullscreen_tucked {
                island_win::set_visible(app.island_hwnd, true);
                app.rt.pose = IslandPose::Compact;
            }
            app.rt.motion.kick_pulse(36.0, 10.0);
        }
        IpcCommand::SyncGlass { frost, tint, refraction, saturation, dark } => {
            if let Some(v) = frost { app.rt.settings.frost = v.clamp(0.0, 1.0); }
            if let Some(v) = tint { app.rt.settings.tint = v.clamp(0.0, 1.0); }
            if let Some(v) = refraction { app.rt.settings.refraction = v.clamp(0.0, 1.0); }
            if let Some(v) = saturation { app.rt.settings.saturation = v.clamp(0.0, 1.0); }
            if let Some(d) = dark {
                app.rt.settings.dark_mode = d;
                app.rt.settings.reload_rustyfiles_theme_with_system(false, hi_win::system::system_prefers_dark());
            }
            app.dirty_settings = true;
        }
    }
    app.dirty_island = true;
}

fn handle_tray(app: &mut AppState, act: TrayAction) {
    match act {
        TrayAction::Toggle => handle_ipc(app, IpcCommand::Toggle),
        TrayAction::OpenSettings => open_settings_window(app),
        TrayAction::Tuck => {
            if app.island_ui.manually_hidden || app.rt.pose == IslandPose::Tucked {
                app.island_ui.manually_hidden = false;
                app.island_ui.hidden_at = None;
                app.island_ui.last_active_at = Instant::now();
                island_win::set_visible(app.island_hwnd, true);
                app.rt.pose = IslandPose::Compact;
            } else {
                app.island_ui.manually_hidden = true;
                app.island_ui.hidden_at = Some(Instant::now());
                app.rt.pose = IslandPose::Tucked;
                island_win::set_visible(app.island_hwnd, false);
            }
            app.dirty_island = true;
            app.dirty_settings = true;
        }
        TrayAction::OpenPluginsDir => {
            let dir = app.rt.data_dir.join("plugins");
            let _ = hi_win::system::open_folder(&dir);
        }
        TrayAction::Quit => app.quit = true,
    }
}

/// Finds the screens again and puts the island's window at its spot, sized for that screen.
fn place_island(app: &mut AppState) -> ((i32, i32), f32) {
    app.island_ui.place.relayout(&app.rt.settings, island_win::screens());
    (app.island_ui.place.origin, app.island_ui.place.scale())
}

fn center_on_primary(hwnd: isize) {
    let (mon_l, mon_t, mon_w, mon_h) = island_win::primary_monitor_rect();
    if let Some((l, t, r, b)) = island_win::window_rect_px(hwnd) {
        let x = mon_l + (mon_w - (r - l)) / 2;
        let y = mon_t + (mon_h - (b - t)) / 2;
        unsafe {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            let _ = SetWindowPos(HWND(hwnd as *mut _), None, x, y, 0, 0, flags);
        }
    }
}

/// GPU renderer plus one swapchain per window, rebuilt together when the device is lost.
struct Gfx {
    gpu: GpuRenderer,
    island: WindowSurface,
    settings: WindowSurface,
}

impl Gfx {
    fn open(island_hwnd: isize, island_scale: f32, settings_hwnd: isize) -> Option<Self> {
        let log_err = |e| log::error!("GPU setup failed: {e}");
        let gpu = GpuRenderer::new().map_err(log_err).ok()?;
        let surface = |hwnd: isize, w: f32, h: f32, sc: f32| {
            gpu.create_surface(hwnd, (w * sc) as u32, (h * sc) as u32).map_err(log_err).ok()
        };
        let island = surface(island_hwnd, WINDOW_W, WINDOW_H, island_scale)?;
        let settings = surface(settings_hwnd, SETTINGS_W, SETTINGS_H, island_win::dpi_scale(settings_hwnd))?;
        Some(Self { gpu, island, settings })
    }
}

fn create_windows(origin: (i32, i32), island_scale: f32) -> (isize, isize) {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        let icon = LoadIconW(Some(hinst.into()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default();

        let island_cls = WNDCLASSW {
            lpfnWndProc: Some(island_wnd_proc),
            hInstance: hinst.into(),
            hCursor: cursor,
            hIcon: icon,
            lpszClassName: w!("ISLEitNative"),
            ..Default::default()
        };
        RegisterClassW(&island_cls);

        let settings_cls = WNDCLASSW {
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinst.into(),
            hCursor: cursor,
            hIcon: icon,
            lpszClassName: w!("ISLEitSettingsNative"),
            ..Default::default()
        };
        RegisterClassW(&settings_cls);

        let (mon_l, mon_t, mon_w, mon_h) = island_win::primary_monitor_rect();

        let island_hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            w!("ISLEitNative"),
            w!("ISLEit"),
            WS_POPUP,
            origin.0,
            origin.1,
            (WINDOW_W * island_scale) as i32,
            (WINDOW_H * island_scale) as i32,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("CreateWindowExW island failed");

        island_win::make_frameless_glass_window(island_hwnd.0 as isize);
        let _ = ShowWindow(island_hwnd, SW_SHOWNOACTIVATE);
        let on_primary = island_win::screens().first().map_or(1.0, |s| s.scale);

        let sw = (SETTINGS_W * on_primary) as i32;
        let sh = (SETTINGS_H * on_primary) as i32;
        let settings_hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            w!("ISLEitSettingsNative"),
            w!("ISLEit Settings"),
            WS_POPUP,
            mon_l + (mon_w - sw) / 2,
            mon_t + (mon_h - sh) / 2,
            sw,
            sh,
            None,
            None,
            Some(hinst.into()),
            None,
        )
        .expect("CreateWindowExW settings failed");
        island_win::make_frameless_glass_window(settings_hwnd.0 as isize);

        (island_hwnd.0 as isize, settings_hwnd.0 as isize)
    }
}

/// Keeps the live picture in the island's shape, and hides it while the island shows something else.
fn step_screen(app: &mut AppState) {
    let Some(host) = &mut app.host else { return };
    if app.rt.screen.source.is_none() {
        return;
    }
    let seen = host.seen();
    if seen.gone {
        gestures::close_screen(app);
        gestures::toast(app, "It closed", "");
        return;
    }
    if let Some(a) = seen.aspect
        && (a - app.rt.screen.aspect).abs() > 0.01
    {
        app.rt.screen.aspect = a;
        app.dirty_island = true;
    }
    if let (Some(title), Some(screen::Source::Page { title: shown, .. })) = (seen.title, &mut app.rt.screen.source)
        && *shown != title
    {
        *shown = title;
        app.dirty_island = true;
    }
    if (app.rt.screen.loading, &app.rt.screen.address) != (seen.loading, &seen.address) {
        app.rt.screen.loading = seen.loading;
        app.rt.screen.address = seen.address;
        app.dirty_island = true;
    }
    // The player's own full screen button fills the island's screen
    if seen.full {
        let r = app.island_ui.place.screens.get(app.island_ui.place.screen).map(|s| s.rect);
        host.place(r.map(|(x, y, w, h)| Frame { at: (x, y, w, h), shape: Shape::Round((x, y, w, h, 0)), holes: Vec::new(), inset: (0, 0, 0, 0) }));
        return;
    }
    let shown = app.rt.showing() && app.rt.pose == IslandPose::Expanded && !app.island_ui.peeking;
    host.place(shown.then(|| picture_frame(&app.island_ui, &app.rt)));
}

/// The picture has its final size from the start; the island's edge uncovers it as the island opens.
fn picture_frame(ui: &IslandUi, rt: &IslandRuntime) -> Frame {
    let (k, o) = (ui.place.scale(), ui.place.origin);
    let to = |x: f32, y: f32| ((x * k).round() as i32 + o.0, (y * k).round() as i32 + o.1);
    let round = |r: Rect, rad: f32| {
        let ((x, y), (x2, y2)) = (to(r.x, r.y), to(r.x + r.w, r.y + r.h));
        (x, y, x2 - x, y2 - y, (rad * k).round() as i32)
    };
    let (w, h) = ui.picture_size(rt);
    let rad = rt.motion.corner_radius.value;
    if let Some((x, y)) = ui.fly {
        let at = (x.round() as i32, y.round() as i32, (w * k).round() as i32, (h * k).round() as i32);
        let clear = (rad * 0.3 * k) as i32;
        return Frame { at, shape: Shape::Round((at.0, at.1, at.2, at.3, (rad * k) as i32)), holes: Vec::new(), inset: (clear, clear, clear, clear) };
    }
    let full = round(ui.place.rest_rect(w, h, rt.motion.gap.value), rad);
    // The island's own smooth edge stays around the picture's hard one
    let rim = 1.0 / k;
    let r = ui.rest;
    let shape = match &ui.outline {
        Some(edge) => Shape::Poly(edge.iter().map(|p| to(p[0], p[1])).collect()),
        None => {
            // Flush with an edge of the screen, its corners there are square
            let (wx, wy) = ui.place.spot.walls();
            let past = rad * 2.0 * rt.motion.notch_factor.value.clamp(0.0, 1.0);
            let out = |wall: bool| if wall { past } else { 0.0 } - rim;
            let (l, t, rt, b) = (out(wx < 0.0), out(wy < 0.0), out(wx > 0.0), out(wy > 0.0));
            Shape::Round(round(Rect::new(r.x - l, r.y - t, r.w + l + rt, r.h + t + b), rad - rim))
        }
    };
    let mut holes = Vec::new();
    if ui.bar.value > 0.02 {
        let b = ui.bar_rect();
        holes.push(Hole::Round(round(b, b.h * 0.5)));
        for right in ui.edges() {
            let (outer, inner, r) = ui.edge(rt, right);
            holes.push(Hole::Corner(round(outer, 0.0), round(inner, r)));
        }
    }
    let out = ui.bar.value.clamp(0.0, 1.0);
    let clear = rad * 0.3 + 8.0 * out;
    let top = clear.max(ui.bar_rect().y + ui.bar_rect().h + 6.0 - r.y);
    // A mirrored window grows with the island instead of being uncovered by it
    let ((l, t), (rt, b)) = (to(r.x + clear, r.y + top), to(r.x + r.w - clear, r.y + r.h - clear));
    let inset = (l - full.0, t - full.1, full.0 + full.2 - rt, full.1 + full.3 - b);
    Frame { at: (full.0, full.1, full.2, full.3), shape, holes, inset }
}

fn instance_name(data_dir: &std::path::Path) -> String {
    let _ = std::fs::create_dir_all(data_dir);
    let full = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let mut hasher = DefaultHasher::new();
    full.to_string_lossy().to_lowercase().hash(&mut hasher);
    format!("isleit.{:016x}", hasher.finish())
}

fn send_cli_rpc(data_dir: &std::path::Path, method: &str, mut params: serde_json::Map<String, serde_json::Value>) -> bool {
    use std::io::Write;
    let Ok(bytes) = std::fs::read(data_dir.join("rpc.json")) else {
        return false;
    };
    let Ok(info) = serde_json::from_slice::<ipc::RpcInfo>(&bytes) else {
        return false;
    };
    params.insert("token".into(), serde_json::Value::String(info.token));
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params,
    })
    .to_string();
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], info.port));
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(120)) else {
        return false;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    let req = format!(
        "POST / HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        info.port,
        body.len(),
        body
    );
    stream.write_all(req.as_bytes()).is_ok()
}

fn handle_cli_oneshot(args: &[String], data_dir: &std::path::Path) -> bool {
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--toast" | "--notify" => {
                let title = args.get(i + 1).cloned().unwrap_or_default();
                let value = args.get(i + 2).cloned().unwrap_or_default();
                let mut m = serde_json::Map::new();
                m.insert("title".into(), title.into());
                m.insert("value".into(), value.into());
                let _ = send_cli_rpc(data_dir, "isleit.toast", m);
                return true;
            }
            "--push" => {
                let id = args.get(i + 1).cloned().unwrap_or_else(|| "cli".into());
                let title = args.get(i + 2).cloned().unwrap_or_else(|| id.clone());
                let value = args.get(i + 3).cloned().unwrap_or_default();
                let sub = args.get(i + 4).cloned().unwrap_or_default();
                let mut m = serde_json::Map::new();
                m.insert("id".into(), id.into());
                m.insert("title".into(), title.into());
                m.insert("value".into(), value.into());
                m.insert("sub".into(), sub.into());
                m.insert("pulse".into(), true.into());
                if let Some(ac) = args.get(i + 5) {
                    m.insert("accent".into(), ac.clone().into());
                }
                let _ = send_cli_rpc(data_dir, "isleit.pushWidget", m);
                return true;
            }
            "--clear" => {
                let id = args.get(i + 1).cloned().unwrap_or_else(|| "cli".into());
                let mut m = serde_json::Map::new();
                m.insert("id".into(), id.into());
                let _ = send_cli_rpc(data_dir, "isleit.removeWidget", m);
                return true;
            }
            "--shape" => {
                if let Some(sh) = args.get(i + 1) {
                    let mut m = serde_json::Map::new();
                    m.insert("shape".into(), sh.clone().into());
                    let _ = send_cli_rpc(data_dir, "isleit.setShape", m);
                }
                return true;
            }
            "--opacity" => {
                if let Some(v) = args.get(i + 1).and_then(|s| s.parse::<f64>().ok()) {
                    let mut m = serde_json::Map::new();
                    m.insert("opacity".into(), v.into());
                    let _ = send_cli_rpc(data_dir, "isleit.setOpacity", m);
                }
                return true;
            }
            "--widget" => {
                if let Some(w) = args.get(i + 1) {
                    let mut m = serde_json::Map::new();
                    m.insert("widget".into(), w.clone().into());
                    let _ = send_cli_rpc(data_dir, "isleit.setWidget", m);
                }
                return true;
            }
            "--settings" => {
                let mut m = serde_json::Map::new();
                if let Some(p) = args.get(i + 1)
                    && !p.starts_with("--")
                {
                    m.insert("page".into(), p.clone().into());
                }
                let _ = send_cli_rpc(data_dir, "isleit.openSettings", m);
                return true;
            }
            "--expand" => {
                let _ = send_cli_rpc(data_dir, "isleit.expand", serde_json::Map::new());
                return true;
            }
            "--compact" => {
                let _ = send_cli_rpc(data_dir, "isleit.compact", serde_json::Map::new());
                return true;
            }
            "--show" => {
                let _ = send_cli_rpc(data_dir, "isleit.show", serde_json::Map::new());
                return true;
            }
            "--hide" => {
                let _ = send_cli_rpc(data_dir, "isleit.hide", serde_json::Map::new());
                return true;
            }
            "--dark" => {
                let dark = args.get(i + 1).is_none_or(|v| v != "false" && v != "0");
                let mut m = serde_json::Map::new();
                m.insert("dark".into(), dark.into());
                let _ = send_cli_rpc(data_dir, "isleit.setDarkMode", m);
                return true;
            }
            _ => i += 1,
        }
    }
    false
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("ISLEit {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--check") {
        let dir = parse_data_dir(&args);
        let settings = hi_core::settings::Settings::load_with_system_dark(
            &dir,
            hi_win::system::system_prefers_dark(),
        );
        let pulse = hi_win::system::poll_system_pulse();
        println!(
            "ISLEit {} OK | data={} | shape={:?} | cpu={}% ram={}%",
            env!("CARGO_PKG_VERSION"),
            dir.display(),
            settings.shape,
            pulse.cpu_percent,
            pulse.ram_percent
        );
        return;
    }

    let data_dir = parse_data_dir(&args);
    if handle_cli_oneshot(&args, &data_dir) {
        return;
    }
    // One copy per data folder: a second launch shows the running island and exits
    if !args.iter().any(|a| a == "--allow-capture") && !hi_win::system::claim_single_instance(&instance_name(&data_dir)) {
        // The first copy may still be starting, so give it a moment to answer
        for _ in 0..20 {
            if send_cli_rpc(&data_dir, "isleit.show", serde_json::Map::new()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        return;
    }
    let mut rt = IslandRuntime::new(data_dir.clone());
    // The installer can add the entry too, so the registry decides what the switch shows
    rt.settings.start_with_windows = hi_win::system::starts_with_windows();
    let bg_tx = rt.bg_tx.clone();

    let rpc_tx = bg_tx.clone();
    if let Ok(info) = ipc::start_rpc_server(&data_dir, move |cmd| {
        let _ = rpc_tx.send(BgUpdate::Ipc(cmd));
    }) {
        log::info!("ISLEit RPC listening on 127.0.0.1:{}", info.port);
    }

    let (tray_tx, tray_rx) = crossbeam_channel::unbounded();
    hi_win::tray::start_tray(tray_tx);
    let bg_tray = bg_tx.clone();
    let _ = std::thread::Builder::new()
        .name("hi-tray-bridge".into())
        .spawn(move || {
            while let Ok(act) = tray_rx.recv() {
                let _ = bg_tray.send(BgUpdate::Tray(act));
            }
        });

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mut island_ui = IslandUi::new(Place::new(&rt.settings, island_win::screens()));
    island_ui.still = !hi_win::system::animations_on();
    let first_scale = island_ui.place.scale();
    let (island_hwnd, settings_hwnd) = create_windows(island_ui.place.origin, first_scale);
    hi_win::drag::accept_drops(island_hwnd, |e| {
        with_app(|app| gestures::on_drop(app, e));
    });
    let tandem_on = Arc::new(AtomicBool::new(rt.settings.tandem));
    let assist = tandem::start(bg_tx.clone(), tandem_on.clone(), &rt.settings.tandem_exe);
    let hwnd_atomic = Arc::new(AtomicIsize::new(island_hwnd));
    let shared_plugins = Arc::new(Mutex::new(rt.settings.plugins.clone()));
    let initial_bat = rt
        .settings
        .plugins
        .iter()
        .find(|p| p.id.eq_ignore_ascii_case("battray"))
        .is_none_or(|p| p.enabled);
    let battray_enabled = Arc::new(AtomicBool::new(initial_bat));
    spawn_background_pollers(
        bg_tx,
        hwnd_atomic,
        data_dir.clone(),
        shared_plugins.clone(),
        battray_enabled.clone(),
    );

    let allow_capture = args.iter().any(|a| a == "--allow-capture");
    // Mark both windows for Rustyfiles cross-process snip reveal & exclude from own DXGI capture
    island_win::set_click_through(island_hwnd, true);
    island_win::mark_glass_window(island_hwnd, true);
    island_win::mark_glass_window(settings_hwnd, true);
    if !allow_capture {
        island_win::set_exclude_from_capture(island_hwnd, true);
        island_win::set_exclude_from_capture(settings_hwnd, true);
    }

    let cross_reveal = island_win::AffinityReveal::start(|| {
        REVEAL_WAKE.store(true, Ordering::Release);
    });

    let mut gfx = Gfx::open(island_hwnd, first_scale, settings_hwnd);
    assert!(gfx.is_some(), "failed to initialize the D3D11 + DirectWrite renderer");

    APP.with(|cell| {
        *cell.borrow_mut() = Some(AppState {
            rt,
            island_hwnd,
            settings_hwnd,
            settings_open: false,
            island_ui,
            settings_ui: SettingsUi::new(),
            dragging_settings: None,
            shared_plugins,
            battray_enabled,
            dirty_island: true,
            dirty_settings: true,
            pending_color_pick: None,
            pending_show_settings: false,
            pending_hide_settings: false,
            pending_focus_island: false,
            last_click_through: Some(true),
            last_activatable: false,
            prev_lbutton_down: false,
            external_drag: false,
            pending_drag_out: None,
            dragging_out: false,
            host: None,
            assist,
            tandem_on,
            allow_capture,
            real_click: false,
            zipping: false,
            inbox_open: false,
            quit: false,
            last_frame: Instant::now(),
            last_second_tick: Instant::now(),
        });
    });

    let mut ext_revealed = false;
    let mut ext_reveal_until: Option<Instant> = None;
    let mut last_desk_poll = Instant::now();
    let mut last_present_at = Instant::now() - Duration::from_secs(1);
    // True once the hidden island has been presented as fully transparent
    let mut tucked_cleared = false;
    let mut window_at = (i32::MIN, i32::MIN);

    // Unified single-swapchain Win32 message + D3D11/DirectWrite frame loop
    'main_loop: loop {
        let frame_start = Instant::now();
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    break 'main_loop;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        let Some(g) = gfx.as_mut() else {
            std::thread::sleep(Duration::from_millis(250));
            let scale = with_app(|app| app.island_ui.place.scale()).unwrap_or(1.0);
            gfx = Gfx::open(island_hwnd, scale, settings_hwnd);
            tucked_cleared = false;
            with_app(|app| {
                app.dirty_island = true;
                app.dirty_settings = true;
            });
            continue;
        };
        if RELAYOUT.swap(false, Ordering::AcqRel) {
            if let Some((origin, scale)) = with_app(place_island) {
                island_win::set_island_rect(island_hwnd, origin.0, origin.1, (WINDOW_W * scale) as i32, (WINDOW_H * scale) as i32);
            }
            if !island_win::is_on_screen(settings_hwnd) {
                center_on_primary(settings_hwnd);
            }
            g.gpu.reset_duplication();
            tucked_cleared = false;
            with_app(|app| {
                app.dirty_island = true;
                app.dirty_settings = true;
            });
        }

        // 1. Cross-process snip reveal handshake (Rustyfiles snip: Win+Shift+S / Dock / --snip)
        if !allow_capture
            && let Some(ref rev) = cross_reveal
            && (REVEAL_WAKE.swap(false, Ordering::AcqRel) || rev.is_requested())
            && rev.is_requested()
        {
            let manage = !ext_revealed;
            if manage {
                island_win::set_exclude_from_capture(island_hwnd, false);
                island_win::set_exclude_from_capture(settings_hwnd, false);
            }
            rev.set_acknowledged(true);
            let started = Instant::now();
            while rev.is_requested() && started.elapsed() < Duration::from_millis(1500) {
                std::thread::sleep(Duration::from_millis(5));
            }
            if rev.is_requested() {
                rev.force_clear_request();
            }
            rev.set_acknowledged(false);
            if manage {
                island_win::set_exclude_from_capture(island_hwnd, true);
                island_win::set_exclude_from_capture(settings_hwnd, true);
                island_win::dwm_flush_twice();
                g.gpu.reset_duplication();
            }
            rev.notify_resumed();
            continue;
        }

        // 2. External snip tool reveal (Windows Snipping Tool / Win+Shift+S / PrintScreen / ShareX)
        if !allow_capture {
            let now = Instant::now();
            let snip_now = island_win::is_screenshot_tool_active();
            let want_rev = if snip_now {
                ext_reveal_until = Some(now + Duration::from_millis(900));
                true
            } else if ext_revealed && ext_reveal_until.is_some_and(|t| now < t) {
                true
            } else {
                ext_reveal_until = None;
                false
            };
            if want_rev != ext_revealed {
                ext_revealed = want_rev;
                island_win::set_exclude_from_capture(island_hwnd, !ext_revealed);
                island_win::set_exclude_from_capture(settings_hwnd, !ext_revealed);
                if !ext_revealed {
                    island_win::dwm_flush_twice();
                    g.gpu.reset_duplication();
                }
            }
            if ext_revealed {
                std::thread::sleep(Duration::from_millis(12));
                continue;
            }
        }

        // 3. Drain background channels, check cursor-edge reveal/auto-collapse, and step springs
        let (should_quit, animating, is_tucked, need_island, need_settings) = with_app(|app| {
            while let Ok(upd) = app.rt.bg_rx.try_recv() {
                match upd {
                    BgUpdate::Media(m) => {
                        if app.rt.media != m {
                            app.rt.media = m;
                            if app.rt.pose != IslandPose::Tucked {
                                app.dirty_island = true;
                            }
                        }
                    }
                    BgUpdate::Audio(a) => {
                        if app.rt.audio != a {
                            app.rt.audio = a;
                            if app.rt.pose != IslandPose::Tucked {
                                app.dirty_island = true;
                            }
                        }
                    }
                    BgUpdate::AudioPeak(peak) => {
                        if (app.rt.audio.master_peak - peak).abs() > 0.015 {
                            app.rt.audio.master_peak = peak;
                            if app.rt.pose != IslandPose::Tucked {
                                app.dirty_island = true;
                            }
                        }
                    }
                    BgUpdate::Privacy(p) => {
                        app.rt.privacy = p;
                    }
                    BgUpdate::Pulse(p) => {
                        app.island_ui.push_pulse_sample(p.cpu_percent, p.ram_percent);
                        let bat_changed = app.rt.pulse.battery_percent != p.battery_percent
                            || app.rt.pulse.charging != p.charging;
                        app.rt.pulse = p;
                        if app.rt.pose == IslandPose::Expanded || (app.rt.pose != IslandPose::Tucked && bat_changed) {
                            app.dirty_island = true;
                        }
                    }
                    BgUpdate::ForegroundFullscreen(fullscreen) => {
                        if app.rt.settings.tuck_in_fullscreen {
                            if fullscreen && app.rt.pose != IslandPose::Tucked {
                                app.island_ui.fullscreen_tucked = true;
                                app.rt.pose = IslandPose::Tucked;
                                app.dirty_island = true;
                            } else if !fullscreen && app.island_ui.fullscreen_tucked {
                                app.island_ui.fullscreen_tucked = false;
                                if !app.island_ui.manually_hidden {
                                    app.rt.pose = IslandPose::Compact;
                                    app.island_ui.last_active_at = Instant::now();
                                    app.dirty_island = true;
                                }
                            }
                        }
                    }
                    BgUpdate::ClipboardText(t) => {
                        app.rt.clipboard.push_text(t);
                        app.dirty_island = true;
                    }
                    BgUpdate::ClipboardFiles(f) => {
                        app.rt.clipboard.push_files(f);
                        app.dirty_island = true;
                    }
                    BgUpdate::Notifications(list) => {
                        let seeded = app.rt.notifications_seeded;
                        let mut newest: Option<hi_core::stores::NotificationItem> = None;
                        let mut any_added = false;
                        for n in list {
                            let cand = n.clone();
                            if app.rt.inbox.upsert(n) {
                                any_added = true;
                                if seeded
                                    && newest
                                        .as_ref()
                                        .is_none_or(|cur| cand.received_at >= cur.received_at)
                                {
                                    newest = Some(cand);
                                }
                            }
                        }
                        if !seeded {
                            app.rt.notifications_seeded = true;
                        }
                        if let Some(n) = newest {
                            let title_raw = if !n.title.trim().is_empty() {
                                n.title.trim()
                            } else if !n.app_name.trim().is_empty() {
                                n.app_name.trim()
                            } else {
                                "Notification"
                            };
                            let val_raw = if !n.body.trim().is_empty() {
                                n.body.trim()
                            } else if !n.app_name.trim().is_empty() && n.app_name.trim() != title_raw {
                                n.app_name.trim()
                            } else {
                                ""
                            };
                            let title_clean: String = title_raw
                                .replace(['\r', '\n'], " ")
                                .chars()
                                .take(42)
                                .collect();
                            let val_clean: String = val_raw
                                .replace(['\r', '\n'], " ")
                                .chars()
                                .take(56)
                                .collect();
                            let ac = format!(
                                "#{:02X}{:02X}{:02X}",
                                (app.rt.settings.silhouette_rgb()[0] * 255.0).round() as u8,
                                (app.rt.settings.silhouette_rgb()[1] * 255.0).round() as u8,
                                (app.rt.settings.silhouette_rgb()[2] * 255.0).round() as u8,
                            );
                            let dur = Duration::from_millis(4800);
                            app.rt.active_toast = Some((
                                hi_core::ipc::LiveToast {
                                    title: title_clean.clone(),
                                    value: val_clean,
                                    accent: Some(ac),
                                    duration_ms: 4800,
                                },
                                Instant::now() + dur,
                            ));
                            app.rt.active_toast_tab = Some(crate::state::WidgetTab::Inbox);
                            app.rt.toast_note = n.id;
                            app.island_ui.last_active_at = Instant::now();
                            if app.rt.pose == IslandPose::Tucked
                                && !app.island_ui.manually_hidden
                                && !app.island_ui.fullscreen_tucked
                            {
                                island_win::set_visible(app.island_hwnd, true);
                                app.rt.pose = IslandPose::Compact;
                            }
                            if app.rt.pose == IslandPose::Expanded
                                && app.rt.active_tab != crate::state::WidgetTab::Inbox
                            {
                                let fb: String = title_clean.chars().take(18).collect();
                                app.island_ui.set_feedback(&fb);
                            }
                            app.rt.motion.kick_pulse(38.0, 12.0);
                            app.dirty_island = true;
                        } else if any_added {
                            app.dirty_island = true;
                        }
                    }
                    BgUpdate::BatTray(devs) => {
                        let cards = hi_win::battray::to_live_cards(&devs);
                        app.rt.battery_devices = devs;
                        app.rt.live_cards.retain(|c| !c.id.starts_with("battray:"));
                        for c in cards {
                            app.rt.upsert_live_card(c);
                        }
                        app.dirty_island = true;
                    }
                    BgUpdate::PluginCards(cards) => {
                        app.rt.live_cards.retain(|c| !c.id.starts_with("plugin:"));
                        for c in cards {
                            app.rt.upsert_live_card(c);
                        }
                        app.dirty_island = true;
                    }
                    BgUpdate::PluginsReloaded(list) => {
                        app.rt.settings.plugins = list;
                        sync_poller_state(app);
                        app.dirty_island = true;
                        app.dirty_settings = true;
                    }
                    BgUpdate::ShelfZipped(dest) => {
                        app.zipping = false;
                        app.island_ui.set_feedback(if dest.is_some() { "Zipped" } else { "Zip Failed" });
                        if let Some(dest) = dest {
                            hi_win::system::reveal_in_folder(&dest);
                        }
                        app.dirty_island = true;
                    }
                    BgUpdate::Assist(u) => {
                        if let tandem::Update::Failed(why) = &u {
                            gestures::toast(app, "Tandem", why);
                        }
                        let asks = app.rt.assist.apply(u);
                        if asks {
                            app.island_ui.last_active_at = Instant::now();
                            if app.rt.pose == IslandPose::Tucked && !app.island_ui.manually_hidden {
                                app.rt.pose = IslandPose::Compact;
                            }
                            app.rt.motion.kick_pulse(30.0, 12.0);
                        }
                        app.dirty_island = true;
                    }
                    BgUpdate::Wallpaper(rgb) => {
                        app.rt.settings.wallpaper = Some(rgb);
                        app.dirty_island = true;
                        app.dirty_settings = true;
                    }
                    BgUpdate::ThemeFiles => {
                        let dark = app.rt.settings.dark_mode;
                        if app.rt.settings.sync_rustyfiles_glass
                            && app.rt.settings.reload_rustyfiles_theme_with_system(false, hi_win::system::system_prefers_dark())
                        {
                            app.rt.settings.dark_mode = dark;
                            app.dirty_island = true;
                            app.dirty_settings = true;
                        }
                    }
                    BgUpdate::Done(what) => gestures::toast(app, what, ""),
                    BgUpdate::Watch(path) => {
                        if let Some(url) = hi_win::windows::page_address(&path) {
                            gestures::watch_page(app, url);
                        }
                    }
                    BgUpdate::Ipc(cmd) => handle_ipc(app, cmd),
                    BgUpdate::Tray(act) => handle_tray(app, act),
                }
            }

            if app.last_second_tick.elapsed() >= Duration::from_secs(1) {
                app.last_second_tick = Instant::now();
                if app.rt.prune_stale_cards() {
                    app.dirty_island = true;
                }
                if let Some(finished) = app.rt.focus.tick_second(&app.rt.data_dir) {
                    app.rt.sync_zen_outputs(app.island_hwnd);
                    let (title, value) = match finished {
                        hi_core::focus::FocusPhase::Work => ("Focus Done", "Take a break"),
                        hi_core::focus::FocusPhase::ShortBreak => ("Break Done", "Back to focus"),
                        hi_core::focus::FocusPhase::LongBreak => ("Break Done", "Cycle complete"),
                        hi_core::focus::FocusPhase::Idle => ("Focus", "Ready"),
                    };
                    let ac = format!(
                        "#{:02X}{:02X}{:02X}",
                        (app.rt.settings.silhouette_rgb()[0] * 255.0).round() as u8,
                        (app.rt.settings.silhouette_rgb()[1] * 255.0).round() as u8,
                        (app.rt.settings.silhouette_rgb()[2] * 255.0).round() as u8,
                    );
                    let dur = Duration::from_millis(3200);
                    app.rt.active_toast = Some((
                        hi_core::ipc::LiveToast {
                            title: title.into(),
                            value: value.into(),
                            accent: Some(ac),
                            duration_ms: 3200,
                        },
                        Instant::now() + dur,
                    ));
                    app.rt.active_toast_tab = Some(crate::state::WidgetTab::Focus);
                    app.island_ui.last_active_at = Instant::now();
                    if app.rt.pose == IslandPose::Tucked
                        && !app.island_ui.manually_hidden
                        && !app.island_ui.fullscreen_tucked
                    {
                        island_win::set_visible(app.island_hwnd, true);
                        app.rt.pose = IslandPose::Compact;
                    }
                    app.rt.motion.kick_pulse(34.0, 10.0);
                    app.dirty_island = true;
                }
                if app.rt.pose != IslandPose::Tucked {
                    match &app.host {
                        Some(h) if h.is_placed() => island_win::keep_over(h.window(), app.island_hwnd),
                        _ => island_win::ensure_topmost(app.island_hwnd),
                    }
                    if app.rt.focus.running
                        || (app.rt.pose == IslandPose::Expanded
                            && matches!(
                                app.rt.active_tab,
                                crate::state::WidgetTab::Live | crate::state::WidgetTab::Clock
                            ))
                    {
                        app.dirty_island = true;
                    }
                }
            }

            // Cursor-edge hover reveal, click-outside collapse & Esc collapse
            let (btn_down, btn_edge) = island_win::poll_outside_click();
            let esc_pressed = island_win::poll_escape_pressed();
            let mut cursor_inside = false;
            let mut cursor_in_settings = false;
            if app.island_ui.active_slider.is_none()
                && app.island_ui.press.is_none()
                && let Some((cx_px, cy_px)) = hi_win::system::cursor_pos()
            {
                if app.settings_open
                    && let Some((sl, st, sr, sb)) = island_win::window_rect_px(app.settings_hwnd)
                {
                    cursor_in_settings = cx_px >= sl && cx_px <= sr && cy_px >= st && cy_px <= sb;
                }
                let (wx, wy) = app.island_ui.place.to_window((cx_px, cy_px));
                app.island_ui.pointer = Some((wx, wy));
                let inside = app.island_ui.covers(&app.rt, wx, wy);
                cursor_inside = inside;
                app.island_ui.wait_for_leave &= inside;
                // Ctrl over the island lets the user see and click what is behind it. It lasts a moment
                // longer than the key, so the click itself does not have to be a Ctrl+click.
                if !inside || app.island_ui.typing.is_some() {
                    app.island_ui.peek_until = None;
                } else if island_win::ctrl_held() {
                    app.island_ui.peek_until = Some(Instant::now() + PEEK_LINGER);
                }
                let peek = app.island_ui.peek_until.is_some_and(|t| Instant::now() < t);
                let peeking = peek && app.rt.pose != IslandPose::Tucked;
                if app.island_ui.peeking != peeking {
                    app.island_ui.peeking = peeking;
                    app.dirty_island = true;
                }
                if !inside && btn_down {
                    app.external_drag = true;
                } else if !btn_down {
                    app.external_drag = false;
                }
                if inside && !app.external_drag {
                    app.island_ui.last_active_at = Instant::now();
                    let wake_ready = app
                        .island_ui
                        .hidden_at
                        .is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
                    if app.rt.pose == IslandPose::Tucked && wake_ready && !peek && !app.island_ui.wait_for_leave {
                        app.island_ui.manually_hidden = false;
                        app.island_ui.hidden_at = None;
                        island_win::set_visible(app.island_hwnd, true);
                        app.island_ui.hovered = true;
                        app.rt.pose = IslandPose::Compact;
                        app.dirty_island = true;
                        app.dirty_settings = true;
                    }
                } else if app.island_ui.hovered {
                    app.island_ui.hovered = false;
                    app.island_ui.last_active_at = Instant::now();
                    if app.rt.pose == IslandPose::Expanded && app.island_ui.unhovered_at.is_none() {
                        app.island_ui.unhovered_at = Some(Instant::now());
                    }
                    app.dirty_island = true;
                } else if app.rt.pose == IslandPose::Expanded && app.island_ui.unhovered_at.is_none() {
                    app.island_ui.unhovered_at = Some(Instant::now());
                }
            } else if app.island_ui.active_slider.is_some() || app.island_ui.press.is_some() {
                cursor_inside = true;
            }

            // Collapse Expanded -> Compact when clicking outside the island (even if Settings is open) or pressing Esc
            let clicked_outside = btn_edge || (btn_down && !app.prev_lbutton_down);
            // A live picture stays open while the user works elsewhere
            let watching = app.rt.showing();
            if app.rt.pose == IslandPose::Expanded
                && !watching
                && app.island_ui.typing.is_none()
                && app.island_ui.active_slider.is_none()
                && ((esc_pressed && !app.settings_open)
                    || (!cursor_inside && !cursor_in_settings && clicked_outside))
            {
                app.rt.pose = IslandPose::Compact;
                app.island_ui.unhovered_at = None;
                app.island_ui.last_active_at = Instant::now();
                app.dirty_island = true;
            }
            app.prev_lbutton_down = btn_down;

            if app.rt.settings.auto_hide
                && !app.island_ui.manually_hidden
                && !app.island_ui.hovered
                && !app.settings_open
                && !watching
                && app.island_ui.typing.is_none()
                && app.island_ui.place.dock.is_none()
            {
                let delay = Duration::from_secs(app.rt.settings.auto_rehide_secs.clamp(1, 15) as u64);
                let live_activity = app.rt.active_toast.is_some()
                    || app.rt.assist.is_active()
                    || app.rt.drop.is_some()
                    || (app.rt.media.active && app.rt.media.playing)
                    || app.rt.focus.running
                    || app.rt.privacy.mic_in_use
                    || app.rt.privacy.cam_in_use;
                if app.rt.pose == IslandPose::Expanded
                    && app.island_ui.unhovered_at.is_some_and(|t| t.elapsed() >= delay)
                {
                    app.rt.pose = IslandPose::Compact;
                    app.island_ui.unhovered_at = None;
                    app.island_ui.last_active_at = Instant::now();
                    app.dirty_island = true;
                } else if app.rt.pose == IslandPose::Compact
                    && !live_activity
                    && app.island_ui.last_active_at.elapsed() >= delay
                {
                    app.rt.pose = IslandPose::Tucked;
                    app.dirty_island = true;
                }
            }

            // Leaving the Inbox marks what it showed as read, which clears the unread dot and badge
            let inbox_open = app.rt.pose == IslandPose::Expanded && app.rt.active_tab == WidgetTab::Inbox;
            if app.inbox_open && !inbox_open && app.rt.inbox.unread_count() > 0 {
                app.rt.inbox.mark_all_read();
                app.dirty_island = true;
            }
            app.inbox_open = inbox_open;

            // While it is a screen the island has no small form; it is the picture
            if app.rt.showing() && app.rt.pose == IslandPose::Compact && app.rt.drop.is_none() {
                app.rt.pose = IslandPose::Expanded;
                app.dirty_island = true;
            }

            let dt = app.last_frame.elapsed().as_secs_f32();
            app.last_frame = Instant::now();
            if app.island_ui.step(&mut app.rt, dt) {
                app.dirty_island = true;
            }
            if app.settings_open {
                if app.settings_ui.step(&app.rt.settings, dt) {
                    app.dirty_settings = true;
                }
                if app.settings_ui.page == crate::settings_ui::SettingsPage::Style {
                    // The volume samples move with whatever is playing
                    let peak = app.rt.audio.master_peak;
                    let bands = if peak > 0.01 { hi_win::spectrum::watch() } else { [0.0; volume::BANDS] };
                    if app.settings_ui.volume.step(dt, peak, &bands) {
                        app.dirty_settings = true;
                    }
                }
            }

            if std::mem::take(&mut app.rt.place_changed) | std::mem::take(&mut app.rt.spot_tabs_changed) {
                gestures::save(app);
                app.dirty_settings = true;
            }
            if std::mem::take(&mut app.rt.relayout) {
                RELAYOUT.store(true, Ordering::Release);
            }
            step_screen(app);

            let animating = app.island_ui.is_live_animating(&app.rt)
                || (app.settings_open && !app.settings_ui.is_settled())
                || app.island_ui.active_slider.is_some()
                || app.island_ui.press.is_some_and(|p| p.moved)
                || app.settings_ui.active_slider.is_some()
                || app.dragging_settings.is_some();
            let tucked = app.rt.pose == IslandPose::Tucked && app.island_ui.is_settled(&app.rt);
            // Cross-process click-through via WS_EX_LAYERED | WS_EX_TRANSPARENT (preserves outer drop shadow & glow)
            let click_through = tucked
                || app.island_ui.manually_hidden
                || app.island_ui.peeking
                || (!cursor_inside
                    && app.island_ui.active_slider.is_none()
                    && app.island_ui.press.is_none());
            if app.last_click_through != Some(click_through) {
                app.last_click_through = Some(click_through);
                island_win::set_click_through(app.island_hwnd, click_through);
            }
            // A strip at the edge is still drawn, but only when it changes
            let tucked = tucked && app.rt.motion.opacity.value < 0.01;
            (app.quit, animating, tucked, app.dirty_island, app.settings_open && app.dirty_settings)
        })
        .unwrap_or((true, false, true, false, false));

        if should_quit {
            break;
        }

        // The window follows the island; moved outside the borrow because Windows calls back into it
        if let Some(origin) = with_app(|app| app.island_ui.place.origin)
            && window_at != origin
        {
            window_at = origin;
            island_win::move_window(island_hwnd, origin.0, origin.1);
        }
        if let Some(path) = with_app(|app| {
            let path = app.pending_drag_out.take();
            app.dragging_out = path.is_some();
            path
        })
        .flatten()
        {
            hi_win::drag::drag_out(island_hwnd, &[path]);
            with_app(|app| {
                app.dragging_out = false;
                app.island_ui.pressing = false;
                app.dirty_island = true;
            });
        }

        let (pending_pick, show_settings, hide_settings, focus_island, want_activatable) = with_app(|app| {
            let pick = app.pending_color_pick.take();
            let show = std::mem::take(&mut app.pending_show_settings);
            let hide = std::mem::take(&mut app.pending_hide_settings);
            let focus = std::mem::take(&mut app.pending_focus_island);
            let activatable = app.island_ui.typing.is_some();
            let changed = if app.last_activatable != activatable {
                app.last_activatable = activatable;
                Some(activatable)
            } else {
                None
            };
            (pick, show, hide, focus, changed)
        })
        .unwrap_or((None, false, false, false, None));

        if let Some(activatable) = want_activatable
            && island_hwnd != 0
        {
            unsafe {
                let h = HWND(island_hwnd as *mut _);
                let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                let next = if activatable {
                    ex & !WS_EX_NOACTIVATE.0
                } else {
                    ex | WS_EX_NOACTIVATE.0
                };
                if next != ex {
                    SetWindowLongW(h, GWL_EXSTYLE, next as i32);
                }
            }
        }
        if hide_settings && settings_hwnd != 0 {
            unsafe {
                let _ = ShowWindow(HWND(settings_hwnd as *mut _), SW_HIDE);
            }
        } else if show_settings && settings_hwnd != 0 {
            unsafe {
                let h = HWND(settings_hwnd as *mut _);
                let _ = ShowWindow(h, SW_SHOW);
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                let _ = SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
                let _ = SetForegroundWindow(h);
            }
        }
        if focus_island && island_hwnd != 0 {
            unsafe {
                let h = HWND(island_hwnd as *mut _);
                let _ = SetForegroundWindow(h);
                let _ = SetFocus(Some(h));
            }
        }
        if let Some(target) = pending_pick {
            let cur = with_app(|app| get_target_color(&app.rt.settings, target).to_string())
                .unwrap_or_else(|| "#0A84FF".to_string());
            if let Some(picked) = hi_win::system::pick_color_dialog(settings_hwnd, &cur) {
                with_app(|app| {
                    set_target_color(&mut app.rt.settings, target, picked);
                    app.rt.settings.save(&app.rt.data_dir);
                    app.dirty_settings = true;
                    app.dirty_island = true;
                });
            }
        }

        // 4. Smart GPU rendering: 0% GPU when tucked/idle, locked VSync when animating
        // The solid look never samples the desktop, so it skips screen capture entirely
        let glass = with_app(|a| a.rt.settings.theme == Theme::Glass).unwrap_or(false);
        let (_, mut desk_updated) = if glass
            && (!is_tucked || need_settings)
            && (animating || last_desk_poll.elapsed() >= Duration::from_millis(100))
        {
            last_desk_poll = Instant::now();
            g.gpu.capture_desktop_status()
        } else {
            (false, false)
        };
        if last_present_at.elapsed() < Duration::from_millis(180) {
            desk_updated = false;
        }

        let draw_island = !is_tucked && (need_island || desk_updated || animating);
        let settings_open = with_app(|a| a.settings_open).unwrap_or(false);
        let draw_settings = settings_open && (need_settings || desk_updated);
        let mut device_lost = false;

        if draw_island {
            with_app(|app| {
                let s = &app.rt.settings;
                let sc = app.island_ui.place.scale();
                let (px, py, pw, ph) = app.island_ui.pill_rect;
                let outline = app.island_ui.outline;
                let look = LookParams {
                    frost: s.frost,
                    tint: s.tint,
                    refraction: s.refraction,
                    saturation: s.saturation,
                };
                let opts = GlassOptions {
                    dark: s.is_dark(),
                    scale: sc,
                    radius_css: app.rt.motion.corner_radius.value,
                    walls: app.island_ui.place.spot.walls(),
                    border: Palette::border(s),
                    shape: [px * sc, py * sc, pw * sc, ph * sc],
                    notch_factor: app.rt.motion.notch_factor.value,
                    opacity: (app.rt.motion.opacity.value * s.opacity).clamp(0.0, 1.0),
                    shadow: if app.rt.motion.notch_factor.value < 0.85 {
                        Some(Shadow::SOFT)
                    } else {
                        Some(Shadow { opacity: 0.26, offset_y_css: 6.0, spread_css: 14.0 })
                    },
                    silhouette_glow: if s.theme == Theme::Glass && s.silhouette_enabled && s.silhouette_intensity > 0.01 {
                        let [r, g, b] = s.silhouette_rgb();
                        Some([r, g, b, s.silhouette_intensity])
                    } else {
                        None
                    },
                    bg_color: if s.active_bg_enabled() { Some(s.active_bg_rgb()) } else { None },
                    solid: Palette::solid_surface(s),
                    beam_phase: app.island_ui.beam_phase,
                    beam_strength: if app.island_ui.hovered || (app.rt.media.active && app.rt.media.playing) || app.rt.focus.running {
                        0.85
                    } else {
                        0.45
                    },
                };
                device_lost |= g
                    .gpu
                    .render_with_ui(&mut g.island, &opts, &look, outline.as_ref().map(|o| &o[..]), animating, |c| app.island_ui.draw(c, &app.rt))
                    .is_err();
                app.dirty_island = false;
            });
            last_present_at = Instant::now();
            tucked_cleared = false;
        } else if is_tucked && need_island && !tucked_cleared {
            // Present one clean transparent frame when entering Tucked so no ghost pixels linger
            with_app(|app| {
                let opts = GlassOptions { opacity: 0.0, ..Default::default() };
                device_lost |= g
                    .gpu
                    .render_with_ui(&mut g.island, &opts, &LookParams::default(), None, false, |_| {})
                    .is_err();
                app.dirty_island = false;
            });
            tucked_cleared = true;
            last_present_at = Instant::now();
        }

        if draw_settings {
            with_app(|app| {
                let s = &app.rt.settings;
                let sc = island_win::dpi_scale(app.settings_hwnd);
                let look = LookParams {
                    frost: s.frost,
                    tint: s.tint,
                    refraction: s.refraction,
                    saturation: s.saturation,
                };
                let opts = GlassOptions {
                    dark: s.is_dark(),
                    border: Palette::border(s),
                    scale: sc,
                    radius_css: 18.0f32.min(theme::max_radius(s)),
                    walls: (0.0, 0.0),
                    shape: [0.0, 0.0, SETTINGS_W * sc, SETTINGS_H * sc],
                    notch_factor: 0.0,
                    opacity: 1.0,
                    shadow: None,
                    silhouette_glow: None,
                    bg_color: if s.active_bg_enabled() { Some(s.active_bg_rgb()) } else { None },
                    solid: Palette::solid_surface(s),
                    beam_phase: app.island_ui.beam_phase,
                    beam_strength: 0.30,
                };
                let hidden = app.island_ui.manually_hidden || app.rt.pose == IslandPose::Tucked;
                device_lost |= g
                    .gpu
                    .render_with_ui(&mut g.settings, &opts, &look, None, false, |c| {
                        app.settings_ui.draw(c, &app.rt.settings, hidden);
                    })
                    .is_err();
                app.dirty_settings = false;
            });
            last_present_at = Instant::now();
        }

        if device_lost {
            log::warn!("GPU device lost, rebuilding the renderer");
            gfx = None;
            continue;
        }

        // An animating island follows the screen refresh; everything else must sleep
        if draw_island && animating {
            island_win::pace_frame(frame_start);
        } else {
            let settings_moving = settings_open && animating;
            let ms = if settings_moving { 8 } else if is_tucked { 60 } else { 33 };
            std::thread::sleep(Duration::from_millis(ms));
        }
    }

    hi_win::tray::stop_tray();
    hi_core::disk::flush();
    let rpc_path = data_dir.join("rpc.json");
    if let Ok(bytes) = std::fs::read(&rpc_path)
        && let Ok(info) = serde_json::from_slice::<ipc::RpcInfo>(&bytes)
        && info.pid == std::process::id()
    {
        let _ = std::fs::remove_file(&rpc_path);
    }
    island_win::mark_glass_window(island_hwnd, false);
    island_win::mark_glass_window(settings_hwnd, false);
}
