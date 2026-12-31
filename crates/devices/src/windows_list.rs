//! The real device list and the list of running programs, from Windows.
//! Both come from the system's own records: no device is opened and
//! nothing is sent to one.

use crate::{Lister, Present};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_ALLCLASSES, DIGCF_PRESENT, SP_DEVINFO_DATA, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo,
    SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW,
};
use windows_sys::Win32::Devices::Properties::{DEVPKEY_Device_BusReportedDeviceDesc, DEVPROP_TYPE_STRING};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// Asks Windows what is plugged in and what is running.
pub struct WindowsLister;

/// Text from a buffer Windows filled, up to its closing zero.
fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

impl Lister for WindowsLister {
    fn present(&self) -> Vec<Present> {
        let mut found = Vec::new();
        let usb: Vec<u16> = "USB\0".encode_utf16().collect();
        // SAFETY: `usb` is a zero-ended string that outlives the call; the
        // other pointers may be null for "every class, no window".
        let set = unsafe {
            SetupDiGetClassDevsW(std::ptr::null(), usb.as_ptr(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_ALLCLASSES)
        };
        if set as isize == INVALID_HANDLE_VALUE as isize {
            return found;
        }
        for index in 0.. {
            // SAFETY: an all-zero SP_DEVINFO_DATA with its size set is what
            // the call expects to fill in.
            let mut device: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            device.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            // SAFETY: `set` is the live list from above; `device` is ours.
            if unsafe { SetupDiEnumDeviceInfo(set, index, &mut device) } == 0 {
                break;
            }
            let mut id = [0u16; 512];
            // SAFETY: the buffer and its length in characters are passed
            // together; the required-size pointer may be null.
            let got_id = unsafe {
                SetupDiGetDeviceInstanceIdW(set, &device, id.as_mut_ptr(), id.len() as u32, std::ptr::null_mut())
            };
            if got_id == 0 {
                continue;
            }
            let mut name = [0u16; 512];
            let mut kind = 0u32;
            // SAFETY: the buffer is passed with its length in bytes; the
            // key is a constant from the bindings.
            let got_name = unsafe {
                SetupDiGetDevicePropertyW(
                    set,
                    &device,
                    &DEVPKEY_Device_BusReportedDeviceDesc,
                    &mut kind,
                    name.as_mut_ptr().cast(),
                    std::mem::size_of_val(&name) as u32,
                    std::ptr::null_mut(),
                    0,
                )
            };
            let reported_name = (got_name != 0 && kind == DEVPROP_TYPE_STRING).then(|| text(&name));
            found.push(Present { instance_id: text(&id), reported_name });
        }
        // SAFETY: `set` came from SetupDiGetClassDevsW and isn't used again.
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        found
    }

    /// Several parts of Breakerbox ask this about once a second each:
    /// one list serves all who ask within the same moment.
    fn running(&self) -> Vec<String> {
        use std::sync::Mutex;
        use std::time::{Duration, Instant};
        static LAST: Mutex<Option<(Instant, Vec<String>)>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((at, names)) = last.as_ref()
            && at.elapsed() < Duration::from_millis(500)
        {
            return names.clone();
        }
        let names = programs();
        *last = Some((Instant::now(), names.clone()));
        names
    }
}

/// Every program running now, by its file's name without ".exe".
fn programs() -> Vec<String> {
    let mut names = Vec::new();
    // SAFETY: asks for a snapshot of every process; no pointers.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return names;
    }
    // SAFETY: an all-zero PROCESSENTRY32W with its size set is what
    // the calls expect to fill in.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    // SAFETY: `snapshot` is live and `entry` is ours, here and below.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while more {
        let name = text(&entry.szExeFile);
        let cut = name.len().saturating_sub(4);
        let bare = if name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case(".exe") {
            name[..cut].to_string()
        } else {
            name
        };
        names.push(bare);
        more = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    // SAFETY: `snapshot` is ours to close and isn't used again.
    unsafe { CloseHandle(snapshot) };
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover;

    #[test]
    fn text_stops_at_the_zero() {
        assert_eq!(text(&[b'h' as u16, b'i' as u16, 0, b'x' as u16]), "hi");
        assert_eq!(text(&[b'h' as u16, b'i' as u16]), "hi");
    }

    /// Needs the user's PC: the hub is on its desk.
    #[test]
    #[ignore]
    fn this_pc_has_the_hub() {
        let found = discover(&WindowsLister);
        for device in &found {
            println!("{device:?}");
        }
        assert!(found.iter().any(|d| d.vid == 0x1B1C && d.pid == 0x0C3F), "no iCUE LINK System Hub in {found:?}");
        assert!(!WindowsLister.running().is_empty());
    }
}
