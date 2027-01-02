//! What only Windows has: one-instance-only, waiting quietly in the tray,
//! and the list of monitors. (The Linux version will get a file like this
//! one beside it.)

use crate::placement::Monitor;
use crate::tray::{Tray, TrayAction};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, LocalFree, RECT, WAIT_OBJECT_0};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Recovery::{RESTART_NO_PATCH, RESTART_NO_REBOOT, RegisterApplicationRestart};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, GetCurrentProcess, OpenEventW, SetEvent, Sleep, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, GetWindowThreadProcessId, IsIconic, KillTimer, MONITORINFOF_PRIMARY, MSG, MsgWaitForMultipleObjects, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SW_RESTORE, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Held by the one running Breakerbox of this instance name.
pub struct Only {
    mutex: HANDLE,
    /// Raised by a later start, to ask this one to show its window.
    show: HANDLE,
    /// Raised by a later start with `--quit`, to ask this one to stop.
    quit: HANDLE,
}

impl Drop for Only {
    fn drop(&mut self) {
        // SAFETY: the handles are ours and aren't used again.
        unsafe {
            CloseHandle(self.quit);
            CloseHandle(self.show);
            CloseHandle(self.mutex);
        }
    }
}

/// Waits until a program (by its number) has ended, half a minute at
/// most. One that is gone already is not waited for.
pub fn wait_for_end_of(id: Option<u32>) {
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
    let Some(id) = id else { return };
    // SAFETY: the handle is checked, only waited on, and closed once.
    unsafe {
        let program = OpenProcess(PROCESS_SYNCHRONIZE, 0, id);
        if !program.is_null() {
            WaitForSingleObject(program, 30_000);
            CloseHandle(program);
        }
    }
}

/// What a later start asks of the Breakerbox that is already running.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Show,
    Quit,
}

/// `Some` for the first Breakerbox. A later one passes on what it was
/// started for to the first, and gets `None`.
pub fn only_instance(instance: &str, ask: Ask) -> Option<Only> {
    let mutex_name = wide(&breakerbox_core::running_name(instance));
    let show_name = wide(&breakerbox_core::show_signal(instance));
    let quit_name = wide(&breakerbox_core::quit_signal(instance));
    // A Breakerbox running with Windows' permission must still be
    // reachable by a later start without it (and by Setup and the
    // uninstaller): its name and signals are open to the signed-in user,
    // not only to programs with permission.
    let rule = wide("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;IU)");
    // SAFETY: the names and the rule are zero-ended and outlive the
    // calls; the rule Windows builds from the text is freed once the
    // three things are made. If it can't be built, the default is used.
    unsafe {
        let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let built = ConvertStringSecurityDescriptorToSecurityDescriptorW(rule.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) != 0;
        let open_to_user = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descriptor, bInheritHandle: 0 };
        let attributes: *const SECURITY_ATTRIBUTES = if built { &open_to_user } else { std::ptr::null() };
        let free = |descriptor: PSECURITY_DESCRIPTOR| {
            if !descriptor.is_null() {
                LocalFree(descriptor);
            }
        };
        let mutex = CreateMutexW(attributes, 0, mutex_name.as_ptr());
        // "Not allowed" also means one is running: an older one that
        // kept its name to itself.
        if matches!(GetLastError(), ERROR_ALREADY_EXISTS | ERROR_ACCESS_DENIED) {
            free(descriptor);
            let name = match ask {
                Ask::Show => &show_name,
                Ask::Quit => &quit_name,
            };
            // The first one makes its signals a moment after its name:
            // give it that moment if it has only just started.
            for _ in 0..20 {
                let signal = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                if !signal.is_null() {
                    SetEvent(signal);
                    CloseHandle(signal);
                    break;
                }
                Sleep(50);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return None;
        }
        let show = CreateEventW(attributes, 0, 0, show_name.as_ptr());
        let quit = CreateEventW(attributes, 0, 0, quit_name.as_ptr());
        free(descriptor);
        Some(Only { mutex, show, quit })
    }
}

