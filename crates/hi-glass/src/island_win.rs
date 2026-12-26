//! Frameless floating/notch island Win32 window helpers.
//! Keeps the island always-on-top, excluded from taskbar/Alt-Tab, and non-activating
//! on mouse click so clicking or dragging never steals focus from games or active apps.

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_EXCLUDED_FROM_PEEK,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmFlush, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, INFINITE, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW, ResetEvent, SetEvent,
    WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GWL_EXSTYLE,
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOPMOST, IsIconic, IsWindowVisible, RemovePropW, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER,
    SetPropW, SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, ShowWindow, SWP_ASYNCWINDOWPOS,
    WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
use windows_core::{PCWSTR, PWSTR, w};

fn hwnd_of(h: isize) -> HWND {
    HWND(h as *mut _)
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

/// Disables DWM border, rounding, and Aero Peek on a frameless glass window without
/// changing its activation style or window procedure.
pub fn make_frameless_glass_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd_of(hwnd);
    unsafe {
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
    }
}

/// Toggles `WS_EX_LAYERED | WS_EX_TRANSPARENT` for cross-process click-through without clipping outer shadows or glow.
pub fn set_click_through(hwnd: isize, transparent: bool) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd_of(hwnd);
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mask = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        let has = (ex & mask) == mask;
        if has == transparent && (transparent || (ex & mask) == 0) {
            return;
        }
        let next = if transparent {
            ex | mask
        } else {
            ex & !mask
        };
        SetWindowLongPtrW(h, GWL_EXSTYLE, next as isize);
        let _ = SetWindowPos(
            h,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Returns true if either primary or secondary mouse button was clicked since the last poll
/// (catches fast clicks between frames via `0x0001` bit) or is currently pressed (`0x8000`).
pub fn poll_outside_click() -> (bool, bool) {
    unsafe {
        let l = GetAsyncKeyState(0x01) as u16;
        let r = GetAsyncKeyState(0x02) as u16;
        let down = ((l | r) & 0x8000) != 0;
        let edge_since_poll = ((l | r) & 0x0001) != 0;
        (down, edge_since_poll)
    }
}

/// True while either Ctrl key (`VK_CONTROL`) is down.
pub fn ctrl_held() -> bool {
    unsafe { GetAsyncKeyState(0x11) < 0 }
}

/// Returns true if Escape (`VK_ESCAPE`) was pressed since the last poll.
pub fn poll_escape_pressed() -> bool {
    unsafe { (GetAsyncKeyState(0x1B) as u16 & 0x0001) != 0 }
}

/// Returns the window's screen-space bounds `(left, top, right, bottom)` in physical pixels.
pub fn window_rect_px(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    if hwnd == 0 {
        return None;
    }
    let mut r = RECT::default();
    unsafe {
        if GetWindowRect(hwnd_of(hwnd), &mut r).is_ok() {
            Some((r.left, r.top, r.right, r.bottom))
        } else {
            None
        }
    }
}

/// Excludes or includes this window from screen capture (used by DXGI capture mode).
pub fn set_exclude_from_capture(hwnd: isize, exclude: bool) {
    if hwnd == 0 {
        return;
    }
    if exclude && std::env::var_os("ISLEIT_REVEAL").is_some() {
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

/// Marks or unmarks this window with the shared `rustyfiles.glass.v1` Win32 property so
/// Rustyfiles' cross-process screen snip discovers this process and runs the freeze-and-reveal handshake.
pub fn mark_glass_window(hwnd: isize, on: bool) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        let h = hwnd_of(hwnd);
        let mut pid = 0u32;
        if GetWindowThreadProcessId(h, Some(&mut pid)) == 0 || pid != GetCurrentProcessId() {
            return;
        }
        if on {
            let _ = SetPropW(h, w!("rustyfiles.glass.v1"), Some(HANDLE(pid as usize as *mut _)));
        } else {
            let _ = RemovePropW(h, w!("rustyfiles.glass.v1"));
        }
    }
}

/// Blocks until the next screen refresh when a frame that began at `start` finished well before it.
/// `Present` alone often returns at once for cheap frames, which would spin the loop.
pub fn pace_frame(start: std::time::Instant) {
    let early = |ms| start.elapsed() < std::time::Duration::from_millis(ms);
    if early(4) {
        unsafe {
            let _ = DwmFlush();
        }
        // The flush does not wait while the display is off
        if early(1) {
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
    }
}

/// Waits for two DWM composition passes so display-affinity changes settle before DXGI resumes.
pub fn dwm_flush_twice() {
    unsafe {
        let _ = DwmFlush();
        let _ = DwmFlush();
    }
}

/// Cross-process freeze-and-reveal handshake matching Rustyfiles (`Local\rustyfiles.glass.reveal.v1`
/// and `Local\rustyfiles.glass.revealed.v1.<pid>`).
pub struct AffinityReveal {
    reveal: isize,
    ack: isize,
    stop: isize,
    resumed: isize,
    watcher: Option<std::thread::JoinHandle<()>>,
}

impl AffinityReveal {
    pub fn start(on_wake: impl Fn() + Send + 'static) -> Option<Self> {
        let wide_z = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let pid = unsafe { GetCurrentProcessId() };
        let reveal_name = wide_z("Local\\rustyfiles.glass.reveal.v1");
        let ack_name = wide_z(&format!("Local\\rustyfiles.glass.revealed.v1.{pid}"));

        let reveal = unsafe { CreateEventW(None, true, false, PCWSTR(reveal_name.as_ptr())) }.ok()?.0 as isize;
        let ack = match unsafe { CreateEventW(None, true, false, PCWSTR(ack_name.as_ptr())) } {
            Ok(h) => h.0 as isize,
            Err(_) => {
                unsafe { let _ = CloseHandle(HANDLE(reveal as *mut _)); }
                return None;
            }
        };
        let stop = match unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
            Ok(h) => h.0 as isize,
            Err(_) => {
                unsafe {
                    let _ = CloseHandle(HANDLE(ack as *mut _));
                    let _ = CloseHandle(HANDLE(reveal as *mut _));
                }
                return None;
            }
        };
        let resumed = match unsafe { CreateEventW(None, false, false, PCWSTR::null()) } {
            Ok(h) => h.0 as isize,
            Err(_) => {
                unsafe {
                    let _ = CloseHandle(HANDLE(stop as *mut _));
                    let _ = CloseHandle(HANDLE(ack as *mut _));
                    let _ = CloseHandle(HANDLE(reveal as *mut _));
                }
                return None;
            }
        };

        let watcher = std::thread::Builder::new()
            .name("hi-glass-reveal".into())
            .spawn(move || {
                let wait_req = [HANDLE(stop as *mut _), HANDLE(reveal as *mut _)];
                let wait_resume = [HANDLE(stop as *mut _), HANDLE(resumed as *mut _)];
                loop {
                    let r = unsafe { WaitForMultipleObjects(&wait_req, false, INFINITE) };
                    if r == WAIT_OBJECT_0 || r.0 != WAIT_OBJECT_0.0 + 1 {
                        break;
                    }
                    on_wake();
                    let done = unsafe { WaitForMultipleObjects(&wait_resume, false, 2000) };
                    if done == WAIT_OBJECT_0 {
                        break;
                    }
                    if unsafe { WaitForSingleObject(HANDLE(reveal as *mut _), 0) } == WAIT_OBJECT_0 {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                }
            })
            .ok()?;

        Some(Self { reveal, ack, stop, resumed, watcher: Some(watcher) })
    }

    pub fn is_requested(&self) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.reveal as *mut _), 0) == WAIT_OBJECT_0 }
    }

    pub fn set_acknowledged(&self, on: bool) {
        unsafe {
            let h = HANDLE(self.ack as *mut _);
            let _ = if on { SetEvent(h) } else { ResetEvent(h) };
        }
    }

    pub fn force_clear_request(&self) {
        unsafe {
            let _ = ResetEvent(HANDLE(self.reveal as *mut _));
        }
    }

    pub fn notify_resumed(&self) {
        unsafe {
            let _ = SetEvent(HANDLE(self.resumed as *mut _));
        }
    }
}

