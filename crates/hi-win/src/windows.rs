//! The user's open windows, and a small window that shows one of them live or plays a web page or video.

#![allow(unsafe_op_in_unsafe_fn)]

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded, unbounded};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Controller2, ICoreWebView2Controller4, ICoreWebView2EnvironmentOptions, COREWEBVIEW2_COLOR,
};
use webview2_com::{
    CoreWebView2EnvironmentOptions, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    ContainsFullScreenElementChangedEventHandler, DocumentTitleChangedEventHandler, NewWindowRequestedEventHandler, SourceChangedEventHandler,
    WebMessageReceivedEventHandler,
};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE,
    DWMWA_CLOAKED, DwmGetWindowAttribute, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
    DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, CombineRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, GetStockObject, HBRUSH, HRGN, RGN_AND, RGN_DIFF, SetWindowRgn, WINDING};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT, TranslateMessage, WM_NULL, EnumWindows, GW_OWNER, GetClientRect, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongW,
    GetWindowTextW, GetWindowThreadProcessId, HWND_TOPMOST, IDC_ARROW, IsIconic, IsWindow, IsWindowVisible, LoadCursorW, RegisterClassW,
    SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowPos, ShowWindow,
    WM_LBUTTONUP, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, w};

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

/// Width over height of what is inside a window.
pub fn shape_of(h: isize) -> Option<f32> {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd(h), &mut r) }.ok()?;
    (r.right > 0 && r.bottom > 0).then(|| r.right as f32 / r.bottom as f32)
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
    zoom: f64,
    /// Shape of the video that fills the page.
    aspect: Option<f32>,
    /// Shown at its real size instead of zoomed out like a page.
    is_file: bool,
    /// The page asked for the whole screen, as a player's full screen button does.
    full: bool,
    failed: bool,
    /// Closed before it finished starting.
    dropped: bool,
}

/// A box with rounded corners: x, y, width, height and radius.
pub type Round = (i32, i32, i32, i32, i32);

