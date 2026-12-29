//! The life of the program on this PC: it starts in the tray, shows its
//! window when started again, goes back to the tray when the window is
//! closed, opens a second time, and stops when asked. It prints the memory
//! and processor time it uses on the way.
//!
//! For the helper: `ignored life_on_this_pc`. With
//! `BREAKERBOX_EXE=<Breakerbox.exe>` it tries that file (the release
//! build, say) instead of the one cargo just built.

use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{FILETIME, HANDLE, HWND, LPARAM};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Recovery::GetApplicationRestartSettings;
use windows_sys::Win32::System::Threading::GetProcessTimes;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE,
};

/// A name of its own, so this never meets a Breakerbox that is really
/// running (or the picture-taking test).
const INSTANCE: &str = "test-life";

fn exe() -> PathBuf {
    std::env::var_os("BREAKERBOX_EXE")
        .filter(|file| !file.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_Breakerbox-Hub")))
}

/// The settings folder for this test: never the real one.
fn settings() -> PathBuf {
    std::env::var_os("BREAKERBOX_SETTINGS_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("breakerbox-test-settings"))
}

fn start(arguments: &[&str]) -> Child {
    Command::new(exe())
        .args(arguments)
        .env("BREAKERBOX_INSTANCE", INSTANCE)
        .env("BREAKERBOX_SETTINGS_DIR", settings())
        .env_remove("BREAKERBOX_SHOTS")
        .spawn()
        .expect("Breakerbox should start")
}

/// Stops the program this test started if the test ends early, so nothing
/// is left running.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Waits for a program that should end by itself; stops it and fails if it
/// doesn't.
fn finish_within(what: &str, mut program: Child, limit: Duration) -> ExitStatus {
    let started = Instant::now();
    loop {
        if let Some(status) = program.try_wait().unwrap() {
            return status;
        }
        if started.elapsed() > limit {
            let _ = program.kill();
            let _ = program.wait();
            panic!("{what} didn't end within {limit:?}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "{what} didn't happen within {limit:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The program's windows named "Breakerbox" that are showing.
fn windows_of(pid: u32) -> Vec<HWND> {
    struct Find {
        pid: u32,
        found: Vec<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, find: LPARAM) -> i32 {
        // SAFETY: `find` is the pointer passed to EnumWindows below, alive
        // for the whole call; the title buffer is sized as stated.
        unsafe {
            let find = &mut *(find as *mut Find);
            let mut owner = 0u32;
            GetWindowThreadProcessId(window, &mut owner);
            let mut title = [0u16; 64];
            let length = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32).max(0) as usize;
            if owner == find.pid && IsWindowVisible(window) != 0 && String::from_utf16_lossy(&title[..length]) == "Breakerbox Hub" {
                find.found.push(window);
            }
        }
        1
    }
    let mut find = Find { pid, found: Vec::new() };
    // SAFETY: the callback only runs during this call.
    unsafe {
        EnumWindows(Some(each), &mut find as *mut Find as LPARAM);
    }
    find.found
}

fn handle(program: &Child) -> HANDLE {
    program.as_raw_handle() as HANDLE
}

/// Memory in use, in MB: what is in RAM right now, and what the program has
/// asked for altogether.
fn memory(program: &Child) -> (f64, f64) {
    // SAFETY: the struct is plain data sized as stated; the handle is the
    // running child's.
    let counters = unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let read = K32GetProcessMemoryInfo(
            handle(program),
            &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        );
        assert!(read != 0, "the program's memory couldn't be read");
        counters
    };
    const MB: f64 = 1024.0 * 1024.0;
    (counters.WorkingSetSize as f64 / MB, counters.PrivateUsage as f64 / MB)
}

/// Processor time used so far, in milliseconds.
fn processor_ms(program: &Child) -> f64 {
    let hundred_ns = |time: FILETIME| ((time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64) as f64;
    // SAFETY: four plain structs the call fills in.
    unsafe {
        let mut times: [FILETIME; 4] = std::mem::zeroed();
        let [created, ended, kernel, user] = &mut times;
        assert!(GetProcessTimes(handle(program), created, ended, kernel, user) != 0, "the program's times couldn't be read");
        (hundred_ns(times[2]) + hundred_ns(times[3])) / 10_000.0
    }
}

/// The design's limits on RAM in use: sitting in the tray, and with the
/// window open.
const TRAY_LIMIT_MB: f64 = 30.0;
const WINDOW_LIMIT_MB: f64 = 150.0;

/// Prints the memory in use and holds it to a limit.
/// Whether the program has asked Windows to start it again after a crash.
fn asks_to_be_restarted(program: &Child) -> bool {
    let mut length = 0u32;
    // SAFETY: only asks whether a setting exists; no buffer is filled.
    let found = unsafe { GetApplicationRestartSettings(handle(program), std::ptr::null_mut(), &mut length, std::ptr::null_mut()) };
    // "Not found" when nothing was asked for; anything else means there
    // is a command (here, one too long for an empty buffer).
    found != 0x8007_0490_u32 as i32
}

fn report(when: &str, program: &Child, limit_mb: f64) {
    let (in_ram, asked_for) = memory(program);
    println!("MEMORY {when}: {in_ram:.0} MB in RAM, {asked_for:.0} MB its own");
    assert!(in_ram <= limit_mb, "{when}: {in_ram:.0} MB in RAM is over the limit of {limit_mb:.0} MB");
}

#[test]
#[ignore]
fn life_on_this_pc() {
    println!("TRYING {}", exe().display());

    // Asked to stop when nothing is running: it ends at once and starts
    // nothing.
    let status = finish_within("--quit with nothing running", start(&["--quit"]), Duration::from_secs(10));
    assert!(status.success(), "--quit with nothing running ended with {status}");

    let place = settings().join("window.json");
    let _ = std::fs::remove_file(&place);
    let mut program = Running(start(&["--tray"]));
    let pid = program.0.id();

    // In the tray: running, with no window.
    std::thread::sleep(Duration::from_secs(4));
    assert!(program.0.try_wait().unwrap().is_none(), "Breakerbox stopped by itself");
    assert!(windows_of(pid).is_empty(), "started with --tray, yet a window is showing");
    report("in the tray, window never opened", &program.0, TRAY_LIMIT_MB);
    // Windows would start a crashed Breakerbox again as the everyday one,
    // with the real settings: a test run must never ask for that.
    assert!(!asks_to_be_restarted(&program.0), "a test run asked Windows to restart it after a crash");
    let before = processor_ms(&program.0);
    std::thread::sleep(Duration::from_secs(10));
    println!("PROCESSOR in the tray for 10 s: {:.0} ms", processor_ms(&program.0) - before);

    // Opened and closed four times over. Each time: a later start ends at
    // once and the first one shows its window; closing the window leaves
    // Breakerbox running in the tray with its RAM handed back.
    let mut kept_after_close = Vec::new();
    for round in 1..=4 {
        let status = finish_within("a later start", start(&[]), Duration::from_secs(10));
        assert!(status.success(), "a later start ended with {status}");
        wait_until("the window showing after a later start", Duration::from_secs(20), || !windows_of(pid).is_empty());
        std::thread::sleep(Duration::from_secs(3));
        report(&format!("window open (time {round})"), &program.0, WINDOW_LIMIT_MB);
        if round == 1 {
            let before = processor_ms(&program.0);
            std::thread::sleep(Duration::from_secs(10));
            println!("PROCESSOR with the window open for 10 s: {:.0} ms", processor_ms(&program.0) - before);
        }

        for window in windows_of(pid) {
            // SAFETY: posts the ordinary "close" message to our own
            // program's window.
            unsafe {
                PostMessageW(window, WM_CLOSE, 0, 0);
            }
        }
        wait_until("the window closing", Duration::from_secs(10), || windows_of(pid).is_empty());
        std::thread::sleep(Duration::from_secs(3));
        assert!(program.0.try_wait().unwrap().is_none(), "closing the window stopped Breakerbox");
        report(&format!("back in the tray (time {round})"), &program.0, TRAY_LIMIT_MB);
        kept_after_close.push(memory(&program.0).1);
    }

    // Opening the window again and again mustn't pile memory up.
    let (first, last) = (kept_after_close[0], kept_after_close[3]);
    assert!(last <= first + 15.0, "memory kept after closing the window grew from {first:.0} MB to {last:.0} MB over four openings");

    // Where the window was is remembered: the size of its inside (the
    // first size, 1180 x 720, at its monitor's scale), not of its frame,
    // or it would come back a little bigger every time.
    let text = std::fs::read_to_string(&place).expect("the window's place should be written down when it closes");
    let saved: serde_json::Value = serde_json::from_str(&text).expect("window.json should be readable");
    let (w, h) = (saved["w"].as_u64().unwrap_or(0), saved["h"].as_u64().unwrap_or(0));
    println!("PLACE {}", text.split_whitespace().collect::<Vec<_>>().join(" "));
    assert!(w > 0 && w * 720 == h * 1180, "the remembered size {w} x {h} isn't the inside of the window");

    // Asked to stop while the window is open: it stops, window and all.
    let status = finish_within("a later start", start(&[]), Duration::from_secs(10));
    assert!(status.success(), "a later start ended with {status}");
    wait_until("the window showing once more", Duration::from_secs(20), || !windows_of(pid).is_empty());

    // Asked to stop (what the uninstaller does): it stops, window and all.
    let status = finish_within("--quit", start(&["--quit"]), Duration::from_secs(10));
    assert!(status.success(), "--quit ended with {status}");
    wait_until("Breakerbox stopping when asked to", Duration::from_secs(10), || program.0.try_wait().unwrap().is_some());
    let status = program.0.try_wait().unwrap().unwrap();
    assert!(status.success(), "Breakerbox ended with {status}");
}

/// Windows shutting down, as far as the program can tell: its hidden
/// window is told so, and the program ends by itself, in good time and
/// in good order. Nothing is shown. (Only this test's own program is
/// told; Windows isn't shut down.)
#[test]
#[ignore]
fn windows_ending_on_this_pc() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, SendNotifyMessageW, WM_ENDSESSION, WM_QUERYENDSESSION};
    let program = Running(start(&["--tray"]));
    let name: Vec<u16> = "BreakerboxWindowsIsEnding\0".encode_utf16().collect();
    // The one that belongs to this test's program: the user's own may be running too.
    let hidden = || {
        let mut at: HWND = std::ptr::null_mut();
        loop {
            // SAFETY: a zero-ended name; the owner's number is written to `pid`.
            at = unsafe { FindWindowExW(std::ptr::null_mut(), at, name.as_ptr(), std::ptr::null()) };
            if at.is_null() {
                return None;
            }
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(at, &mut pid) };
            if pid == program.0.id() {
                return Some(at);
            }
        }
    };
    wait_until("the hidden window is there", Duration::from_secs(15), || hidden().is_some());
    std::thread::sleep(Duration::from_secs(2));
    let window = hidden().unwrap();
    let mut program = program;
    // Called off: nothing happens.
    unsafe {
        SendNotifyMessageW(window, WM_QUERYENDSESSION, 0, 0);
        SendNotifyMessageW(window, WM_ENDSESSION, 0, 0);
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(program.0.try_wait().unwrap().is_none(), "it stopped though the shutdown was called off");
    let began = Instant::now();
    unsafe { SendNotifyMessageW(window, WM_ENDSESSION, 1, 0) };
    let status = loop {
        if let Some(status) = program.0.try_wait().unwrap() {
            break status;
        }
        assert!(began.elapsed() < Duration::from_secs(5), "still running when Windows would have ended it");
        std::thread::sleep(Duration::from_millis(20));
    };
    println!("ENDED {status} after {:?}", began.elapsed());
    assert!(status.success());
}