impl Only {
    /// What a later start has asked for since the last call, if anything.
    /// Doesn't wait. Stopping comes before showing.
    pub fn asked(&self) -> Option<Wake> {
        // SAFETY: both handles are ours and live; a wait of zero only looks.
        unsafe {
            let quit = WaitForSingleObject(self.quit, 0) == WAIT_OBJECT_0;
            let show = WaitForSingleObject(self.show, 0) == WAIT_OBJECT_0;
            if quit {
                Some(Wake::Quit)
            } else if show {
                Some(Wake::Open)
            } else {
                None
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wake {
    Open,
    Quit,
}

/// Sits in the tray until the user asks for the window or to quit. Uses no
/// processor time while nothing happens.
pub fn wait(only: &Only, tray: &Tray, woken: &mut dyn FnMut()) -> Wake {
    let signals = [only.quit, only.show];
    loop {
        // SAFETY: two live handles are passed with their count; the call
        // only waits.
        let woke = unsafe { MsgWaitForMultipleObjects(2, signals.as_ptr(), 0, u32::MAX, QS_ALLINPUT) };
        if woke == WAIT_OBJECT_0 {
            return Wake::Quit;
        }
        if woke == WAIT_OBJECT_0 + 1 {
            return Wake::Open;
        }
        // SAFETY: MSG is plain data the calls fill in; this is the
        // standard message pump for the windows this thread owns (the
        // tray icon's).
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        let asked = tray.poll();
        woken();
        match asked {
            Some(TrayAction::Open) => return Wake::Open,
            Some(TrayAction::Quit) => return Wake::Quit,
            None => {}
        }
    }
}

/// The program's first thread, by Windows' number for it.
static MAIN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Said once by the program's first thread: `wake_main` reaches it.
pub fn this_is_main() {
    // SAFETY: only asks for this thread's number.
    MAIN.store(unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }, std::sync::atomic::Ordering::Release);
}

/// Has the first thread look at what it was asked, from any thread.
pub fn wake_main() {
    let main = MAIN.load(std::sync::atomic::Ordering::Acquire);
    if main != 0 {
        // SAFETY: an empty message to a thread of this program.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(main, windows_sys::Win32::UI::WindowsAndMessaging::WM_NULL, 0, 0) };
    }
}

thread_local! {
    /// What the beat calls, on the thread that started it.
    static BEAT: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
}

/// A beat running on this thread. Stops when dropped.
pub struct Beat(usize);

/// Calls `each` on this thread about every `every`, from the thread's own
/// message loop: whether or not any window of it is being drawn. One beat
/// at a time for a thread.
pub fn beat(every: std::time::Duration, each: Box<dyn FnMut()>) -> Beat {
    BEAT.with(|beat| *beat.borrow_mut() = Some(each));
    // SAFETY: a timer of this thread's own with no window; `tick` matches
    // the signature Windows calls and is only ever called on this thread.
    Beat(unsafe { SetTimer(std::ptr::null_mut(), 0, every.as_millis().clamp(10, 60_000) as u32, Some(tick)) })
}

unsafe extern "system" fn tick(_window: HWND, _message: u32, _id: usize, _time: u32) {
    beat_now();
}

/// Calls this thread's beat right away, if it has one: for something that
/// has just happened and shouldn't wait for the next beat.
pub fn beat_now() {
    BEAT.with(|beat| {
        // A beat that lands while the last one is still at work is let go.
        if let Ok(mut beat) = beat.try_borrow_mut()
            && let Some(each) = beat.as_mut()
        {
            each();
        }
    });
}

impl Drop for Beat {
    fn drop(&mut self) {
        // SAFETY: stops the timer this beat started; a timer already gone
        // is only reported.
        unsafe {
            KillTimer(std::ptr::null_mut(), self.0);
        }
        BEAT.with(|beat| {
            if let Ok(mut beat) = beat.try_borrow_mut() {
                *beat = None;
            }
        });
    }
}

/// This process's own top-level window with this title, if it has one.
fn own_window(title: &str) -> Option<HWND> {
    let title = wide(title);
    // SAFETY: looks through the top-level windows with this title; the
    // calls only read.
    unsafe {
        let mut window: HWND = std::ptr::null_mut();
        loop {
            window = FindWindowExW(std::ptr::null_mut(), window, std::ptr::null(), title.as_ptr());
            if window.is_null() {
                return None;
            }
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if process == GetCurrentProcessId() {
                return Some(window);
            }
        }
    }
}

/// Brings this program's own window with this title back up if it is
/// minimized, and to the front.
pub fn bring_up(title: &str) {
    let Some(window) = own_window(title) else { return };
    // SAFETY: a live window of this process; the calls only show and
    // raise it.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
}

/// Asks Windows 11 to round the corners of this program's own window with
/// this title, as it does for windows with its own frame. Older Windows
/// says no, and the corners stay square.
pub fn round_corners(title: &str) {
    let Some(window) = own_window(title) else { return };
    let round: u32 = DWMWCP_ROUND as u32;
    // SAFETY: a live window of this process, and a value of the size
    // given.
    unsafe {
        DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), std::mem::size_of::<u32>() as u32);
    }
}

/// Hands the RAM this program isn't using right now back to Windows: what
/// starting up needed, and what the window left behind (the graphics
/// driver keeps a good deal after a window has closed). Anything still
/// needed comes straight back when it is touched.
///
/// Not while sound is flowing: the parts that carry it would have to be
/// fetched back at that moment, and the sound can break up.
pub fn hand_back_memory() {
    if SOUND_FLOWS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    // SAFETY: asks Windows to trim this process's own memory; nothing is
    // lost.
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

/// A stretch of this program's own memory: where it starts and ends.
type Stretch = (usize, usize);

/// Every stretch of memory of this program's own that is in use.
fn own_memory() -> Vec<Stretch> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let (mut all, mut at) = (Vec::<Stretch>::new(), 0usize);
    loop {
        // SAFETY: only asks what is at an address; the struct is ours and passed with its size.
        let mut about: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(at as *const _, &mut about, std::mem::size_of_val(&about)) } == 0 {
            return all;
        }
        let end = about.BaseAddress as usize + about.RegionSize;
        if about.State == MEM_COMMIT && about.Type == MEM_PRIVATE {
            match all.last_mut() {
                Some(last) if last.1 == about.BaseAddress as usize => last.1 = end,
                _ => all.push((about.BaseAddress as usize, end)),
            }
        }
        if end <= at {
            return all;
        }
        at = end;
    }
}

