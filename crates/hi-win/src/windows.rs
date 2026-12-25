//! The user's open windows, and a small window that shows one of them live or plays a web page or video.

#![allow(unsafe_op_in_unsafe_fn)]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2EnvironmentOptions,
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, DocumentTitleChangedEventHandler, NewWindowRequestedEventHandler,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    DWMWA_CLOAKED, DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, CreateRoundRectRgn, GetStockObject, HBRUSH, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongW,
    GetWindowTextW, GetWindowThreadProcessId, HWND_TOPMOST, IDC_ARROW, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, RegisterClassW,
    SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
    WM_LBUTTONUP, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

#[derive(Clone, Debug, PartialEq)]
pub struct OpenWindow {
    pub hwnd: isize,
    pub title: String,
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

/// Windows the user could switch to, front to back, without ISLEit's own.
pub fn list_open() -> Vec<OpenWindow> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let out = &mut *(out.0 as *mut Vec<OpenWindow>);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let listed = ex & WS_EX_APPWINDOW.0 != 0 || (ex & WS_EX_TOOLWINDOW.0 == 0 && !owned);
        if !listed || pid == std::process::id() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return true.into();
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        let mut buf = [0u16; 256];
        let class_len = GetClassNameW(h, &mut buf) as usize;
        let class = String::from_utf16_lossy(&buf[..class_len]);
        let len = GetWindowTextW(h, &mut buf) as usize;
        if cloaked == 0 && len > 0 && !matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            out.push(OpenWindow { hwnd: h.0 as isize, title: String::from_utf16_lossy(&buf[..len]) });
        }
        true.into()
    }
    let mut out = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out.truncate(24);
    out
}

/// Whether a program has any window on the user's desktop, shown or not.
pub fn on_this_desktop(pid: u32) -> bool {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> windows_core::BOOL {
        let search = &mut *(lp.0 as *mut (u32, bool));
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        search.1 |= pid == search.0;
        (!search.1).into()
    }
    let mut search = (pid, false);
    // Ends early, which counts as an error, once a window is found
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut search as *mut _ as isize)) };
    search.1
}

pub fn is_open(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}

