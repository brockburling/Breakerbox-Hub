//! Starting with Windows: an entry in the list of programs Windows starts
//! when the user signs in. (The Linux version will get a file like this
//! one beside it.)

use std::io;
use std::path::Path;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
    RegDeleteValueW, RegGetValueW, RegSetValueExW,
};

/// Windows' own list of programs to start when the user signs in (theirs
/// alone: no administrator rights are needed to change it).
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where test runs keep lists of their own, which Windows never reads.
pub const TEST_LISTS: &str = r"Software\Breakerbox\Test\";

/// One entry in a start-up list.
pub struct Autostart {
    pub(crate) key: String,
    value: String,
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// What Windows is told to run: this program, quietly in the tray.
pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" --tray", exe.display())
}

impl Autostart {
    /// The entry for this instance: in Windows' own list for the everyday
    /// program, in a list of its own for a test run.
    pub fn for_instance(instance: &str) -> Self {
        if instance == "main" { Self::at(RUN_KEY, breakerbox_core::NAME) } else { Self::at(&format!("{TEST_LISTS}{instance}"), breakerbox_core::NAME) }
    }

    /// Moves a start-up entry made under the old name to the new one:
    /// `old` is taken out of the list, and this one put in if this
    /// program was the one `old` started. `true` when something moved.
    pub fn bring_over(&self, old: &Autostart, exe: &Path) -> bool {
        if old.command().is_none() {
            return false;
        }
        if old.is_on(exe) {
            let _ = self.set(true, exe);
        }
        old.set(false, exe).is_ok()
    }

    pub fn at(key: &str, value: &str) -> Self {
        Self { key: key.to_string(), value: value.to_string() }
    }

    /// What Windows has been told to run, if anything.
    pub fn command(&self) -> Option<String> {
        let (key, value) = (wide(&self.key), wide(&self.value));
        let mut text = [0u16; 1024];
        let mut bytes = (text.len() * 2) as u32;
        // SAFETY: zero-ended names, and a buffer passed with its size in
        // bytes; only text is asked for.
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        (found == ERROR_SUCCESS).then(|| {
            let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..end])
        })
    }

    /// Whether Windows will start this very program file (another copy of
    /// Breakerbox elsewhere doesn't count).
    pub fn is_on(&self, exe: &Path) -> bool {
        self.command().is_some_and(|command| command.to_lowercase() == command_for(exe).to_lowercase())
    }

    /// Puts this program in the list, or takes Breakerbox out of it.
    pub fn set(&self, on: bool, exe: &Path) -> io::Result<()> {
        let (key, value) = (wide(&self.key), wide(&self.value));
        // SAFETY: zero-ended names; the key handle is closed before
        // returning; the text is passed with its size in bytes.
        let done = unsafe {
            let mut opened: HKEY = std::ptr::null_mut();
            let made = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut opened,
                std::ptr::null_mut(),
            );
            if made != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(made as i32));
            }
            let done = if on {
                let command = wide(&command_for(exe));
                RegSetValueExW(opened, value.as_ptr(), 0, REG_SZ, command.as_ptr().cast(), (command.len() * 2) as u32)
            } else {
                match RegDeleteValueW(opened, value.as_ptr()) {
                    ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                    other => other,
                }
            };
            RegCloseKey(opened);
            done
        };
        if done == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(done as i32)) }
    }
}

#[cfg(test)]
pub(crate) fn remove_test_list(key: &str) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteTreeW};
    assert!(key.starts_with(TEST_LISTS), "only a test's own list may be removed, not {key}");
    let key: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a zero-ended name; removes a key this test made.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// A list of this test's own in the registry, removed again when the
    /// test ends. Windows' real list is never touched.
    struct Scratch(Autostart);

    impl Scratch {
        fn new(name: &str) -> Self {
            Scratch(Autostart::at(&format!(r"{TEST_LISTS}unit-{}-{name}", std::process::id()), "Breakerbox"))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            remove_test_list(&self.0.key);
        }
    }

    const INSTALLED: &str = r"C:\Program Files\Breakerbox\Breakerbox.exe";

    #[test]
    fn nothing_is_set_until_it_is_switched_on() {
        let list = Scratch::new("fresh");
        assert_eq!(list.0.command(), None);
        assert!(!list.0.is_on(Path::new(INSTALLED)));
    }

    #[test]
    fn switching_on_tells_windows_to_start_this_program_in_the_tray() {
        let list = Scratch::new("on");
        list.0.set(true, Path::new(INSTALLED)).unwrap();
        assert_eq!(list.0.command().as_deref(), Some(r#""C:\Program Files\Breakerbox\Breakerbox.exe" --tray"#));
        assert!(list.0.is_on(Path::new(INSTALLED)));
    }

    #[test]
    fn another_copy_of_the_program_isnt_this_one() {
        let list = Scratch::new("copies");
        list.0.set(true, Path::new(INSTALLED)).unwrap();
        assert!(!list.0.is_on(Path::new(r"D:\Breakerbox\target\0.1\dev-run\debug\Breakerbox.exe")));
        assert!(list.0.is_on(Path::new(r"c:\program files\breakerbox\BREAKERBOX.EXE")), "Windows paths ignore letter case");
        // Switching it on from the other copy hands the start over to it.
        let other = Path::new(r"D:\Breakerbox\target\0.1\dev-run\debug\Breakerbox.exe");
        list.0.set(true, other).unwrap();
        assert!(list.0.is_on(other) && !list.0.is_on(Path::new(INSTALLED)));
    }

    #[test]
    fn switching_off_takes_it_out_again() {
        let list = Scratch::new("off");
        list.0.set(true, Path::new(INSTALLED)).unwrap();
        list.0.set(false, Path::new(INSTALLED)).unwrap();
        assert_eq!(list.0.command(), None);
        list.0.set(false, Path::new(INSTALLED)).expect("switching off what is already off is fine");
    }

    #[test]
    fn only_the_everyday_program_uses_windows_own_list() {
        assert_eq!(Autostart::for_instance("main").key, RUN_KEY);
        let test = Autostart::for_instance("test-life");
        assert!(test.key.starts_with(TEST_LISTS), "a test run would write to {}", test.key);
        assert_ne!(test.key, RUN_KEY);
    }

    #[test]
    fn an_entry_under_the_old_name_is_moved_to_the_new_one() {
        let key = format!(r"{TEST_LISTS}unit-{}-moved", std::process::id());
        let (old, new) = (Scratch(Autostart::at(&key, "Breakerbox")), Scratch(Autostart::at(&key, "Breakerbox Hub")));
        let exe = Path::new(INSTALLED);
        assert!(!new.0.bring_over(&old.0, exe), "nothing to move");
        old.0.set(true, exe).unwrap();
        assert!(new.0.bring_over(&old.0, exe));
        assert!(new.0.is_on(exe) && old.0.command().is_none());
    }
}
