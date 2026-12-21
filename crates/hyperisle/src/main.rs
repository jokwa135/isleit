//! HyperIsle — HyperGlass Dynamic Island companion for Windows and Rustyfiles add-on.
//!
//! CLI flags:
//!   --data <DIR>       Data & `rpc.json` directory (used by Rustyfiles add-on host)
//!   --version          Print version and exit
//!   --check            Run self-diagnostic check and exit

#![windows_subsystem = "windows"]

mod components;
mod settings_win;
mod state;
mod theme;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use hi_core::agents::ActivityHub;
use hi_core::ipc;
use hi_core::settings::default_data_dir;
use hi_glass::island_win;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::state::{BgUpdate, IslandRuntime};
use crate::view::{IslandView, WINDOW_H, WINDOW_W};

pub(crate) fn native_hwnd(window: &Window) -> isize {
    HasWindowHandle::window_handle(window)
        .ok()
        .and_then(|h| match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
            _ => None,
        })
        .unwrap_or(0)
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

fn spawn_background_pollers(
    tx: crossbeam_channel::Sender<BgUpdate>,
    island_hwnd: Arc<std::sync::atomic::AtomicIsize>,
) {
    // Fast poller: clipboard sequence + media + audio + privacy (every 450ms)
    let tx_fast = tx.clone();
    let _ = std::thread::Builder::new()
        .name("hi-poll-fast".into())
        .spawn(move || {
            let mut last_clip_seq = hi_win::clipboard::sequence_number();
            loop {
                let seq = hi_win::clipboard::sequence_number();
                if seq != last_clip_seq {
                    last_clip_seq = seq;
                    match hi_win::clipboard::read_clipboard() {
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
                std::thread::sleep(Duration::from_millis(450));
            }
        });

    // Medium poller: CPU/RAM/Battery + fullscreen foreground detection + notifications (every 1.2s)
    let _ = std::thread::Builder::new()
        .name("hi-poll-sys".into())
        .spawn(move || {
            let mut tick = 0u64;
            loop {
                let hwnd = island_hwnd.load(std::sync::atomic::Ordering::Relaxed);
                let _ = tx.send(BgUpdate::Pulse(hi_win::system::poll_system_pulse()));
                let _ = tx.send(BgUpdate::Foreground(hi_win::system::poll_foreground(hwnd)));
                if tick.is_multiple_of(3) {
                    let notifs = hi_win::notifications::poll_notifications();
                    if !notifs.is_empty() {
                        let _ = tx.send(BgUpdate::Notifications(notifs));
                    }
                }
                tick = tick.wrapping_add(1);
                std::thread::sleep(Duration::from_millis(1200));
            }
        });
}

fn main() {
    env_logger::init();
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("HyperIsle {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--check") {
        let dir = parse_data_dir(&args);
        let settings = hi_core::settings::Settings::load(&dir);
        let pulse = hi_win::system::poll_system_pulse();
        println!(
            "HyperIsle {} OK | data={} | shape={:?} | cpu={}% ram={}%",
            env!("CARGO_PKG_VERSION"),
            dir.display(),
            settings.shape,
            pulse.cpu_percent,
            pulse.ram_percent
        );
        return;
    }

    let data_dir = parse_data_dir(&args);
    let hub = Arc::new(ActivityHub::new());
    let rt = IslandRuntime::new(data_dir.clone(), hub.clone());
    let bg_tx = rt.bg_tx.clone();

    // Start local JSON-RPC server (writes rpc.json for Rustyfiles add-on bridge)
    let rpc_tx = bg_tx.clone();
    match ipc::start_rpc_server(&data_dir, move |cmd| {
        let _ = rpc_tx.send(BgUpdate::Ipc(cmd));
    }) {
        Ok(info) => log::info!("HyperIsle RPC listening on 127.0.0.1:{}", info.port),
        Err(e) => log::warn!("HyperIsle RPC failed to start: {e}"),
    }

    // Start coding agent named-pipe listeners
    hi_win::agent_pipes::start_agent_pipes(hub);

    // Start Windows System Tray icon (right-click menu: Open, Settings, Tuck, Plugins, Quit)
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

    let hwnd_atomic = Arc::new(std::sync::atomic::AtomicIsize::new(0));
    spawn_background_pollers(bg_tx, hwnd_atomic.clone());

    let (mon_l, mon_t, mon_w, _) = island_win::primary_monitor_rect();

    gpui_windows::SMOOTH_SCROLL.store(false, std::sync::atomic::Ordering::Relaxed);
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
        let x_px = mon_l + (mon_w - WINDOW_W as i32) / 2;
        let y_px = mon_t;

        let bounds = Bounds {
            origin: point(px(x_px as f32), px(y_px as f32)),
            size: size(px(WINDOW_W), px(WINDOW_H)),
        };

        let opts = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..Default::default()
        };

        let hwnd_slot = hwnd_atomic.clone();
        let _ = cx.open_window(opts, move |window, cx| {
            let hwnd = HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|h| match h.as_raw() {
                    RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                    _ => None,
                })
                .unwrap_or(0);

            if hwnd != 0 {
                hwnd_slot.store(hwnd, std::sync::atomic::Ordering::Relaxed);
                // Defer Win32 styling & positioning to next foreground tick so GPUI's App borrow is released
                cx.spawn(async move |_| {
                    island_win::make_island(hwnd);
                    let scale = island_win::dpi_scale(hwnd);
                    let phys_w = (WINDOW_W * scale) as i32;
                    let phys_h = (WINDOW_H * scale) as i32;
                    let phys_x = mon_l + (mon_w - phys_w) / 2;
                    island_win::set_island_rect(hwnd, phys_x, mon_t, phys_w, phys_h);
                    island_win::set_visible(hwnd, true);
                })
                .detach();
            }

            cx.new(|cx| IslandView::new(rt, hwnd, cx))
        });
    });
}
