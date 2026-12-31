//! Takes Breakerbox off the PC. It lives in the install folder as
//! `Uninstall.exe`, and Windows' list of installed apps starts it.
//!
//! A program can't delete its own file while it runs, so the work is done
//! by a copy of this program outside that folder: the one in the install
//! folder asks, makes the copy, starts it and ends.
//!
//! `--quiet`: no questions and no messages (settings are kept).
//! `--remove-settings`: take the user's settings, saved looks and backups too.
#![windows_subsystem = "windows"]

use breakerbox_install::{Manifest, Scope, is_elevated, run_elevated, uninstall};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO, MessageBoxW,
};

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// One of Windows' own message boxes. Gives back the button pressed.
fn message(text: &str, style: u32) -> i32 {
    let (text, title) = (wide(text), wide("Breakerbox Hub"));
    // SAFETY: two zero-ended strings and no owner window.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style | MB_SETFOREGROUND) }
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |wanted: &str| arguments.iter().any(|argument| argument == wanted);
    let quiet = has("--quiet");
    let from = arguments.iter().position(|argument| argument == "--remove-from").and_then(|at| arguments.get(at + 1)).map(PathBuf::from);
    let done = match from {
        Some(dir) => remove(&dir, has("--remove-settings"), quiet),
        None => ask_and_hand_over(has("--confirmed"), has("--remove-settings"), quiet),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            if !quiet {
                message(&why, MB_OK | MB_ICONERROR);
            }
            ExitCode::FAILURE
        }
    }
}

/// The program in the install folder: asks, then hands the work to a copy
/// of itself outside that folder.
fn ask_and_hand_over(confirmed: bool, mut remove_settings: bool, quiet: bool) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|err| format!("Couldn't find this program's own file: {err}"))?;
    let dir = me.parent().ok_or("This program isn't in a folder.")?.to_path_buf();
    let manifest = Manifest::load(&dir).map_err(|err| err.to_string())?;

    if !quiet && !confirmed {
        if message("Remove Breakerbox Hub from this PC?", MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(());
        }
        let settings = "Remove your Breakerbox Hub settings, saved looks and backups as well?\n\nChoose No to keep them for next time.";
        remove_settings = message(settings, MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) == IDYES;
    }

    // An install made for every user needs Windows' permission to remove.
    if manifest.scope == Scope::AllUsers && !is_elevated() {
        if quiet {
            return Err("Removing this Breakerbox Hub needs Windows' permission.".to_string());
        }
        let arguments = if remove_settings { "--confirmed --remove-settings" } else { "--confirmed" };
        return match run_elevated(&me, arguments) {
            Ok(0) => Ok(()),
            Ok(_) => Err("Breakerbox Hub couldn't be removed.".to_string()),
            Err(_) => Err("Breakerbox Hub wasn't removed: Windows' permission wasn't given.".to_string()),
        };
    }

    sweep_old_copies();
    let copy = copies_folder().join(format!("{COPY_PREFIX}{}.exe", std::process::id()));
    std::fs::copy(&me, &copy).map_err(|err| format!("Couldn't get ready to remove Breakerbox Hub: {err}"))?;
    let mut worker = Command::new(&copy);
    worker.arg("--remove-from").arg(&dir);
    if remove_settings {
        worker.arg("--remove-settings");
    }
    if quiet {
        worker.arg("--quiet");
    }
    worker.spawn().map_err(|err| format!("Couldn't start removing Breakerbox Hub: {err}"))?;
    Ok(())
}

/// What the working copies are named.
const COPY_PREFIX: &str = "Breakerbox-Uninstall-";

/// Where a working copy goes. One that runs with Windows' permission goes
/// where that takes permission too: anyone can change what is in the temp
/// folder, or leave a library beside the copy for it to load.
fn copies_folder() -> PathBuf {
    if is_elevated() && let Ok(folder) = breakerbox_install::program_files() { folder } else { std::env::temp_dir() }
}

/// Whether a file is one of this program's working copies: in a folder
/// they are put in, under the name they are given.
fn is_working_copy(file: &Path) -> bool {
    let tidy = |folder: &Path| folder.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    let in_place = file.parent().is_some_and(|folder| [std::env::temp_dir(), copies_folder()].iter().any(|place| tidy(folder) == tidy(place)));
    let name = file.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    in_place && name.starts_with(&COPY_PREFIX.to_lowercase()) && name.ends_with(".exe")
}