/// What of `now` isn't in `before`. Both in order.
fn grown(now: &[Stretch], before: &[Stretch]) -> Vec<Stretch> {
    let mut all = Vec::new();
    for (start, end) in now {
        let mut from = *start;
        for (had_from, had_to) in before.iter().filter(|had| had.1 > *start && had.0 < *end) {
            if *had_from > from {
                all.push((from, *had_from));
            }
            from = from.max(*had_to);
        }
        if from < *end {
            all.push((from, *end));
        }
    }
    all
}

/// Memory from before the camera's background effect was set up, while
/// one is; and what such effects have been seen to take.
static EFFECT_MEMORY: std::sync::Mutex<(Option<Vec<Stretch>>, Vec<Stretch>)> = std::sync::Mutex::new((None, Vec::new()));

/// Said right before a background effect is set up.
pub fn effect_starts() {
    let mut kept = EFFECT_MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if kept.0.is_none() {
        kept.0 = Some(own_memory());
    }
}

/// Hands back the RAM a background effect took, once it has been let go
/// of. NVIDIA's libraries keep hold of some 400 MB. Only their share is
/// touched, so this is safe while sound is flowing, as
/// `hand_back_memory` isn't.
pub fn hand_back_effect_memory() {
    use windows_sys::Win32::System::Memory::VirtualUnlock;
    let mut kept = EFFECT_MEMORY.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(before) = kept.0.take() {
        let more = grown(&grown(&own_memory(), &before), &kept.1);
        kept.1.extend(more);
        kept.1.sort_unstable();
    }
    for (from, to) in &kept.1 {
        // Unlocking memory that was never locked is Windows' documented
        // way to say a part isn't needed in RAM now. A little at a time,
        // since a stretch may have holes by now.
        for at in (*from..*to).step_by(1 << 20) {
            // SAFETY: changes no memory; an address no longer in use is only refused.
            unsafe { VirtualUnlock(at as *const _, (1 << 20).min(to - at)) };
        }
    }
}

