//! Profiles: sound, lights, cooling and the rest as they were set, kept
//! under a name, to switch between all at once. Each one says which parts
//! it covers; the rest is left as it is. Kept in `profiles.json`.
//!
//! A profile sets things. It never adds or removes any: not a channel,
//! a sound on the soundboard, a mix or a fan preset.

use crate::hands::Hands;
use crate::hotkeys::Shortcut;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;
use std::sync::Mutex;

/// The most kept: the list is a menu, not a library.
pub const MOST: usize = 12;
const FILE: &str = "profiles.json";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Covers {
    Sound,
    Lights,
    Cooling,
    Mouse,
    Camera,
    Controllers,
    Look,
}

impl Covers {
    pub const ALL: [Covers; 7] = [Covers::Sound, Covers::Lights, Covers::Cooling, Covers::Mouse, Covers::Camera, Covers::Controllers, Covers::Look];

    pub fn name(self) -> &'static str {
        match self {
            Covers::Sound => "Sound",
            Covers::Lights => "Lights",
            Covers::Cooling => "Cooling",
            Covers::Mouse => "Mouse",
            Covers::Camera => "Camera",
            Covers::Controllers => "Controller buttons",
            Covers::Look => "Look",
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Covers::Sound => "Volumes, mutes and effects, and which microphone and headphones you use. Your channels and sounds stay.",
            Covers::Lights => "Colors, brightness, effects and layers.",
            Covers::Cooling => "Which preset each fan uses, and temperature warnings.",
            Covers::Mouse => "Pointer speed and report rate.",
            Covers::Camera => "Picture settings, color look and background.",
            Covers::Controllers => "What the buttons on controllers and Stream Decks do.",
            Covers::Look => "Breakerbox's own colors and sizes.",
        }
    }

    fn files(self) -> &'static [&'static str] {
        match self {
            Covers::Sound => &["micout.json"],
            Covers::Lights => &["cooling.json"],
            Covers::Cooling => &["cooling.json", "card-fans.json"],
            Covers::Mouse => &["mouse.json"],
            Covers::Camera => &["camera-effects.json", "camera-settings.json"],
            Covers::Controllers => &["controllers.json"],
            Covers::Look => &["look.json"],
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Profile {
    pub name: String,
    pub covers: Vec<Covers>,
    /// What it sets, by part and by settings file.
    pub sets: std::collections::BTreeMap<String, Value>,
    #[serde(default)]
    pub shortcut: Option<Shortcut>,
    /// Switched to by itself every day at this time: the hour (0 to 23) and the minute.
    #[serde(default)]
    pub at: Option<(u8, u8)>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Profiles {
    #[serde(default)]
    pub all: Vec<Profile>,
    /// The one switched to last.
    #[serde(default)]
    pub active: Option<String>,
}

/// The parts of the sound's settings a profile never touches: the lists
/// themselves, and what decides which devices Windows has.
const SOUND_STAYS: [&str; 13] = ["channels_on", "clips", "clip_categories", "eq_saved", "mixes", "mic_name", "on", "own_devices", "guard", "stream", "second_mix", "voice_in_mixes", "clips_in_mixes"];
/// The same for one channel.
const CHANNEL_STAYS: [&str; 5] = ["name", "color", "icon", "in_mixes", "programs"];

fn without(value: &Value, keys: &[&str]) -> Value {
    let mut map = value.as_object().cloned().unwrap_or_default();
    map.retain(|key, _| !keys.contains(&key.as_str()));
    Value::Object(map)
}

fn only(value: &Value, keys: &[&str]) -> Value {
    Value::Object(keys.iter().filter_map(|key| Some((key.to_string(), value.get(key)?.clone()))).collect())
}

/// What a profile keeps of one settings file.
fn kept(covers: Covers, file: &str, now: &Value) -> Value {
    match (covers, file) {
        (Covers::Sound, _) => {
            let mut sound = without(now, &SOUND_STAYS);
            if let Some(channels) = sound.get_mut("channels").and_then(Value::as_array_mut) {
                channels.iter_mut().for_each(|channel| *channel = without(channel, &CHANNEL_STAYS));
            }
            sound
        }
        (Covers::Mouse, _) => only(now, &["dpi", "rate"]),
        (Covers::Lights, _) => without(&now["lighting"], &["place", "place_down"]),
        (Covers::Cooling, "cooling.json") => only(now, &["on", "assigned", "steady", "warnings"]),
        (Covers::Cooling, _) => without(now, &["before"]),
        (Covers::Camera, "camera-effects.json") => without(now, &["used", "offered", "preview_off"]),
        _ => now.clone(),
    }
}

fn laid_over(under: &mut Value, over: &Value) {
    if let (Some(under), Some(over)) = (under.as_object_mut(), over.as_object()) {
        under.extend(over.iter().map(|(key, value)| (key.clone(), value.clone())));
    }
}

/// A settings file with what a profile keeps of it put in.
fn merged(covers: Covers, file: &str, now: &Value, kept: &Value) -> Value {
    let mut new = if now.is_object() { now.clone() } else { Value::Object(Map::new()) };
    match (covers, file) {
        (Covers::Sound, _) => {
            laid_over(&mut new, &without(kept, &["channels"]));
            let wanted = |channel: &Value| kept["channels"].as_array().and_then(|all| all.iter().find(|has| has["serial"] == channel["serial"]));
            // Two things only one channel can be: where the profile says which, no other is.
            let said = |flag: &str| kept["channels"].as_array().is_some_and(|all| all.iter().any(|channel| channel[flag] == true));
            let alone: Vec<&str> = ["usual", "the_rest"].into_iter().filter(|flag| said(flag)).collect();
            let channels = new.get_mut("channels").and_then(Value::as_array_mut);
            for channel in channels.into_iter().flatten() {
                for flag in &alone {
                    channel[*flag] = Value::Bool(false);
                }
                if let Some(wanted) = wanted(channel) {
                    laid_over(channel, wanted);
                }
            }
        }
        (Covers::Lights, _) => laid_over(&mut new["lighting"], kept),
        (Covers::Cooling, "cooling.json") => {
            laid_over(&mut new, &without(kept, &["assigned"]));
            // A fan whose preset has been removed since keeps the one it has.
            let there = |id: &Value| now["presets"].as_array().is_some_and(|all| all.iter().any(|preset| preset["id"] == *id));
            let wanted: Map<String, Value> = kept["assigned"].as_object().into_iter().flatten().filter(|(_, id)| there(id)).map(|(fan, id)| (fan.clone(), id.clone())).collect();
            let steady = |fan: &String| kept["steady"].as_array().is_some_and(|all| all.iter().any(|has| has == fan));
            if let Some(assigned) = new.get_mut("assigned").and_then(Value::as_object_mut) {
                assigned.retain(|fan, _| !steady(fan));
                assigned.extend(wanted);
            }
        }
        (Covers::Camera, "camera-settings.json") => {
            // Another camera's settings stay.
            for (camera, settings) in kept["cameras"].as_object().into_iter().flatten() {
                new.as_object_mut().map(|new| new.entry("cameras").or_insert_with(|| Value::Object(Map::new()))).and_then(Value::as_object_mut).map(|all| all.insert(camera.clone(), settings.clone()));
            }
        }
        (Covers::Mouse | Covers::Controllers, _) => {
            let set: Map<String, Value> = kept.as_object().into_iter().flatten().filter(|(_, value)| !value.is_null()).map(|(key, value)| (key.clone(), value.clone())).collect();
            laid_over(&mut new, &Value::Object(set));
        }
        _ => laid_over(&mut new, kept),
    }
    new
}

fn key(covers: Covers, file: &str) -> String {
    format!("{}/{file}", covers.name())
}

fn gathered(covers: &[Covers], hands: &Hands) -> std::collections::BTreeMap<String, Value> {
    covers.iter().flat_map(|covers| covers.files().iter().map(|file| (key(*covers, file), kept(*covers, file, &hands.now(file))))).filter(|(_, value)| !value.is_null()).collect()
}

/// A name as it is kept: trimmed, 24 letters at most.
pub fn named(typed: &str) -> Option<String> {
    let name: String = typed.trim().chars().take(24).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

impl Profiles {
    pub fn load(dir: &Path) -> Profiles {
        std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join(format!("{FILE}.part"));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join(FILE));
        }
        crate::changes::ring();
    }

    pub fn taken(&self, name: &str) -> bool {
        self.all.iter().any(|profile| profile.name.eq_ignore_ascii_case(name))
    }

    /// The profile in use goes along with what the user changes: it is
    /// brought up to date before another takes its place.
    fn keep_active(&mut self, hands: &Hands) {
        let active = self.active.clone();
        if let Some(profile) = self.all.iter_mut().find(|profile| Some(&profile.name) == active.as_ref()) {
            profile.sets = gathered(&profile.covers, hands);
        }
    }

    /// Keeps everything as it is now under a new name.
    pub fn add(&mut self, name: &str, covers: &[Covers], hands: &Hands) -> Result<(), String> {
        let name = named(name).ok_or("Give the profile a name.")?;
        if self.taken(&name) {
            return Err("There is already a profile with that name.".into());
        }
        if covers.is_empty() {
            return Err("Tick at least one setting.".into());
        }
        if self.all.len() >= MOST {
            return Err("That's as many profiles as there can be. Remove one first.".into());
        }
        self.keep_active(hands);
        self.all.push(Profile { sets: gathered(covers, hands), name: name.clone(), covers: covers.to_vec(), shortcut: None, at: None });
        self.active = Some(name);
        Ok(())
    }

    /// Keeps things as they are now in one there is.
    pub fn update(&mut self, name: &str, covers: &[Covers], hands: &Hands) {
        self.keep_active(hands);
        if let Some(profile) = self.all.iter_mut().find(|profile| profile.name == name) {
            (profile.sets, profile.covers) = (gathered(covers, hands), covers.to_vec());
            self.active = Some(name.to_string());
        }
    }

    pub fn rename(&mut self, name: &str, new: &str) -> bool {
        let Some(new) = named(new) else { return false };
        if !new.eq_ignore_ascii_case(name) && self.taken(&new) {
            return false;
        }
        for profile in self.all.iter_mut().filter(|profile| profile.name == name) {
            profile.name = new.clone();
        }
        if self.active.as_deref() == Some(name) {
            self.active = Some(new);
        }
        true
    }

    pub fn remove(&mut self, name: &str) {
        self.all.retain(|profile| profile.name != name);
        if self.active.as_deref() == Some(name) {
            self.active = None;
        }
    }
}

/// Switches to a profile. All of it is one change, and one undo.
pub fn switch(name: &str, hands: &mut Hands) -> Result<(), String> {
    let _switching = crate::log::doing("switching profile", std::time::Duration::from_secs(3));
    crate::log::say("profile", &format!("switching to {name}"));
    let mut profiles = Profiles::load(hands.dir);
    // What was changed while the one in use was in use is its own.
    profiles.keep_active(hands);
    let profile = profiles.all.iter().find(|profile| profile.name == name).cloned().ok_or("That profile isn't there anymore.")?;
    let mut wanted: Vec<(String, Value, Value)> = Vec::new();
    for covers in &profile.covers {
        for file in covers.files() {
            let Some(kept) = profile.sets.get(&key(*covers, file)) else { continue };
            // Lights and cooling share a file: the second goes on from the first.
            match wanted.iter_mut().find(|(has, _, _)| has == file) {
                Some((_, _, new)) => *new = merged(*covers, file, new, kept),
                None => {
                    let now = hands.now(file);
                    let new = merged(*covers, file, &now, kept);
                    wanted.push((file.to_string(), now, new));
                }
            }
        }
    }
    let now = hands.now(FILE);
    let from = profiles.active.replace(name.to_string()).unwrap_or_default();
    let new = serde_json::to_value(&profiles).map_err(|err| err.to_string())?;
    // Last, so that a profile is only said to be in use once it was set.
    wanted.push((FILE.to_string(), now, new));
    crate::changes::together("Profile", &from, name, wanted, hands)
}

/// Where it is kept which timed switch was done last, so each is done once.
const TIMES_FILE: &str = "profile-times.txt";
/// Whether any profile has a time of day: nothing is read or looked at otherwise.
static TIMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The days since 1970 began, for a date: so that yesterday is today less one.
fn day_number(year: i64, month: i64, day: i64) -> i64 {
    // (Counted in years that begin in March, so a leap day is a year's last.)
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// Today's number and the minutes since midnight, from the PC's own clock as `backup::clock` says it ("2026-12-27 21.05.09").
fn today(clock: &str) -> Option<(i64, u16)> {
    let mut parts = clock.split(['-', ' ', '.']).map(|part| part.parse::<i64>().ok());
    let (year, month, day, hour, minute) = (parts.next()??, parts.next()??, parts.next()??, parts.next()??, parts.next()??);
    Some((day_number(year, month, day), (hour * 60 + minute) as u16))
}

impl Profiles {
    /// The profile whose time of day came last, going by today's number
    /// and the minutes since midnight: its name, and that very moment
    /// (the day it fell on, and the minutes since that day's midnight).
    pub fn timed(&self, day: i64, minutes: u16) -> Option<(&str, Moment)> {
        let timed = || self.all.iter().filter_map(|profile| profile.at.map(|(hour, minute)| (u16::from(hour) * 60 + u16::from(minute), profile)));
        // Today's latest that has come; before the day's first, yesterday's last.
        let (on, (at, profile)) = match timed().filter(|(at, _)| *at <= minutes).max_by_key(|(at, _)| *at) {
            Some(came) => (day, came),
            None => (day - 1, timed().max_by_key(|(at, _)| *at)?),
        };
        Some((&profile.name, (on, at)))
    }
}

/// A day's number and the minutes since its midnight.
type Moment = (i64, u16);

/// The last moment a timed switch was done for, as it is kept.
fn done_at(dir: &Path) -> Option<Moment> {
    let text = std::fs::read_to_string(dir.join(TIMES_FILE)).ok()?;
    let mut parts = text.split_whitespace();
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn keep_done((day, minutes): Moment, dir: &Path) {
    let _ = breakerbox_core::write_whole(&dir.join(TIMES_FILE), format!("{day} {minutes}").as_bytes());
}

/// Whether a moment is still to be done: only one later than the last
/// done. So renaming or removing a profile never brings an older time back.
fn due(moment: Moment, done: Option<Moment>) -> bool {
    done.is_none_or(|done| moment > done)
}

/// Said when the times of day were changed: only times still to come
/// count from now on, so setting 10 PM in the afternoon doesn't switch
/// at once for last night's.
pub fn times_changed(dir: &Path, profiles: &Profiles) {
    TIMED.store(profiles.all.iter().any(|profile| profile.at.is_some()), std::sync::atomic::Ordering::Relaxed);
    // (This very minute counts as done: a time set for a minute ago doesn't switch now.)
    if let Some(now) = today(&crate::backup::clock()) {
        keep_done(now, dir);
    }
}

/// Switches to each profile at its time of day, for as long as the
/// program runs. A time that passed while the PC was off is made up for
/// at the start. Twice a minute the clock is looked at, and only while
/// a profile has a time.
pub fn keep_time(dir: std::path::PathBuf) {
    TIMED.store(Profiles::load(&dir).all.iter().any(|profile| profile.at.is_some()), std::sync::atomic::Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("profile times".into()).spawn(move || {
        loop {
            if TIMED.load(std::sync::atomic::Ordering::Relaxed)
                && let Some((day, minutes)) = today(&crate::backup::clock())
            {
                let profiles = Profiles::load(&dir);
                if let Some((name, moment)) = profiles.timed(day, minutes)
                    && due(moment, done_at(&dir))
                {
                    keep_done(moment, &dir);
                    if profiles.active.as_deref() != Some(name) {
                        crate::log::say("profile", &format!("time for {name}"));
                        ask(name);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
    });
}

/// What other parts of the program asked to be switched to: a
/// controller's button, a shortcut or the tray icon's menu.
static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn asked() -> std::sync::MutexGuard<'static, Vec<String>> {
    ASKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Asks for a switch, from any thread. The program's main thread does it.
pub fn ask(name: &str) {
    asked().push(name.to_string());
    crate::platform::wake_main();
}

/// Does what was asked for.
pub fn tend(hands: &mut Hands) {
    let last = std::mem::take(&mut *asked()).pop();
    if let Some(name) = last {
        let _ = switch(&name, hands);
    }
}

/// Whether something is asked for: a quick look, for a pulse that comes several times a second.
pub fn waiting() -> bool {
    !asked().is_empty()
}

/// Has the profiles' shortcuts be the ones Windows tells about.
#[cfg(windows)]
pub fn shortcuts(profiles: &Profiles) {
    use crate::hotkeys::Keys;
    static KEYS: std::sync::OnceLock<Keys> = std::sync::OnceLock::new();
    static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let with: Vec<(String, Shortcut)> = profiles.all.iter().filter_map(|profile| Some((profile.name.clone(), profile.shortcut?))).collect();
    if with.is_empty() && KEYS.get().is_none() {
        return;
    }
    *NAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = with.iter().map(|(name, _)| name.clone()).collect();
    let keys = KEYS.get_or_init(|| {
        Keys::start(|number| {
            let name = NAMES.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).get(number).cloned();
            if let Some(name) = name {
                ask(&name);
            }
        })
    });
    keys.want(with.into_iter().enumerate().map(|(number, (_, shortcut))| (number, shortcut)).collect());
}

#[cfg(not(windows))]
pub fn shortcuts(_: &Profiles) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::tests::Made;
    use crate::micout::{Channel, MicOut};
    use breakerbox_core::{Lighting, Reply, Request};

    #[test]
    fn a_profile_sets_what_it_covers_and_undoing_it_puts_everything_back() {
        let dir = std::env::temp_dir().join(format!("breakerbox-profiles-{}", std::process::id()));
        let turn = crate::changes::for_a_test(dir.clone());
        let made = Made::new(&dir);
        let mut hands = made.hands();
        let lights = |hands: &Hands| match hands.engine.ask(Request::Cooling) {
            Reply::Cooling(cooling) => cooling.lighting,
            _ => panic!("no lights"),
        };
        let mut set = made.micout.set();
        set.channels[0].level = 80;
        made.micout.change(set);
        hands.engine.ask(Request::CoolingLights { lighting: Lighting { all: [255, 0, 0], ..Lighting::default() } });
        let mut profiles = Profiles::default();
        profiles.add(" Gaming ", &[Covers::Sound, Covers::Lights], &hands).unwrap();
        assert!(profiles.add("gaming", &[Covers::Sound], &hands).is_err() && profiles.add("Empty", &[], &hands).is_err() && profiles.add(" ", &[Covers::Sound], &hands).is_err());
        // Not the one in use: what is changed now isn't its own.
        profiles.active = None;
        profiles.save(&dir);

        // Since then: another volume, another color, a channel more, a sound less, and another mouse speed.
        let mut set = made.micout.set();
        set.channels[0].level = 20;
        set.channels.push(Channel { serial: "NEW".into(), level: 55, ..Channel::new("New one") });
        let clips = set.clips.len();
        set.clips.clear();
        made.micout.change(set);
        hands.engine.ask(Request::CoolingLights { lighting: Lighting { all: [0, 0, 255], ..Lighting::default() } });
        crate::changes::settle_now();
        let before = crate::changes::all().len();

        switch("Gaming", &mut hands).unwrap();
        let set = made.micout.set();
        assert_eq!((set.channels[0].level, lights(&hands).all), (80, [255, 0, 0]));
        assert_eq!((set.channels.len(), set.channels.last().unwrap().level, set.clips.len()), (3, 55, 0), "a profile adds and removes nothing ({clips} sounds before)");
        assert_eq!(crate::changes::all().len(), before + 1, "one change for all of it");
        crate::changes::settle_now();
        assert_eq!(crate::changes::all().len(), before + 1);

        crate::changes::turn(crate::changes::next_undo().unwrap(), &mut hands).unwrap();
        assert_eq!((made.micout.set().channels[0].level, lights(&hands).all), (20, [0, 0, 255]));
        assert!(switch("Not there", &mut hands).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        drop(turn);
    }

    #[test]
    fn a_profile_remembers_what_was_changed_while_it_was_in_use() {
        let dir = std::env::temp_dir().join(format!("breakerbox-kept-{}", std::process::id()));
        let turn = crate::changes::for_a_test(dir.clone());
        let made = Made::new(&dir);
        let mut hands = made.hands();
        let level = |to: Option<u8>| {
            let mut set = made.micout.set();
            if let Some(to) = to {
                set.channels[0].level = to;
                made.micout.change(set.clone());
            }
            set.channels[0].level
        };
        level(Some(100));
        let mut profiles = Profiles::default();
        profiles.add("Main", &[Covers::Sound], &hands).unwrap();
        profiles.add("Main 2", &[Covers::Sound], &hands).unwrap();
        profiles.save(&dir);
        // Turned down in Main 2, and there and back again.
        level(Some(0));
        switch("Main", &mut hands).unwrap();
        assert_eq!(level(None), 100);
        switch("Main 2", &mut hands).unwrap();
        assert_eq!(level(None), 0, "what was changed in Main 2 was forgotten");
        // Undone, Main is in use again as it was; and what is changed there stays Main's.
        crate::changes::turn(crate::changes::next_undo().unwrap(), &mut hands).unwrap();
        assert_eq!((level(None), Profiles::load(&dir).active.as_deref()), (100, Some("Main")));
        level(Some(70));
        switch("Main 2", &mut hands).unwrap();
        assert_eq!(level(None), 0);
        switch("Main", &mut hands).unwrap();
        assert_eq!(level(None), 70);
        let _ = std::fs::remove_dir_all(&dir);
        drop(turn);
    }

    #[test]
    fn a_fan_keeps_its_preset_when_the_profiles_is_gone() {
        let now = serde_json::json!({"on": true, "presets": [{"id": 1}, {"id": 2}], "assigned": {"A": 1, "B": 2, "C": 1}, "steady": [], "names": {"A": "Back"}});
        let kept = serde_json::json!({"on": true, "assigned": {"A": 2, "B": 9}, "steady": ["C"], "warnings": []});
        let new = merged(Covers::Cooling, "cooling.json", &now, &kept);
        assert_eq!(new["assigned"], serde_json::json!({"A": 2, "B": 2}));
        assert_eq!(new["names"]["A"], "Back");
    }

    #[test]
    fn each_profile_with_a_time_of_day_is_switched_to_when_that_time_has_come() {
        let timed = |name: &str, at| Profile { name: name.into(), covers: vec![Covers::Lights], sets: Default::default(), shortcut: None, at };
        let profiles = Profiles { all: vec![timed("Day", Some((8, 0))), timed("Night", Some((22, 30))), timed("Stream", None)], active: None };
        let said = |day, hour: u16, minute: u16| profiles.timed(day, hour * 60 + minute).map(|(name, moment)| (name.to_string(), moment));
        assert_eq!(said(100, 9, 0), Some(("Day".into(), (100, 480))));
        assert_eq!(said(100, 22, 29).unwrap().0, "Day");
        assert_eq!(said(100, 22, 30), Some(("Night".into(), (100, 1350))));
        // Before the day's first, last night's still stands, and is the same moment as it was then.
        assert_eq!(said(101, 7, 59), Some(("Night".into(), (100, 1350))));
        // Each moment is done once. With Night removed at 11 PM, Day's morning isn't done over.
        assert!(due((100, 1350), Some((100, 480))) && !due((100, 1350), Some((100, 1350))) && !due((100, 480), Some((100, 1350))) && due((100, 480), None));
        let dir = std::env::temp_dir().join(format!("breakerbox-times-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(done_at(&dir), None);
        keep_done((100, 1350), &dir);
        assert_eq!(done_at(&dir), Some((100, 1350)));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Profiles { all: vec![timed("Stream", None)], active: None }.timed(100, 600), None);
        // The clock, read: the last day of February in a leap year, and the day after.
        assert_eq!(today("2028-02-29 21.05.09"), Some((day_number(2028, 3, 1) - 1, 21 * 60 + 5)));
        assert_eq!((day_number(1970, 1, 1), day_number(2026, 12, 31), day_number(2027, 1, 1)), (0, 20818, 20819));
        assert_eq!(today("not a clock"), None);
    }

    #[test]
    fn names_are_kept_apart_and_the_one_in_use_goes_along() {
        let profile = |name: &str| Profile { name: name.into(), covers: vec![Covers::Sound], sets: Default::default(), shortcut: None, at: None };
        let mut profiles = Profiles { all: vec![profile("Work"), profile("Games")], active: Some("Work".into()) };
        assert!(!profiles.rename("Work", "games") && !profiles.rename("Work", " ") && profiles.rename("Work", "Office"));
        assert_eq!(profiles.active.as_deref(), Some("Office"));
        profiles.remove("Office");
        assert_eq!((profiles.all.len(), profiles.active), (1, None));
    }
}