impl Drop for AffinityReveal {
    fn drop(&mut self) {
        unsafe {
            let _ = SetEvent(HANDLE(self.stop as *mut _));
        }
        if let Some(w) = self.watcher.take() {
            let _ = w.join();
        }
        unsafe {
            let _ = ResetEvent(HANDLE(self.ack as *mut _));
            let _ = CloseHandle(HANDLE(self.resumed as *mut _));
            let _ = CloseHandle(HANDLE(self.stop as *mut _));
            let _ = CloseHandle(HANDLE(self.ack as *mut _));
            let _ = CloseHandle(HANDLE(self.reveal as *mut _));
        }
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
            | "microsoft-windows-snippereditor"
            | "microsoft-windows-tablet-snippereditor"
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
        let _ = CloseHandle(proc);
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
    struct SnipCache {
        last_fg: isize,
        last_fg_snip: bool,
        last_class_scan: std::time::Instant,
        last_class_snip: bool,
    }
    thread_local! {
        static SNIP_CACHE: std::cell::RefCell<SnipCache> = std::cell::RefCell::new(SnipCache {
            last_fg: 0,
            last_fg_snip: false,
            last_class_scan: std::time::Instant::now() - std::time::Duration::from_secs(1),
            last_class_snip: false,
        });
    }
    unsafe {
        // VK_SNAPSHOT (PrintScreen) pressed or toggled since last check
        if (GetAsyncKeyState(0x2C) as u16 & 0x8001) != 0 {
            return true;
        }
        // Win+Shift+S hotkey chord: reveal immediately before ScreenClippingHost grabs the desktop
        let win_down = (GetAsyncKeyState(0x5B) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(0x5C) as u16 & 0x8000) != 0;
        let shift_down = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
        let s_down = (GetAsyncKeyState(0x53) as u16 & 0x8001) != 0;
        if win_down && shift_down && s_down {
            return true;
        }
        let fg = GetForegroundWindow();
        let fg_raw = fg.0 as isize;
        SNIP_CACHE.with(|cell| {
            let mut c = cell.borrow_mut();
            if fg_raw != c.last_fg {
                c.last_fg = fg_raw;
                c.last_fg_snip = false;
                if !fg.is_invalid() {
                    let mut cbuf = [0u16; 128];
                    let n = GetClassNameW(fg, &mut cbuf);
                    if n > 0 && is_snip_class(&String::from_utf16_lossy(&cbuf[..n as usize])) {
                        c.last_fg_snip = true;
                    } else if let Some(exe) = hwnd_basename(fg) {
                        if is_snip_exe(&exe) {
                            c.last_fg_snip = true;
                        } else if exe.eq_ignore_ascii_case("ApplicationFrameHost.exe")
                            && let Ok(child) = FindWindowExW(Some(fg), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null())
                            && !child.is_invalid()
                            && hwnd_basename(child).is_some_and(|ch| is_snip_exe(&ch))
                        {
                            c.last_fg_snip = true;
                        }
                    }
                }
            }
            if c.last_fg_snip {
                return true;
            }
            if c.last_class_scan.elapsed() >= std::time::Duration::from_millis(150) {
                c.last_class_scan = std::time::Instant::now();
                c.last_class_snip = is_visible_class(w!("Microsoft-Windows-SnipperToolbar"))
                    || is_visible_class(w!("Microsoft-Windows-Tablet-SnipperToolbar"))
                    || is_visible_class(w!("Microsoft-Windows-SnipperCaptureForm"))
                    || is_visible_class(w!("Microsoft-Windows-Tablet-SnipperCaptureForm"))
                    || is_visible_class(w!("ScreenClippingHost"));
            }
            c.last_class_snip
        })
    }
}

/// Re-asserts topmost Z-order without moving or activating.
/// Keeps a window over all others with the island right under it.
pub fn keep_over(top: isize, island: isize) {
    unsafe {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS;
        let _ = SetWindowPos(hwnd_of(top), Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        let _ = SetWindowPos(hwnd_of(island), Some(hwnd_of(top)), 0, 0, 0, 0, flags);
    }
}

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
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

/// Returns true when any part of the window is on a connected monitor.
pub fn is_on_screen(hwnd: isize) -> bool {
    unsafe { !MonitorFromWindow(hwnd_of(hwnd), MONITOR_DEFAULTTONULL).is_invalid() }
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

/// A connected screen in physical pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// Device name, which stays the same while the screen is connected.
    pub name: String,
    /// `(left, top, width, height)`.
    pub rect: (i32, i32, i32, i32),
    pub scale: f32,
}

/// Every connected screen, the primary one first.
pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows_core::BOOL {
        let out = unsafe { &mut *(out.0 as *mut Vec<(bool, Screen)>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(mon, &mut info.monitorInfo) }.as_bool() {
            let r = info.monitorInfo.rcMonitor;
            let (mut dx, mut dy) = (96, 96);
            let _ = unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
            const PRIMARY: u32 = 1;
            out.push((
                info.monitorInfo.dwFlags & PRIMARY != 0,
                Screen {
                    name: String::from_utf16_lossy(&info.szDevice[..len]),
                    rect: (r.left, r.top, r.right - r.left, r.bottom - r.top),
                    scale: dx.max(48) as f32 / 96.0,
                },
            ));
        }
        true.into()
    }
    let mut found: Vec<(bool, Screen)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|(primary, _)| !primary);
    if found.is_empty() {
        found.push((true, Screen { name: String::new(), rect: primary_monitor_rect(), scale: 1.0 }));
    }
    found.into_iter().map(|(_, s)| s).collect()
}

/// Moves the island window without changing its size or order.
pub fn move_window(hwnd: isize, x: i32, y: i32) {
    if hwnd != 0 {
        unsafe {
            let _ = SetWindowPos(hwnd_of(hwnd), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

/// Returns DPI scale factor (e.g. 1.0, 1.25, 1.5, 2.0) for the given window.
pub fn dpi_scale(hwnd: isize) -> f32 {
    if hwnd == 0 {
        return 1.0;
    }
    let dpi = unsafe { GetDpiForWindow(hwnd_of(hwnd)) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}