#[cfg(test)]
mod memory_tests {
    use super::grown;

    #[test]
    fn only_what_is_new_counts() {
        assert_eq!(grown(&[(10, 20), (30, 60), (70, 80)], &[(10, 20), (35, 40), (50, 55)]), [(30, 35), (40, 50), (55, 60), (70, 80)]);
        assert_eq!(grown(&[(10, 20)], &[(5, 25)]), []);
        assert_eq!(grown(&[(10, 20)], &[]), [(10, 20)]);
    }
}

/// Whether the sound part is at work (told by its own thread).
pub static SOUND_FLOWS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Asks Windows not to slow Breakerbox down to save power while its
/// window is shut or behind others: sound, fans and lights go on then.
pub fn never_slowed_down() {
    use windows_sys::Win32::System::Threading::{PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation};
    // One at a time: an older Windows doesn't know the second.
    for what in [PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION] {
        let off = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: what, StateMask: 0 };
        // SAFETY: about this program only; the state is passed with its size.
        unsafe {
            SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, std::ptr::from_ref(&off).cast(), std::mem::size_of_val(&off) as u32);
        }
    }
}

/// Breakerbox goes a step ahead of ordinary programs while the processor
/// is full, and its window (the thread this is called on) two more: it
/// does little, but what it does is fans, sound and a window to click
/// in. Sound has a place of its own far ahead of this
/// (`breakerbox_audio::sound_thread`). Programs it starts don't inherit it.
pub fn ahead_of_others() {
    use windows_sys::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentThread, SetPriorityClass, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    // SAFETY: about this program and this thread only.
    unsafe {
        SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
}

/// Windows' counts of the time the whole processor has been idle, and of all its time.
pub fn processor_time() -> (u64, u64) {
    use windows_sys::Win32::{Foundation::FILETIME, System::Threading::GetSystemTimes};
    let mut times = [FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 }; 3];
    let [idle, kernel, user] = &mut times;
    // SAFETY: Windows fills in the three it is given.
    if unsafe { GetSystemTimes(idle, kernel, user) } == 0 {
        return (0, 0);
    }
    let whole = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    // (The time in Windows' core counts the idle time too.)
    (whole(&times[0]), whole(&times[1]) + whole(&times[2]))
}

/// Asks Windows to start Breakerbox again, quietly in the tray, if it
/// crashes or stops answering. Windows does that for a program that had
/// been running for a minute or more. Restarts after updates and reboots
/// are left to "Start with Windows".
pub fn restart_after_a_crash() {
    let quietly = wide("--tray");
    // SAFETY: a zero-ended string that Windows copies.
    unsafe {
        RegisterApplicationRestart(quietly.as_ptr(), RESTART_NO_PATCH | RESTART_NO_REBOOT);
    }
}

