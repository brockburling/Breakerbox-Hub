//! Installing and uninstalling, into places of the tests' own: folders
//! under the temp folder and registry keys under
//! `HKCU\Software\Breakerbox\Test`. Windows' real Start menu, list of
//! installed apps and start-up list are never touched.

use breakerbox_install::{
    APP_FILE, Hive, Key, MANIFEST_FILE, Manifest, PAWNIO_LICENSE_FILE, PAWNIO_SETUP_FILE, Payload, Places, RUN_KEY, Scope, UNINSTALL_FILE, UNINSTALL_KEY, USBIP_LICENSE_FILE, USBIP_SETUP_FILE, can_write_in, install,
    is_elevated, run_elevated, shortcut_target, uninstall,
};
use std::path::{Path, PathBuf};

struct Scratch {
    root: PathBuf,
    keys: Key,
    name: String,
}

impl Scratch {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("breakerbox-install-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let keys = Key { hive: Hive::CurrentUser, path: format!(r"Software\Breakerbox\Test\install-{}-{name}", std::process::id()) };
        Scratch { root, keys, name: name.to_string() }
    }

    fn places(&self, desktop_shortcut: bool) -> Places {
        Places {
            dir: self.root.join("app"),
            scope: Scope::ThisUser,
            uninstall_key: Key { hive: Hive::CurrentUser, path: format!(r"{}\Uninstall\Breakerbox Hub", self.keys.path) },
            start_menu: self.root.join("start menu"),
            desktop: desktop_shortcut.then(|| self.root.join("desktop")),
            run: Key { hive: Hive::CurrentUser, path: format!(r"{}\Run", self.keys.path) },
            settings_dir: self.root.join("appdata").join("Breakerbox Hub"),
            instance: format!("test-install-{}", self.name),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        let _ = self.keys.remove();
    }
}

fn version_one() -> Payload<'static> {
    Payload { app: b"the program, version one", uninstaller: b"the uninstaller", version: "9.8.7" }
}

fn read(file: &Path) -> Vec<u8> {
    std::fs::read(file).unwrap_or_else(|err| panic!("{} should be there: {err}", file.display()))
}

#[test]
fn registry_lines_can_be_written_read_and_removed() {
    let scratch = Scratch::new("registry");
    let key = Key { hive: Hive::CurrentUser, path: format!(r"{}\Somewhere", scratch.keys.path) };
    assert!(!key.exists());
    assert_eq!(key.text("Name"), None);
    key.set_text("Name", "Breakerbox Hub ünïcode").unwrap();
    key.set_number("Count", 7).unwrap();
    assert!(key.exists());
    assert_eq!(key.text("Name").as_deref(), Some("Breakerbox Hub ünïcode"));
    assert_eq!(key.number("Count"), Some(7));
    key.remove_value("Name").unwrap();
    key.remove_value("Name").expect("removing what is already gone is fine");
    assert_eq!(key.text("Name"), None);
    key.remove().unwrap();
    key.remove().expect("removing a key that is already gone is fine");
    assert!(!key.exists());
}

/// Microsoft's C++ runtime comes with other programs, not with Windows:
/// asking for it, this would not start on a new PC.
#[test]
#[cfg(target_env = "msvc")]
fn the_uninstaller_starts_on_a_new_windows() {
    let file = std::fs::read(env!("CARGO_BIN_EXE_Breakerbox-Uninstall")).unwrap();
    let asks_for = |library: &str| file.windows(library.len()).any(|name| name.eq_ignore_ascii_case(library.as_bytes()));
    assert!(asks_for("kernel32.dll") && !asks_for("vcruntime140"), "it asks for a library a new Windows doesn't have");
}

