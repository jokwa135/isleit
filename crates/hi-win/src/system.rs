//! System pulse (CPU, RAM, Battery), fullscreen/foreground app detection for smart tucking,
//! shell open / DirectLook preview, and Zen click-through screen dim overlay.

#![allow(unsafe_op_in_unsafe_fn)]

use std::path::Path;
use std::sync::Mutex;

use windows::Win32::Foundation::{COLORREF, FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetCursorPos, GetForegroundWindow, GetWindowRect,
    GetWindowThreadProcessId, HWND_TOPMOST, LWA_ALPHA, SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL,
    SWP_NOACTIVATE, SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_core::PCWSTR;

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemPulse {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub battery_percent: Option<u8>,
    pub charging: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ForegroundInfo {
    pub hwnd: isize,
    pub process_name: String,
    pub is_fullscreen: bool,
}

static PREV_CPU: Mutex<(u64, u64, u64)> = Mutex::new((0, 0, 0));

fn ft_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub fn poll_system_pulse() -> SystemPulse {
    let mut pulse = SystemPulse::default();
    unsafe {
        // CPU
        let (mut idle, mut kernel, mut user) =
            (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).is_ok() {
            let (i, k, u) = (ft_u64(idle), ft_u64(kernel), ft_u64(user));
            let mut prev = PREV_CPU.lock().unwrap_or_else(|p| p.into_inner());
            let di = i.saturating_sub(prev.0);
            let dk = k.saturating_sub(prev.1);
            let du = u.saturating_sub(prev.2);
            let total = dk + du;
            if total > 0 && prev.1 > 0 {
                let busy = total.saturating_sub(di);
                pulse.cpu_percent = ((busy * 100) / total).min(100) as u8;
            }
            *prev = (i, k, u);
        }

        // RAM
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() {
            pulse.ram_percent = mem.dwMemoryLoad.min(100) as u8;
        }

        // Battery
        let mut pwr = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut pwr).is_ok() && pwr.BatteryLifePercent <= 100 {
            pulse.battery_percent = Some(pwr.BatteryLifePercent);
            pulse.charging = pwr.ACLineStatus == 1;
        }
    }
    pulse
}

/// Returns the current cursor position in screen pixels.
pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

/// Checks the foreground window and detects whether a fullscreen app or game is active.
pub fn poll_foreground(ignore_hwnd: isize) -> ForegroundInfo {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg.0 as isize == ignore_hwnd {
            return ForegroundInfo::default();
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        let mut proc_name = String::new();
        if pid != 0
            && let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
        {
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                windows_core::PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok()
                && len > 0
            {
                let full = String::from_utf16_lossy(&buf[..len as usize]);
                proc_name = Path::new(&full)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or(full);
            }
            let _ = windows::Win32::Foundation::CloseHandle(h);
        }

        let mut win_rect = RECT::default();
        let mut is_fullscreen = false;
        if GetWindowRect(fg, &mut win_rect).is_ok()
            && !proc_name.eq_ignore_ascii_case("explorer")
            && !proc_name.eq_ignore_ascii_case("SearchHost")
        {
            let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let m = mi.rcMonitor;
                let on_primary = m.left == 0 && m.top == 0;
                is_fullscreen = on_primary
                    && win_rect.left <= m.left + 2
                    && win_rect.top <= m.top + 2
                    && win_rect.right >= m.right - 2
                    && win_rect.bottom >= m.bottom - 2;
            }
        }

        ForegroundInfo {
            hwnd: fg.0 as isize,
            process_name: proc_name,
            is_fullscreen,
        }
    }
}

