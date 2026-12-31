//! The keys as they are pressed, for lighting that goes by them.
//!
//! Windows is asked to say when a key goes down, its own documented way
//! for a program in the background ("raw input"). No program's keys are
//! held up or changed, and nothing is read from any program. All that is
//! taken from a press is where the key sits on a keyboard, so the lights
//! there can come on; that is forgotten a second or two later, and never
//! written anywhere. Nothing runs unless a light goes by the keys.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

/// How long after the last use the listening stops, in thousandths of a second.
const UNTIL: u64 = 4000;

static RUNNING: AtomicBool = AtomicBool::new(false);
static HEEDED: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static SINCE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Said by whoever shows a light that goes by the keys, again and again
/// while they do: the listening begins with the first and ends a few
/// seconds after the last.
pub fn heed() {
    HEEDED.store(now(), Ordering::Relaxed);
    if cfg!(test) || RUNNING.swap(true, Ordering::Relaxed) {
        return;
    }
    let begun = std::thread::Builder::new().name("keys for lights".into()).spawn(|| {
        #[cfg(windows)]
        listen();
        RUNNING.store(false, Ordering::Relaxed);
    });
    if begun.is_err() {
        RUNNING.store(false, Ordering::Relaxed);
    }
}

/// Which keys are down, so a key held isn't taken for many presses.
struct Down([bool; 512]);

impl Down {
    /// Takes in what Windows says of one key. Gives the key's place when this is it going down.
    fn heard(&mut self, scan: u16, added: bool, released: bool) -> Option<(f32, f32)> {
        // 0 and 0xFF are Windows' own words for "none" and "too many at once".
        if scan == 0 || scan >= 0xFF {
            return None;
        }
        let at = usize::from(scan) | (usize::from(added) << 8);
        let was = std::mem::replace(&mut self.0[at], !released);
        if released || was { None } else { breakerbox_cooling::live::key_place(scan, added) }
    }
}

#[cfg(windows)]
fn listen() {
    use windows_sys::Win32::UI::Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, RI_KEY_BREAK, RI_KEY_E0, WM_INPUT};
    let class: Vec<u16> = "Static\0".encode_utf16().collect();
    let mut down = Down([false; 512]);
    // SAFETY: a window that only takes messages, made, used and taken
    // away on this thread; every structure is plain data of the size
    // Windows is told, and lives through the call it is passed to.
    unsafe {
        let window = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        if window.is_null() {
            crate::log::say("lights", "key presses can't be listened for: no window for the messages");
            return;
        }
        // Keyboards (page 1, usage 6), also while another program has the keyboard.
        let wanted = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
        let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
        if RegisterRawInputDevices(&wanted, 1, size) == 0 {
            crate::log::say("lights", "key presses can't be listened for: Windows refused");
            DestroyWindow(window);
            return;
        }
        let mut message: MSG = std::mem::zeroed();
        while now().saturating_sub(HEEDED.load(Ordering::Relaxed)) < UNTIL {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 1000, QS_ALLINPUT);
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_INPUT {
                    let mut input: RAWINPUT = std::mem::zeroed();
                    let mut room = std::mem::size_of::<RAWINPUT>() as u32;
                    let got = GetRawInputData(message.lParam as HRAWINPUT, RID_INPUT, (&raw mut input).cast(), &mut room, std::mem::size_of::<RAWINPUTHEADER>() as u32);
                    if got != u32::MAX && input.header.dwType == RIM_TYPEKEYBOARD {
                        let key = input.data.keyboard;
                        let flags = u32::from(key.Flags);
                        if let Some((across, rows)) = down.heard(key.MakeCode, flags & RI_KEY_E0 != 0, flags & RI_KEY_BREAK != 0) {
                            breakerbox_cooling::live::pressed(across, rows);
                        }
                    }
                }
                // Windows tidies up after each message itself.
                DispatchMessageW(&message);
            }
        }
        let unwanted = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: std::ptr::null_mut() };
        RegisterRawInputDevices(&unwanted, 1, size);
        DestroyWindow(window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_counts_once_when_it_goes_down_and_again_only_after_it_came_up() {
        let mut down = Down([false; 512]);
        let a = down.heard(0x1E, false, false);
        assert!(a.is_some());
        assert_eq!(down.heard(0x1E, false, false), None, "held: Windows repeats it");
        assert_eq!(down.heard(0x1E, false, true), None);
        assert_eq!(down.heard(0x1E, false, false), a);
        // The right-hand Ctrl is another key than the left-hand one.
        assert!(down.heard(0x1D, false, false).is_some() && down.heard(0x1D, true, false).is_some());
        assert_eq!((down.heard(0, false, false), down.heard(0xFF, false, false)), (None, None));
    }
}
