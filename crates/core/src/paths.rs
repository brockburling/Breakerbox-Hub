//! Where Breakerbox keeps its files, and the name of the channel the engine
//! and the panel talk over.

use std::ffi::OsString;
use std::path::PathBuf;

/// The program's name, as it is shown everywhere.
pub const NAME: &str = "Breakerbox Hub";
/// What it was called up to 0.22, and its settings folder with it.
pub const OLD_NAME: &str = "Breakerbox";

/// Brings the settings over from the folder of the old name, once: when
/// there is an old folder and no new one. Nothing is done while the
/// folder is given from outside (test runs). `true` when it was moved.
pub fn bring_settings_over() -> bool {
    if std::env::var_os("BREAKERBOX_SETTINGS_DIR").is_some_and(|dir| !dir.is_empty()) {
        return false;
    }
    let Some(app_data) = app_data() else { return false };
    bring_over(&PathBuf::from(app_data))
}

/// `bring_settings_over` within a given folder, so it can be tested.
pub fn bring_over(app_data: &std::path::Path) -> bool {
    let (old, new) = (app_data.join(OLD_NAME), app_data.join(NAME));
    old.is_dir() && !new.exists() && std::fs::rename(&old, &new).is_ok()
}

/// The folder for settings, looks and logs: `BREAKERBOX_SETTINGS_DIR` when
/// set (test runs use it), else `Breakerbox Hub` under the user's app data.
pub fn settings_dir() -> PathBuf {
    settings_dir_from(std::env::var_os("BREAKERBOX_SETTINGS_DIR"), app_data())
}

/// `settings_dir` with its two inputs given, so it can be tested.
pub fn settings_dir_from(given: Option<OsString>, app_data: Option<OsString>) -> PathBuf {
    match given {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(app_data.unwrap_or_default()).join(NAME),
    }
}

/// The user's app-data folder: `%APPDATA%` on Windows; elsewhere the usual
/// config folder (for the Linux version, later).
fn app_data() -> Option<OsString> {
    if cfg!(windows) {
        return std::env::var_os("APPDATA");
    }
    std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()).or_else(|| {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config").into_os_string())
    })
}

/// Whether a file is somewhere inside a folder, going by its path alone:
/// upper and lower case are the same, and a path that climbs back out
/// (`..`, however it is written) is not inside. For files a settings
/// file names: Breakerbox runs with Windows' permission, so it only ever
/// loads what sits in a folder that takes that permission to put it in.
pub fn within(file: &std::path::Path, folder: &std::path::Path) -> bool {
    let parts = |path: &std::path::Path| path.to_string_lossy().trim_end_matches(['\\', '/']).split(['\\', '/']).map(str::to_lowercase).collect::<Vec<String>>();
    let (file, folder) = (parts(file), parts(folder));
    // (Windows lets a name end in dots and spaces it then forgets.)
    file.len() > folder.len() && file.starts_with(&folder) && folder.iter().any(|part| !part.is_empty()) && file[folder.len()..].iter().all(|part| !part.trim_matches(['.', ' ']).is_empty())
}

/// The engine's pipe for one user: letters and digits of the user's name
/// in lower case, anything else as `_`.
pub fn pipe_name(user: &str) -> String {
    let safe: String =
        user.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!(r"\\.\pipe\breakerbox-{safe}")
}

/// Writes a file whole or not at all: beside the old one first, then
/// swapped in. A PC that loses power in between keeps the old one.
pub fn write_whole(file: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn settings_dir_follows_the_override() {
        let dir = settings_dir_from(Some("X:\\test".into()), Some("C:\\appdata".into()));
        assert_eq!(dir, Path::new("X:\\test"));
    }

    #[test]
    fn settings_dir_is_under_appdata_otherwise() {
        let dir = settings_dir_from(None, Some("C:\\appdata".into()));
        assert_eq!(dir, Path::new("C:\\appdata").join("Breakerbox Hub"));
    }

    #[test]
    fn a_file_is_inside_a_folder_only_when_its_path_never_leaves_it() {
        let folder = Path::new(r"C:\Program Files\Common Files\VST3");
        for inside in [r"C:\Program Files\Common Files\VST3\Reverb.vst3", r"c:\program files\COMMON FILES\vst3\Maker\Reverb.vst3", r"C:/Program Files/Common Files/VST3/Reverb.vst3"] {
            assert!(within(Path::new(inside), folder), "{inside}");
        }
        for outside in [
            r"C:\Users\someone\Reverb.vst3",
            r"C:\Program Files\Common Files\VST3",
            r"C:\Program Files\Common Files\VST3\",
            r"C:\Program Files\Common Files\VST3 of mine\Reverb.vst3",
            r"C:\Program Files\Common Files\VST3\..\..\..\Users\someone\Reverb.vst3",
            r"C:\Program Files\Common Files\VST3\.. \.. \Reverb.vst3",
            r"\\?\C:\Users\someone\Reverb.vst3",
            r"\\elsewhere\share\Reverb.vst3",
            "Reverb.vst3",
            "",
        ] {
            assert!(!within(Path::new(outside), folder), "{outside}");
        }
        assert!(!within(Path::new(r"C:\Windows\x.dll"), Path::new("")), "no folder holds nothing");
    }

    #[test]
    fn an_empty_override_is_no_override() {
        let dir = settings_dir_from(Some("".into()), Some("C:\\appdata".into()));
        assert_eq!(dir, Path::new("C:\\appdata").join("Breakerbox Hub"));
    }

    #[test]
    fn settings_under_the_old_name_are_brought_over_once_and_never_over_new_ones() {
        let app_data = std::env::temp_dir().join(format!("breakerbox-core-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&app_data);
        assert!(!bring_over(&app_data), "nothing to bring over");
        std::fs::create_dir_all(app_data.join("Breakerbox")).unwrap();
        std::fs::write(app_data.join("Breakerbox").join("look.json"), "{}").unwrap();
        assert!(bring_over(&app_data));
        assert!(app_data.join("Breakerbox Hub").join("look.json").is_file() && !app_data.join("Breakerbox").exists());
        // A new folder is never replaced by an old one that turns up.
        std::fs::create_dir_all(app_data.join("Breakerbox")).unwrap();
        assert!(!bring_over(&app_data));
        assert!(app_data.join("Breakerbox").is_dir());
        let _ = std::fs::remove_dir_all(&app_data);
    }

    #[test]
    fn pipe_name_is_safe() {
        assert_eq!(pipe_name("Büro PC"), r"\\.\pipe\breakerbox-b_ro_pc");
    }

    #[test]
    fn pipe_name_keeps_plain_names() {
        assert_eq!(pipe_name("someone"), r"\\.\pipe\breakerbox-someone");
    }
}
