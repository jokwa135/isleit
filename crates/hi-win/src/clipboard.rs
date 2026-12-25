//! Win32 Clipboard sequence watcher, text/file reader, and writer.

#![allow(unsafe_op_in_unsafe_fn)]

use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows_core::w;

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

#[derive(Clone, Debug)]
pub enum ClipboardPayload {
    Text(String),
    Files(Vec<String>),
}

pub fn sequence_number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

pub fn read_clipboard() -> Option<ClipboardPayload> {
    read(false)
}

/// Like `read_clipboard`, but returns `None` when the copying app (such as a password
/// manager) marked the content as not to be recorded.
pub fn read_clipboard_for_history() -> Option<ClipboardPayload> {
    read(true)
}

fn read(for_history: bool) -> Option<ClipboardPayload> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = if for_history && is_excluded_from_history() {
            None
        } else if IsClipboardFormatAvailable(CF_HDROP).is_ok() {
            read_hdrop().map(ClipboardPayload::Files)
        } else if IsClipboardFormatAvailable(CF_UNICODETEXT).is_ok() {
            read_unicode_text().map(ClipboardPayload::Text)
        } else {
            None
        };
        let _ = CloseClipboard();
        result
    }
}

/// Checks the opt-out formats clipboard owners set. The clipboard must be open.
unsafe fn is_excluded_from_history() -> bool {
    let present = |format: u32| format != 0 && IsClipboardFormatAvailable(format).is_ok();
    if present(RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing")))
        || present(RegisterClipboardFormatW(w!("Clipboard Viewer Ignore")))
    {
        return true;
    }
    // A DWORD: 0 means "keep out of clipboard history"
    let can_include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
    if !present(can_include) {
        return false;
    }
    let Ok(h) = GetClipboardData(can_include) else {
        return false;
    };
    let hg = windows::Win32::Foundation::HGLOBAL(h.0);
    if GlobalSize(hg) < std::mem::size_of::<u32>() {
        return false;
    }
    let ptr = GlobalLock(hg) as *const u32;
    if ptr.is_null() {
        return false;
    }
    let value = ptr.read_unaligned();
    let _ = GlobalUnlock(hg);
    value == 0
}

unsafe fn read_unicode_text() -> Option<String> {
    let h = GetClipboardData(CF_UNICODETEXT).ok()?;
    let hg = windows::Win32::Foundation::HGLOBAL(h.0);
    let max_u16 = (GlobalSize(hg) / std::mem::size_of::<u16>()).min(256_000);
    let ptr = GlobalLock(hg) as *const u16;
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while len < max_u16 && *ptr.add(len) != 0 {
        len += 1;
    }
    let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
    let _ = GlobalUnlock(hg);
    if text.trim().is_empty() { None } else { Some(text) }
}

unsafe fn read_hdrop() -> Option<Vec<String>> {
    let h = GetClipboardData(CF_HDROP).ok()?;
    let hdrop = HDROP(h.0);
    let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
    if count == 0 {
        return None;
    }
    let mut files = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let len = DragQueryFileW(hdrop, idx, None) as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        DragQueryFileW(hdrop, idx, Some(&mut buf));
        files.push(String::from_utf16_lossy(&buf[..len]));
    }
    if files.is_empty() { None } else { Some(files) }
}

pub fn write_clipboard_text(text: &str) -> bool {
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let bytes = wide.len() * std::mem::size_of::<u16>();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))).is_ok() {
                    true
                } else {
                    let _ = GlobalFree(Some(hmem));
                    false
                }
            } else {
                let _ = GlobalFree(Some(hmem));
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

pub fn write_clipboard_files(paths: &[String]) -> bool {
    if paths.is_empty() {
        return false;
    }
    #[repr(C)]
    struct DropFilesHeader {
        p_files: u32,
        pt_x: i32,
        pt_y: i32,
        f_nc: i32,
        f_wide: i32,
    }
    let mut wide_list: Vec<u16> = Vec::new();
    for p in paths {
        wide_list.extend(p.encode_utf16());
        wide_list.push(0);
    }
    wide_list.push(0); // double-NUL terminator
    let hdr_size = std::mem::size_of::<DropFilesHeader>();
    let total_bytes = hdr_size + wide_list.len() * std::mem::size_of::<u16>();

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
            let ptr = GlobalLock(hmem) as *mut u8;
            if !ptr.is_null() {
                let hdr = DropFilesHeader {
                    p_files: hdr_size as u32,
                    pt_x: 0,
                    pt_y: 0,
                    f_nc: 0,
                    f_wide: 1,
                };
                std::ptr::copy_nonoverlapping(
                    &hdr as *const DropFilesHeader as *const u8,
                    ptr,
                    hdr_size,
                );
                std::ptr::copy_nonoverlapping(
                    wide_list.as_ptr() as *const u8,
                    ptr.add(hdr_size),
                    wide_list.len() * std::mem::size_of::<u16>(),
                );
                let _ = GlobalUnlock(hmem);
                if SetClipboardData(CF_HDROP, Some(HANDLE(hmem.0))).is_ok() {
                    true
                } else {
                    let _ = GlobalFree(Some(hmem));
                    false
                }
            } else {
                let _ = GlobalFree(Some(hmem));
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}
