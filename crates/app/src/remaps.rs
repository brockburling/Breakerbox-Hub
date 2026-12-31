//! Key remaps kept in Windows' own table (see `breakerbox_keyboard::remap`):
//! reading it, and writing it with Windows' permission. Only ever
//! written when the user presses Apply on the Keyboard page.

use breakerbox_keyboard::remap::{Remap, read, table};

#[cfg(windows)]
const KEY: &str = r"SYSTEM\CurrentControlSet\Control\Keyboard Layout";
#[cfg(windows)]
const VALUE: &str = "Scancode Map";

/// The remaps as text for a second start of the program:
/// "003A>001D,E05B>0000", or "none".
pub fn told(remaps: &[Remap]) -> String {
    if remaps.is_empty() {
        return "none".to_string();
    }
    remaps.iter().map(|remap| format!("{:04X}>{:04X}", remap.from, remap.to)).collect::<Vec<_>>().join(",")
}

/// That text read back. `None` for anything else: nothing is then written.
pub fn heard(text: &str) -> Option<Vec<Remap>> {
    if text == "none" {
        return Some(Vec::new());
    }
    text.split(',')
        .map(|pair| {
            let (from, to) = pair.split_once('>')?;
            let number = |text: &str| (text.len() == 4).then(|| u16::from_str_radix(text, 16).ok()).flatten();
            Some(Remap { from: number(from).filter(|from| *from != 0)?, to: number(to)? })
        })
        .collect()
}

/// The remaps Windows has now. `Err` when its table is there and isn't
/// one Breakerbox can read: it is then left alone.
#[cfg(windows)]
pub fn stored() -> Result<Vec<Remap>, String> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW};
    let (key, value) = (wide(KEY), wide(VALUE));
    let mut bytes = [0u8; 4096];
    let mut size = bytes.len() as u32;
    // SAFETY: zero-ended names, and a buffer passed with its size.
    let found = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), value.as_ptr(), RRF_RT_REG_BINARY, std::ptr::null_mut(), bytes.as_mut_ptr().cast(), &mut size) };
    match found {
        ERROR_SUCCESS => read(&bytes[..size as usize]).ok_or_else(|| "Windows has key remaps from another program that Breakerbox Hub can't read. They are left as they are.".to_string()),
        ERROR_FILE_NOT_FOUND => Ok(Vec::new()),
        other => Err(format!("Windows' key remaps couldn't be read ({other}).")),
    }
}

#[cfg(not(windows))]
pub fn stored() -> Result<Vec<Remap>, String> {
    Ok(Vec::new())
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Writes the table (or takes it away, for no remaps). Needs Windows'
/// permission: see `ask`.
#[cfg(windows)]
pub fn store(remaps: &[Remap]) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_BINARY, RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW};
    let (key, value) = (wide(KEY), wide(VALUE));
    // SAFETY: zero-ended names; the bytes are passed with their length;
    // the key is closed before returning.
    let done = unsafe {
        let mut opened: HKEY = std::ptr::null_mut();
        let found = RegOpenKeyExW(HKEY_LOCAL_MACHINE, key.as_ptr(), 0, KEY_SET_VALUE, &mut opened);
        if found != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(found as i32));
        }
        let done = match table(remaps) {
            Some(bytes) => RegSetValueExW(opened, value.as_ptr(), 0, REG_BINARY, bytes.as_ptr(), bytes.len() as u32),
            None => match RegDeleteValueW(opened, value.as_ptr()) {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                other => other,
            },
        };
        RegCloseKey(opened);
        done
    };
    if done == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(done as i32)) }
}

#[cfg(not(windows))]
pub fn store(_: &[Remap]) -> std::io::Result<()> {
    Err(std::io::Error::other("only on Windows"))
}

/// Stores the remaps from a Breakerbox that may not have Windows'
/// permission: done here if it has, and otherwise by a second start of
/// the program that Windows asks the user about.
pub fn ask(remaps: &[Remap]) -> Result<(), String> {
    if breakerbox_install::is_elevated() {
        return store(remaps).map_err(|err| format!("Couldn't be saved: {err}."));
    }
    let arguments = format!("--key-remaps {}", told(remaps));
    let code = std::env::current_exe().and_then(|exe| breakerbox_install::run_elevated(&exe, &arguments)).map_err(|err| format!("Windows didn't allow this: {err}."))?;
    if code == 0 { Ok(()) } else { Err("Couldn't be saved.".to_string()) }
}

/// What Breakerbox last had Windows store (key-remaps.txt), so
/// uninstalling takes away its own remaps and nobody else's.
const RECORD: &str = "key-remaps.txt";

pub fn note(dir: &std::path::Path, remaps: &[Remap]) {
    let _ = std::fs::create_dir_all(dir).and_then(|()| breakerbox_core::write_whole(&dir.join(RECORD), told(remaps).as_bytes()));
}

/// Whether Windows' table is exactly the one Breakerbox stored.
fn ours(recorded: Option<Vec<Remap>>, stored: &[Remap]) -> bool {
    let sorted = |remaps: &[Remap]| {
        let mut remaps = remaps.to_vec();
        remaps.sort();
        remaps
    };
    recorded.is_some_and(|recorded| !recorded.is_empty() && sorted(&recorded) == sorted(stored))
}

/// As Breakerbox is uninstalled: its remaps go with it. A table another
/// program has changed since is left as it is.
pub fn take_away(dir: &std::path::Path) {
    let recorded = std::fs::read_to_string(dir.join(RECORD)).ok().and_then(|text| heard(text.trim()));
    if stored().is_ok_and(|stored| ours(recorded, &stored)) && store(&[]).is_ok() {
        note(dir, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaps_are_told_to_a_second_start_and_heard_the_same() {
        let remaps = vec![Remap { from: 0x3A, to: 0x1D }, Remap { from: 0xE05B, to: 0 }];
        assert_eq!(told(&remaps), "003A>001D,E05B>0000");
        assert_eq!(heard(&told(&remaps)), Some(remaps));
        assert_eq!((told(&[]), heard("none")), ("none".to_string(), Some(Vec::new())));
    }

    #[test]
    fn only_remaps_breakerbox_stored_are_taken_away_with_it() {
        let (caps, win) = (Remap { from: 0x3A, to: 0x1D }, Remap { from: 0xE05B, to: 0 });
        assert!(ours(Some(vec![caps, win]), &[win, caps]), "the order doesn't matter");
        assert!(!ours(None, &[caps]), "nothing on record: another program's");
        assert!(!ours(Some(vec![caps]), &[caps, win]), "changed since by another program");
        assert!(!ours(Some(vec![caps]), &[]) && !ours(Some(Vec::new()), &[]), "nothing to take away");
    }

    #[test]
    fn anything_else_is_heard_as_nothing_to_write() {
        for wrong in ["", "3A>1D", "003A", "003A>001D,", "003A>00ZZ", "0000>001D", "003A>001D>0001", "all"] {
            assert_eq!(heard(wrong), None, "{wrong:?}");
        }
    }
}
