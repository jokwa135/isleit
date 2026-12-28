//! System pulse (CPU, RAM, Battery), fullscreen/foreground app detection for smart tucking,
//! shell open, and Zen click-through screen dim overlay.

#![allow(unsafe_op_in_unsafe_fn)]

use std::path::Path;
use std::sync::{Mutex, Once};

use windows::Win32::Foundation::{COLORREF, ERROR_FILE_NOT_FOUND, FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BLACK_BRUSH, GetMonitorInfoW, GetStockObject, HBRUSH, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetExitCodeProcess, GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetSystemMetrics, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    HWND_TOPMOST, LWA_ALPHA, RegisterClassW, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, WNDCLASSW, WS_CAPTION, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_core::{PCWSTR, w};

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemPulse {
    pub cpu_percent: u8,
    pub ram_percent: u8,
    pub battery_percent: Option<u8>,
    pub charging: bool,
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

/// Returns true when a fullscreen app or game owns the foreground on the primary monitor.
pub fn is_foreground_fullscreen(ignore_hwnd: isize) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() || fg.0 as isize == ignore_hwnd {
            return false;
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

        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(fg, &mut cls_buf);
        let cls_name = if cls_len > 0 {
            String::from_utf16_lossy(&cls_buf[..cls_len as usize])
        } else {
            String::new()
        };

        let ignored_proc = [
            "explorer",
            "searchhost",
            "rustyfiles",
            "rustyfiles-shellguard",
            "shellexperiencehost",
            "startmenuexperiencehost",
            "lockapp",
            "textinputhost",
            "isleit",
            "hyperisle",
        ]
        .iter()
        .any(|p| proc_name.eq_ignore_ascii_case(p));

        let ignored_cls = [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Shell_InputSwitchTopLevelWindow",
        ]
        .iter()
        .any(|c| cls_name.eq_ignore_ascii_case(c));

        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;

        let mut win_rect = RECT::default();
        let mut is_fullscreen = false;
        if GetWindowRect(fg, &mut win_rect).is_ok()
            && !ignored_proc
            && !ignored_cls
            && !has_caption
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

        is_fullscreen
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

/// Opens a file, folder, or URL asynchronously on an STA worker thread so `ShellExecuteW`
/// never pumps Win32 messages on the UI thread (avoiding `RefCell` re-entrancy crashes).
pub fn shell_open(target: &str) {
    let target = target.trim().to_string();
    if target.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("hi-shell-open".into())
        .spawn(move || {
            use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
            let w_verb: Vec<u16> = "open\0".encode_utf16().collect();
            let w: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let _ = ShellExecuteW(
                    None,
                    PCWSTR(w_verb.as_ptr()),
                    PCWSTR(w.as_ptr()),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
                if com_ok {
                    CoUninitialize();
                }
            }
        });
}

/// Ensures `dir` exists and opens it asynchronously via the user's default Folder shell handler
/// (e.g. Rustyfiles), falling back to `explorer.exe` if `ShellExecuteW` fails.
pub fn open_folder(dir: &Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let dir_buf = dir.to_path_buf();
    std::thread::Builder::new()
        .name("hi-open-folder".into())
        .spawn(move || {
            use std::os::windows::process::CommandExt;
            use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;

            let path_str = dir_buf.to_string_lossy();
            let w_verb: Vec<u16> = "open\0".encode_utf16().collect();
            let w_path: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
            let res = unsafe {
                let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let r = ShellExecuteW(
                    None,
                    PCWSTR(w_verb.as_ptr()),
                    PCWSTR(w_path.as_ptr()),
                    None,
                    None,
                    SW_SHOWNORMAL,
                );
                if com_ok {
                    CoUninitialize();
                }
                r
            };
            if (res.0 as isize) <= 32 {
                let _ = std::process::Command::new("explorer.exe")
                    .arg(&dir_buf)
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        })
        .is_ok()
}

/// Reveals a file in its parent folder (or opens the folder directly if `path` is a directory).
pub fn reveal_in_folder(path: &Path) {
    if path.is_dir() {
        let _ = open_folder(path);
        return;
    }
    let arg = format!("/select,{}", path.display());
    if std::process::Command::new("explorer.exe").arg(&arg).spawn().is_err()
        && let Some(parent) = path.parent()
    {
        let _ = open_folder(parent);
    }
}

/// Whether Windows' "Show animations" setting is on.
pub fn animations_on() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = windows_core::BOOL(1);
    let asked = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    asked.is_err() || on.as_bool()
}

/// Lets the user pick a video. Call it on a thread of its own.
pub fn pick_video(owner: isize) -> Option<std::path::PathBuf> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("Videos"), pszSpec: w!("*.mp4;*.webm;*.mov;*.m4v;*.mkv;*.ogv") }]);
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path.map(Into::into)
    }
}

/// Returns `true` when Windows is configured for Dark Mode apps.
pub fn system_prefers_dark() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut val: u32 = 0;
    let mut sz = std::mem::size_of::<u32>() as u32;
    let ok = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut sz),
        )
        .is_ok()
    };
    if ok { val == 0 } else { true }
}

