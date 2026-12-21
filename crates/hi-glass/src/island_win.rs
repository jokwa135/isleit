//! Frameless floating/notch island Win32 window helpers.
//! Keeps the island always-on-top, excluded from taskbar/Alt-Tab, and non-activating
//! on mouse click so clicking or dragging never steals focus from games or active apps.

use std::sync::Mutex;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_EXCLUDED_FROM_PEEK,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow, RGN_OR, SetWindowRgn,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, FindWindowExW, FindWindowW, GWL_EXSTYLE, GWLP_WNDPROC,
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST,
    IsIconic, IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowDisplayAffinity,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    WM_MOUSEACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WNDPROC, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};
use windows_core::{PCWSTR, PWSTR, w};

const MA_NOACTIVATE: isize = 3;

static PREV_PROCS: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

fn hwnd_of(h: isize) -> HWND {
    HWND(h as *mut _)
}

/// Computes the extended window style for an island window.
pub fn island_ex_style(ex: u32) -> u32 {
    (ex | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) & !WS_EX_APPWINDOW.0
}

unsafe extern "system" fn island_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return LRESULT(MA_NOACTIVATE);
    }
    if msg == WM_NCCALCSIZE {
        return LRESULT(0);
    }
    let key = hwnd.0 as isize;
    let prev = {
        let mut guard = PREV_PROCS.lock().unwrap_or_else(|p| p.into_inner());
        let found = guard.iter().find(|(h, _)| *h == key).map(|(_, p)| *p);
        if msg == WM_NCDESTROY {
            guard.retain(|(h, _)| *h != key);
        }
        found
    };
    match prev {
        Some(p) => unsafe {
            let proc_fn: WNDPROC = std::mem::transmute(p);
            CallWindowProcW(proc_fn, hwnd, msg, wp, lp)
        },
        None => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Converts a GPUI window HWND into a frameless, non-activating, topmost island.
pub fn make_island(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd_of(hwnd);
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        SetWindowLongPtrW(h, GWL_EXSTYLE, island_ex_style(ex) as isize);

        // Disable DWM border, rounding, and Aero Peek so HyperGlass owns the silhouette
        let ncrp = DWMNCRP_DISABLED.0 as u32;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_NCRENDERING_POLICY,
            &ncrp as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let corner = DWMWCP_DONOTROUND.0 as u32;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let border = DWMWA_COLOR_NONE;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            &border as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let peek: i32 = 1;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_EXCLUDED_FROM_PEEK,
            &peek as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );

        // Install non-activating, frameless WndProc once
        let already = PREV_PROCS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .any(|(k, _)| *k == hwnd);
        if !already {
            let old = SetWindowLongPtrW(h, GWLP_WNDPROC, island_wnd_proc as *const () as isize);
            if old != 0 {
                PREV_PROCS
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((hwnd, old));
            }
        }

        let _ = SetWindowPos(
            h,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
        );
    }
}

/// Moves and resizes the island window without activating it.
pub fn set_island_rect(hwnd: isize, x: i32, y: i32, w: i32, h: i32) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd_of(hwnd),
            Some(HWND_TOPMOST),
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

/// Shows or hides the island window without stealing keyboard focus.
pub fn set_visible(hwnd: isize, visible: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd_of(hwnd), if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Clips the window's hit-test region to the visible pill/notch silhouette so every pixel
/// outside passes mouse clicks straight through to underlying windows.
pub fn set_hit_region(hwnd: isize, x: i32, y: i32, w: i32, h: i32, radius_px: i32, is_notch: bool) {
    if hwnd == 0 || w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let d = (radius_px * 2).min(w).min(h).max(2);
        let rgn = CreateRoundRectRgn(x, y, x + w + 1, y + h + 1, d, d);
        if !rgn.is_invalid() {
            if is_notch && h > 4 {
                // Keep top edge flush with exact width (zero protruding side flaps)
                let top_rgn = CreateRectRgn(x, y, x + w + 1, y + (h / 2) + 1);
                if !top_rgn.is_invalid() {
                    let _ = CombineRgn(Some(rgn), Some(rgn), Some(top_rgn), RGN_OR);
                    let _ = DeleteObject(top_rgn.into());
                }
            }
            // SetWindowRgn takes ownership of the region handle on success.
            let _ = SetWindowRgn(hwnd_of(hwnd), Some(rgn), true);
        }
    }
}