#[test]
fn installing_puts_the_program_its_uninstaller_and_a_list_in_the_folder() {
    let scratch = Scratch::new("files");
    let places = scratch.places(false);
    let manifest = install(&version_one(), &places).unwrap();
    assert_eq!(read(&places.dir.join(APP_FILE)), b"the program, version one");
    assert_eq!(read(&places.dir.join(UNINSTALL_FILE)), b"the uninstaller");
    assert_eq!(manifest.files, [APP_FILE, UNINSTALL_FILE]);
    assert_eq!(manifest.version, "9.8.7");
    assert_eq!(Manifest::load(&places.dir).unwrap(), manifest, "the list in the folder is the one that was returned");
    assert!(places.dir.join(MANIFEST_FILE).exists());
}

#[test]
fn installing_adds_a_start_menu_shortcut_to_the_program() {
    let scratch = Scratch::new("startmenu");
    let places = scratch.places(false);
    let manifest = install(&version_one(), &places).unwrap();
    let link = places.start_menu.join("Breakerbox Hub.lnk");
    assert_eq!(shortcut_target(&link).unwrap(), places.dir.join(APP_FILE));
    assert_eq!(manifest.shortcuts, [link]);
    assert!(!scratch.root.join("desktop").exists(), "no Desktop shortcut unless asked for");
}

#[test]
fn a_desktop_shortcut_is_added_when_asked_for() {
    let scratch = Scratch::new("desktop");
    let places = scratch.places(true);
    let manifest = install(&version_one(), &places).unwrap();
    let link = scratch.root.join("desktop").join("Breakerbox Hub.lnk");
    assert_eq!(shortcut_target(&link).unwrap(), places.dir.join(APP_FILE));
    assert_eq!(manifest.shortcuts.len(), 2);
}

#[test]
fn windows_list_of_installed_apps_gets_breakerbox() {
    let scratch = Scratch::new("applist");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    let key = &places.uninstall_key;
    assert_eq!(key.text("DisplayName").as_deref(), Some("Breakerbox Hub"));
    assert_eq!(key.text("DisplayVersion").as_deref(), Some("9.8.7"));
    assert_eq!(key.text("InstallLocation"), Some(places.dir.display().to_string()));
    assert_eq!(key.text("DisplayIcon"), Some(places.dir.join(APP_FILE).display().to_string()));
    let uninstaller = places.dir.join(UNINSTALL_FILE).display().to_string();
    assert_eq!(key.text("UninstallString"), Some(format!("\"{uninstaller}\"")));
    assert_eq!(key.text("QuietUninstallString"), Some(format!("\"{uninstaller}\" --quiet")));
    assert_eq!((key.number("NoModify"), key.number("NoRepair")), (Some(1), Some(1)));
    assert!(key.number("EstimatedSize").is_some());
}