/// Brings a window to the front, restoring it if needed.
pub fn bring_forward(h: isize) {
    unsafe {
        if IsIconic(hwnd(h)).as_bool() {
            let _ = ShowWindow(hwnd(h), SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd(h));
    }
}

#[derive(Default)]
struct Web {
    controller: Option<ICoreWebView2Controller>,
    page: Option<ICoreWebView2>,
    title: String,
    size: (i32, i32),
    /// Shown at its real size instead of zoomed out like a page.
    is_file: bool,
    /// The page asked for the whole screen, as a player's full screen button does.
    full: bool,
    failed: bool,
    /// Closed before it finished starting.
    dropped: bool,
}

/// The live picture. It is owned by the island's window, so it always stays right above it.
pub struct ScreenHost {
    hwnd: isize,
    thumb: isize,
    source: isize,
    web: Option<Rc<RefCell<Web>>>,
    placed: Option<(i32, i32, i32, i32, i32)>,
    visible: bool,
}

thread_local! {
    /// Window to bring forward when the picture is clicked.
    static CLICKED: RefCell<isize> = const { RefCell::new(0) };
}

unsafe extern "system" fn host_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_LBUTTONUP {
        let target = CLICKED.with(|c| *c.borrow());
        if target != 0 {
            bring_forward(target);
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, msg, wp, lp)
}

impl ScreenHost {
    pub fn new(owner: isize) -> Option<Self> {
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(host_proc),
                hInstance: inst.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: w!("ISLEitScreen"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let h = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("ISLEitScreen"),
                w!("ISLEit Screen"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                16,
                16,
                Some(hwnd(owner)),
                None,
                Some(inst.into()),
                None,
            )
            .ok()?;
            Some(Self { hwnd: h.0 as isize, thumb: 0, source: 0, web: None, placed: None, visible: false })
        }
    }

    pub fn window(&self) -> isize {
        self.hwnd
    }

    /// Puts the picture back above the island, which raises itself now and then.
    pub fn raise(&self) {
        if self.visible {
            unsafe {
                let _ = SetWindowPos(hwnd(self.hwnd), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER);
            }
        }
    }

    /// Mirrors a window live. Returns false when Windows cannot show it.
    pub fn show_window(&mut self, source: isize) -> bool {
        self.clear();
        match unsafe { DwmRegisterThumbnail(hwnd(self.hwnd), hwnd(source)) } {
            Ok(t) => {
                self.thumb = t;
                self.source = source;
                CLICKED.with(|c| *c.borrow_mut() = source);
                true
            }
            Err(_) => false,
        }
    }

    /// Opens a page or a local video. `data_dir` keeps its cache and sign-ins.
    pub fn show_page(&mut self, url: &str, data_dir: &Path) -> bool {
        self.clear();
        let web = Rc::new(RefCell::new(Web { is_file: url.starts_with("file:"), ..Web::default() }));
        self.web = Some(web.clone());
        let (host, url, dir) = (self.hwnd, url.to_string(), HSTRING::from(data_dir));
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe { options.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required".into()) };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let failed = web.clone();
        let started = unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                &dir,
                &options,
                &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |_, env| {
                    let Some(env) = env else {
                        web.borrow_mut().failed = true;
                        return Ok(());
                    };
                    env.CreateCoreWebView2Controller(
                        hwnd(host),
                        &CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, controller| {
                            let Some(controller) = controller else {
                                web.borrow_mut().failed = true;
                                return Ok(());
                            };
                            if web.borrow().dropped {
                                return controller.Close();
                            }
                            open_page(&web, controller, &url)
                        })),
                    )
                })),
            )
        };
        if started.is_err() {
            failed.borrow_mut().failed = true;
        }
        started.is_ok()
    }

    /// Width over height of what is shown, if it has a shape of its own.
    pub fn aspect(&self) -> Option<f32> {
        if self.thumb == 0 {
            return self.web.as_ref().map(|_| 16.0 / 9.0);
        }
        let size = unsafe { DwmQueryThumbnailSourceSize(self.thumb) }.ok()?;
        (size.cx > 0 && size.cy > 0).then(|| size.cx as f32 / size.cy as f32)
    }

    pub fn title(&self) -> Option<String> {
        let web = self.web.as_ref()?.borrow();
        (!web.title.is_empty()).then(|| web.title.clone())
    }

    /// The player's full screen button was pressed.
    pub fn is_full(&self) -> bool {
        self.web.as_ref().is_some_and(|w| w.borrow().full)
    }

    /// Where the page is now, after any links followed in it.
    pub fn address(&self) -> Option<String> {
        let page = self.web.as_ref()?.borrow().page.clone()?;
        let mut s = PWSTR::null();
        unsafe { page.Source(&mut s) }.ok()?;
        Some(webview2_com::take_pwstr(s)).filter(|s| s.starts_with("http"))
    }

    pub fn go_back(&self) {
        // Taken out first: moving calls back into the page's handlers
        let page = self.web.as_ref().and_then(|w| w.borrow().page.clone());
        if let Some(p) = page {
            let _ = unsafe { p.GoBack() };
        }
    }

    /// The mirrored window was closed, or the page could not start.
    pub fn is_gone(&self) -> bool {
        (self.thumb != 0 && !is_open(self.source)) || self.web.as_ref().is_some_and(|w| w.borrow().failed)
    }

    /// Puts the picture at `(x, y, w, h)` in physical pixels with rounded corners, or hides it.
    pub fn place(&mut self, at: Option<(i32, i32, i32, i32, i32)>) {
        unsafe {
            let Some((x, y, w, h, radius)) = at.filter(|_| self.thumb != 0 || self.web.is_some()) else {
                if std::mem::take(&mut self.visible) {
                    let _ = ShowWindow(hwnd(self.hwnd), SW_HIDE);
                }
                return;
            };
            if self.placed != at {
                self.placed = at;
                let _ = SetWindowPos(hwnd(self.hwnd), None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
                let _ = SetWindowRgn(hwnd(self.hwnd), Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, radius * 2, radius * 2)), true);
            }
            if self.thumb != 0 {
                let mut r = RECT { left: 0, top: 0, right: w, bottom: h };
                // Keep the window's own shape inside the frame
                if let Some(a) = self.aspect() {
                    let (fw, fh) = if w as f32 / h as f32 > a { (h as f32 * a, h as f32) } else { (w as f32, w as f32 / a) };
                    let (dx, dy) = (((w as f32 - fw) * 0.5) as i32, ((h as f32 - fh) * 0.5) as i32);
                    r = RECT { left: dx, top: dy, right: w - dx, bottom: h - dy };
                }
                let props = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY | DWM_TNP_SOURCECLIENTAREAONLY,
                    rcDestination: r,
                    opacity: 255,
                    fVisible: true.into(),
                    fSourceClientAreaOnly: true.into(),
                    ..Default::default()
                };
                let _ = DwmUpdateThumbnailProperties(self.thumb, &props);
            }
            if let Some(web) = &self.web {
                let mut web = web.borrow_mut();
                if web.size != (w, h)
                    && let Some(c) = web.controller.clone()
                {
                    web.size = (w, h);
                    let _ = c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                    // Pages lay out as if the window were about 1100 px wide
                    let _ = c.SetZoomFactor(if web.is_file { 1.0 } else { (w as f64 / 1100.0).clamp(0.25, 1.0) });
                }
            }
            if !std::mem::replace(&mut self.visible, true) {
                let _ = ShowWindow(hwnd(self.hwnd), SW_SHOWNOACTIVATE);
                self.raise();
            }
        }
    }

    pub fn clear(&mut self) {
        unsafe {
            if self.thumb != 0 {
                let _ = DwmUnregisterThumbnail(self.thumb);
            }
            if let Some(web) = self.web.take() {
                let mut web = web.borrow_mut();
                web.dropped = true;
                if let Some(c) = web.controller.take() {
                    let _ = c.Close();
                }
            }
        }
        self.thumb = 0;
        self.source = 0;
        CLICKED.with(|c| *c.borrow_mut() = 0);
        self.placed = None;
        self.place(None);
    }
}

