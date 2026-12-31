//! Word from Breakerbox while its window is shut: a wireless mouse,
//! headset or controller whose battery runs low, and a temperature over
//! its warning. Shown by Windows as a notification from the tray icon,
//! once for each, and as lines when the icon is pointed at.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const FILE: &str = "notices.json";
/// At or under this a battery is low; it has to get past the other to be told of again.
const LOW: u8 = 15;
const FINE: u8 = 25;

#[derive(serde::Serialize, serde::Deserialize)]
struct Kept {
    on: bool,
}

/// Whether notifications are wanted.
static ON: AtomicBool = AtomicBool::new(true);
/// The lines for the tray icon.
static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The mouse's battery as it was last heard: its name, percent, and whether it is charging.
static MOUSE: Mutex<Option<(String, u8, bool)>> = Mutex::new(None);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn load(dir: &Path) {
    let kept = std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok());
    ON.store(kept.is_none_or(|kept| kept.on), Ordering::Relaxed);
}

pub fn choose(dir: &Path, on: bool) {
    ON.store(on, Ordering::Relaxed);
    if let Ok(bytes) = serde_json::to_vec(&Kept { on }) {
        let _ = std::fs::create_dir_all(dir).and_then(|()| breakerbox_core::write_whole(&dir.join(FILE), &bytes));
    }
}

/// Said by whoever looks after the mouse.
pub fn mouse(now: Option<(String, u8, bool)>) {
    *MOUSE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = now;
}

/// What the tray icon is to say under the program's name.
pub fn lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

/// One battery: its device's name, its charge, and whether it is filling up.
type Charge = (String, u8, bool);

/// A battery said in words, as the Controller page has it, in percent.
fn read(words: &str) -> Option<(u8, bool)> {
    let charging = words.starts_with("Charging");
    let number: String = words.chars().filter(char::is_ascii_digit).collect();
    match number.parse::<u8>() {
        Ok(percent) => Some((percent.min(100), charging)),
        // Xbox controllers say it in four steps.
        Err(_) if words.ends_with("empty") => Some((5, false)),
        Err(_) if words.ends_with("low") => Some((LOW, false)),
        Err(_) => None,
    }
}

fn charges() -> Vec<Charge> {
    use breakerbox_gear::headset::Battery;
    let mut all: Vec<Charge> = MOUSE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone().into_iter().collect();
    if let Some(headset) = crate::headset::look() {
        match headset.battery {
            Some(Battery::Percent(level)) => all.push((headset.name, level, false)),
            Some(Battery::ChargingAt(level)) => all.push((headset.name, level, true)),
            _ => {}
        }
    }
    all.extend(crate::pads::look().into_iter().filter_map(|pad| {
        let (percent, charging) = read(pad.battery.as_deref()?)?;
        Some((pad.name, percent, charging))
    }));
    all
}

/// Which have just run low. `told` holds the ones seen low (not yet
/// spoken of) and the ones spoken of. One low reading isn't believed: a
/// device can say something odd for a moment, so it has to be low at
/// two looks. And only a real charge past `FINE` lets a battery be
/// told of again: a charger that comes and goes doesn't.
fn low(all: &[Charge], told: &mut BTreeMap<String, bool>) -> Vec<(String, u8)> {
    let mut new = Vec::new();
    for (name, percent, charging) in all {
        if *percent >= FINE {
            told.remove(name);
        } else if *percent > LOW || *charging {
            // Not low now: one seen low a single time is forgotten.
            if told.get(name) == Some(&false) {
                told.remove(name);
            }
        } else if let Some(spoken) = told.get_mut(name) {
            if !std::mem::replace(spoken, true) {
                new.push((name.clone(), *percent));
            }
        } else {
            told.insert(name.clone(), false);
        }
    }
    new
}