/// Tells Windows this program works in real screen pixels, on every
/// monitor, so nothing is stretched and blurred for it. Called first thing,
/// before any window exists.
pub fn see_real_pixels() {
    // SAFETY: a plain setting for this process. It fails harmlessly if it
    // was already made.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// The monitors as Windows lays them out, in real pixels (after
/// `see_real_pixels`).
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, found: LPARAM) -> i32 {
        // SAFETY: `found` is the pointer to the Vec passed below, alive
        // for the whole enumeration; the info struct is sized as asked.
        unsafe {
            let found = &mut *(found as *mut Vec<Monitor>);
            let mut info: MONITORINFOEXW = std::mem::zeroed();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) != 0 {
                let area = info.monitorInfo.rcMonitor;
                let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
                // 96 dots per inch is Windows' 100%.
                let (mut dpi, mut dpi_down) = (96u32, 96u32);
                if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_down) != 0 {
                    dpi = 96;
                }
                found.push(Monitor {
                    name: String::from_utf16_lossy(&info.szDevice[..end]),
                    x: area.left,
                    y: area.top,
                    w: (area.right - area.left).max(0) as u32,
                    h: (area.bottom - area.top).max(0) as u32,
                    primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                    scale: dpi as f32 / 96.0,
                });
            }
        }
        1
    }
    let mut found: Vec<Monitor> = Vec::new();
    // SAFETY: the callback only runs during this call, with the pointer to
    // `found`, which lives until after it.
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut found as *mut Vec<Monitor> as LPARAM);
    }
    found
}

/// The hidden window's name, so a test can find it.
pub const ENDING_WINDOW: &str = "BreakerboxWindowsIsEnding";

/// Listens for Windows shutting down, restarting or signing the user
/// out. Windows tells a program so through its windows and then ends it
/// where it stands, so a window that is never shown waits for the word,
/// asks this Breakerbox to quit the ordinary way (the mouse, the sound
/// devices and the fans are handed back), and has Windows wait for it:
/// Windows gives a program five seconds.
pub fn quit_when_windows_ends(instance: &str) {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, WM_ENDSESSION, WM_QUERYENDSESSION, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP};
    static QUIT: std::sync::OnceLock<Vec<u16>> = std::sync::OnceLock::new();
    unsafe extern "system" fn heard(window: HWND, message: u32, how: WPARAM, more: LPARAM) -> LRESULT {
        match message {
            // Nothing here stands in the way of a shutdown.
            WM_QUERYENDSESSION => 1,
            // (Called off again where `how` is zero: another program said no.)
            WM_ENDSESSION if how != 0 => {
                if let Some(name) = QUIT.get() {
                    // SAFETY: a zero-ended name; the handle is closed by the program's end, which is what is asked for.
                    unsafe {
                        let quit = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                        if !quit.is_null() {
                            SetEvent(quit);
                        }
                    }
                    // The program ends by itself during this; Windows waits meanwhile.
                    std::thread::sleep(std::time::Duration::from_millis(4500));
                }
                0
            }
            // SAFETY: passed on as it came.
            _ => unsafe { DefWindowProcW(window, message, how, more) },
        }
    }
    let _ = QUIT.set(wide(&breakerbox_core::quit_signal(instance)));
    let _ = std::thread::Builder::new().name("windows ending".into()).spawn(|| {
        let name = wide(ENDING_WINDOW);
        // SAFETY: the class and its name live through the calls; the window is
        // this thread's own, and this is the standard loop for it.
        unsafe {
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(heard);
            class.lpszClassName = name.as_ptr();
            RegisterClassW(&class);
            let window = CreateWindowExW(WS_EX_TOOLWINDOW, name.as_ptr(), name.as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            if window.is_null() {
                return;
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        }
    });
}

/// Opens a web page in the user's own browser. Only ever from a button
/// the user pressed.
pub fn open_link(link: &str) {
    #[cfg(debug_assertions)]
    if std::env::var_os("BREAKERBOX_FILM").is_some() {
        return;
    }
    // Only a plain web address is handed to Windows.
    if link.starts_with("https://") && !link.contains(['"', ' ', '&', '|']) {
        let _ = std::process::Command::new("explorer.exe").arg(link).spawn();
    }
}

/// The programs that have a window of their own on the screen right
/// now (one that shows and has a title), by their numbers in Windows:
/// what a person would call "open". A read of Windows' list of
/// windows; nothing is asked of any program.
pub fn programs_with_windows() -> Vec<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};
    unsafe extern "system" fn each(window: windows_sys::Win32::Foundation::HWND, found: isize) -> i32 {
        // SAFETY: `found` is the list handed to EnumWindows below, which outlives the call.
        unsafe {
            if IsWindowVisible(window) != 0 && GetWindowTextLengthW(window) > 0 {
                let mut number = 0u32;
                GetWindowThreadProcessId(window, &mut number);
                let found = &mut *(found as *mut Vec<u32>);
                if number != 0 && !found.contains(&number) {
                    found.push(number);
                }
            }
        }
        1
    }
    let mut found: Vec<u32> = Vec::new();
    // SAFETY: Windows calls `each` for every window before this returns, with the list's address.
    unsafe {
        EnumWindows(Some(each), std::ptr::from_mut(&mut found) as isize);
    }
    found
}