#[test]
fn a_new_version_installs_over_the_old_one() {
    let scratch = Scratch::new("upgrade");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    let two = Payload { app: b"the program, version two", uninstaller: b"the uninstaller, two", version: "9.9.0" };
    let manifest = install(&two, &places).unwrap();
    assert_eq!(read(&places.dir.join(APP_FILE)), b"the program, version two");
    assert_eq!(read(&places.dir.join(UNINSTALL_FILE)), b"the uninstaller, two");
    assert_eq!(places.uninstall_key.text("DisplayVersion").as_deref(), Some("9.9.0"));
    assert_eq!(manifest.shortcuts.len(), 1);
    let left: Vec<String> = std::fs::read_dir(&places.dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(left.len(), 3, "nothing half-written is left behind: {left:?}");
}

#[test]
fn a_folder_with_other_things_in_it_is_not_taken_over() {
    let scratch = Scratch::new("taken");
    let places = scratch.places(true);
    // Another program's folder, with a file named like one of Breakerbox's.
    std::fs::create_dir_all(&places.dir).unwrap();
    std::fs::write(places.dir.join(UNINSTALL_FILE), "another program's uninstaller").unwrap();
    std::fs::write(places.dir.join("game.dat"), "another program's file").unwrap();
    let refused = install(&version_one(), &places).expect_err("installing among another program's files");
    assert!(refused.to_string().contains("other things in it"), "{refused}");
    assert_eq!(read(&places.dir.join(UNINSTALL_FILE)), b"another program's uninstaller", "another program's file was replaced");
    assert!(!places.dir.join(APP_FILE).exists() && !places.dir.join(MANIFEST_FILE).exists(), "something was installed all the same");
    assert!(!places.uninstall_key.exists() && !places.start_menu.exists(), "something was added outside the folder");
}

#[test]
fn an_empty_folder_that_is_already_there_is_fine() {
    let scratch = Scratch::new("emptydir");
    let places = scratch.places(false);
    std::fs::create_dir_all(&places.dir).unwrap();
    install(&version_one(), &places).unwrap();
    assert_eq!(read(&places.dir.join(APP_FILE)), b"the program, version one");
}

#[test]
fn an_install_that_failed_half_way_can_be_tried_again() {
    let scratch = Scratch::new("halfway");
    let places = scratch.places(false);
    // Something sits where the Start menu folder should be, so the
    // shortcut can't be made.
    std::fs::write(&places.start_menu, "in the way").unwrap();
    install(&version_one(), &places).expect_err("the shortcut couldn't have been made");
    std::fs::remove_file(&places.start_menu).unwrap();
    install(&version_one(), &places).expect("a second try, with the way clear");
    uninstall(&places.dir, false).unwrap();
    assert!(!places.dir.exists(), "something of the failed try was left in the folder");
}

#[test]
fn a_shortcut_an_earlier_install_made_is_still_removed() {
    let scratch = Scratch::new("carried");
    let first = install(&version_one(), &scratch.places(true)).unwrap();
    let on_the_desktop = scratch.root.join("desktop").join("Breakerbox Hub.lnk");
    assert!(on_the_desktop.exists());
    // Updated later, this time without asking for a Desktop shortcut.
    let places = scratch.places(false);
    let second = install(&version_one(), &places).unwrap();
    assert!(second.shortcuts.contains(&on_the_desktop), "the Desktop shortcut fell off the list: {:?}", second.shortcuts);
    assert_eq!(second.shortcuts.len(), first.shortcuts.len(), "a shortcut is listed twice: {:?}", second.shortcuts);
    uninstall(&places.dir, false).unwrap();
    assert!(!on_the_desktop.exists(), "the earlier install's Desktop shortcut was left behind");
}

#[test]
fn an_older_line_in_windows_list_is_replaced_not_left_beside_the_new_one() {
    let scratch = Scratch::new("moved");
    let first = scratch.places(false);
    install(&version_one(), &first).unwrap();
    // Installed again in the same folder, this time for every user: its
    // line in Windows' list is kept somewhere else.
    let mut second = scratch.places(false);
    second.uninstall_key = Key { hive: Hive::CurrentUser, path: format!(r"{}\Every user\Uninstall\Breakerbox Hub", scratch.keys.path) };
    install(&version_one(), &second).unwrap();
    assert!(second.uninstall_key.exists());
    assert!(!first.uninstall_key.exists(), "Breakerbox Hub is in Windows' list twice");
}

#[test]
fn a_setup_with_nothing_inside_installs_nothing() {
    let scratch = Scratch::new("empty");
    let places = scratch.places(true);
    let empty = Payload { app: b"", uninstaller: b"the uninstaller", version: "9.8.7" };
    let refused = install(&empty, &places).unwrap_err();
    assert!(refused.to_string().contains("no program inside"), "{refused}");
    assert!(!places.dir.exists() && !places.uninstall_key.exists() && !places.start_menu.exists());
}

#[test]
fn uninstalling_removes_exactly_what_was_installed() {
    let scratch = Scratch::new("remove");
    let places = scratch.places(true);
    let manifest = install(&version_one(), &places).unwrap();
    // The user's own additions: a file in the folder, start with Windows
    // switched on, and settings.
    std::fs::write(places.dir.join("my notes.txt"), "mine").unwrap();
    places.run.set_text("Breakerbox Hub", &format!("\"{}\" --tray", places.dir.join(APP_FILE).display())).unwrap();
    places.run.set_text("Something else", "another program").unwrap();
    std::fs::create_dir_all(&places.settings_dir).unwrap();
    std::fs::write(places.settings_dir.join("look.json"), "{}").unwrap();

    uninstall(&places.dir, false).unwrap();

    for gone in [APP_FILE, UNINSTALL_FILE, MANIFEST_FILE] {
        assert!(!places.dir.join(gone).exists(), "{gone} is still there");
    }
    for link in &manifest.shortcuts {
        assert!(!link.exists(), "{} is still there", link.display());
    }
    assert!(!places.uninstall_key.exists(), "still in the list of installed apps");
    assert_eq!(places.run.text("Breakerbox Hub"), None, "still set to start with Windows");
    assert_eq!(places.run.text("Something else").as_deref(), Some("another program"), "another program's start-up line was touched");
    assert_eq!(read(&places.dir.join("my notes.txt")), b"mine", "a file Setup didn't install was removed");
    assert_eq!(read(&places.settings_dir.join("look.json")), b"{}", "settings were removed without being asked");
}

#[test]
fn another_copys_start_with_windows_is_left_alone() {
    let scratch = Scratch::new("othercopy");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    places.run.set_text("Breakerbox Hub", r#""D:\Breakerbox\target\0.1\dev-run\debug\Breakerbox Hub.exe" --tray"#).unwrap();
    uninstall(&places.dir, false).unwrap();
    assert!(places.run.text("Breakerbox Hub").is_some(), "the start-up line of a Breakerbox Hub elsewhere was removed");
}

#[test]
fn settings_go_only_when_asked_and_an_empty_folder_goes_too() {
    let scratch = Scratch::new("settings");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    std::fs::create_dir_all(&places.settings_dir).unwrap();
    std::fs::write(places.settings_dir.join("look.json"), "{}").unwrap();
    uninstall(&places.dir, true).unwrap();
    assert!(!places.settings_dir.exists(), "asked to remove the settings, and they are still there");
    assert!(!places.dir.exists(), "the empty install folder is still there");
}

#[test]
fn what_breakerbox_added_later_goes_too() {
    let scratch = Scratch::new("added");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    for ours in [PAWNIO_LICENSE_FILE, PAWNIO_SETUP_FILE, USBIP_LICENSE_FILE, USBIP_SETUP_FILE, "Breakerbox Camera.dll", "Breakerbox Camera.old3.dll", "breakerbox-task-812-0.xml"] {
        std::fs::write(places.dir.join(ours), "Breakerbox's").unwrap();
    }
    uninstall(&places.dir, false).unwrap();
    assert!(!places.dir.exists(), "left behind: {:?}", std::fs::read_dir(&places.dir).map(|left| left.flatten().map(|entry| entry.file_name()).collect::<Vec<_>>()));
}

#[test]
fn it_can_be_installed_again_where_windows_still_held_a_file_of_its_own() {
    let scratch = Scratch::new("again");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    // As after an uninstall while Windows still had the camera's library, or by a
    // Breakerbox that didn't take PawnIO's license with it.
    uninstall(&places.dir, false).unwrap();
    std::fs::create_dir_all(&places.dir).unwrap();
    std::fs::write(places.dir.join("Breakerbox Camera.dll"), "held").unwrap();
    std::fs::write(places.dir.join(PAWNIO_LICENSE_FILE), "a license").unwrap();
    install(&version_one(), &places).expect("only Breakerbox's own files were there");
    assert_eq!(read(&places.dir.join(APP_FILE)), b"the program, version one");
    // With anything else beside them it is somebody's folder again.
    uninstall(&places.dir, false).unwrap();
    std::fs::create_dir_all(&places.dir).unwrap();
    std::fs::write(places.dir.join(PAWNIO_LICENSE_FILE), "a license").unwrap();
    std::fs::write(places.dir.join("Breakerbox Camera.dll.txt"), "mine").unwrap();
    install(&version_one(), &places).expect_err("installing among someone's files");
}

#[test]
fn a_folder_setup_didnt_install_into_is_never_touched() {
    let scratch = Scratch::new("stranger");
    let dir = scratch.root.join("someone elses folder");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(APP_FILE), "not ours").unwrap();
    let refused = uninstall(&dir, true).unwrap_err();
    assert!(refused.to_string().contains("wasn't installed"), "{refused}");
    assert_eq!(read(&dir.join(APP_FILE)), b"not ours");
}

#[test]
fn a_list_that_points_outside_the_install_is_refused() {
    let scratch = Scratch::new("tampered");
    let places = scratch.places(false);
    let good = install(&version_one(), &places).unwrap();
    let outside = scratch.root.join("outside.txt");
    std::fs::write(&outside, "keep me").unwrap();
    let victim = Key { hive: Hive::CurrentUser, path: format!(r"{}\Victim", scratch.keys.path) };
    victim.set_text("Keep", "me").unwrap();

    let tampered = [
        Manifest { files: vec![r"..\outside.txt".to_string()], ..good.clone() },
        Manifest { files: vec![outside.display().to_string()], ..good.clone() },
        Manifest { uninstall_key: Key { hive: Hive::LocalMachine, path: r"Software\Microsoft\Windows".to_string() }, ..good.clone() },
        Manifest { run: Key { hive: Hive::CurrentUser, path: r"Software\Microsoft".to_string() }, ..good.clone() },
        Manifest { shortcuts: vec![outside.clone()], ..good.clone() },
        Manifest { settings_dir: scratch.root.clone(), ..good.clone() },
    ];
    for (number, bad) in tampered.iter().enumerate() {
        bad.save(&places.dir).unwrap();
        let refused = uninstall(&places.dir, true).unwrap_err();
        assert!(refused.to_string().contains("doesn't look right"), "list {number}: {refused}");
        assert_eq!(read(&outside), b"keep me", "list {number} got a file outside the install removed");
        assert!(places.dir.join(APP_FILE).exists(), "list {number}: removing started before the list was checked");
    }
    assert_eq!(victim.text("Keep").as_deref(), Some("me"));
}

#[test]
fn only_folders_that_need_it_ask_for_windows_permission() {
    let scratch = Scratch::new("permission");
    assert!(can_write_in(&scratch.root.join("not").join("made").join("yet")), "a folder under the temp folder needs no permission");
    assert!(!scratch.root.join("not").exists(), "checking must not leave folders behind");
    // Program Files needs it, unless these tests were themselves started
    // with it.
    let program_files = PathBuf::from(std::env::var_os("ProgramFiles").expect("Windows sets ProgramFiles"));
    assert_eq!(can_write_in(&program_files.join("Breakerbox Hub test that is never made")), is_elevated());
}

#[test]
fn a_real_install_uses_windows_own_places() {
    let dir = Path::new(r"D:\Somewhere\Breakerbox Hub");
    let mine = Places::real(dir, Scope::ThisUser, false).unwrap();
    assert_eq!(mine.dir, dir);
    assert_eq!(mine.uninstall_key, Key { hive: Hive::CurrentUser, path: UNINSTALL_KEY.to_string() });
    assert_eq!(mine.run, Key { hive: Hive::CurrentUser, path: RUN_KEY.to_string() });
    assert!(mine.start_menu.ends_with("Programs") && mine.start_menu.is_dir(), "{}", mine.start_menu.display());
    assert_eq!(mine.desktop, None);
    assert!(mine.settings_dir.ends_with("Breakerbox Hub"));
    assert_eq!(mine.instance, "main");

    let everyone = Places::real(dir, Scope::AllUsers, true).unwrap();
    assert_eq!(everyone.uninstall_key, Key { hive: Hive::LocalMachine, path: UNINSTALL_KEY.to_string() });
    assert_ne!(everyone.start_menu, mine.start_menu, "for everyone, the shared Start menu");
    assert!(everyone.desktop.is_some_and(|desktop| desktop.is_dir()));
    assert_eq!(everyone.run.hive, Hive::CurrentUser, "starting with Windows is each user's own");
}

/// Stands in for a running Breakerbox: it holds the program file the way
/// Windows holds a running program's (nobody else may write to it), and
/// lets go when its stop signal is set, or after ten seconds. Gives back
/// whether it was asked to stop.
fn runs_until_asked(places: &Places) -> std::thread::JoinHandle<bool> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    const OTHERS_MAY_ONLY_READ: u32 = 1;
    let held = std::fs::OpenOptions::new().read(true).share_mode(OTHERS_MAY_ONLY_READ).open(places.dir.join(APP_FILE)).unwrap();
    let name: Vec<u16> = breakerbox_core::quit_signal(&places.instance).encode_utf16().chain([0]).collect();
    // SAFETY: a zero-ended name; the handle is closed by the thread below.
    let signal = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) } as usize;
    assert!(signal != 0, "the stand-in's stop signal couldn't be made");
    std::thread::spawn(move || {
        // SAFETY: the handle made above, used and closed only here.
        let asked = unsafe { WaitForSingleObject(signal as HANDLE, 10_000) } == WAIT_OBJECT_0;
        drop(held);
        unsafe { CloseHandle(signal as HANDLE) };
        asked
    })
}

