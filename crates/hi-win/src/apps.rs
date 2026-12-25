//! Finds the app behind a notification and takes the user there.

#![allow(unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_int, c_void};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CLSIDFromString, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Notifications::INotificationActivationCallback;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsWindowVisible, WS_EX_TOOLWINDOW,
};
use windows_core::{BOOL, GUID, HSTRING, PWSTR, s, w};

use windows::Win32::Foundation::PROPERTYKEY;

/// Where the app's shortcut points.
const TARGET_PATH: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
/// The app's own handler for clicks on its notifications.
const TOAST_ACTIVATOR: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 26 };

fn text(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string().ok() };
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s.filter(|s| !s.is_empty())
}

/// The app as the Start menu knows it.
fn start_item(id: &str) -> Option<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None).ok() }
}

fn registered(id: &str, value: &str) -> Option<String> {
    let key = HSTRING::from(format!(r"Software\Classes\AppUserModelId\{id}"));
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().find_map(|root| {
        let mut buf = [0u16; 260];
        let mut size = size_of_val(&buf) as u32;
        let got = unsafe { RegGetValueW(root, &key, &HSTRING::from(value), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut size)) };
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        (got.is_ok() && len > 0).then(|| String::from_utf16_lossy(&buf[..len]))
    })
}

/// What people call the app with this id. Needs COM.
pub fn name(id: &str) -> Option<String> {
    let shown = start_item(id).and_then(|i| unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY).ok() }).and_then(text);
    shown.or_else(|| registered(id, "DisplayName"))
}

/// Calls `each` with the app id and contents of every notification Windows still holds.
pub fn each_notification(db: &std::path::Path, mut each: impl FnMut(&str, &[u8])) -> Option<()> {
    type Db = *mut c_void;
    type Row = *mut c_void;
    type OpenFn = unsafe extern "system" fn(*const c_char, *mut Db, c_int, *const c_char) -> c_int;
    type PrepareFn = unsafe extern "system" fn(Db, *const c_char, c_int, *mut Row, *mut *const c_char) -> c_int;
    type RowFn = unsafe extern "system" fn(Row) -> c_int;
    type CloseFn = unsafe extern "system" fn(Db) -> c_int;
    type DataFn = unsafe extern "system" fn(Row, c_int) -> *const c_void;
    type SizeFn = unsafe extern "system" fn(Row, c_int) -> c_int;
    const READ_ONLY: c_int = 1;
    const HAS_ROW: c_int = 100;
    let path = std::ffi::CString::new(db.to_str()?).ok()?;
    let sql = c"SELECT h.PrimaryId, n.Payload FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Type = 'toast'";
    // SAFETY: Windows' own copy of SQLite, with the signatures from its public header.
    unsafe {
        let lib = LoadLibraryW(w!("winsqlite3.dll")).ok()?;
        macro_rules! load {
            ($name:literal as $t:ty) => {
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $t>(GetProcAddress(lib, s!($name))?)
            };
        }
        let open = load!("sqlite3_open_v2" as OpenFn);
        let prepare = load!("sqlite3_prepare_v2" as PrepareFn);
        let step = load!("sqlite3_step" as RowFn);
        let finalize = load!("sqlite3_finalize" as RowFn);
        let close = load!("sqlite3_close" as CloseFn);
        let blob = load!("sqlite3_column_blob" as DataFn);
        let id_text = load!("sqlite3_column_text" as DataFn);
        let bytes = load!("sqlite3_column_bytes" as SizeFn);

        let (mut db, mut rows): (Db, Row) = (std::ptr::null_mut(), std::ptr::null_mut());
        let ok = open(path.as_ptr(), &mut db, READ_ONLY, std::ptr::null()) == 0
            && prepare(db, sql.as_ptr(), -1, &mut rows, std::ptr::null_mut()) == 0;
        while ok && step(rows) == HAS_ROW {
            let (id, data) = (id_text(rows, 0), blob(rows, 1).cast::<u8>());
            if !id.is_null() && !data.is_null() {
                let id = CStr::from_ptr(id.cast()).to_string_lossy();
                each(&id, std::slice::from_raw_parts(data, bytes(rows, 1).max(0) as usize));
            }
        }
        finalize(rows);
        close(db);
        ok.then_some(())
    }
}

/// Whether Windows may open this as a link: an address, never a file or a program on this PC.
fn is_link(link: &str) -> bool {
    link.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
            && !["file", "shell", "javascript", "data"].contains(&scheme.to_ascii_lowercase().as_str())
    })
}

fn window_app_id(h: HWND) -> Option<String> {
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        Some(store.GetValue(&PKEY_AppUserModel_ID).ok()?.to_string()).filter(|s| !s.is_empty())
    }
}