/// Windows' own settings for any mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pointer {
    /// 1 to 20; 10 is Windows' middle.
    pub speed: u32,
    /// "Enhance pointer precision": the pointer goes further the faster the mouse moves.
    pub precision: bool,
    pub swapped: bool,
    /// Lines a notch of the wheel scrolls.
    pub lines: u32,
}

pub fn pointer() -> Pointer {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_GETWHEELSCROLLLINES, SystemParametersInfoW};
    let (mut speed, mut lines, mut mouse) = (10u32, 3u32, [0i32; 3]);
    // SAFETY: each call fills a local of the kind it asks for.
    unsafe {
        SystemParametersInfoW(SPI_GETMOUSESPEED, 0, (&raw mut speed).cast(), 0);
        SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0);
        SystemParametersInfoW(SPI_GETMOUSE, 0, mouse.as_mut_ptr().cast(), 0);
        Pointer { speed, precision: mouse[2] != 0, swapped: GetSystemMetrics(SM_SWAPBUTTON) != 0, lines }
    }
}

/// Changes what differs from `was`, as Windows' own settings page would.
pub fn set_pointer(was: Pointer, now: Pointer) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_SETMOUSE, SPI_SETMOUSEBUTTONSWAP, SPI_SETMOUSESPEED, SPI_SETWHEELSCROLLLINES, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW};
    let kept = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
    // SAFETY: plain calls with values; the one array outlives its call.
    unsafe {
        if was.speed != now.speed {
            SystemParametersInfoW(SPI_SETMOUSESPEED, 0, now.speed.clamp(1, 20) as usize as *mut _, kept);
        }
        if was.precision != now.precision {
            // Windows' own two sets of numbers for on and off.
            let mut mouse: [i32; 3] = if now.precision { [6, 10, 1] } else { [0, 0, 0] };
            SystemParametersInfoW(SPI_SETMOUSE, 0, mouse.as_mut_ptr().cast(), kept);
        }
        if was.swapped != now.swapped {
            SystemParametersInfoW(SPI_SETMOUSEBUTTONSWAP, now.swapped.into(), std::ptr::null_mut(), kept);
        }
        if was.lines != now.lines {
            SystemParametersInfoW(SPI_SETWHEELSCROLLLINES, now.lines, std::ptr::null_mut(), kept);
        }
    }
}

