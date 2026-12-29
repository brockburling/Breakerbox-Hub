//! Installing.

use crate::manifest::Manifest;
use crate::places::Places;
use crate::{SetupError, shortcut, while_doing, wide};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};

pub const APP_FILE: &str = "Breakerbox Hub.exe";
pub const UNINSTALL_FILE: &str = "Uninstall.exe";
pub const SHORTCUT: &str = "Breakerbox Hub.lnk";
/// The program file and the shortcut as they were named up to 0.22.
pub const OLD_APP_FILE: &str = "Breakerbox.exe";
pub const OLD_SHORTCUT: &str = "Breakerbox.lnk";

/// The licenses of the drivers Setup carries, left in the folder where it
/// was asked to add them, and their own installers while they run from there.
pub const PAWNIO_LICENSE_FILE: &str = "PawnIO license.txt";
pub const PAWNIO_SETUP_FILE: &str = "PawnIO_setup.exe";
pub const USBIP_LICENSE_FILE: &str = "usbip-win2 license.txt";
pub const USBIP_SETUP_FILE: &str = "USBip_setup.exe";

/// Whether a file in the install folder is one Breakerbox puts there
/// besides what Setup lists: the drivers' licenses, Breakerbox Camera's
/// library (which the program puts beside itself when the camera is
/// first switched on, and moves aside for a new one), and what was being
/// written when something was cut short. Uninstalling takes them too; one
/// that Windows still held then is no reason to refuse the folder later.
pub(crate) fn is_ours(name: &str) -> bool {
    [PAWNIO_LICENSE_FILE, PAWNIO_SETUP_FILE, USBIP_LICENSE_FILE, USBIP_SETUP_FILE].contains(&name)
        || name == "Breakerbox Camera.dll"
        || (name.starts_with("Breakerbox Camera.old") && name.ends_with(".dll"))
        || (name.starts_with(breakerbox_core::TASK_FILE) && name.ends_with(".xml"))
        || [APP_FILE, UNINSTALL_FILE].iter().any(|file| name.strip_suffix(".new") == Some(file))
}

/// What Setup carries inside it.
pub struct Payload<'a> {
    pub app: &'a [u8],
    pub uninstaller: &'a [u8],
    pub version: &'a str,
}

/// Sets the running Breakerbox's stop signal, if one is running. No
/// program is started for it: whatever file sits in the folder is never
/// run.
fn ask_to_stop(instance: &str) {
    let name = wide(breakerbox_core::quit_signal(instance));
    // SAFETY: a zero-ended name; the handle is closed before returning.
    unsafe {
        let signal = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !signal.is_null() {
            SetEvent(signal);
            CloseHandle(signal);
        }
    }
}

