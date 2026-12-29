//! Uninstalling: exactly what the install's list names, and nothing else.

use crate::manifest::{MANIFEST_FILE, Manifest};
use crate::setup::{APP_FILE, OLD_APP_FILE, is_ours, stop_running};
use crate::{SetupError, while_doing};
use std::path::Path;
use std::time::{Duration, Instant};

/// Removes a file, giving Windows a few seconds to let go of it (the
/// uninstaller's own file is free only once that program has ended). Fine
/// if it is already gone.
fn remove_file(file: &Path) -> std::io::Result<()> {
    let started = Instant::now();
    loop {
        match std::fs::remove_file(file) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) if started.elapsed() > Duration::from_secs(8) => return Err(err),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Takes Breakerbox out of `dir`: asks it to stop, then removes its
/// start-with-Windows line, its shortcuts, its line in Windows' list of
/// installed apps, and the files Setup put there. Anything else in the
/// folder stays, and so do the user's settings unless `remove_settings`.
pub fn uninstall(dir: &Path, remove_settings: bool) -> Result<(), SetupError> {
    let manifest = Manifest::load(dir)?;
    manifest.check()?;
    stop_running(dir, &manifest.instance)?;

    // Start with Windows, when it starts the Breakerbox in this folder.
    // Under either name the program and its line have had.
    for (line, file) in [(breakerbox_core::NAME, APP_FILE), (breakerbox_core::OLD_NAME, OLD_APP_FILE)] {
        let here = dir.join(file).display().to_string().to_lowercase();
        if manifest.run.text(line).is_some_and(|command| command.to_lowercase().contains(&here)) {
            manifest.run.remove_value(line).map_err(while_doing("switch off starting with Windows"))?;
        }
    }
    for link in &manifest.shortcuts {
        remove_file(link).map_err(while_doing(format!("remove the shortcut {}", link.display())))?;
    }
    manifest.uninstall_key.remove().map_err(while_doing("take Breakerbox Hub out of Windows' list of installed apps"))?;
    for name in manifest.files.iter().map(String::as_str).chain([MANIFEST_FILE]) {
        let file = dir.join(name);
        remove_file(&file).map_err(while_doing(format!("remove {}", file.display())))?;
    }
    // What else Breakerbox put there. A camera library Windows still
    // holds stays, and the folder with it.
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if is_ours(&entry.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    // The folder goes only if nothing else is in it.
    let _ = std::fs::remove_dir(dir);
    if remove_settings && manifest.settings_dir.exists() {
        std::fs::remove_dir_all(&manifest.settings_dir).map_err(while_doing("remove the settings"))?;
    }
    Ok(())
}

/// After installing into `places`: takes away an install made under the
/// old name somewhere else, keeping the user's settings (the program
/// brings those over itself) and their choice to start with Windows.
/// Nothing to do when there is none, or it is this very folder.
pub fn replace_old_install(places: &crate::Places) -> Result<(), SetupError> {
    let Some(old) = crate::old_install_at().filter(|old| old != &places.dir) else { return Ok(()) };
    let started_it = old.join(OLD_APP_FILE).display().to_string().to_lowercase();
    let starts_with_windows = places.run.text(breakerbox_core::OLD_NAME).is_some_and(|command| command.to_lowercase().contains(&started_it));
    uninstall(&old, false)?;
    if starts_with_windows {
        let command = format!("\"{}\" --tray", places.dir.join(APP_FILE).display());
        places.run.set_text(breakerbox_core::NAME, &command).map_err(while_doing("keep starting with Windows"))?;
    }
    Ok(())
}
