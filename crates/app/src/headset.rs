//! The headset that is plugged in, when it is one with settings of its
//! own (`breakerbox_gear::headset`): its battery, and what the user set
//! on it, said to it again when it comes back. A thread of its own does
//! the talking; without such a headset it only looks for one now and then.

use breakerbox_gear::headset::{Battery, Can, Headset, Set};
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_secs(4);
const BATTERY: Duration = Duration::from_secs(30);
/// How often it is asked while something goes by whether it is switched on.
const BATTERY_CLOSELY: Duration = Duration::from_secs(8);
static CLOSELY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Has the headset asked more often whether it is switched on: the sound goes elsewhere while it isn't.
pub fn closely(wanted: bool) {
    CLOSELY.store(wanted, std::sync::atomic::Ordering::Relaxed);
}

/// What the user chose on a headset. Kept in `headsets.json`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct Chosen {
    pub sidetone: Option<u8>,
    pub auto_off: Option<u8>,
    /// In halves of a decibel.
    pub bands: Option<Vec<i8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub name: String,
    pub can: Can,
    pub battery: Option<Battery>,
    pub chosen: Chosen,
    /// What is in the way, if anything is.
    pub says: Option<String>,
}

type Kept = std::collections::BTreeMap<String, Chosen>;

#[derive(Default)]
struct Seat {
    dir: PathBuf,
    now: Mutex<Option<Now>>,
    asked: Mutex<Vec<Set>>,
    rung: Condvar,
}

static SEAT: OnceLock<Seat> = OnceLock::new();

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The headset as it stands, while one is plugged in.
pub fn look() -> Option<Now> {
    held(&SEAT.get()?.now).clone()
}

/// Sets something on it.
pub fn set(set: Set) {
    let Some(seat) = SEAT.get() else { return };
    // Shown at once; said to the headset by the thread.
    if let Some(now) = held(&seat.now).as_mut() {
        match &set {
            Set::Sidetone(step) => now.chosen.sidetone = Some(*step),
            Set::AutoOff(minutes) => now.chosen.auto_off = Some(*minutes),
            Set::Bands(bands) => now.chosen.bands = Some(bands.clone()),
        }
    }
    held(&seat.asked).push(set);
    seat.rung.notify_all();
}