/// Asks the Breakerbox running from this folder to stop, and waits until
/// its program file is free. Nothing to do when none is running from
/// here.
pub fn stop_running(dir: &Path, instance: &str) -> Result<(), SetupError> {
    // Under its name now, or the one it had up to 0.22.
    let Some(app) = [APP_FILE, OLD_APP_FILE].into_iter().map(|name| dir.join(name)).find(|app| app.exists()) else { return Ok(()) };
    // Windows lets go of the file once the program has gone.
    let free = |file: &Path| std::fs::OpenOptions::new().write(true).open(file).is_ok();
    let waiting = Instant::now();
    loop {
        // A program file nobody holds isn't running: a Breakerbox
        // started from somewhere else is left alone.
        if free(&app) {
            return Ok(());
        }
        // Asked each time round: one that has only just started makes
        // its signal a moment after it begins.
        ask_to_stop(instance);
        if waiting.elapsed() > Duration::from_secs(15) {
            return Err(SetupError("Breakerbox Hub is still running. Quit it from its tray icon and try again.".to_string()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Writes a file whole: beside its place first, then swapped in, so a
/// failure half-way never leaves a broken program behind.
fn write_whole(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut beside = file.as_os_str().to_owned();
    beside.push(".new");
    let beside = Path::new(&beside);
    std::fs::write(beside, bytes)?;
    std::fs::rename(beside, file).inspect_err(|_| {
        let _ = std::fs::remove_file(beside);
    })
}

/// Installs, or installs over an older version. Returns the list of what
/// was made, which is also kept in the folder.
pub fn install(payload: &Payload, places: &Places) -> Result<Manifest, SetupError> {
    if payload.app.is_empty() || payload.uninstaller.is_empty() {
        return Err(SetupError("This Setup has no program inside it: it wasn't built whole.".to_string()));
    }
    let dir = &places.dir;
    // What an earlier Setup made in this folder, if one did.
    let earlier = Manifest::load(dir).ok().filter(|earlier| earlier.check().is_ok());
    // A folder holding anything else is never taken over: Breakerbox's
    // files would land among another program's, and replace any of the
    // same name.
    let has_other_things = std::fs::read_dir(dir).is_ok_and(|inside| inside.into_iter().any(|entry| entry.map_or(true, |entry| !is_ours(&entry.file_name().to_string_lossy()))));
    if earlier.is_none() && has_other_things {
        return Err(SetupError(format!(
            "{} already has other things in it. Choose an empty folder, or add \\Breakerbox Hub to the end.",
            dir.display()
        )));
    }
    std::fs::create_dir_all(dir).map_err(while_doing(format!("make the folder {}", dir.display())))?;
    stop_running(dir, &places.instance)?;

    let app = dir.join(APP_FILE);
    let uninstaller = dir.join(UNINSTALL_FILE);
    let wanted: Vec<PathBuf> = std::iter::once(&places.start_menu).chain(&places.desktop).map(|folder| folder.join(SHORTCUT)).collect();
    // What an earlier install made stays on the list, so that it is
    // still removed one day: a Desktop shortcut asked for then and not
    // now, say.
    let mut shortcuts = wanted.clone();
    for link in earlier.iter().flat_map(|earlier| &earlier.shortcuts) {
        // A shortcut under the old name goes now: its program file does.
        if link.file_name().is_some_and(|name| name == OLD_SHORTCUT) {
            let _ = std::fs::remove_file(link);
        } else if !shortcuts.contains(link) && link.exists() {
            shortcuts.push(link.clone());
        }
    }

    // The list goes in first. From here on the folder is Breakerbox's, so
    // an install that fails half-way can be tried again, or removed.
    let manifest = Manifest {
        version: payload.version.to_string(),
        scope: places.scope,
        files: vec![APP_FILE.to_string(), UNINSTALL_FILE.to_string()],
        shortcuts,
        uninstall_key: places.uninstall_key.clone(),
        run: places.run.clone(),
        settings_dir: places.settings_dir.clone(),
        instance: places.instance.clone(),
    };
    manifest.save(dir)?;

    write_whole(&app, payload.app).map_err(while_doing(format!("write {}", app.display())))?;
    write_whole(&uninstaller, payload.uninstaller).map_err(while_doing(format!("write {}", uninstaller.display())))?;
    // The program file an install under the old name left here.
    if earlier.as_ref().is_some_and(|earlier| earlier.files.iter().any(|name| name == OLD_APP_FILE)) {
        let _ = std::fs::remove_file(dir.join(OLD_APP_FILE));
    }

    for link in &wanted {
        if let Some(folder) = link.parent() {
            std::fs::create_dir_all(folder).map_err(while_doing(format!("make the folder {}", folder.display())))?;
        }
        shortcut::create(link, &app, "Breakerbox Hub").map_err(while_doing(format!("make the shortcut {}", link.display())))?;
    }

    let listed = |done: std::io::Result<()>| done.map_err(while_doing("add Breakerbox Hub to Windows' list of installed apps"));
    let key = &places.uninstall_key;
    let quoted = format!("\"{}\"", uninstaller.display());
    listed(key.set_text("DisplayName", "Breakerbox Hub"))?;
    listed(key.set_text("DisplayVersion", payload.version))?;
    listed(key.set_text("Publisher", "Breakerbox Hub"))?;
    listed(key.set_text("DisplayIcon", &app.display().to_string()))?;
    listed(key.set_text("InstallLocation", &dir.display().to_string()))?;
    listed(key.set_text("UninstallString", &quoted))?;
    listed(key.set_text("QuietUninstallString", &format!("{quoted} --quiet")))?;
    listed(key.set_number("NoModify", 1))?;
    listed(key.set_number("NoRepair", 1))?;
    listed(key.set_number("EstimatedSize", ((payload.app.len() + payload.uninstaller.len()) / 1024) as u32))?;

    // An earlier install's line somewhere else in Windows' list (made for
    // this user, and now for every user, say) has had its day.
    if let Some(earlier) = earlier.filter(|earlier| earlier.uninstall_key != places.uninstall_key) {
        let _ = earlier.uninstall_key.remove();
    }
    Ok(manifest)
}