/// Opens the native Windows full-spectrum color picker dialog (`ChooseColorW`)
/// initialized with `initial_hex` (`#RRGGBB`), returning the chosen `#RRGGBB` if accepted.
pub fn pick_color_dialog(owner_hwnd: isize, initial_hex: &str) -> Option<String> {
    #[repr(C)]
    struct ChooseColorW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        rgb_result: u32,
        lp_cust_colors: *mut u32,
        flags: u32,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
    }
    #[link(name = "comdlg32")]
    unsafe extern "system" {
        fn ChooseColorW(lpcc: *mut ChooseColorW) -> i32;
    }

    let hex = initial_hex.trim().trim_start_matches('#');
    let (r, g, b) = if hex.len() >= 6
        && let Ok(v) = u32::from_str_radix(&hex[..6], 16)
    {
        (((v >> 16) & 0xFF), ((v >> 8) & 0xFF), (v & 0xFF))
    } else {
        (0xD3, 0x64, 0x68)
    };
    // Win32 COLORREF is 0x00BBGGRR
    let init_ref = (b << 16) | (g << 8) | r;
    let mut cust = [0x00FFFFFFu32; 16];
    cust[0] = init_ref;

    const CC_RGBINIT: u32 = 0x0000_0001;
    const CC_FULLOPEN: u32 = 0x0000_0002;
    const CC_ANYCOLOR: u32 = 0x0000_0100;

    let mut cc = ChooseColorW {
        l_struct_size: std::mem::size_of::<ChooseColorW>() as u32,
        hwnd_owner: owner_hwnd,
        h_instance: 0,
        rgb_result: init_ref,
        lp_cust_colors: cust.as_mut_ptr(),
        flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: std::ptr::null(),
    };
    let ok = unsafe { ChooseColorW(&mut cc) };
    if ok != 0 {
        let nr = cc.rgb_result & 0xFF;
        let ng = (cc.rgb_result >> 8) & 0xFF;
        let nb = (cc.rgb_result >> 16) & 0xFF;
        Some(format!("#{nr:02X}{ng:02X}{nb:02X}"))
    } else {
        None
    }
}

/// Opens a file, folder, or URL with the default Windows shell handler.
pub fn shell_open(target: &str) {
    let w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(None, None, PCWSTR(w.as_ptr()), None, None, SW_SHOWNORMAL);
    }
}

/// Enables or disables starting HyperIsle automatically with Windows (HKCU Run).
pub fn set_start_with_windows(enable: bool) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };
    let sub: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Run"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let name: Vec<u16> = "HyperIsle"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = if enable {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"", exe.display());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                RegSetValueExW(hkey, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes)).is_ok()
            } else {
                false
            }
        } else {
            RegDeleteValueW(hkey, PCWSTR(name.as_ptr())).is_ok()
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

/// Click-through Zen dim overlay covering the primary monitor when Zen mode is active.
pub struct ZenDimOverlay {
    hwnd: isize,
}

impl Default for ZenDimOverlay {
    fn default() -> Self {
        Self { hwnd: 0 }
    }
}

impl ZenDimOverlay {
    pub fn set_active(&mut self, active: bool) {
        if active {
            if self.hwnd == 0 {
                self.create();
            }
            if self.hwnd != 0 {
                unsafe {
                    let _ = ShowWindow(HWND(self.hwnd as *mut _), SW_SHOWNOACTIVATE);
                }
            }
        } else if self.hwnd != 0 {
            unsafe {
                let _ = ShowWindow(HWND(self.hwnd as *mut _), SW_HIDE);
            }
        }
    }

    fn create(&mut self) {
        unsafe {
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if let Ok(hwnd) = CreateWindowExW(
                ex,
                PCWSTR(class.as_ptr()),
                None,
                WS_POPUP,
                0,
                0,
                1920,
                1080,
                None,
                None,
                None,
                None,
            ) {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 115, LWA_ALPHA);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    3840,
                    2160,
                    SWP_NOACTIVATE,
                );
                self.hwnd = hwnd.0 as isize;
            }
        }
    }
}

impl Drop for ZenDimOverlay {
    fn drop(&mut self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = DestroyWindow(HWND(self.hwnd as *mut _));
            }
        }
    }
}