/// The process's program file and, for a Store app, its id.
fn process_of(pid: u32) -> (Option<String>, Option<String>) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (None, None) };
        let (mut path, mut n) = ([0u16; 1024], 1024u32);
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok();
        let (mut id, mut m) = ([0u16; 256], 256u32);
        let has_id = GetApplicationUserModelId(p, &mut m, Some(PWSTR(id.as_mut_ptr()))).is_ok();
        let _ = CloseHandle(p);
        let str = |b: &[u16], n: u32| String::from_utf16_lossy(&b[..n as usize]);
        (got.then(|| str(&path, n)), has_id.then(|| str(&id, m.saturating_sub(1))))
    }
}

/// The app's frontmost window, minimized ones included.
fn window_of(id: &str, program: Option<&str>) -> Option<isize> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        let tool = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if IsWindowVisible(h).as_bool() && !tool && !owned && GetWindowTextLengthW(h) > 0 {
            (*(out.0 as *mut Vec<HWND>)).push(h);
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    if let Some(h) = all.iter().find(|h| window_app_id(**h).is_some_and(|w| w.eq_ignore_ascii_case(id))) {
        return Some(h.0 as isize);
    }
    let mut known = HashMap::new();
    let ours = |h: &&HWND| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(**h, Some(&mut pid)) };
        let (path, app) = known.entry(pid).or_insert_with(|| process_of(pid));
        app.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(id))
            || program.is_some_and(|p| path.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(p)))
    };
    all.iter().find(ours).map(|h| h.0 as isize)
}

/// How a notification can be followed, best first.
#[derive(Debug, PartialEq)]
enum Way {
    Link(String),
    /// Hand the click to the app itself, as Windows does.
    Handler(GUID),
    Window(isize),
    Start,
}

fn way_to(id: &str, link: &str, args: &str) -> Way {
    if is_link(link) {
        return Way::Link(link.to_string());
    }
    let item = start_item(id);
    if !args.is_empty() {
        let own = item.as_ref().and_then(|i| unsafe { i.GetCLSID(&TOAST_ACTIVATOR).ok() });
        let own = own.or_else(|| registered(id, "CustomActivator").and_then(|c| unsafe { CLSIDFromString(&HSTRING::from(c)).ok() }));
        if let Some(clsid) = own {
            return Way::Handler(clsid);
        }
    }
    let program = item.and_then(|i| unsafe { i.GetString(&TARGET_PATH).ok() }).and_then(text);
    window_of(id, program.as_deref()).map_or(Way::Start, Way::Window)
}

/// Goes to what a notification is about: its link, the app's own handler, the app's window, or the app itself.
pub fn follow(id: &str, link: &str, args: &str) {
    let (id, link, args) = (id.to_string(), link.to_string(), args.to_string());
    // On its own thread, because shell calls pump messages and an app can take seconds to answer
    let _ = std::thread::Builder::new().name("hi-follow".into()).spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        // The click came to us; this lets the app come forward for it
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let mut way = way_to(&id, &link, &args);
        if let Way::Handler(clsid) = way {
            let done = CoCreateInstance::<_, INotificationActivationCallback>(&clsid, None, CLSCTX_LOCAL_SERVER)
                .and_then(|app| app.Activate(&HSTRING::from(&id), &HSTRING::from(&args), &[]));
            if done.is_err() {
                way = way_to(&id, "", "");
            }
        }
        match way {
            Way::Link(link) => crate::system::shell_open(&link),
            Way::Window(h) => crate::windows::bring_forward(h),
            Way::Start => crate::system::shell_open(&format!(r"shell:AppsFolder\{id}")),
            Way::Handler(_) => {}
        }
        if com {
            CoUninitialize();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_count_as_links() {
        for ok in ["https://example.com/a?b=1", "nvidiaapp://route/#x", "ms-settings:display"] {
            assert!(is_link(ok), "{ok}");
        }
        for no in ["", "action=open", r"C:\Windows\System32\cmd.exe", "file:///C:/a.exe", "shell:Startup", "--type:x"] {
            assert!(!is_link(no), "{no}");
        }
    }

    /// Shows how each app that notified this PC would be reached. Opens nothing.
    #[test]
    #[ignore = "reads this PC's own notifications"]
    fn ways_on_this_pc() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let db = dirs::data_local_dir().unwrap().join(r"Microsoft\Windows\Notifications\wpndatabase.db");
        let mut ids = std::collections::BTreeSet::new();
        each_notification(&db, |id, _| {
            ids.insert(id.to_string());
        })
        .unwrap();
        ids.extend(["Chrome", "com.squirrel.Discord.Discord"].map(String::from));
        for id in ids {
            println!("{id} | {:?} | {:?}", name(&id), way_to(&id, "", ""));
        }
    }
}
