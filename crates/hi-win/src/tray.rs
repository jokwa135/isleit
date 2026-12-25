//! Windows System Tray icon (`Shell_NotifyIconW`) with left-click toggle and right-click menu
//! (Open / Expand, Settings…, Tuck / Hide, Open Plugins Folder, Quit).

#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use crossbeam_channel::Sender;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_TOPALIGN, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
};
use windows_core::{PCWSTR, w};

const WM_TRAY_ICON: u32 = WM_APP + 42;
const CMD_TOGGLE: usize = 1001;
const CMD_SETTINGS: usize = 1002;
const CMD_TUCK: usize = 1003;
const CMD_PLUGINS_DIR: usize = 1004;
const CMD_QUIT: usize = 1005;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Toggle,
    OpenSettings,
    Tuck,
    OpenPluginsDir,
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IslandMenuAction {
    ToggleExpand,
    /// Shows the copied link on the island.
    ShowLink,
    ShowFile,
    ShowWindow(isize),
    StopShowing,
    Hide,
    OpenSettings,
    Quit,
}

/// Shows a native Win32 context menu at the cursor when right-clicking the island. `on` is whether it is a screen
/// now, and `link` whether a link was copied.
pub fn show_island_context_menu(owner_hwnd: isize, expanded: bool, on: bool, link: bool) -> Option<IslandMenuAction> {
    unsafe {
        let hwnd = HWND(owner_hwnd as *mut _);
        let Ok(menu) = CreatePopupMenu() else {
            return None;
        };
        let add = |id: usize, label: &str| {
            let w = to_wide(label);
            let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
        };
        add(1, if expanded { "Collapse" } else { "Expand" });
        const WINDOWS: usize = 100;
        let windows = crate::windows::list_open();
        if let Ok(sub) = CreatePopupMenu() {
            let put = |id: usize, label: &str, on: bool| {
                // A single & would underline the next letter
                let w = to_wide(&label.replace('&', "&&"));
                let _ = AppendMenuW(sub, if on { MF_STRING } else { MF_STRING | MF_GRAYED }, id, PCWSTR(w.as_ptr()));
            };
            put(5, "Copied link", link);
            put(6, "Video file…", true);
            if !windows.is_empty() {
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, None);
            }
            for (i, w) in windows.iter().enumerate() {
                let short: String = w.title.chars().take(48).collect();
                put(WINDOWS + i, &short, true);
            }
            let w = to_wide("Show on island");
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
        }
        if on {
            add(7, "Stop showing");
        }
        add(2, "Hide ISLEit");
        add(3, "Settings…");
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        add(4, "Quit ISLEit");

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
            pt.x,
            pt.y,
            Some(0),
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        match chosen.0 as usize {
            1 => Some(IslandMenuAction::ToggleExpand),
            2 => Some(IslandMenuAction::Hide),
            3 => Some(IslandMenuAction::OpenSettings),
            4 => Some(IslandMenuAction::Quit),
            5 => Some(IslandMenuAction::ShowLink),
            6 => Some(IslandMenuAction::ShowFile),
            7 => Some(IslandMenuAction::StopShowing),
            i if i >= WINDOWS => windows.get(i - WINDOWS).map(|w| IslandMenuAction::ShowWindow(w.hwnd)),
            _ => None,
        }
    }
}

static TRAY_TX: OnceLock<Sender<TrayAction>> = OnceLock::new();
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static WM_TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static TRAY_JOIN: std::sync::Mutex<Option<std::thread::JoinHandle<()>>> = std::sync::Mutex::new(None);

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn emit(act: TrayAction) {
    if let Some(tx) = TRAY_TX.get() {
        let _ = tx.send(act);
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = (lp.0 as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                emit(TrayAction::Toggle);
            } else if ev == WM_RBUTTONUP {
                show_context_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            match id {
                CMD_TOGGLE => emit(TrayAction::Toggle),
                CMD_SETTINGS => emit(TrayAction::OpenSettings),
                CMD_TUCK => emit(TrayAction::Tuck),
                CMD_PLUGINS_DIR => emit(TrayAction::OpenPluginsDir),
                CMD_QUIT => {
                    emit(TrayAction::Quit);
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            TRAY_HWND.store(0, Ordering::Release);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => {
            let tb_msg = WM_TASKBAR_CREATED.load(Ordering::Relaxed);
            if tb_msg != 0 && msg == tb_msg {
                let hinst = GetModuleHandleW(None).unwrap_or_default();
                let hicon = LoadIconW(Some(hinst.into()), PCWSTR(std::ptr::without_provenance(1)))
                    .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                    .unwrap_or_default();
                let mut tip = [0u16; 128];
                for (dst, src) in tip.iter_mut().zip("ISLEit".encode_utf16()) {
                    *dst = src;
                }
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: 1,
                    uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                    uCallbackMessage: WM_TRAY_ICON,
                    hIcon: hicon,
                    szTip: tip,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_ADD, &nid);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
    }
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let add = |id: usize, label: &str| {
        let w = to_wide(label);
        let _ = AppendMenuW(menu, MF_STRING, id, PCWSTR(w.as_ptr()));
    };
    add(CMD_TOGGLE, "Expand / Compact");
    add(CMD_TUCK, "Show / Hide ISLEit");
    add(CMD_SETTINGS, "Settings…");
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    add(CMD_PLUGINS_DIR, "Open Add-ons Folder");
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    add(CMD_QUIT, "Quit ISLEit");

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN | TPM_BOTTOMALIGN, pt.x, pt.y, Some(0), hwnd, None);
    let _ = DestroyMenu(menu);
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
}

/// Spawns the Windows System Tray icon on a dedicated Win32 message-loop thread.
pub fn start_tray(tx: Sender<TrayAction>) {
    let _ = TRAY_TX.set(tx);
    let handle = std::thread::Builder::new()
        .name("hi-tray".into())
        .spawn(|| unsafe {
            let tb_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
            WM_TASKBAR_CREATED.store(tb_msg, Ordering::Relaxed);
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            let class_name = to_wide("ISLEitTrayHost");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);

            let Ok(hwnd) = CreateWindowExW(
                Default::default(),
                PCWSTR(class_name.as_ptr()),
                None,
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinst.into()),
                None,
            ) else {
                return;
            };
            TRAY_HWND.store(hwnd.0 as isize, Ordering::Release);

            // Load embedded icon resource ID 1 (isleit.ico), fallback to default app icon
            let hicon = LoadIconW(Some(hinst.into()), PCWSTR(std::ptr::without_provenance(1)))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default();

            let mut tip = [0u16; 128];
            for (dst, src) in tip.iter_mut().zip("ISLEit".encode_utf16()) {
                *dst = src;
            }

            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: hwnd,
                uID: 1,
                uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: hicon,
                szTip: tip,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        })
        .ok();
    if let Some(h) = handle {
        *TRAY_JOIN.lock().unwrap_or_else(|p| p.into_inner()) = Some(h);
    }
}

/// Cleanly removes the tray icon (`NIM_DELETE`) and exits the tray message thread.
pub fn stop_tray() {
    let raw = TRAY_HWND.swap(0, Ordering::AcqRel);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(raw as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    if let Some(h) = TRAY_JOIN.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = h.join();
    }
}
