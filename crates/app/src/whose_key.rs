//! An experiment, kept as a test to run on a real PC: in which order
//! Windows hands a key press to a low-level keyboard hook and to raw
//! input, and whether a press the hook swallows still reaches raw input.
//!
//! Why it matters: a keypad such as Razer's Tartarus sends ordinary keys.
//! Only raw input says which device a key came from, and only a hook can
//! hold a key back. Giving one device's keys other jobs without a driver
//! in Windows' core needs both to work together, and what is written
//! about their order disagrees. So this asks the PC itself.
//!
//! The keys pressed here are ones no keyboard has (Windows' number E8),
//! marked as ours, and no real key is ever held back.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput};
use windows_sys::Win32::UI::Input::{GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD, RegisterRawInputDevices};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DestroyWindow, DispatchMessageW, HC_ACTION, HWND_MESSAGE, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, MsgWaitForMultipleObjects, PM_NOREMOVE, PM_REMOVE, PeekMessageW, QS_ALLINPUT, SetWindowsHookExW, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WM_INPUT,
};

const MARK: usize = 0x00BB_0C4B;
const NO_KEY: u16 = 0xE8;

static HOLD_BACK: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
/// For our own presses, let through and held back: seen by the hook, raw input already waiting then, raw input arrived.
static OURS: [[AtomicU32; 3]; 2] = [[AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)], [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)]];
/// For real keys, should any be pressed meanwhile: seen by the hook, raw input already waiting then, raw input arrived (with a device named).
static REAL: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];

/// The raw input message waiting at the front, if there is one: whether it is ours.
unsafe fn waiting() -> Option<bool> {
    // SAFETY: plain data of the sizes Windows is told; the message is looked at, not taken.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        if PeekMessageW(&mut message, std::ptr::null_mut(), WM_INPUT, WM_INPUT, PM_NOREMOVE) == 0 {
            return None;
        }
        read(message.lParam).map(|(ours, _)| ours)
    }
}

/// A raw input message: whether it is ours, and whether a device is named.
unsafe fn read(lparam: LPARAM) -> Option<(bool, bool)> {
    // SAFETY: plain data of the sizes Windows is told.
    unsafe {
        let mut input: RAWINPUT = std::mem::zeroed();
        let mut room = std::mem::size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(lparam as HRAWINPUT, RID_INPUT, (&raw mut input).cast(), &mut room, std::mem::size_of::<RAWINPUTHEADER>() as u32);
        (got != u32::MAX && input.header.dwType == RIM_TYPEKEYBOARD).then(|| (input.data.keyboard.ExtraInformation as usize == MARK, !input.header.hDevice.is_null()))
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: Windows hands a key's details for this call; nothing is kept.
    unsafe {
        if code == HC_ACTION as i32 {
            let key = &*(lparam as *const KBDLLHOOKSTRUCT);
            let there = waiting();
            if key.dwExtraInfo == MARK {
                let held = HOLD_BACK.load(Relaxed);
                OURS[usize::from(held)][0].fetch_add(1, Relaxed);
                if there == Some(true) {
                    OURS[usize::from(held)][1].fetch_add(1, Relaxed);
                }
                if held {
                    return 1;
                }
            } else if key.flags & LLKHF_INJECTED == 0 {
                REAL[0].fetch_add(1, Relaxed);
                if there == Some(false) {
                    REAL[1].fetch_add(1, Relaxed);
                }
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
    }
}

fn listen() {
    let class: Vec<u16> = "Static\0".encode_utf16().collect();
    // SAFETY: a window that only takes messages and a hook, both made, used and taken away on this thread.
    unsafe {
        let window = CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        let wanted = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: window };
        let size = std::mem::size_of::<RAWINPUTDEVICE>() as u32;
        assert!(!window.is_null() && RegisterRawInputDevices(&wanted, 1, size) != 0);
        let hooked = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()), 0);
        assert!(!hooked.is_null(), "Windows gave no hook");
        let mut message: MSG = std::mem::zeroed();
        while !STOP.load(Relaxed) {
            MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 20, QS_ALLINPUT);
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                if message.message == WM_INPUT {
                    match read(message.lParam) {
                        Some((true, _)) => drop(OURS[usize::from(HOLD_BACK.load(Relaxed))][2].fetch_add(1, Relaxed)),
                        Some((false, true)) => drop(REAL[2].fetch_add(1, Relaxed)),
                        _ => {}
                    }
                }
                DispatchMessageW(&message);
            }
        }
        UnhookWindowsHookEx(hooked);
        RegisterRawInputDevices(&RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_REMOVE, hwndTarget: std::ptr::null_mut() }, 1, size);
        DestroyWindow(window);
    }
}

fn press() {
    for flags in [0, KEYEVENTF_KEYUP] {
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: NO_KEY, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: MARK } } };
        // SAFETY: one whole input, with its own size, as Windows asks.
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

#[test]
#[ignore = "presses a key no keyboard has, on a real PC"]
fn whose_key_on_this_pc() {
    let listener = std::thread::spawn(listen);
    std::thread::sleep(std::time::Duration::from_millis(400));
    for held in [false, true] {
        HOLD_BACK.store(held, Relaxed);
        for _ in 0..3 {
            press();
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    STOP.store(true, Relaxed);
    listener.join().unwrap();
    let count = |three: &[AtomicU32; 3]| [three[0].load(Relaxed), three[1].load(Relaxed), three[2].load(Relaxed)];
    println!("WHOSE let through: hook, raw waiting in the hook, raw arrived = {:?}", count(&OURS[0]));
    println!("WHOSE held back:   hook, raw waiting in the hook, raw arrived = {:?}", count(&OURS[1]));
    println!("WHOSE real keys meanwhile: hook, raw waiting in the hook, raw arrived = {:?}", count(&REAL));
    assert_eq!((OURS[0][0].load(Relaxed), OURS[1][0].load(Relaxed)), (6, 6), "the hook saw every press of ours");
}
