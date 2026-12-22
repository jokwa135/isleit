//! Win32 Clipboard sequence watcher, text/file reader, and writer.

#![allow(unsafe_op_in_unsafe_fn)]

use windows::Win32::Foundation::{GlobalFree, HANDLE};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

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
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = if IsClipboardFormatAvailable(CF_HDROP).is_ok() {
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