#[test]
fn a_running_breakerbox_is_signalled_to_stop_when_a_new_version_goes_in() {
    let scratch = Scratch::new("signalin");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    let running = runs_until_asked(&places);
    install(&version_one(), &places).unwrap();
    assert!(running.join().unwrap(), "the running Breakerbox Hub was never asked to stop");
}

#[test]
fn a_running_breakerbox_is_signalled_to_stop_when_it_is_uninstalled() {
    let scratch = Scratch::new("signalout");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    let running = runs_until_asked(&places);
    uninstall(&places.dir, false).unwrap();
    assert!(running.join().unwrap(), "the running Breakerbox Hub was never asked to stop");
}

#[test]
fn a_breakerbox_running_from_another_folder_is_left_running() {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
    let scratch = Scratch::new("elsewhere");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    // A Breakerbox is running (its stop signal is there), but not the
    // one in this folder: this folder's program file is free. The
    // development version beside an installed one, say.
    let name: Vec<u16> = breakerbox_core::quit_signal(&places.instance).encode_utf16().chain([0]).collect();
    // SAFETY: a zero-ended name; the handle is closed below.
    let signal = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
    assert!(!signal.is_null());
    install(&version_one(), &places).unwrap();
    uninstall(&places.dir, false).unwrap();
    // SAFETY: the handle made above.
    let asked = unsafe { WaitForSingleObject(signal, 0) } == WAIT_OBJECT_0;
    unsafe { CloseHandle(signal) };
    assert!(!asked, "a Breakerbox Hub that wasn't in the way was told to stop");
}