/// Windows' own "open a file" box. `kind` is what the files are called
/// ("Color looks") and `ending` their ending ("cube"). `None` when the
/// user closes it without choosing.
pub fn pick_file(kind: &str, ending: &str) -> Option<std::path::PathBuf> {
    // A film has nobody to choose: the file is named beforehand.
    #[cfg(debug_assertions)]
    if let Some(file) = std::env::var_os("BREAKERBOX_FILM_FILE") {
        return Some(file.into());
    }
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    // "Color looks (*.cube)" 0 "*.cube" 0 0
    let filter: Vec<u16> = format!("{kind} (*.{ending})\0*.{ending}\0\0").encode_utf16().collect();
    let mut file = vec![0u16; 1024];
    // SAFETY: the struct is zeroed, sized, and points at a filter and a
    // buffer that outlive the call; Windows writes a zero-ended path
    // into the buffer, never past the length given.
    let chosen = unsafe {
        let mut ask: OPENFILENAMEW = std::mem::zeroed();
        ask.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ask.lpstrFilter = filter.as_ptr();
        ask.lpstrFile = file.as_mut_ptr();
        ask.nMaxFile = file.len() as u32;
        ask.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        GetOpenFileNameW(&mut ask) != 0
    };
    let length = file.iter().position(|unit| *unit == 0).unwrap_or(0);
    (chosen && length > 0).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&file[..length])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_is_turned_away_and_asks_the_first_to_show_its_window() {
        let first = only_instance("unit-show", Ask::Show).expect("the first start runs");
        assert_eq!(first.asked(), None, "nothing asked yet");
        assert!(only_instance("unit-show", Ask::Show).is_none(), "a second start must not run");
        assert_eq!(first.asked(), Some(Wake::Open));
        assert_eq!(first.asked(), None, "asked once, told once");
    }

    #[test]
    fn a_start_with_quit_asks_the_first_to_stop() {
        let first = only_instance("unit-quit", Ask::Quit).expect("nothing was running, so this one is first");
        assert!(only_instance("unit-quit", Ask::Quit).is_none());
        assert_eq!(first.asked(), Some(Wake::Quit));
        assert_eq!(first.asked(), None);
    }

    #[test]
    fn stopping_comes_before_showing_when_both_were_asked() {
        let first = only_instance("unit-both", Ask::Show).unwrap();
        assert!(only_instance("unit-both", Ask::Show).is_none());
        assert!(only_instance("unit-both", Ask::Quit).is_none());
        assert_eq!(first.asked(), Some(Wake::Quit));
    }

    #[test]
    fn the_name_is_free_again_once_the_first_has_gone() {
        drop(only_instance("unit-again", Ask::Show).unwrap());
        assert!(only_instance("unit-again", Ask::Show).is_some());
    }

    /// Needs this PC's real monitors: lists them.
    #[test]
    #[ignore]
    fn monitors_on_this_pc() {
        see_real_pixels();
        let found = monitors();
        for monitor in &found {
            println!("MONITOR {monitor:?}");
        }
        assert!(!found.is_empty(), "no monitor found");
        assert_eq!(found.iter().filter(|m| m.primary).count(), 1, "one monitor is the main one");
        assert!(found.iter().all(|m| m.w > 0 && m.h > 0 && (1.0..=5.0).contains(&m.scale)));
    }

    /// What Windows has been asked to start this process with after a
    /// crash, if anything.
    fn restart_command() -> Option<String> {
        use windows_sys::Win32::System::Recovery::GetApplicationRestartSettings;
        let mut text = [0u16; 512];
        let mut length = text.len() as u32;
        // SAFETY: a buffer with its length, for this process.
        let found = unsafe { GetApplicationRestartSettings(GetCurrentProcess(), text.as_mut_ptr(), &mut length, std::ptr::null_mut()) };
        (found == 0).then(|| {
            let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..end])
        })
    }

    #[test]
    fn windows_is_asked_to_bring_breakerbox_back_in_the_tray_after_a_crash() {
        assert_eq!(restart_command(), None, "nothing asked for yet");
        restart_after_a_crash();
        assert_eq!(restart_command().as_deref(), Some("--tray"));
        // SAFETY: takes back what this test just asked for.
        unsafe {
            windows_sys::Win32::System::Recovery::UnregisterApplicationRestart();
        }
    }

    #[test]
    fn the_programs_threads_are_counted_by_their_names() {
        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let busy = std::thread::Builder::new()
            .name("busy for a test".into())
            .spawn(move || {
                let began = std::time::Instant::now();
                let mut sum = 0u64;
                while began.elapsed() < std::time::Duration::from_millis(1300) {
                    sum = std::hint::black_box(sum.wrapping_add(1));
                }
                let _ = stopped.recv();
            })
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let all = own_threads();
        drop(stop);
        busy.join().unwrap();
        assert!(all.iter().any(|(name, seconds)| name == "busy for a test" && *seconds >= 1), "{all:?}");
        assert!(all.windows(2).all(|pair| pair[0].1 >= pair[1].1), "the busiest first: {all:?}");
    }

    #[test]
    fn instances_with_other_names_dont_meet() {
        let first = only_instance("unit-one", Ask::Show).unwrap();
        let other = only_instance("unit-two", Ask::Quit);
        assert!(other.is_some(), "another name runs beside the first");
        assert_eq!(first.asked(), None);
    }
}