#[cfg(windows)]
pub fn start(engine: std::sync::Arc<crate::engine::Engine>, dir: PathBuf, icon: isize) {
    use breakerbox_core::{Reply, Request};
    use std::time::Duration;
    load(&dir);
    let _ = std::thread::Builder::new().name("notices".into()).spawn(move || {
        let mut told = BTreeMap::new();
        let mut hot: Vec<String> = Vec::new();
        loop {
            std::thread::sleep(Duration::from_secs(10));
            let over = match engine.ask(Request::Cooling) {
                Reply::Cooling(cooling) => cooling.over,
                _ => Vec::new(),
            };
            let all = charges();
            let new = low(&all, &mut told);
            if on() {
                for (name, percent) in new {
                    crate::log::say("notice", &format!("{name} is at {percent} %"));
                    show(icon, "Battery low", &format!("{name} is at {percent} %."));
                }
                for one in over.iter().filter(|one| !hot.contains(&one.sensor)) {
                    show(icon, "Running hot", &one.says());
                }
            }
            hot = over.iter().map(|one| one.sensor.clone()).collect();
            let mut now: Vec<String> = over.iter().map(|one| one.says()).collect();
            now.extend(all.iter().map(|(name, percent, charging)| format!("{name}: {percent} %{}", if *charging { ", charging" } else { "" })));
            let mut lines = LINES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if *lines != now {
                *lines = now;
                drop(lines);
                crate::platform::wake_main();
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start(_: std::sync::Arc<crate::engine::Engine>, dir: PathBuf, _: isize) {
    load(&dir);
}

/// Has Windows show a notification from the tray icon in the window `icon`.
#[cfg(windows)]
fn show(icon: isize, title: &str, text: &str) -> bool {
    use windows_sys::Win32::UI::Shell::{NIF_INFO, NIIF_NONE, NIIF_RESPECT_QUIET_TIME, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
    fn put(text: &str, into: &mut [u16]) {
        let room = into.len() - 1;
        for (place, unit) in into[..room].iter_mut().zip(text.encode_utf16()) {
            *place = unit;
        }
    }
    // SAFETY: a zeroed struct of the size it says, with zero-ended texts;
    // Windows copies what it needs. The icon is this program's only one,
    // so one of the first few numbers is its.
    unsafe {
        let mut data: NOTIFYICONDATAW = std::mem::zeroed();
        data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = icon as _;
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_NONE | NIIF_RESPECT_QUIET_TIME;
        put(title, &mut data.szInfoTitle);
        put(text, &mut data.szInfo);
        for number in 0..4 {
            data.uID = number;
            if Shell_NotifyIconW(NIM_MODIFY, &data) != 0 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_battery_is_told_of_once_until_it_has_been_charged() {
        let mut told = BTreeMap::new();
        let at = |percent, charging| vec![("Mouse".to_string(), percent, charging)];
        assert!(low(&at(16, false), &mut told).is_empty());
        assert!(low(&at(15, false), &mut told).is_empty(), "one low reading isn't believed yet");
        assert_eq!(low(&at(15, false), &mut told), [("Mouse".to_string(), 15)]);
        assert!(low(&at(9, false), &mut told).is_empty() && low(&at(18, false), &mut told).is_empty() && low(&at(14, false), &mut told).is_empty(), "hovering about the line says nothing new");
        // A charger that comes and goes says nothing new either: only a real charge does.
        assert!(low(&at(14, true), &mut told).is_empty() && low(&at(14, false), &mut told).is_empty() && low(&at(14, false), &mut told).is_empty());
        assert!(low(&at(60, true), &mut told).is_empty() && low(&at(14, false), &mut told).is_empty());
        assert_eq!(low(&at(14, false), &mut told).len(), 1, "charged, and low again");
        // A device that says something odd for a moment (a mouse said 0 % now and then) is never spoken of.
        let mut told = BTreeMap::new();
        for _ in 0..5 {
            assert!(low(&at(0, false), &mut told).is_empty() && low(&at(82, false), &mut told).is_empty());
        }
    }

    #[test]
    fn a_controllers_battery_is_read_from_its_words() {
        assert_eq!((read("Battery 80 %"), read("Charging · 40 %"), read("Battery empty"), read("Battery low"), read("Battery full")), (Some((80, false)), Some((40, true)), Some((5, false)), Some((15, false)), None));
    }

    /// Puts an icon in this PC's tray for a moment, with a notification from it.
    #[cfg(windows)]
    #[test]
    #[ignore = "shows a notification on this PC"]
    fn a_notice_on_this_pc() {
        let tray = crate::tray::Tray::new().expect("a tray icon");
        assert!(show(tray.window(), "Breakerbox test", "Notifications work. Nothing to do."), "Windows didn't take the notification");
        std::thread::sleep(std::time::Duration::from_secs(4));
    }

    #[test]
    fn the_choice_is_kept() {
        let dir = std::env::temp_dir().join(format!("breakerbox-notices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        load(&dir);
        assert!(on(), "on until switched off");
        choose(&dir, false);
        load(&dir);
        assert!(!on());
        choose(&dir, true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