#[test]
fn a_program_run_with_windows_permission_is_waited_for_and_its_result_given_back() {
    // Run without that permission, Windows would stop and ask someone.
    // It is tried only where no question comes (the build helper has it).
    if !is_elevated() {
        println!("not tried: these tests are running without Windows' permission");
        return;
    }
    let scratch = Scratch::new("permitted");
    let places = scratch.places(false);
    install(&version_one(), &places).unwrap();
    // The stand-in for the program isn't one Windows can start. It is
    // taken away first, so that nothing here could ever try to (Windows
    // puts a box on the screen when a program started this way does).
    std::fs::remove_file(places.dir.join(APP_FILE)).unwrap();
    // The built uninstaller, told to remove that test install: it has no
    // window, and it ends with 0 when it worked and 1 when it didn't.
    let uninstaller = Path::new(env!("CARGO_BIN_EXE_Breakerbox-Uninstall"));
    let arguments = format!("--quiet --remove-from \"{}\"", places.dir.display());
    assert_eq!(run_elevated(uninstaller, &arguments).unwrap(), 0, "removing a test install");
    assert!(!places.dir.exists(), "it was back before the program had finished");
    assert_eq!(run_elevated(uninstaller, &arguments).unwrap(), 1, "nothing is installed there any more");
}

