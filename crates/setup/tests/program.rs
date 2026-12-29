//! The real Setup program on this PC, with Breakerbox inside it, told to
//! install without its window into places of the test's own.
//!
//! For the helper: `ignored setup_program_on_this_pc`, with the lines
//! `BREAKERBOX_SETUP_APP=<built Breakerbox.exe>` and
//! `BREAKERBOX_SETUP_UNINSTALL=<built Breakerbox-Uninstall.exe>` so that
//! Setup is built with them inside. `BREAKERBOX_SETUP_EXE=<a built Setup>`
//! tries that one instead (the release build).

use breakerbox_install::{Hive, Key};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < limit, "{what} didn't happen within {limit:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Microsoft's C++ runtime comes with other programs, not with Windows:
/// asking for it, this would not start on a new PC.
#[test]
#[cfg(target_env = "msvc")]
fn setup_starts_on_a_new_windows() {
    let file = std::fs::read(env!("CARGO_BIN_EXE_Breakerbox-Setup")).unwrap();
    let asks_for = |library: &str| file.windows(library.len()).any(|name| name.eq_ignore_ascii_case(library.as_bytes()));
    assert!(asks_for("kernel32.dll") && !asks_for("vcruntime140"), "it asks for a library a new Windows doesn't have");
}

#[test]
#[ignore]
fn setup_program_on_this_pc() {
    let inside = std::env::var("BREAKERBOX_SETUP_APP").expect("build Setup with BREAKERBOX_SETUP_APP set");
    // `BREAKERBOX_SETUP_EXE` names another built Setup to try (the release
    // one); otherwise it is the one cargo built for this test.
    let setup = std::env::var("BREAKERBOX_SETUP_EXE").unwrap_or_else(|_| env!("CARGO_BIN_EXE_Breakerbox-Setup").to_string());
    println!("SETUP is {setup}");
    let root = std::env::temp_dir().join(format!("breakerbox-setup-program-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let dir = root.join("Breakerbox Hub");
    let why = root.join("why.txt");

    let done = Command::new(&setup)
        .args(["--install", &dir.display().to_string(), "--desktop", "--error-file", &why.display().to_string()])
        .env("BREAKERBOX_SETUP_TEST_ROOT", &root)
        .status()
        .expect("Setup should start");
    let reason = std::fs::read_to_string(&why).unwrap_or_default();
    assert!(done.success(), "Setup ended with {done}: {reason}");

    // What it carried is what was installed.
    assert_eq!(std::fs::read(dir.join("Breakerbox Hub.exe")).unwrap(), std::fs::read(&inside).unwrap(), "the installed program isn't the one put inside Setup");
    assert!(dir.join("Uninstall.exe").is_file() && dir.join("install.json").is_file());
    assert!(root.join("start menu").join("Breakerbox Hub.lnk").is_file(), "no Start menu shortcut");
    assert!(root.join("desktop").join("Breakerbox Hub.lnk").is_file(), "no Desktop shortcut though asked for");
    println!("SETUP installed into {}", dir.display());

    // And the uninstaller it put there takes it all away again.
    let asked = Command::new(dir.join("Uninstall.exe")).arg("--quiet").status().expect("the uninstaller should start");
    assert!(asked.success(), "the uninstaller ended with {asked}");
    wait_until("the install folder going", Duration::from_secs(20), || !dir.exists());
    assert!(!root.join("start menu").join("Breakerbox Hub.lnk").exists() && !root.join("desktop").join("Breakerbox Hub.lnk").exists());
    println!("SETUP's install was removed again");
    sweep_uninstaller_copies();
    let _ = std::fs::remove_dir_all(&root);
    // The registry lines Setup's test places used.
    let keys = Key { hive: Hive::CurrentUser, path: format!(r"Software\Breakerbox\Test\{}", root.file_name().unwrap().to_string_lossy()) };
    let _ = keys.remove();
}

/// A picture of Setup's window, to look at. For the helper:
/// `ignored setup_window_on_this_pc` with `BREAKERBOX_SHOTS=<folder>` and
/// `BREAKERBOX_SHOTS_AT=x,y` (a place off the main monitor);
/// `BREAKERBOX_SHOTS_STAGE=update`, `problem` or `done` for the window's
/// other faces. The picture is `setup.png`, or `setup-<stage>.png`.
#[test]
#[ignore]
fn setup_window_on_this_pc() {
    let folder = std::env::var("BREAKERBOX_SHOTS").expect("set BREAKERBOX_SHOTS to a folder");
    let taken = Path::new(&folder).join("setup.png");
    let _ = std::fs::remove_file(&taken);
    let mut setup = Command::new(env!("CARGO_BIN_EXE_Breakerbox-Setup")).spawn().expect("Setup should start");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = setup.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = setup.kill();
            panic!("Setup didn't take its picture and close within a minute");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "Setup ended with {status}");
    assert!(taken.exists(), "no picture at {}", taken.display());
    // Each face of the window keeps a picture of its own.
    if let Ok(stage) = std::env::var("BREAKERBOX_SHOTS_STAGE") {
        let kept = Path::new(&folder).join(format!("setup-{stage}.png"));
        let _ = std::fs::remove_file(&kept);
        std::fs::rename(&taken, &kept).unwrap();
    }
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
