//! Dragging things onto the island and files out of it.

#![allow(unsafe_op_in_unsafe_fn)]

use std::cell::Cell;
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    OleInitialize, RegisterDragDrop, ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    BHID_DataObject, Common::ITEMIDLIST, DragQueryFileW, HDROP, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName,
};
use windows_core::{HSTRING, Ref, implement, w};

#[derive(Clone, Debug, PartialEq)]
pub enum Dragged {
    Files(Vec<PathBuf>),
    Link(String),
    Text(String),
}

pub enum DropEvent {
    Enter(Dragged),
    Over,
    Leave,
    Drop(Dragged),
}

type Handler = Box<dyn Fn(DropEvent)>;

#[implement(IDropTarget)]
struct Target {
    on: Handler,
    taking: Cell<bool>,
}

unsafe fn global_text(data: &IDataObject, format: u16) -> Option<String> {
    let f = FORMATETC { cfFormat: format, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut medium = data.GetData(&f).ok()?;
    let mem = medium.u.hGlobal;
    let p = GlobalLock(mem) as *const u16;
    let text = (!p.is_null()).then(|| {
        let max = (GlobalSize(mem) / 2).min(100_000);
        let s = std::slice::from_raw_parts(p, max);
        String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(max)])
    });
    let _ = GlobalUnlock(mem);
    ReleaseStgMedium(&mut medium);
    text
}

unsafe fn files(data: &IDataObject) -> Option<Vec<PathBuf>> {
    let f = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    let mut medium = data.GetData(&f).ok()?;
    let drop = HDROP(medium.u.hGlobal.0);
    let count = DragQueryFileW(drop, u32::MAX, None);
    let list = (0..count)
        .filter_map(|i| {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            (DragQueryFileW(drop, i, Some(&mut buf)) > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
        })
        .collect::<Vec<_>>();
    ReleaseStgMedium(&mut medium);
    (!list.is_empty()).then_some(list)
}

/// What a drag carries. A link dragged from a browser also comes as text, so links are looked for first.
fn read(data: Option<&IDataObject>) -> Option<Dragged> {
    let data = data?;
    unsafe {
        if let Some(list) = files(data) {
            return Some(Dragged::Files(list));
        }
        let url = RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16;
        let text = global_text(data, url).or_else(|| global_text(data, CF_UNICODETEXT.0))?.trim().to_string();
        if text.is_empty() {
            return None;
        }
        let link = (text.starts_with("http://") || text.starts_with("https://")) && !text.contains(char::is_whitespace);
        Some(if link { Dragged::Link(text) } else { Dragged::Text(text) })
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        let what = read(data.as_ref());
        self.taking.set(what.is_some());
        if let Some(what) = what {
            (self.on)(DropEvent::Enter(what));
        }
        self.answer(effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        if self.taking.get() {
            (self.on)(DropEvent::Over);
        }
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> windows_core::Result<()> {
        if self.taking.replace(false) {
            (self.on)(DropEvent::Leave);
        }
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> windows_core::Result<()> {
        self.answer(effect);
        self.taking.set(false);
        match read(data.as_ref()) {
            Some(what) => (self.on)(DropEvent::Drop(what)),
            None => (self.on)(DropEvent::Leave),
        }
        Ok(())
    }
}

impl Target {
    /// Files stay where they are, so a source must never be told they were moved.
    fn answer(&self, effect: *mut DROPEFFECT) {
        if !effect.is_null() {
            unsafe {
                let offered = *effect;
                let wanted = if offered.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else { DROPEFFECT(offered.0 & DROPEFFECT_LINK.0) };
                *effect = if self.taking.get() { wanted } else { DROPEFFECT_NONE };
            }
        }
    }
}

/// Lets files, links and text be dropped on a window of this thread.
pub fn accept_drops(hwnd: isize, on: impl Fn(DropEvent) + 'static) -> bool {
    unsafe {
        if OleInitialize(None).is_err() {
            return false;
        }
        let target: IDropTarget = Target { on: Box::new(on), taking: Cell::new(false) }.into();
        RegisterDragDrop(HWND(hwnd as *mut _), &target).is_ok()
    }
}

/// Starts dragging files out of a window; returns when they are dropped or the drag ends.
pub fn drag_out(hwnd: isize, paths: &[PathBuf]) -> bool {
    unsafe {
        let mut ids: Vec<*const ITEMIDLIST> = Vec::new();
        for p in paths.iter().filter(|p| p.exists()) {
            let mut id = std::ptr::null_mut();
            if SHParseDisplayName(&HSTRING::from(p.as_path()), None, &mut id, 0, None).is_ok() {
                ids.push(id);
            }
        }
        let done = !ids.is_empty()
            && SHCreateShellItemArrayFromIDLists(&ids)
                .and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject))
                .and_then(|d| SHDoDragDrop(Some(HWND(hwnd as *mut _)), &d, None, DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0)))
                .is_ok_and(|e| e != DROPEFFECT_NONE);
        for id in ids {
            ILFree(Some(id));
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{STGMEDIUM, STGMEDIUM_0};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc};
    use windows::Win32::UI::Shell::SHCreateDataObject;

    fn carrying(format: u16, text: &str) -> IDataObject {
        unsafe {
            let _ = OleInitialize(None);
            let data: IDataObject = SHCreateDataObject(None, None, None).unwrap();
            let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).unwrap();
            std::ptr::copy_nonoverlapping(wide.as_ptr(), GlobalLock(mem) as *mut u16, wide.len());
            let _ = GlobalUnlock(mem);
            let f = FORMATETC { cfFormat: format, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
            let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: mem }, pUnkForRelease: Default::default() };
            data.SetData(&f, &medium, true).unwrap();
            data
        }
    }

    #[test]
    fn it_tells_links_from_text() {
        let text = CF_UNICODETEXT.0;
        assert_eq!(read(Some(&carrying(text, " two words "))), Some(Dragged::Text("two words".into())));
        assert_eq!(read(Some(&carrying(text, "https://a.b/c"))), Some(Dragged::Link("https://a.b/c".into())));
        let url = unsafe { RegisterClipboardFormatW(w!("UniformResourceLocatorW")) } as u16;
        assert_eq!(read(Some(&carrying(url, "https://a.b/c"))), Some(Dragged::Link("https://a.b/c".into())));
        assert_eq!(read(Some(&carrying(text, "  "))), None);
        assert_eq!(read(None), None);
    }
}