/// Says how these tests are running on this PC, for whoever reads the log.
#[test]
#[ignore]
fn permission_on_this_pc() {
    let program_files = PathBuf::from(std::env::var_os("ProgramFiles").unwrap());
    println!("PERMISSION running with Windows' permission: {}", is_elevated());
    println!("PERMISSION can write in {}: {}", program_files.display(), can_write_in(&program_files.join("Breakerbox Hub")));
}

/// An install as 0.22 and earlier made it, when the program was plain
/// "Breakerbox": its files, its shortcut, its lines and its list.
fn installed_under_the_old_name(scratch: &Scratch) -> Places {
    let places = scratch.places(false);
    let old_key = Key { hive: Hive::CurrentUser, path: format!(r"{}\Uninstall\Breakerbox", scratch.keys.path) };
    std::fs::create_dir_all(&places.dir).unwrap();
    std::fs::create_dir_all(&places.start_menu).unwrap();
    std::fs::write(places.dir.join("Breakerbox.exe"), b"the old program").unwrap();
    std::fs::write(places.dir.join(UNINSTALL_FILE), b"the old uninstaller").unwrap();
    std::fs::write(places.start_menu.join("Breakerbox.lnk"), b"a shortcut").unwrap();
    old_key.set_text("InstallLocation", &places.dir.display().to_string()).unwrap();
    places.run.set_text("Breakerbox", &format!("\"{}\" --tray", places.dir.join("Breakerbox.exe").display())).unwrap();
    let old = Manifest {
        version: "0.22.2".into(),
        scope: Scope::ThisUser,
        files: vec!["Breakerbox.exe".into(), UNINSTALL_FILE.into()],
        shortcuts: vec![places.start_menu.join("Breakerbox.lnk")],
        uninstall_key: old_key,
        run: places.run.clone(),
        settings_dir: scratch.root.join("appdata").join("Breakerbox"),
        instance: places.instance.clone(),
    };
    old.check().expect("an old install's list is still known for what it is");
    old.save(&places.dir).unwrap();
    places
}

