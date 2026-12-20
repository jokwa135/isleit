//! Live webcam and microphone privacy indicator detection via Windows CapabilityAccessManager.

#![allow(unsafe_op_in_unsafe_fn)]

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW,
    RegGetValueW, RegOpenKeyExW,
};
use windows_core::PCWSTR;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PrivacyStatus {
    pub mic_in_use: bool,
    pub cam_in_use: bool,
}

pub fn poll_privacy() -> PrivacyStatus {
    PrivacyStatus {
        mic_in_use: is_capability_active(
            r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone",
        ),
        cam_in_use: is_capability_active(
            r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam",
        ),
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn is_capability_active(base_subkey: &str) -> bool {
    unsafe {
        let base_w = to_wide(base_subkey);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(base_w.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let active = check_subkeys_active(hkey, 0);
        let _ = RegCloseKey(hkey);
        active
    }
}

unsafe fn check_subkeys_active(parent: HKEY, depth: u32) -> bool {
    if depth > 2 {
        return false;
    }
    let mut idx = 0u32;
    let mut name_buf = [0u16; 260];
    loop {
        let mut len = name_buf.len() as u32;
        if RegEnumKeyExW(
            parent,
            idx,
            Some(windows_core::PWSTR(name_buf.as_mut_ptr())),
            &mut len,
            None,
            None,
            None,
            None,
        )
        .is_err()
        {
            break;
        }
        idx += 1;
        let sub_name = String::from_utf16_lossy(&name_buf[..len as usize]);
        let sub_w = to_wide(&sub_name);
        let mut child = HKEY::default();
        if RegOpenKeyExW(parent, PCWSTR(sub_w.as_ptr()), Some(0), KEY_READ, &mut child).is_ok() {
            if sub_name.eq_ignore_ascii_case("NonPackaged") {
                if check_subkeys_active(child, depth + 1) {
                    let _ = RegCloseKey(child);
                    return true;
                }
            } else if key_has_active_usage(child) {
                let _ = RegCloseKey(child);
                return true;
            }
            let _ = RegCloseKey(child);
        }
    }
    false
}

unsafe fn key_has_active_usage(hkey: HKEY) -> bool {
    let start_w = to_wide("LastUsedTimeStart");
    let stop_w = to_wide("LastUsedTimeStop");
    let mut start: u64 = 0;
    let mut stop: u64 = 1;
    let mut sz = std::mem::size_of::<u64>() as u32;
    let got_start = RegGetValueW(
        hkey,
        None,
        PCWSTR(start_w.as_ptr()),
        RRF_RT_REG_QWORD,
        None,
        Some(&mut start as *mut u64 as *mut _),
        Some(&mut sz),
    )
    .is_ok();
    if !got_start || start == 0 {
        return false;
    }
    sz = std::mem::size_of::<u64>() as u32;
    let got_stop = RegGetValueW(
        hkey,
        None,
        PCWSTR(stop_w.as_ptr()),
        RRF_RT_REG_QWORD,
        None,
        Some(&mut stop as *mut u64 as *mut _),
        Some(&mut sz),
    )
    .is_ok();
    got_stop && stop == 0
}
