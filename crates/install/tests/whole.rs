//! The whole thing with the real programs, on this PC: install the built
//! Breakerbox and the built uninstaller into a test folder, start
//! Breakerbox, run the uninstaller, and find nothing left.
//!
//! For the helper: `ignored setup_on_this_pc`.

use breakerbox_install::{APP_FILE, Hive, Key, Payload, Places, Scope, UNINSTALL_FILE, install};
use std::process::Command;
use std::time::{Duration, Instant};

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "{what} didn't happen within {limit:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
#[ignore]
fn setup_on_this_pc() {
    // The Breakerbox cargo built in the same run: in the build folder
    // this test's own program sits somewhere inside.
    let me = std::env::current_exe().unwrap();
    let built = me
        .ancestors()
        // (Cargo builds it without the space the installed one has.)
        .map(|folder| folder.join("Breakerbox-Hub.exe"))
        .find(|file| file.is_file())
        .unwrap_or_else(|| panic!("no built {APP_FILE} above {}", me.display()));
    println!("USING {}", built.display());
    let app = std::fs::read(&built).unwrap();
    let uninstaller = std::fs::read(env!("CARGO_BIN_EXE_Breakerbox-Uninstall")).unwrap();

    let root = std::env::temp_dir().join(format!("breakerbox-setup-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let keys = Key { hive: Hive::CurrentUser, path: format!(r"Software\Breakerbox\Test\whole-{}", std::process::id()) };
    let instance = "test-setup".to_string();
    let places = Places {
        dir: root.join("Breakerbox Hub"),
        scope: Scope::ThisUser,
        uninstall_key: Key { hive: Hive::CurrentUser, path: format!(r"{}\Uninstall\Breakerbox Hub", keys.path) },
        start_menu: root.join("start menu"),
        desktop: Some(root.join("desktop")),
        run: Key { hive: Hive::CurrentUser, path: format!(r"{}\Run", keys.path) },
        settings_dir: root.join("appdata").join("Breakerbox Hub"),
        instance: instance.clone(),
    };
    let manifest = install(&Payload { app: &app, uninstaller: &uninstaller, version: env!("CARGO_PKG_VERSION") }, &places).unwrap();
    println!("INSTALLED into {}", places.dir.display());

    // The installed Breakerbox runs, in the tray, as a test run.
    let mut program = Command::new(places.dir.join(APP_FILE))
        .arg("--tray")
        .env("BREAKERBOX_INSTANCE", &instance)
        .env("BREAKERBOX_SETTINGS_DIR", &places.settings_dir)
        .spawn()
        .expect("the installed Breakerbox Hub should start");
    std::thread::sleep(Duration::from_secs(3));
    assert!(program.try_wait().unwrap().is_none(), "the installed Breakerbox Hub stopped by itself");

    // A newer version installs over it while it is running.
    install(&Payload { app: &app, uninstaller: &uninstaller, version: "99.0.0" }, &places).expect("installing over a running Breakerbox Hub");
    wait_until("the running Breakerbox Hub stopping for the new version", Duration::from_secs(10), || program.try_wait().unwrap().is_some());
    assert_eq!(places.uninstall_key.text("DisplayVersion").as_deref(), Some("99.0.0"));

    // Started again, then uninstalled while running: the uninstaller asks
    // it to stop, and removes everything Setup put there.
    let mut program = Command::new(places.dir.join(APP_FILE))
        .arg("--tray")
        .env("BREAKERBOX_INSTANCE", &instance)
        .env("BREAKERBOX_SETTINGS_DIR", &places.settings_dir)
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(3));
    // A working copy an earlier uninstall left in the temp folder.
    let stale = std::env::temp_dir().join("Breakerbox-Uninstall-left-by-a-test.exe");
    std::fs::write(&stale, b"left behind").unwrap();
    // A name left to give back (of a camera this PC never had): undone by the program before it goes.
    let names = places.settings_dir.join("raw-camera-names.json");
    std::fs::create_dir_all(&places.settings_dir).unwrap();
    std::fs::write(&names, r#"{"no such camera": "Camera"}"#).unwrap();
    let asked = Command::new(places.dir.join(UNINSTALL_FILE)).arg("--quiet").status().expect("the uninstaller should start");
    assert!(asked.success(), "the uninstaller ended with {asked}");
    let stale_left = stale.exists();
    wait_until("Breakerbox Hub stopping for the uninstaller", Duration::from_secs(20), || program.try_wait().unwrap().is_some());
    wait_until("the install folder going", Duration::from_secs(20), || !places.dir.exists());
    for link in &manifest.shortcuts {
        assert!(!link.exists(), "{} is still there", link.display());
    }
    assert!(!places.uninstall_key.exists(), "still in the list of installed apps");
    assert_eq!(std::fs::read_to_string(&names).unwrap().trim(), "{}", "what was left in Windows wasn't undone");
    println!("REMOVED, nothing left in {}", root.display());

    sweep_uninstaller_copies();
    let _ = std::fs::remove_dir_all(&root);
    let _ = keys.remove();
    assert!(!stale_left, "the uninstaller left an earlier run's working copy in the temp folder");
}

/// Clears the uninstaller's working copies out of the temp folder, once
/// they have ended.
fn sweep_uninstaller_copies() {
    std::thread::sleep(Duration::from_millis(800));
    for entry in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with("Breakerbox-Uninstall-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