/// Clears away working copies left by earlier runs
/// (each one can't delete itself, and Windows only clears it at a restart
/// when it has permission to).
fn sweep_old_copies() {
    let entries = [std::env::temp_dir(), copies_folder()].into_iter().filter_map(|folder| std::fs::read_dir(folder).ok()).flatten();
    for entry in entries.flatten() {
        if is_working_copy(&entry.path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Has the installed program itself undo what it left in Windows (names,
/// its camera, key remaps), once the running one has stopped. Removing
/// goes on whatever comes of it, and never waits long.
fn undo_in_windows(dir: &Path) {
    use std::time::{Duration, Instant};
    let Ok(manifest) = Manifest::load(dir) else { return };
    // `uninstall` says so if it can't be stopped or the list isn't right.
    if manifest.check().is_err() || breakerbox_install::stop_running(dir, &manifest.instance).is_err() {
        return;
    }
    let Ok(mut program) = Command::new(dir.join(breakerbox_install::APP_FILE)).arg("--before-uninstall").env("BREAKERBOX_SETTINGS_DIR", &manifest.settings_dir).spawn() else { return };
    let began = Instant::now();
    while matches!(program.try_wait(), Ok(None)) {
        if began.elapsed() > Duration::from_secs(20) {
            let _ = program.kill();
            let _ = program.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The working copy: does the removing.
fn remove(dir: &Path, remove_settings: bool, quiet: bool) -> Result<(), String> {
    undo_in_windows(dir);
    // Windows' tasks that start this Breakerbox with permission, if it
    // made any: by name, and no others.
    for tray in [false, true] {
        use std::os::windows::process::CommandExt;
        let app = dir.join(breakerbox_install::APP_FILE);
        // Under the name they have now, and the one from before they had a folder.
        for name in [breakerbox_core::task_name(&app, tray), breakerbox_core::old_task_name(&app, tray)] {
            let _ = std::process::Command::new("schtasks").args(["/delete", "/tn", &name, "/f"]).creation_flags(0x0800_0000).output();
        }
    }
    let done = uninstall(dir, remove_settings).map_err(|err| err.to_string());
    // This copy can't delete itself either: Windows is asked to clear it
    // away at the next restart, where it is allowed to. Only ever a
    // working copy: never the installed uninstaller or any other file.
    if let Ok(me) = std::env::current_exe()
        && is_working_copy(&me)
    {
        let me = wide(me);
        // SAFETY: a zero-ended path; no new name means "delete".
        unsafe {
            MoveFileExW(me.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
        }
    }
    if done.is_ok() && !quiet {
        // Its drivers are other people's programs, and others may use them.
        let left: Vec<&str> = [(breakerbox_install::pawnio_is_there(), "PawnIO"), (breakerbox_install::usbip_is_there(), "usbip-win2")].into_iter().filter_map(|(there, name)| there.then_some(name)).collect();
        let left = if left.is_empty() { String::new() } else { format!("\n\nStill on this PC: {}. Other apps may use {}. To remove {}, open Windows' list of installed apps.", left.join(" and "), if left.len() == 1 { "it" } else { "them" }, if left.len() == 1 { "it" } else { "them" }) };
        message(&format!("Breakerbox Hub has been removed.{left}"), MB_OK | MB_ICONINFORMATION);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_working_copy_in_the_temp_folder_is_cleared_at_restart() {
        let temp = std::env::temp_dir();
        assert!(is_working_copy(&temp.join("Breakerbox-Uninstall-1234.exe")));
        // The installed uninstaller, the built one, and anything else in
        // the temp folder are never handed to Windows to delete.
        assert!(!is_working_copy(Path::new(r"C:\Program Files\Breakerbox Hub\Uninstall.exe")));
        assert!(!is_working_copy(Path::new(r"D:\Breakerbox\target\0.1\debug\Breakerbox-Uninstall.exe")));
        assert!(!is_working_copy(Path::new(r"D:\Somewhere\Breakerbox-Uninstall-1234.exe")));
        assert!(!is_working_copy(&temp.join("Breakerbox-Uninstall.exe")));
        assert!(!is_working_copy(&temp.join("something else.exe")));
    }
}
