//! Keyboard shortcuts that work while another program has the keyboard:
//! the soundboard's. Each is asked of Windows by name ("when Ctrl+Alt+1
//! is pressed, tell me"), which is Windows' own, documented way: no key
//! is watched, nothing is read from any other program, and a shortcut
//! another program already has is refused, not taken.
//!
//! The thread sleeps until Windows says a shortcut was pressed or the
//! list changes.

use serde::{Deserialize, Serialize};

/// One shortcut: a key, with the keys held down with it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    /// Windows' own number for the key: a letter, a digit or F1 to F24.
    pub key: u32,
}

impl Shortcut {
    /// From a key's name as the window's toolkit gives it ("A", "7",
    /// "F9") and what was held with it. Letters and digits need Ctrl or
    /// Alt with them, so typing in other programs is never taken; other
    /// keys aren't offered.
    pub fn from_name(name: &str, ctrl: bool, alt: bool, shift: bool) -> Option<Shortcut> {
        let key = match name.as_bytes() {
            [one] if one.is_ascii_alphanumeric() => (ctrl || alt).then_some(u32::from(one.to_ascii_uppercase()))?,
            [b'F', number @ ..] => {
                let number: u32 = std::str::from_utf8(number).ok()?.parse().ok()?;
                (1..=24).contains(&number).then_some(0x6F + number)?
            }
            _ => return None,
        };
        Some(Shortcut { ctrl, alt, shift, key })
    }

    /// As it is shown: "Ctrl+Alt+1".
    pub fn name(&self) -> String {
        let key = match self.key {
            0x70..=0x87 => format!("F{}", self.key - 0x6F),
            key => char::from_u32(key).filter(char::is_ascii_alphanumeric).map_or("?".to_string(), String::from),
        };
        [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift")].iter().filter(|(held, _)| *held).map(|(_, name)| (*name).to_string()).chain(std::iter::once(key)).collect::<Vec<_>>().join("+")
    }
}

#[cfg(windows)]
pub use real::Keys;

#[cfg(windows)]
mod real {
    use super::Shortcut;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY};

    #[derive(Default)]
    struct Shared {
        /// What each shortcut stands for (a number of the asker's own).
        wanted: Mutex<Vec<(usize, Shortcut)>>,
        /// The ones Windows refused: another program has them.
        refused: Mutex<Vec<usize>>,
        /// The thread's number in Windows, once it can be told things.
        thread: AtomicU32,
    }

    /// The shortcuts asked of Windows, for as long as the program runs.
    #[derive(Clone)]
    pub struct Keys(Arc<Shared>);

    impl Keys {
        /// `pressed` is called, on the shortcuts' own thread, with the number of the one pressed.
        pub fn start(pressed: impl Fn(usize) + Send + 'static) -> Keys {
            let shared = Arc::new(Shared::default());
            let theirs = shared.clone();
            let _ = std::thread::Builder::new().name("shortcuts".into()).spawn(move || {
                // SAFETY: plain calls into Windows about this thread and
                // its own messages; `message` lives through each call.
                unsafe {
                    let mut message: MSG = std::mem::zeroed();
                    // Asking once is what gives the thread a place for messages.
                    PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    theirs.thread.store(GetCurrentThreadId(), Ordering::Release);
                    let mut asked: Vec<i32> = Vec::new();
                    loop {
                        for id in asked.drain(..) {
                            UnregisterHotKey(std::ptr::null_mut(), id);
                        }
                        let wanted = theirs.wanted.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                        let mut refused = Vec::new();
                        for (number, shortcut) in wanted {
                            let held = MOD_NOREPEAT | if shortcut.ctrl { MOD_CONTROL } else { 0 } | if shortcut.alt { MOD_ALT } else { 0 } | if shortcut.shift { MOD_SHIFT } else { 0 };
                            if RegisterHotKey(std::ptr::null_mut(), number as i32, held, shortcut.key) != 0 {
                                asked.push(number as i32);
                            } else {
                                refused.push(number);
                            }
                        }
                        *theirs.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = refused;
                        // Asleep until a shortcut is pressed or the list changes.
                        loop {
                            if GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) <= 0 {
                                return;
                            }
                            match message.message {
                                WM_HOTKEY => pressed(message.wParam),
                                WM_APP => break,
                                _ => {}
                            }
                        }
                    }
                }
            });
            Keys(shared)
        }

        /// The shortcuts to have from now on. Nothing is asked of Windows when they haven't changed.
        pub fn want(&self, wanted: Vec<(usize, Shortcut)>) {
            let mut has = self.0.wanted.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if *has == wanted {
                return;
            }
            *has = wanted;
            drop(has);
            let thread = self.0.thread.load(Ordering::Acquire);
            if thread != 0 {
                // SAFETY: a message with nothing in it, to a thread of this program.
                unsafe {
                    PostThreadMessageW(thread, WM_APP, 0, 0);
                }
            }
        }

        /// The ones Windows refused because another program has them.
        pub fn refused(&self) -> Vec<usize> {
            self.0.refused.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Shortcut;

    #[test]
    fn a_shortcut_is_made_from_what_was_pressed_and_named_as_it_is_shown() {
        let made = Shortcut::from_name("a", true, true, false).expect("Ctrl+Alt+A");
        assert_eq!((made.key, made.name()), (0x41, "Ctrl+Alt+A".to_string()));
        assert_eq!(Shortcut::from_name("7", false, true, true).map(|shortcut| shortcut.name()), Some("Alt+Shift+7".to_string()));
        // A function key may stand alone; a letter or digit may not, nor with Shift only.
        assert_eq!(Shortcut::from_name("F9", false, false, false).map(|shortcut| (shortcut.key, shortcut.name())), Some((0x78, "F9".to_string())));
        assert_eq!(Shortcut::from_name("A", false, false, true), None);
        assert_eq!(Shortcut::from_name("F25", true, false, false), None);
        assert_eq!(Shortcut::from_name("Enter", true, false, false), None);
        // Kept and read back.
        let kept = serde_json::to_string(&made).expect("written");
        assert_eq!(serde_json::from_str::<Shortcut>(&kept).expect("read"), made);
    }
}
