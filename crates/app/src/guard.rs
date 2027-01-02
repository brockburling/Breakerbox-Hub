//! Keeping other programs on Breakerbox's microphone and camera, not
//! the plain ones behind them.
//!
//! The microphone's part is done by the Mic out thread (`micout.rs`);
//! what they share is here: the plain devices' names, kept so they can
//! be given back, and who is using a camera, from the record Windows
//! keeps for its own Privacy page. Everything here reads; the one thing
//! written is a camera's name.

use std::collections::BTreeMap;
use std::path::Path;

/// What the plain microphone and camera are called while Breakerbox's
/// own stand in front of them.
pub const RAW_MIC: &str = "Unfiltered mic";
pub const RAW_CAMERA: &str = "Unfiltered camera";
/// What they were called until 0.65: still to be known for Breakerbox's
/// own names where that version didn't get to put the old ones back.
const RAW_MIC_BEFORE: &str = "Raw mic";
const RAW_CAMERA_BEFORE: &str = "Raw camera";

/// Whether a microphone's own name is one Breakerbox gave it.
pub fn is_our_mic_name(name: &str) -> bool {
    [RAW_MIC, RAW_MIC_BEFORE].contains(&name)
}

/// What follows Breakerbox's name for a camera; `None` for any other name.
pub fn after_our_camera_name(name: &str) -> Option<&str> {
    [RAW_CAMERA, RAW_CAMERA_BEFORE].iter().find_map(|ours| name.strip_prefix(ours))
}

/// The names the plain devices had before Breakerbox gave them others,
/// by Windows' own name for each device (raw-names.json).
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Names(pub BTreeMap<String, String>);

impl Names {
    fn file(dir: &Path, what: &str) -> std::path::PathBuf {
        dir.join(format!("raw-{what}-names.json"))
    }