#[test]
fn installing_over_one_made_under_the_old_name_leaves_nothing_of_the_old_name() {
    let scratch = Scratch::new("old-name-over");
    let places = installed_under_the_old_name(&scratch);
    let old_key = Key { hive: Hive::CurrentUser, path: format!(r"{}\Uninstall\Breakerbox", scratch.keys.path) };
    install(&version_one(), &places).unwrap();
    assert_eq!(read(&places.dir.join(APP_FILE)), b"the program, version one");
    assert!(!places.dir.join("Breakerbox.exe").exists(), "the old program file was left behind");
    assert!(!places.start_menu.join("Breakerbox.lnk").exists(), "the old shortcut was left behind");
    assert!(places.start_menu.join("Breakerbox Hub.lnk").exists());
    assert!(!old_key.exists(), "the old line in the list of installed apps was left behind");
    assert_eq!(places.uninstall_key.text("DisplayName").as_deref(), Some("Breakerbox Hub"));
    let manifest = Manifest::load(&places.dir).unwrap();
    assert_eq!(manifest.files, [APP_FILE, UNINSTALL_FILE]);
    assert!(manifest.shortcuts.iter().all(|link| link.file_name().is_some_and(|name| name == "Breakerbox Hub.lnk")));
}

#[test]
fn one_made_under_the_old_name_can_still_be_removed() {
    let scratch = Scratch::new("old-name-removed");
    let places = installed_under_the_old_name(&scratch);
    uninstall(&places.dir, false).unwrap();
    assert!(!places.dir.exists(), "the old install's folder is still there");
    assert!(!places.start_menu.join("Breakerbox.lnk").exists());
    assert_eq!(places.run.text("Breakerbox"), None, "the old start-up line is still there");
}