impl Drop for ScreenHost {
    fn drop(&mut self) {
        self.clear();
        unsafe {
            let _ = DestroyWindow(hwnd(self.hwnd));
        }
    }
}

/// A video file, and the player on a YouTube page, fill the picture.
const PLAYER_ONLY: &str = r#"
if (location.protocol === 'file:') {
  addEventListener('DOMContentLoaded', () => {
    const v = document.querySelector('video');
    if (v) { v.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;object-fit:contain;background:#000'; v.loop = true; }
  });
} else if (/(^|\.)youtube\.com$/.test(location.hostname)) {
  const s = document.createElement('style');
  s.textContent = `body:has(ytd-watch-flexy:not([hidden])) #masthead-container{display:none!important}
    ytd-watch-flexy:not([hidden]) #movie_player{position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;z-index:2147483647!important;background:#000}
    ytd-watch-flexy:not([hidden]) #movie_player :is(.html5-video-container,video){position:absolute!important;inset:0!important;width:100%!important;height:100%!important;object-fit:contain!important}
    ytd-watch-flexy:not([hidden]) :is(#below,#secondary,#comments){visibility:hidden!important}
    html{scrollbar-width:none}`;
  // Loading can drop the style, so it is put back
  const add = () => { if (!s.isConnected) document.documentElement?.append(s); };
  add();
  for (const e of ['DOMContentLoaded', 'load', 'yt-navigate-finish']) addEventListener(e, add, true);
}"#;

unsafe fn open_page(web: &Rc<RefCell<Web>>, controller: ICoreWebView2Controller, url: &str) -> windows_core::Result<()> {
    let page = controller.CoreWebView2()?;
    if let Ok(s) = page.Settings() {
        let _ = s.SetAreDevToolsEnabled(false);
        let _ = s.SetIsStatusBarEnabled(false);
    }
    let _ = page.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(PLAYER_ONLY), None);
    let mut token = 0;
    let titled = web.clone();
    let _ = page.add_DocumentTitleChanged(
        &DocumentTitleChangedEventHandler::create(Box::new(move |page, _| {
            if let Some(page) = page {
                let mut s = PWSTR::null();
                page.DocumentTitle(&mut s)?;
                titled.borrow_mut().title = webview2_com::take_pwstr(s);
            }
            Ok(())
        })),
        &mut token,
    );
    let filled = web.clone();
    let _ = page.add_ContainsFullScreenElementChanged(
        &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |page, _| {
            if let Some(page) = page {
                let mut on = false.into();
                page.ContainsFullScreenElement(&mut on)?;
                filled.borrow_mut().full = on.as_bool();
            }
            Ok(())
        })),
        &mut token,
    );
    // Links that want a new window open in the same picture
    let _ = page.add_NewWindowRequested(
        &NewWindowRequestedEventHandler::create(Box::new(move |page, args| {
            if let (Some(page), Some(args)) = (page, args) {
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                args.SetHandled(true)?;
                page.Navigate(&HSTRING::from(webview2_com::take_pwstr(uri)))?;
            }
            Ok(())
        })),
        &mut token,
    );
    controller.SetIsVisible(true)?;
    page.Navigate(&HSTRING::from(url))?;
    let mut w = web.borrow_mut();
    // The next `place` gives it its size
    w.size = (0, 0);
    w.controller = Some(controller);
    w.page = Some(page);
    Ok(())
}

/// Turns what the user typed or dropped into an address that may be opened: a web address or a video file.
pub fn page_address(text: &str) -> Option<String> {
    let t = text.trim().trim_matches('"');
    let lower = t.to_ascii_lowercase();
    if t.is_empty() || t.contains(char::is_whitespace) && !Path::new(t).is_file() {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(t.to_string());
    }
    if Path::new(t).is_file() {
        let path = t.replace('\\', "/");
        let escaped: String = path
            .bytes()
            .map(|b| if b.is_ascii_alphanumeric() || b"/:._-~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
            .collect();
        return Some(format!("file:///{escaped}"));
    }
    // "youtube.com/watch?v=..." without the scheme
    let host = lower.split(['/', '?', '#']).next()?;
    let valid = host.contains('.') && !host.contains(':') && !host.contains('\\') && host.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    valid.then(|| format!("https://{t}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_and_real_files_open() {
        assert_eq!(page_address(" youtube.com/watch?v=abc ").as_deref(), Some("https://youtube.com/watch?v=abc"));
        assert_eq!(page_address("https://a.b/c d"), None);
        for bad in ["", "hello", "javascript:alert(1)", "file:///C:/Windows/win.ini", r"C:\missing.mp4", "a..b", "ms-settings:display"] {
            assert_eq!(page_address(bad), None, "{bad}");
        }
        let f = std::env::temp_dir().join(format!("isleit clip #{}.mp4", std::process::id()));
        std::fs::write(&f, b"x").unwrap();
        let got = page_address(&f.to_string_lossy()).unwrap();
        assert!(got.starts_with("file:///") && got.contains("%20clip%20%23") && !got.contains('\\'), "{got}");
        let _ = std::fs::remove_file(&f);
    }
}