/// Where the picture goes, in physical pixels, and what of it can be seen.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub at: (i32, i32, i32, i32),
    /// The island's edge around it.
    pub shape: Shape,
    /// Holes that show the island's own controls.
    pub holes: Vec<Hole>,
    /// Space for a mirrored window: left, top, right and bottom from the picture's edges. Windows paints it over
    /// the holes and rounded corners, so it has to stay clear of them.
    pub inset: (i32, i32, i32, i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Round(Round),
    Poly(Vec<(i32, i32)>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hole {
    Round(Round),
    /// The part of the first box outside the second.
    Corner(Round, Round),
}

impl Frame {
    /// The visible part, relative to the picture's corner.
    unsafe fn region(&self) -> HRGN {
        let (ox, oy, w, h) = self.at;
        let round = |(x, y, w, h, r): Round| CreateRoundRectRgn(x - ox, y - oy, x - ox + w + 1, y - oy + h + 1, r * 2, r * 2);
        let shape = match &self.shape {
            Shape::Round(r) => round(*r),
            Shape::Poly(p) => CreatePolygonRgn(&p.iter().map(|p| POINT { x: p.0 - ox, y: p.1 - oy }).collect::<Vec<_>>(), WINDING),
        };
        let all = CreateRectRgn(0, 0, w, h);
        CombineRgn(Some(all), Some(all), Some(shape), RGN_AND);
        let _ = DeleteObject(shape.into());
        for hole in &self.holes {
            let cut = match hole {
                Hole::Round(r) => round(*r),
                Hole::Corner(outer, inner) => {
                    let (cut, inner) = (round(*outer), round(*inner));
                    CombineRgn(Some(cut), Some(cut), Some(inner), RGN_DIFF);
                    let _ = DeleteObject(inner.into());
                    cut
                }
            };
            CombineRgn(Some(all), Some(all), Some(cut), RGN_DIFF);
            let _ = DeleteObject(cut.into());
        }
        all
    }
}

/// What is known about the picture that shows now.
#[derive(Clone, Default)]
pub struct Seen {
    /// Counts what was opened, so nothing old is taken for the new picture.
    turn: u32,
    /// Width over height of what is shown, if it has a shape of its own.
    pub aspect: Option<f32>,
    pub title: Option<String>,
    /// Where the page is now, after any links followed in it.
    pub address: Option<String>,
    pub loading: bool,
    /// The player's full screen button was pressed.
    pub full: bool,
    /// The mirrored window was closed, or the page could not start.
    pub gone: bool,
}

enum Order {
    Window(u32, isize),
    Page(u32, String, HSTRING),
    Place(Option<Frame>),
    Back,
    Clear(u32),
}

/// The live picture. It runs on a thread of its own: a busy browser may take seconds to answer, and the island must
/// not wait for it.
pub struct ScreenHost {
    hwnd: isize,
    thread: u32,
    orders: Sender<Order>,
    seen: Arc<Mutex<Seen>>,
    turn: u32,
    placed: Option<Frame>,
}

impl ScreenHost {
    pub fn new() -> Option<Self> {
        let (orders, inbox) = unbounded();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let (ready, started) = bounded(1);
        let shared = seen.clone();
        std::thread::Builder::new().name("hi-picture".into()).spawn(move || run(&inbox, &shared, &ready)).ok()?;
        let (hwnd, thread) = started.recv_timeout(Duration::from_secs(5)).ok()??;
        Some(Self { hwnd, thread, orders, seen, turn: 0, placed: None })
    }

    pub fn window(&self) -> isize {
        self.hwnd
    }

    fn order(&self, o: Order) {
        let _ = self.orders.send(o);
        let _ = unsafe { PostThreadMessageW(self.thread, WM_NULL, WPARAM(0), LPARAM(0)) };
    }

    fn next(&mut self) -> u32 {
        self.placed = None;
        self.turn += 1;
        self.turn
    }

    /// Mirrors a window live.
    pub fn show_window(&mut self, source: isize) {
        let turn = self.next();
        self.order(Order::Window(turn, source));
    }

    /// Opens a page or a local video. `data_dir` keeps its cache and sign-ins.
    pub fn show_page(&mut self, url: &str, data_dir: &Path) {
        let turn = self.next();
        self.order(Order::Page(turn, url.to_string(), HSTRING::from(data_dir)));
    }

    /// What is known about the picture. One that was just opened is loading.
    pub fn seen(&self) -> Seen {
        match self.seen.lock() {
            Ok(s) if s.turn == self.turn => s.clone(),
            _ => Seen { loading: true, ..Seen::default() },
        }
    }

    pub fn go_back(&self) {
        self.order(Order::Back);
    }

    /// Puts the picture in its frame, or hides it.
    pub fn place(&mut self, frame: Option<Frame>) {
        if self.placed != frame {
            self.placed.clone_from(&frame);
            self.order(Order::Place(frame));
        }
    }

    pub fn is_placed(&self) -> bool {
        self.placed.is_some()
    }

    pub fn clear(&mut self) {
        let turn = self.next();
        self.order(Order::Clear(turn));
    }
}

/// The picture's thread. It ends when the island lets go of it.
fn run(inbox: &Receiver<Order>, seen: &Mutex<Seen>, ready: &Sender<Option<(isize, u32)>>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Some(mut p) = Picture::new() else {
            let _ = ready.send(None);
            return;
        };
        let _ = ready.send(Some((p.hwnd, GetCurrentThreadId())));
        let mut turn = 0;
        loop {
            // While it moves only the newest place counts
            let mut place = None;
            loop {
                match inbox.try_recv() {
                    Ok(Order::Place(f)) => place = Some(f),
                    Ok(Order::Back) => p.go_back(),
                    Ok(order) => {
                        // It belongs to what was shown before
                        place = None;
                        match order {
                            Order::Window(t, source) => {
                                turn = t;
                                p.show_window(source);
                            }
                            Order::Page(t, url, dir) => {
                                turn = t;
                                p.show_page(&url, &dir);
                            }
                            Order::Clear(t) => {
                                turn = t;
                                p.clear();
                            }
                            Order::Place(_) | Order::Back => {}
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if let Some(f) = place {
                p.place(f);
            } else {
                // A browser that just started still needs its size
                p.fit();
            }
            let now = Seen {
                turn,
                aspect: p.aspect(),
                title: p.title(),
                address: p.address(),
                loading: p.is_loading(),
                full: p.is_full(),
                gone: p.is_gone(),
            };
            if let Ok(mut s) = seen.lock() {
                *s = now;
            }
            MsgWaitForMultipleObjects(None, false, if p.visible { 50 } else { 500 }, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// The window with the picture, on its own thread.
struct Picture {
    hwnd: isize,
    thumb: isize,
    source: isize,
    web: Option<Rc<RefCell<Web>>>,
    placed: Option<Frame>,
    visible: bool,
    failed: bool,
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

impl Picture {
    fn new() -> Option<Self> {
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
                // No owner: that would tie the island's input to the browser's
                None,
                None,
                Some(inst.into()),
                None,
            )
            .ok()?;
            Some(Self { hwnd: h.0 as isize, thumb: 0, source: 0, web: None, placed: None, visible: false, failed: false })
        }
    }

    fn show_window(&mut self, source: isize) {
        self.clear();
        self.source = source;
        CLICKED.with(|c| *c.borrow_mut() = source);
        match unsafe { DwmRegisterThumbnail(hwnd(self.hwnd), hwnd(source)) } {
            Ok(t) => self.thumb = t,
            Err(_) => self.failed = true,
        }
    }

    fn show_page(&mut self, url: &str, dir: &HSTRING) {
        self.clear();
        let web = Rc::new(RefCell::new(Web { is_file: url.starts_with("file:"), ..Web::default() }));
        self.web = Some(web.clone());
        let (host, url) = (self.hwnd, url.to_string());
        let options = CoreWebView2EnvironmentOptions::default();
        unsafe { options.set_additional_browser_arguments("--autoplay-policy=no-user-gesture-required".into()) };
        let options: ICoreWebView2EnvironmentOptions = options.into();
        let failed = web.clone();
        let started = unsafe {
            CreateCoreWebView2EnvironmentWithOptions(
                PCWSTR::null(),
                dir,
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
    }

    fn aspect(&self) -> Option<f32> {
        if self.thumb == 0 {
            return self.web.as_ref().map(|w| w.borrow().aspect.unwrap_or(16.0 / 9.0));
        }
        let size = unsafe { DwmQueryThumbnailSourceSize(self.thumb) }.ok()?;
        (size.cx > 0 && size.cy > 0).then(|| size.cx as f32 / size.cy as f32)
    }

    fn title(&self) -> Option<String> {
        let web = self.web.as_ref()?.borrow();
        (!web.title.is_empty()).then(|| web.title.clone())
    }

    fn is_player(&self) -> bool {
        self.address().is_some_and(|a| a.contains("youtube.com/watch"))
    }

    fn is_loading(&self) -> bool {
        // A video counts as there once its shape is known
        self.web.as_ref().is_some_and(|w| w.borrow().aspect.is_none() && (w.borrow().title.is_empty() || self.is_player()))
    }

    fn is_full(&self) -> bool {
        self.web.as_ref().is_some_and(|w| w.borrow().full)
    }

    fn address(&self) -> Option<String> {
        let page = self.web.as_ref()?.borrow().page.clone()?;
        let mut s = PWSTR::null();
        unsafe { page.Source(&mut s) }.ok()?;
        Some(webview2_com::take_pwstr(s)).filter(|s| s.starts_with("http"))
    }

    fn go_back(&self) {
        // Taken out first: moving calls back into the page's handlers
        let page = self.web.as_ref().and_then(|w| w.borrow().page.clone());
        if let Some(p) = page {
            let _ = unsafe { p.GoBack() };
        }
    }

    fn is_gone(&self) -> bool {
        self.failed || (self.thumb != 0 && !is_open(self.source)) || self.web.as_ref().is_some_and(|w| w.borrow().failed)
    }

    fn place(&mut self, frame: Option<Frame>) {
        unsafe {
            let Some(frame) = frame.filter(|_| self.thumb != 0 || self.web.is_some()) else {
                if std::mem::take(&mut self.visible) {
                    let _ = ShowWindow(hwnd(self.hwnd), SW_HIDE);
                }
                return;
            };
            let (x, y, w, h) = frame.at;
            let inset = frame.inset;
            let moved = self.placed.as_ref().is_none_or(|p| p.at != frame.at);
            if moved {
                let _ = SetWindowPos(hwnd(self.hwnd), None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
            }
            // Seen from its corner, a carried picture keeps its shape
            let seen = |f: &Frame| {
                let mut f = f.clone();
                let (x, y) = (f.at.0, f.at.1);
                f.at = (0, 0, f.at.2, f.at.3);
                let shift = |r: &mut Round| (r.0, r.1) = (r.0 - x, r.1 - y);
                match &mut f.shape {
                    Shape::Round(r) => shift(r),
                    Shape::Poly(p) => p.iter_mut().for_each(|p| *p = (p.0 - x, p.1 - y)),
                }
                for hole in &mut f.holes {
                    match hole {
                        Hole::Round(r) => shift(r),
                        Hole::Corner(a, b) => {
                            shift(a);
                            shift(b);
                        }
                    }
                }
                f
            };
            if self.placed.as_ref().is_none_or(|p| seen(p) != seen(&frame)) {
                // Windows owns the region from here on
                SetWindowRgn(hwnd(self.hwnd), Some(frame.region()), true);
            }
            self.placed = Some(frame);
            if self.thumb != 0 {
                let (iw, ih) = ((w - inset.0 - inset.2).max(1) as f32, (h - inset.1 - inset.3).max(1) as f32);
                // Keep the window's own shape
                let a = self.aspect().unwrap_or(iw / ih);
                let (fw, fh) = if iw / ih > a { (ih * a, ih) } else { (iw, iw / a) };
                let (left, top) = (inset.0 + ((iw - fw) * 0.5) as i32, inset.1 + ((ih - fh) * 0.5) as i32);
                let r = RECT { left, top, right: left + fw as i32, bottom: top + fh as i32 };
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
            self.fit();
            if !std::mem::replace(&mut self.visible, true) {
                let _ = ShowWindow(hwnd(self.hwnd), SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(hwnd(self.hwnd), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
    }

    /// Gives the page the size of its frame.
    fn fit(&mut self) {
        let (Some(web), Some((_, _, w, h))) = (&self.web, self.placed.as_ref().map(|p| p.at)) else { return };
        unsafe {
            // A video player gets a small page, so its buttons stay large enough to use
            let wide = if self.is_player() { 640.0 } else { 1000.0 };
            // Not borrowed while the browser is called, because it may answer through the page's handlers
            let (zoom, changed) = {
                let mut web = web.borrow_mut();
                let zoom = if web.is_file { 1.0 } else { (w as f64 / wide).clamp(0.25, 1.0) };
                let changed = web.controller.clone().filter(|_| web.size != (w, h) || web.zoom != zoom);
                if changed.is_some() {
                    (web.size, web.zoom) = ((w, h), zoom);
                }
                (zoom, changed)
            };
            if let Some(c) = changed {
                let _ = c.SetBounds(RECT { left: 0, top: 0, right: w, bottom: h });
                let _ = c.SetZoomFactor(zoom);
            }
        }
    }

    fn clear(&mut self) {
        unsafe {
            if self.thumb != 0 {
                let _ = DwmUnregisterThumbnail(self.thumb);
            }
            if let Some(web) = self.web.take() {
                web.borrow_mut().dropped = true;
                let controller = web.borrow_mut().controller.take();
                if let Some(c) = controller {
                    let _ = c.Close();
                }
            }
        }
        self.thumb = 0;
        self.source = 0;
        self.failed = false;
        CLICKED.with(|c| *c.borrow_mut() = 0);
        self.placed = None;
        self.place(None);
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.clear();
        unsafe {
            let _ = DestroyWindow(hwnd(self.hwnd));
        }
    }
}

/// A video file, and the player on a YouTube page, fill the picture. Both are a trace see-through: the browser puts a
/// solid video on a layer of its own, whose first frames it draws small in the corner.
const PLAYER_ONLY: &str = r#"
const whole = () => location.protocol === 'file:' || /(^|\.)youtube\.com$/.test(location.hostname) && location.pathname === '/watch';
let told;
const tell = e => {
  const v = e.target;
  const shape = v?.videoWidth / v?.videoHeight;
  if (top === window && shape && shape !== told && whole()) chrome.webview.postMessage(String(told = shape));
};
for (const e of ['loadedmetadata', 'resize', 'playing']) document.addEventListener(e, tell, true);
// Back on a page of YouTube that is not a player
addEventListener('yt-navigate-finish', () => { if (!whole()) chrome.webview.postMessage(String(told = 0)); }, true);
if (location.protocol === 'file:') {
  addEventListener('DOMContentLoaded', () => {
    const v = document.querySelector('video');
    if (v) { v.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;object-fit:contain;background:#000;opacity:.999'; v.loop = true; }
  });
} else if (/(^|\.)youtube\.com$/.test(location.hostname)) {
  const s = document.createElement('style');
  // Nothing of the page around the player shows, not even while it loads
  s.textContent = `html[isleit-player] body{visibility:hidden!important;background:#000!important}
    html[isleit-player] :is(#movie_player,ytd-popup-container,ytd-consent-bump-v2-lightbox){visibility:visible!important}
    html[isleit-player] #masthead-container{display:none!important}
    html[isleit-player] #movie_player{position:fixed!important;inset:0!important;width:100vw!important;height:100vh!important;z-index:2147483647!important;border-radius:0!important;background:#000;opacity:.999!important}
    html[isleit-player] #movie_player :is(.html5-video-container,video){position:absolute!important;inset:0!important;width:100%!important;height:100%!important;border-radius:0!important;object-fit:contain!important}
    html{scrollbar-width:none}`;
  // Loading can drop the style, so it is put back
  const watch = new MutationObserver(() => add());
  let known;
  const add = () => {
    const page = document.documentElement;
    if (!page) return;
    if (page !== known) watch.observe(known = page, { childList: true });
    if (!s.isConnected) page.append(s);
    page.toggleAttribute('isleit-player', whole());
  };
  // From the very first element on
  watch.observe(document, { childList: true });
  add();
  for (const e of ['DOMContentLoaded', 'load', 'yt-navigate-start', 'yt-navigate-finish', 'popstate']) addEventListener(e, add, true);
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
    let shaped = web.clone();
    let _ = page.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut s = PWSTR::null();
                args.TryGetWebMessageAsString(&mut s)?;
                let shape = webview2_com::take_pwstr(s).parse::<f32>().ok();
                shaped.borrow_mut().aspect = shape.filter(|a| a.is_finite() && *a > 0.0);
            }
            Ok(())
        })),
        &mut token,
    );
    // Another page has its own shape
    let left = web.clone();
    let _ = page.add_SourceChanged(
        &SourceChangedEventHandler::create(Box::new(move |_, args| {
            let mut new = false.into();
            if let Some(args) = args {
                args.IsNewDocument(&mut new)?;
            }
            if new.as_bool() {
                left.borrow_mut().aspect = None;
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
    // No white flash while a page loads
    if let Ok(c) = controller.cast::<ICoreWebView2Controller2>() {
        let _ = c.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 0, G: 0, B: 0 });
    }
    // Dropping a file on the picture must not leave the page
    if let Ok(c) = controller.cast::<ICoreWebView2Controller4>() {
        let _ = c.SetAllowExternalDrop(false);
    }
    // It has its size before the page does its layout
    let (mut host, mut r) = (HWND::default(), RECT::default());
    if controller.ParentWindow(&mut host).is_ok() && GetClientRect(host, &mut r).is_ok() {
        let _ = controller.SetBounds(r);
    }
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