/// Launches an add-on executable, script, or URL asynchronously on an STA worker thread
/// with its own working directory so `ShellExecuteW` never blocks or re-enters the UI thread.
pub fn launch_command(cmd: &str) {
    let trimmed = cmd.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("hi-launch-cmd".into())
        .spawn(move || {
            use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

            let (exe_str, args_str): (&str, Option<&str>) = if let Some(rest) = trimmed.strip_prefix('"') {
                if let Some(end_q) = rest.find('"') {
                    let exe = &rest[..end_q];
                    let args = rest[end_q + 1..].trim();
                    (exe, if args.is_empty() { None } else { Some(args) })
                } else {
                    (trimmed.as_str(), None)
                }
            } else if Path::new(&trimmed).exists()
                || trimmed.starts_with("http://")
                || trimmed.starts_with("https://")
            {
                (trimmed.as_str(), None)
            } else if let Some((exe, args)) = trimmed.split_once(char::is_whitespace) {
                (exe, Some(args.trim()))
            } else {
                (trimmed.as_str(), None)
            };

            let p = Path::new(exe_str);
            let w_verb: Vec<u16> = "open\0".encode_utf16().collect();
            let w_path: Vec<u16> = exe_str.encode_utf16().chain(std::iter::once(0)).collect();
            let w_args: Option<Vec<u16>> =
                args_str.map(|a| a.encode_utf16().chain(std::iter::once(0)).collect());
            let w_dir: Option<Vec<u16>> = p
                .parent()
                .filter(|d| !d.as_os_str().is_empty() && d.exists())
                .map(|d| d.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect());
            let args_ptr = w_args.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
            let dir_ptr = w_dir.as_ref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
            unsafe {
                let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
                let _ = ShellExecuteW(
                    None,
                    PCWSTR(w_verb.as_ptr()),
                    PCWSTR(w_path.as_ptr()),
                    args_ptr,
                    dir_ptr,
                    SW_SHOWNORMAL,
                );
                if com_ok {
                    CoUninitialize();
                }
            }
        });
}

/// Returns true when a "start with Windows" entry exists (set here or by the installer).
pub fn starts_with_windows() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            w!("ISLEit"),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
        .is_ok()
    }
}

/// Enables or disables starting ISLEit automatically with Windows (HKCU Run).
pub fn set_start_with_windows(enable: bool) -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };
    let sub: Vec<u16> = r"Software\Microsoft\Windows\CurrentVersion\Run"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let name: Vec<u16> = "ISLEit"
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
            // Already absent counts as disabled
            let res = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
            res.is_ok() || res == ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

/// Click-through Zen dim overlay covering the virtual desktop behind ISLEit when Zen mode is active.
#[derive(Default)]
pub struct ZenDimOverlay {
    hwnd: isize,
}

static DIM_CLASS_REG: Once = Once::new();

impl ZenDimOverlay {
    pub fn set_active(&mut self, active: bool, below_hwnd: isize) {
        if active {
            if self.hwnd == 0 {
                self.create();
            }
            if self.hwnd != 0 {
                unsafe {
                    let h = HWND(self.hwnd as *mut _);
                    let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
                    let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
                    let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1920);
                    let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1080);
                    let insert_after = if below_hwnd != 0 {
                        HWND(below_hwnd as *mut _)
                    } else {
                        HWND_TOPMOST
                    };
                    let _ = SetWindowPos(h, Some(insert_after), vx, vy, vw, vh, SWP_NOACTIVATE);
                    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                }
            }
        } else if self.hwnd != 0 {
            unsafe {
                let _ = ShowWindow(HWND(self.hwnd as *mut _), SW_HIDE);
            }
        }
    }

    fn create(&mut self) {
        unsafe extern "system" fn zen_dim_wnd_proc(
            hwnd: HWND,
            msg: u32,
            wp: windows::Win32::Foundation::WPARAM,
            lp: windows::Win32::Foundation::LPARAM,
        ) -> windows::Win32::Foundation::LRESULT {
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap_or_default();
            DIM_CLASS_REG.call_once(|| {
                let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(zen_dim_wnd_proc),
                    hInstance: hinst.into(),
                    hbrBackground: black,
                    lpszClassName: w!("ISLEitZenDim"),
                    ..Default::default()
                };
                RegisterClassW(&wc);
            });
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1920);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1080);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            if let Ok(hwnd) = CreateWindowExW(
                ex,
                w!("ISLEitZenDim"),
                None,
                WS_POPUP,
                vx,
                vy,
                vw,
                vh,
                None,
                None,
                Some(hinst.into()),
                None,
            ) {
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 115, LWA_ALPHA);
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

/// Returns true when the process with `pid` is still running.
pub fn is_process_alive(pid: u32) -> bool {
    const STILL_ACTIVE: u32 = 259;
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let ok = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE;
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        ok
    }
}

/// Claims `name` for this process until it exits. False when another process already holds it.
pub fn claim_single_instance(name: &str) -> bool {
    use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
    use windows::Win32::System::Threading::CreateMutexW;
    let wide: Vec<u16> = format!("Local\\{name}").encode_utf16().chain([0]).collect();
    unsafe {
        // The handle stays open on purpose: Windows frees the name when the process ends
        match CreateMutexW(None, false, windows::core::PCWSTR(wide.as_ptr())) {
            Ok(_) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_process_is_reported_alive() {
        assert!(is_process_alive(std::process::id()));
        assert!(!is_process_alive(0));
    }
}