/// Excludes or includes this window from screen capture (used by DXGI capture mode).
pub fn set_exclude_from_capture(hwnd: isize, exclude: bool) {
    if hwnd == 0 {
        return;
    }
    if exclude && std::env::var_os("HYPERISLE_REVEAL").is_some() {
        return;
    }
    unsafe {
        let h = hwnd_of(hwnd);
        if exclude {
            // Clear first so Windows 10 DWM always refreshes affinity cleanly after reveal transitions
            let _ = SetWindowDisplayAffinity(h, WDA_NONE);
        }
        let flag = if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        let _ = SetWindowDisplayAffinity(h, flag);
    }
}

fn is_snip_exe(exe: &str) -> bool {
    matches!(
        exe.to_ascii_lowercase().as_str(),
        "snippingtool.exe"
            | "screensketch.exe"
            | "screenclippinghost.exe"
            | "sharex.exe"
            | "greenshot.exe"
            | "lightshot.exe"
            | "snipaste.exe"
            | "flameshot.exe"
    )
}

fn is_snip_class(cls: &str) -> bool {
    matches!(
        cls.to_ascii_lowercase().as_str(),
        "microsoft-windows-snippertoolbar"
            | "microsoft-windows-tablet-snippertoolbar"
            | "microsoft-windows-snippercaptureform"
            | "microsoft-windows-tablet-snippercaptureform"
            | "screenclippinghost"
    )
}

fn hwnd_basename(hwnd: HWND) -> Option<String> {
    let mut pid = 0u32;
    unsafe {
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0 || pid == 0 {
            return None;
        }
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(proc);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Some(full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string())
    }
}

fn is_visible_class(class: PCWSTR) -> bool {
    unsafe {
        match FindWindowW(class, PCWSTR::null()) {
            Ok(h) if !h.is_invalid() => IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool(),
            _ => false,
        }
    }
}

/// Detects active Windows screenshot tools (Snipping Tool, Win+Shift+S ScreenClippingHost,
/// PrintScreen key, ShareX, Greenshot, Lightshot, Snipaste, Flameshot) so HyperGlass can
/// freeze on its last presented frame and temporarily lift `WDA_EXCLUDEFROMCAPTURE`.
pub fn is_screenshot_tool_active() -> bool {
    unsafe {
        // VK_SNAPSHOT (PrintScreen) pressed or toggled since last check
        if (GetAsyncKeyState(0x2C) as u16 & 0x8001) != 0 {
            return true;
        }
        let fg = GetForegroundWindow();
        if !fg.is_invalid() {
            let mut cbuf = [0u16; 128];
            let n = GetClassNameW(fg, &mut cbuf);
            if n > 0 && is_snip_class(&String::from_utf16_lossy(&cbuf[..n as usize])) {
                return true;
            }
            if let Some(exe) = hwnd_basename(fg) {
                if is_snip_exe(&exe) {
                    return true;
                }
                if exe.eq_ignore_ascii_case("ApplicationFrameHost.exe")
                    && let Ok(child) = FindWindowExW(Some(fg), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null())
                    && !child.is_invalid()
                    && hwnd_basename(child).is_some_and(|c| is_snip_exe(&c))
                {
                    return true;
                }
            }
        }
        is_visible_class(w!("Microsoft-Windows-SnipperToolbar"))
            || is_visible_class(w!("Microsoft-Windows-Tablet-SnipperToolbar"))
            || is_visible_class(w!("Microsoft-Windows-SnipperCaptureForm"))
            || is_visible_class(w!("Microsoft-Windows-Tablet-SnipperCaptureForm"))
            || is_visible_class(w!("ScreenClippingHost"))
    }
}

/// Re-asserts topmost Z-order without moving or activating.
pub fn ensure_topmost(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd_of(hwnd),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        );
    }
}

/// Returns the primary monitor bounds `(left, top, width, height)` in physical pixels.
pub fn primary_monitor_rect() -> (i32, i32, i32, i32) {
    unsafe {
        let mon = MonitorFromWindow(HWND(std::ptr::null_mut()), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            let r: RECT = info.rcMonitor;
            return (r.left, r.top, r.right - r.left, r.bottom - r.top);
        }
    }
    (0, 0, 1920, 1080)
}

/// Returns DPI scale factor (e.g. 1.0, 1.25, 1.5, 2.0) for the given window.
pub fn dpi_scale(hwnd: isize) -> f32 {
    if hwnd == 0 {
        return 1.0;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd_of(hwnd)) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn island_ex_style_sets_tool_and_noactivate_and_clears_appwindow() {
        let styled = island_ex_style(WS_EX_APPWINDOW.0);
        assert_ne!(styled & WS_EX_TOOLWINDOW.0, 0);
        assert_ne!(styled & WS_EX_NOACTIVATE.0, 0);
        assert_eq!(styled & WS_EX_APPWINDOW.0, 0);
    }
}