/// How much of the PC this program is using: its memory in megabytes, and
/// the processor time it has had since it started, in seconds.
pub fn own_use() -> Option<(u64, u64)> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetProcessTimes;
    // SAFETY: Windows fills in plain structures of the sizes it is told, about this very process.
    unsafe {
        let mut memory: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        memory.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(GetCurrentProcess(), &mut memory, memory.cb) == 0 {
            return None;
        }
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [made, ended, kernel, user] = &mut times;
        if GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) == 0 {
            return None;
        }
        let ticks = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        Some((memory.WorkingSetSize as u64 / 1_048_576, (ticks(&times[2]) + ticks(&times[3])) / 10_000_000))
    }
}

/// The processor time the calling thread has had so far, in seconds.
pub fn own_thread_time() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    // SAFETY: four times of Windows' own kind are filled in for this thread; nothing is kept.
    unsafe {
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [made, ended, kernel, user] = &mut times;
        if GetThreadTimes(GetCurrentThread(), made, ended, kernel, user) == 0 {
            return 0.0;
        }
        let seconds = |time: &FILETIME| ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 10_000_000.0;
        seconds(&times[2]) + seconds(&times[3])
    }
}

/// The processor time each of this program's threads has had so far, in
/// seconds, by the thread's name, the most first. Threads of one name are
/// counted together, and ones without a name as "other". Only threads
/// still running are seen. For the log: it says where the work goes.
pub fn own_threads() -> Vec<(String, u64)> {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE, LocalFree};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next};
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetThreadDescription, GetThreadTimes, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    let mut by_name: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    // SAFETY: Windows' own list of threads, read entry by entry into a
    // struct of the size it is told; every handle opened is closed, and
    // the name Windows lends is copied and given back.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Vec::new();
        }
        let own = GetCurrentProcessId();
        let mut entry: THREADENTRY32 = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut more = Thread32First(snapshot, &mut entry) != 0;
        while more {
            if entry.th32OwnerProcessID == own {
                let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, entry.th32ThreadID);
                if !thread.is_null() {
                    let mut times: [FILETIME; 4] = std::mem::zeroed();
                    let [made, ended, kernel, user] = &mut times;
                    if GetThreadTimes(thread, made, ended, kernel, user) != 0 {
                        let ticks = |time: &FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
                        let mut named: windows_sys::core::PWSTR = std::ptr::null_mut();
                        let mut name = String::new();
                        if GetThreadDescription(thread, &mut named) >= 0 && !named.is_null() {
                            let long = (0..256).take_while(|at| *named.add(*at) != 0).count();
                            name = String::from_utf16_lossy(std::slice::from_raw_parts(named, long));
                            LocalFree(named.cast());
                        }
                        if name.is_empty() {
                            name = "other".to_string();
                        }
                        *by_name.entry(name).or_default() += ticks(&times[2]) + ticks(&times[3]);
                    }
                    CloseHandle(thread);
                }
            }
            more = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    let mut all: Vec<(String, u64)> = by_name.into_iter().map(|(name, ticks)| (name, ticks / 10_000_000)).collect();
    all.sort_by_key(|(_, seconds)| std::cmp::Reverse(*seconds));
    all
}

/// How much memory the PC has, in whole gigabytes.
pub fn memory_fitted() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: Windows fills in a plain structure of the size it is told.
    unsafe {
        let mut memory: MEMORYSTATUSEX = std::mem::zeroed();
        memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut memory) != 0).then(|| memory.ullTotalPhys.div_ceil(1 << 30))
    }
}

/// Opens a text file of Breakerbox's own in Notepad.
pub fn open_text(file: &std::path::Path) {
    let _ = std::process::Command::new("notepad.exe").arg(file).spawn();
}