fn load(dir: &std::path::Path) -> Kept {
    std::fs::read_to_string(dir.join("headsets.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn save(dir: &std::path::Path, kept: &Kept) {
    if let Ok(text) = serde_json::to_string_pretty(kept)
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = breakerbox_core::write_whole(&dir.join("headsets.json"), text.as_bytes());
    }
    crate::changes::ring();
}

/// Everything chosen, as it is said to a headset that has come back.
fn all_of(chosen: &Chosen) -> Vec<Set> {
    [chosen.sidetone.map(Set::Sidetone), chosen.auto_off.map(Set::AutoOff), chosen.bands.clone().map(Set::Bands)].into_iter().flatten().collect()
}

/// For a picture: a headset that isn't there.
pub fn pretend() {
    let now = Now { name: "SteelSeries Arctis Nova 7".into(), can: Can { sidetone: 3, battery: true, auto_off: &[0, 5, 10, 15, 30, 60, 90], bands: (10, 10) }, battery: Some(Battery::Percent(82)), chosen: Chosen { sidetone: Some(1), auto_off: Some(30), bands: Some(vec![6, 8, 5, 0, -3, -2, 0, 3, 5, 6]) }, says: None };
    let _ = SEAT.set(Seat { now: Mutex::new(Some(now)), ..Seat::default() });
}

#[cfg(windows)]
pub fn start(dir: PathBuf) {
    use breakerbox_devices::{Lister, WindowsLister};
    if SEAT.set(Seat { dir, ..Seat::default() }).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("headset".into()).spawn(|| {
        let Some(seat) = SEAT.get() else { return };
        let mut kept = load(&seat.dir);
        let mut open: Option<(String, Headset)> = None;
        let mut looked: Option<Instant> = None;
        let mut battery_at: Option<Instant> = None;
        loop {
            if looked.is_none_or(|at| at.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                let found = breakerbox_gear::headsets().into_iter().next();
                let key = found.as_ref().map(|found| format!("gear:{:04x}:{:04x}", found.vid, found.pid));
                let holder = key.as_ref().filter(|_| found.is_some()).and_then(|key| crate::desk::holder(key, &WindowsLister.running()));
                match (found, key) {
                    (Some(found), Some(key)) => {
                        if let Some(app) = holder {
                            open = None;
                            *held(&seat.now) = Some(Now { name: found.model.name.into(), can: Can::default(), battery: None, chosen: kept.get(&key).cloned().unwrap_or_default(), says: Some(format!("Paused while {app} is running.")) });
                        } else if open.as_ref().is_none_or(|(has, _)| *has != key) {
                            match breakerbox_gear::open_headset(&found) {
                                Ok(mut headset) => {
                                    let chosen = kept.get(&key).cloned().unwrap_or_default();
                                    for set in all_of(&chosen) {
                                        let _ = headset.set(&set);
                                    }
                                    crate::log::stands("headset", &format!("{} ({key}) found", headset.name()));
                                    *held(&seat.now) = Some(Now { name: headset.name().into(), can: headset.can(), battery: None, chosen, says: None });
                                    (open, battery_at) = (Some((key, headset)), None);
                                }
                                Err(why) => {
                                    crate::log::stands("headset", &format!("{} couldn't be reached: {why}", found.model.name));
                                    *held(&seat.now) = Some(Now { name: found.model.name.into(), can: Can::default(), battery: None, chosen: Chosen::default(), says: Some(format!("The headset couldn't be reached: {why}.")) })
                                }
                            }
                        }
                    }
                    _ => {
                        open = None;
                        *held(&seat.now) = None;
                    }
                }
            }
            let asked = std::mem::take(&mut *held(&seat.asked));
            if let Some((key, headset)) = open.as_mut() {
                let mut says = None;
                for set in &asked {
                    if let Err(why) = headset.set(set) {
                        says = Some(format!("That didn't reach the headset: {why}."));
                    }
                }
                if !asked.is_empty() {
                    let mut now = held(&seat.now);
                    if let Some(now) = now.as_mut() {
                        now.says = says;
                        kept.insert(key.clone(), now.chosen.clone());
                    }
                    drop(now);
                    save(&seat.dir, &kept);
                }
                let every = if CLOSELY.load(std::sync::atomic::Ordering::Relaxed) { BATTERY_CLOSELY } else { BATTERY };
                if headset.can().battery && battery_at.is_none_or(|at| at.elapsed() >= every) {
                    let was = held(&seat.now).as_ref().and_then(|now| now.battery);
                    battery_at = Some(Instant::now());
                    let battery = headset.battery().ok();
                    if (was == Some(Battery::Away)) != (battery == Some(Battery::Away)) {
                        crate::log::say("headset", if battery == Some(Battery::Away) { "switched off or out of reach" } else { "switched on" });
                    }
                    // Back from being away: it may have lost what was set.
                    let mut now = held(&seat.now);
                    let was_away = now.as_ref().is_some_and(|now| now.battery == Some(Battery::Away));
                    let chosen = now.as_ref().map(|now| now.chosen.clone()).unwrap_or_default();
                    if let Some(now) = now.as_mut() {
                        now.battery = battery;
                    }
                    drop(now);
                    if was_away && battery.is_some_and(|battery| battery != Battery::Away) {
                        for set in all_of(&chosen) {
                            let _ = headset.set(&set);
                        }
                    }
                }
            }
            let asked = held(&seat.asked);
            if asked.is_empty() {
                let _ = seat.rung.wait_timeout(asked, LOOK);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start(_: PathBuf) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_is_kept_and_said_again() {
        let dir = std::env::temp_dir().join(format!("breakerbox-headset-{}", std::process::id()));
        let chosen = Chosen { sidetone: Some(2), auto_off: None, bands: Some(vec![1, -1]) };
        let kept: Kept = [("gear:1038:2202".to_string(), chosen.clone())].into();
        save(&dir, &kept);
        assert_eq!(load(&dir), kept);
        assert_eq!(all_of(&chosen), [Set::Sidetone(2), Set::Bands(vec![1, -1])]);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(look().is_none());
    }
}