    pub fn load(dir: &Path, what: &str) -> Names {
        std::fs::read(Names::file(dir, what)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// Whether it was kept: a name is only changed once the old one is safe.
    pub fn save(&self, dir: &Path, what: &str) -> bool {
        serde_json::to_vec_pretty(self).ok().is_some_and(|bytes| breakerbox_core::write_whole(&Names::file(dir, what), &bytes).is_ok())
    }
}

/// A program's file name from the way Windows writes it in its record of
/// camera use ("C:#Program Files#Zoom#Zoom.exe").
pub fn program_in(record: &str) -> String {
    record.rsplit('#').next().unwrap_or(record).to_string()
}

/// A Windows app's own name from its record ("Microsoft.WindowsCamera_8wekyb3d8bbwe").
pub fn app_in(record: &str) -> String {
    let name = record.split('_').next().unwrap_or(record);
    name.rsplit('.').next().unwrap_or(name).to_string()
}

/// Where Windows keeps the name programs are shown for a camera, from
/// the camera's own path: one place for each list it is in.
pub fn camera_name_keys(path: &str) -> Vec<String> {
    const LISTS: [&str; 3] = ["{e5323777-f976-4f5b-9b55-b94699c46e44}", "{65e8773d-8f56-11d0-a3b9-00a0c9223196}", "{6994ad05-93ef-11d0-a3cc-00a0c9223196}"];
    let Some(rest) = path.strip_prefix(r"\\?\") else { return Vec::new() };
    let Some((device, end)) = rest.rsplit_once("#{") else { return Vec::new() };
    let Some((_, part)) = end.split_once('\\') else { return Vec::new() };
    LISTS.iter().map(|list| format!(r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{list}\##?#{device}#{list}\#{part}\Device Parameters")).collect()
}

/// A device's name as the user knows it, where Breakerbox has given it
/// another: "Unfiltered mic (Elgato Wave:3)" is "Microphone (Elgato Wave:3)".
pub fn known_as(shown: &str, before: Option<&String>) -> String {
    match ([RAW_MIC, RAW_MIC_BEFORE].iter().find_map(|ours| shown.strip_prefix(ours)), before) {
        (Some(rest), Some(before)) => format!("{before}{rest}"),
        _ => shown.to_string(),
    }
}

/// Who is on the plain device, in a line, and what to do about it.
pub fn says(programs: &[String], raw: &str, pick: &str) -> Option<String> {
    let mut names: Vec<&str> = programs.iter().map(|name| crate::micout::program_shown(name)).collect();
    names.dedup();
    let who = match names.as_slice() {
        [] => return None,
        [one] => format!("{one} is"),
        [one, two] => format!("{one} and {two} are"),
        [one, rest @ ..] => format!("{one} and {} more are", rest.len()),
    };
    Some(format!("{who} using your {raw}. Pick \"{pick}\" in {} settings.", if names.len() == 1 { "its" } else { "their" }))
}

/// The programs on the plain camera, as the camera's thread last saw it.
static ON_RAW_CAMERA: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The program is ending: the camera keeps its own name from here on.
static ENDING: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

pub fn on_raw_camera() -> Vec<String> {
    ON_RAW_CAMERA.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

pub fn set_on_raw_camera(programs: Vec<String>) {
    *ON_RAW_CAMERA.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = programs;
}

/// Names the plain camera so nobody picks it by mistake, keeping the
/// name it had. Needs Windows' permission; without it nothing changes.
#[cfg(windows)]
pub fn name_camera(dir: &Path, path: &str) -> bool {
    let ending = ENDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if *ending {
        return false;
    }
    let keys: Vec<breakerbox_install::Key> = camera_name_keys(path).into_iter().map(|path| breakerbox_install::Key { hive: breakerbox_install::Hive::LocalMachine, path }).filter(|key| key.text("FriendlyName").is_some()).collect();
    let Some(now) = keys.first().and_then(|key| key.text("FriendlyName")) else { return false };
    let mut names = Names::load(dir, "camera");
    if after_our_camera_name(&now).is_none() {
        names.0.insert(path.to_string(), now);
        if !names.save(dir, "camera") {
            return false;
        }
    }
    let Some(before) = names.0.get(path) else { return false };
    let wanted = format!("{RAW_CAMERA} ({before})");
    keys.iter().filter(|key| key.text("FriendlyName").as_ref() != Some(&wanted)).all(|key| key.set_text("FriendlyName", &wanted).is_ok())
}

/// Gives every camera the name it had, all but the one at `but`.
#[cfg(windows)]
pub fn give_cameras_back(dir: &Path, but: Option<&str>) {
    let mut names = Names::load(dir, "camera");
    if names.0.keys().all(|path| Some(path.as_str()) == but) {
        return;
    }
    names.0.retain(|path, before| {
        let back = |key: breakerbox_install::Key| key.text("FriendlyName").is_none_or(|now| after_our_camera_name(&now).is_none() || key.set_text("FriendlyName", before).is_ok());
        // Kept for another try where Windows wouldn't have it.
        Some(path.as_str()) == but || camera_name_keys(path).into_iter().filter(|path| !back(breakerbox_install::Key { hive: breakerbox_install::Hive::LocalMachine, path: path.clone() })).count() > 0
    });
    names.save(dir, "camera");
}

/// As the program ends: the cameras have their own names again, and keep them.
#[cfg(windows)]
pub fn end(dir: &Path) {
    *ENDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = true;
    give_cameras_back(dir, None);
}

/// The programs using a camera right now, by name. `None` where Windows
/// keeps no record. Which camera each uses, Windows doesn't say.
#[cfg(windows)]
pub fn using_a_camera() -> Option<Vec<String>> {
    const RECORD: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
    let mut found = Vec::new();
    for app in real::keys_under(RECORD)? {
        if app != "NonPackaged" && real::in_use(&format!(r"{RECORD}\{app}")) {
            found.push(app_in(&app));
        }
    }
    for program in real::keys_under(&format!(r"{RECORD}\NonPackaged")).unwrap_or_default() {
        if real::in_use(&format!(r"{RECORD}\NonPackaged\{program}")) {
            found.push(program_in(&program));
        }
    }
    // A program that crashed stays in the record as if it still had the camera.
    let running = breakerbox_audio::programs_running().unwrap_or_default();
    found.retain(|name| !name.starts_with("Breakerbox") && (!name.to_lowercase().ends_with(".exe") || running.iter().any(|(_, has)| has.eq_ignore_ascii_case(name))));
    found.sort();
    found.dedup();
    Some(found)
}

/// The names of the keys inside one of this user's.
#[cfg(windows)]
pub fn keys_in(path: &str) -> Vec<String> {
    real::keys_under(path).unwrap_or_default()
}

#[cfg(windows)]
mod real {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_QWORD, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn keys_under(path: &str) -> Option<Vec<String>> {
        let path = wide(path);
        let mut opened: HKEY = std::ptr::null_mut();
        let mut found = Vec::new();
        // SAFETY: a zero-ended name, a buffer passed with its length, and the handle closed again.
        unsafe {
            if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_READ, &mut opened) != ERROR_SUCCESS {
                return None;
            }
            for place in 0.. {
                let mut name = [0u16; 512];
                let mut length = name.len() as u32;
                if RegEnumKeyExW(opened, place, name.as_mut_ptr(), &mut length, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != ERROR_SUCCESS {
                    break;
                }
                found.push(String::from_utf16_lossy(&name[..length as usize]));
            }
            RegCloseKey(opened);
        }
        Some(found)
    }

    fn moment(path: &str, name: &str) -> Option<u64> {
        let (path, name) = (wide(path), wide(name));
        let (mut value, mut bytes) = (0u64, 8u32);
        // SAFETY: zero-ended names, and eight bytes for the number.
        let done = unsafe { RegGetValueW(HKEY_CURRENT_USER, path.as_ptr(), name.as_ptr(), RRF_RT_REG_QWORD, std::ptr::null_mut(), (&mut value as *mut u64).cast(), &mut bytes) };
        (done == ERROR_SUCCESS).then_some(value)
    }

    /// Started, and not stopped yet.
    pub fn in_use(path: &str) -> bool {
        moment(path, "LastUsedTimeStart").is_some_and(|at| at != 0) && moment(path, "LastUsedTimeStop") == Some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_named_from_windows_own_record() {
        assert_eq!(program_in("C:#Program Files#Zoom#bin#Zoom.exe"), "Zoom.exe");
        assert_eq!(app_in("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
    }

    #[test]
    fn a_cameras_name_is_looked_for_where_windows_keeps_it() {
        let keys = camera_name_keys(r"\\?\usb#vid_0fd9&pid_0078&mi_00#7&1&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\global");
        assert_eq!(keys.len(), 3);
        assert_eq!(keys[0], r"SYSTEM\CurrentControlSet\Control\DeviceClasses\{e5323777-f976-4f5b-9b55-b94699c46e44}\##?#usb#vid_0fd9&pid_0078&mi_00#7&1&0&0000#{e5323777-f976-4f5b-9b55-b94699c46e44}\#global\Device Parameters");
        assert!(camera_name_keys("no camera").is_empty());
    }

    #[test]
    fn a_plain_device_is_shown_by_the_name_the_user_knows() {
        let before = "Microphone".to_string();
        assert_eq!(known_as("Unfiltered mic (Elgato Wave:3)", Some(&before)), "Microphone (Elgato Wave:3)");
        assert_eq!(known_as("Raw mic (Elgato Wave:3)", Some(&before)), "Microphone (Elgato Wave:3)", "named by a version before 0.66");
        assert!(is_our_mic_name("Raw mic") && is_our_mic_name(RAW_MIC) && !is_our_mic_name("Microphone"));
        assert_eq!((after_our_camera_name("Raw camera (Facecam)"), after_our_camera_name("Facecam")), (Some(" (Facecam)"), None));
        assert_eq!(known_as("Microphone (Elgato Wave:3)", Some(&before)), "Microphone (Elgato Wave:3)");
        assert_eq!(known_as("Unfiltered mic (Elgato Wave:3)", None), "Unfiltered mic (Elgato Wave:3)");
    }

    #[test]
    fn who_is_on_the_plain_microphone_is_said_with_what_to_do() {
        let names = |all: &[&str]| all.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(says(&[], "unfiltered mic", "Mic out"), None);
        assert_eq!(says(&names(&["Discord.exe"]), "unfiltered mic", "Mic out (Breakerbox)").unwrap(), "Discord is using your unfiltered mic. Pick \"Mic out (Breakerbox)\" in its settings.");
        assert_eq!(says(&names(&["Discord.exe", "obs64.exe"]), "unfiltered mic", "Mic out").unwrap(), "Discord and obs64 are using your unfiltered mic. Pick \"Mic out\" in their settings.");
        assert!(says(&names(&["a.exe", "b.exe", "c.exe"]), "unfiltered mic", "Mic out").unwrap().starts_with("a and 2 more are"));
    }

    /// On the user's PC, with their yes: the plain camera is named, Windows' own list read again, and its name given back.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_camera_is_named_and_given_its_name_back_on_this_pc() {
        assert_eq!(std::env::var("BREAKERBOX_CAMERA_NAME").as_deref(), Ok("yes"));
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = || breakerbox_camera::listed().unwrap();
        let before = list();
        println!("BEFORE {before:?}");
        let (_, path) = before.iter().find(|(name, _)| !name.starts_with("Breakerbox")).cloned().unwrap();
        println!("NAMED {} {:?}", name_camera(&dir, &path), list());
        let named = list();
        println!("AGAIN {} {:?}", name_camera(&dir, &path), Names::load(&dir, "camera"));
        give_cameras_back(&dir, Some(&path));
        assert_eq!(list(), named, "the one kept was given back");
        give_cameras_back(&dir, None);
        let after = list();
        println!("AFTER {after:?} {:?}", Names::load(&dir, "camera"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(after, before);
        assert!(named.iter().any(|(name, _)| name.starts_with(RAW_CAMERA)), "the new name isn't what programs see");
    }

    #[test]
    fn the_names_from_before_are_kept_and_read_back() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Names::load(&dir, "mic"), Names::default());
        let names = Names(BTreeMap::from([("{id}".to_string(), "Microphone".to_string())]));
        assert!(names.save(&dir, "mic"));
        assert_eq!((Names::load(&dir, "mic"), Names::load(&dir, "camera")), (names, Names::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On the user's PC only, reads only (no camera's picture is started).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn cameras_named_and_used_on_this_pc() {
        println!("USING {:?}", using_a_camera());
        println!("ELEVATED {}", breakerbox_install::is_elevated());
        for camera in breakerbox_camera::cameras().unwrap() {
            println!("CAMERA {} | {}", camera.name, camera.path);
            for path in camera_name_keys(&camera.path) {
                let key = breakerbox_install::Key { hive: breakerbox_install::Hive::LocalMachine, path };
                println!("   KEY there {} name {:?} | {}", key.exists(), key.text("FriendlyName"), key.path);
            }
        }
    }
}
