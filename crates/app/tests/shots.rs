//! Starts the built program in its picture-taking mode. For the helper:
//! `ignored shots_on_this_pc` with `BREAKERBOX_SHOTS=<folder>` (and
//! `BREAKERBOX_SETTINGS_DIR`, `BREAKERBOX_SECTION`).

use std::time::{Duration, Instant};

#[test]
#[ignore]
fn shots_on_this_pc() {
    let folder = std::env::var("BREAKERBOX_SHOTS").expect("set BREAKERBOX_SHOTS to a folder");
    let picture = std::path::Path::new(&folder).join("window.png");
    let _ = std::fs::remove_file(&picture);
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_Breakerbox-Hub"))
        .env("BREAKERBOX_INSTANCE", "test")
        // Never the real settings.
        .env(
            "BREAKERBOX_SETTINGS_DIR",
            std::env::var_os("BREAKERBOX_SETTINGS_DIR")
                .filter(|dir| !dir.is_empty())
                .unwrap_or_else(|| std::env::temp_dir().join("breakerbox-test-settings").into_os_string()),
        )
        .spawn()
        .expect("Breakerbox should start");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = program.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(if std::env::var_os("BREAKERBOX_FILM").is_some() { 150 } else { 60 }) {
            let _ = program.kill();
            panic!("Breakerbox didn't take its picture and close within a minute");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "Breakerbox ended with {status}");
    assert!(picture.exists(), "no picture at {}", picture.display());
}
