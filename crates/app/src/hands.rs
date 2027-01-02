//! Setting anything in Breakerbox from outside its own page, live: for
//! undoing a change, and for switching profiles. Each settings file's
//! part of the program is told the way its page tells it.

use crate::camera::{CamerasNow, Extra};
use crate::mouse::{MouseState, ProfileChange};
use breakerbox_core::Request;
use serde_json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Goes up each time something was set here: the window then reads again what it keeps a copy of.
pub static TURNED: AtomicU64 = AtomicU64::new(0);
/// What was set since the window last read: what is half done on a page
/// about something else stays as it is there.
static AREAS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// What was set since this was last asked.
pub fn turned_areas() -> Vec<String> {
    std::mem::take(&mut *AREAS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

pub struct Hands<'a> {
    pub engine: &'a crate::engine::Engine,
    pub mice: &'a dyn crate::mouse::Mice,
    pub cams: &'a mut dyn crate::camera::Cameras,
    pub micout: &'a dyn crate::micout::MicOut,
    pub card_fans: &'a crate::cardfans::CardFans,
    pub dir: &'a Path,
    /// Not there where there is no window: nothing asks for it then.
    pub autostart: Option<&'a crate::autostart::Autostart>,
    /// The real camera Windows is offered may be told. Not in a test run.
    pub real: bool,
}

fn parsed<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, String> {
    // By way of text, as the files are: a number then reads the same as from a file.
    serde_json::from_str(&value.to_string()).map_err(|_| "That setting can't be read anymore.".to_string())
}

/// A percentage as a level from 0 to 1.
fn level(value: &Value) -> Option<f32> {
    value.as_f64().map(|percent| (percent / 100.0) as f32)
}

/// What is in `new` and not the same in `now`.
fn differing<'v>(now: &'v Value, new: &'v Value) -> impl Iterator<Item = (&'v String, &'v Value)> {
    new.as_object().into_iter().flatten().filter(|(key, value)| now.get(key.as_str()) != Some(value))
}

const ASLEEP: &str = "The mouse isn't answering. Move the mouse, then try again.";

impl Hands<'_> {
    /// A settings file as it stands, also where it is only written a moment later.
    pub fn now(&self, area: &str) -> Value {
        if area == "micout.json" {
            return serde_json::to_string(&self.micout.set()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null);
        }
        std::fs::read_to_string(self.dir.join(area)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Object(Default::default()))
    }

    fn write(&self, file: &str, value: &Value) -> Result<(), String> {
        let text = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
        let part = self.dir.join(format!("{file}.part"));
        std::fs::create_dir_all(self.dir).and_then(|()| std::fs::write(&part, text)).and_then(|()| std::fs::rename(&part, self.dir.join(file))).map_err(|err| format!("That couldn't be saved: {err}."))
    }

    /// Makes `area` what `new` says, where it was `now`.
    pub fn set(&mut self, area: &str, now: &Value, new: &Value) -> Result<(), String> {
        self.set_one(area, now, new)?;
        let mut areas = AREAS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !areas.iter().any(|has| has == area) {
            areas.push(area.to_string());
        }
        drop(areas);
        TURNED.fetch_add(1, Relaxed);
        Ok(())
    }

    fn set_one(&mut self, area: &str, now: &Value, new: &Value) -> Result<(), String> {
        match area {
            "micout.json" => {
                crate::log::say("sound", "the next sound change comes from undo, redo, a profile or a restored backup");
                let mut new = new.clone();
                // From before the channels had a switch of their own.
                if new.get("channels_on").is_none() {
                    new["channels_on"] = new["on"].clone();
                }
                self.micout.change(parsed(&new)?);
            }
            "cooling.json" => match self.engine.ask(Request::Settings { text: new.to_string() }) {
                breakerbox_core::Reply::Error { message } => return Err(message),
                _ => return Ok(()),
            },
            "card-fans.json" => {
                if let Some(percent) = new["steady"].as_u64() {
                    self.card_fans.set_steady(percent.min(100) as u8);
                } else if let Some(preset) = new["preset"].as_u64() {
                    self.card_fans.set(Some((preset as u32, parsed(&new["points"])?)));
                } else {
                    self.card_fans.set(None);
                }
            }
            "mouse.json" => {
                let none = || "There's no earlier setting to go back to.".to_string();
                let gone = |key: &str| now.get(key).is_some_and(|had| !had.is_null()) && new.get(key).is_none_or(Value::is_null);
                if gone("dpi") || gone("rate") {
                    return Err(none());
                }
                for (key, value) in differing(now, new).filter(|(_, value)| !value.is_null()) {
                    match key.as_str() {
                        "dpi" => self.mice.set_dpi(value.as_u64().ok_or_else(none)? as u16),
                        "rate" => self.mice.set_rate(value.as_u64().ok_or_else(none)? as u8),
                        "live" => self.mice.set_own_memory(value.as_bool() == Some(false)),
                        _ => {}
                    }
                }
            }
            "camera-effects.json" => {
                // Read as at a start, so it is made sense of in one place.
                self.write(area, new)?;
                let (was, effects) = (self.cams.effects(), crate::camera::Effects::load(self.dir));
                self.cams.set_effects(effects.clone())?;
                if self.real {
                    let _ = breakerbox_vcam::feed::leave_format(effects.format());
                    let reshaped = (was.high, was.per_second) != (effects.high, effects.per_second);
                    #[cfg(windows)]
                    if effects.offered != was.offered || (effects.offered && reshaped) {
                        if reshaped && was.offered {
                            let _ = crate::vcam::offer(false);
                        }
                        crate::vcam::offer(effects.offered)?;
                    }
                    #[cfg(not(windows))]
                    let _ = reshaped;
                }
            }
            "camera-settings.json" => {
                let CamerasNow::Found(cameras) = self.cams.look() else { return Err("The camera isn't connected.".into()) };
                for camera in cameras {
                    let key = camera.path.to_lowercase();
                    let (was, is) = (&now["cameras"][&key], &new["cameras"][&key]);
                    for (setting, range) in &camera.settings {
                        let name = format!("{setting:?}");
                        let (was, is) = (&was["settings"][&name], &is["settings"][&name]);
                        if was != is {
                            // Never set before: as the camera came.
                            let (value, auto) = (is[0].as_i64().map_or(range.usual, |value| value as i32), is[1].as_bool().unwrap_or(range.can_auto));
                            self.cams.set(&camera.path, *setting, value, auto);
                        }
                    }
                    for (name, make) in [("anti_flicker", (|value: &Value| value.as_u64().map(|value| Extra::AntiFlicker(value as u8))) as fn(&Value) -> Option<Extra>), ("noise_reduction", |value| value.as_bool().map(Extra::NoiseReduction)), ("metering", |value| value.as_u64().map(|value| Extra::Metering(value as u8)))] {
                        if was[name] != is[name]
                            && let Some(extra) = make(&is[name])
                        {
                            self.cams.set_extra(&camera.path, extra);
                        }
                    }
                }
            }
            "headsets.json" => {
                use breakerbox_gear::headset::Set;
                if crate::headset::look().is_none() {
                    return Err("The headset isn't connected.".into());
                }
                for (_, chosen) in differing(now, new) {
                    let chosen: crate::headset::Chosen = parsed(chosen)?;
                    [chosen.sidetone.map(Set::Sidetone), chosen.auto_off.map(Set::AutoOff), chosen.bands.map(Set::Bands)].into_iter().flatten().for_each(crate::headset::set);
                }
            }
            "controllers.json" => {
                let mut keys: Vec<&String> = [now, new].into_iter().filter_map(Value::as_object).flat_map(|map| map.keys()).collect();
                keys.sort();
                keys.dedup();
                for key in keys.into_iter().filter(|key| now.get(key.as_str()) != new.get(key.as_str())) {
                    crate::pads::choose(key, new.get(key.as_str()).map_or_else(|| Ok(Default::default()), parsed)?);
                }
            }
            "phones.json" => {
                self.write(area, new)?;
                crate::phone::load(self.dir);
            }
            file if file.ends_with(".json") => self.write(file, new)?,
            "mouse-memory" => {
                if self.mice.look().state != MouseState::Here {
                    return Err(ASLEEP.into());
                }
                let mut jobs = Vec::new();
                for (key, value) in new.as_object().into_iter().flatten() {
                    match key.as_str() {
                        "speeds" => {
                            let [one, two, three, four, five, usual, shift] = parsed::<[u16; 7]>(value)?;
                            self.mice.set_speeds(breakerbox_mouse::buttons::Speeds { dpi: [one, two, three, four, five], usual: usual as u8, shift: shift as u8 });
                        }
                        "profile" => self.mice.set_profile(parsed(value)?),
                        button => {
                            let number: usize = button.strip_prefix("button ").and_then(|number| number.parse().ok()).unwrap_or(0);
                            jobs.push((number.saturating_sub(1), breakerbox_mouse::buttons::Job::read(parsed(value)?)));
                        }
                    }
                }
                if !jobs.is_empty() {
                    self.mice.set_buttons(jobs);
                }
            }
            "mouse-profiles" => {
                let mouse = self.mice.look();
                if mouse.state != MouseState::Here {
                    return Err(ASLEEP.into());
                }
                for (sector, name) in new.as_object().into_iter().flatten() {
                    let Ok(sector) = sector.parse::<u16>() else { continue };
                    let has = mouse.profiles.iter().any(|(has, _)| *has == sector);
                    self.mice.change_profiles(match name.as_str() {
                        None => ProfileChange::Remove(sector),
                        Some(name) if has => ProfileChange::Rename(sector, name.to_string()),
                        Some(name) => ProfileChange::PutBack(sector, name.to_string()),
                    });
                }
            }
            "key-remaps" => {
                let wanted = crate::remaps::heard(new["all"].as_str().unwrap_or_default()).ok_or("Those key remaps can't be read anymore.")?;
                crate::remaps::ask(&wanted)?;
                crate::remaps::note(self.dir, &wanted);
            }
            "start-with-windows" => {
                let Some(autostart) = self.autostart else { return Ok(()) };
                std::env::current_exe().and_then(|exe| autostart.set(new["on"] == true, &exe)).map_err(|err| format!("Windows wouldn't take the change: {err}."))?;
            }
            "volumes" => {
                for (whose, value) in new.as_object().into_iter().flatten() {
                    let Some(level) = level(value) else { continue };
                    if whose == "ears" { self.micout.ears_level(level) } else { self.micout.program_level(whose, level) }
                }
            }
            "saved-looks" => {
                for (name, look) in new.as_object().into_iter().flatten() {
                    let done = if look.is_null() { breakerbox_look::remove_named(self.dir, name) } else { breakerbox_look::save_named(self.dir, name, &parsed(look)?) };
                    done.map_err(|err| format!("That couldn't be saved: {err}."))?;
                }
            }
            _ => return Err("That can't be undone.".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::mouse::Mice;
    use serde_json::json;
    use std::path::PathBuf;

    /// A made-up PC to set things on.
    pub struct Made {
        pub engine: crate::engine::Engine,
        pub mice: crate::mouse::Sample,
        pub micout: crate::micout::Sample,
        pub card_fans: crate::cardfans::CardFans,
        dir: PathBuf,
    }

    struct Nothing;
    impl breakerbox_devices::Lister for Nothing {
        fn present(&self) -> Vec<breakerbox_devices::Present> {
            Vec::new()
        }
        fn running(&self) -> Vec<String> {
            Vec::new()
        }
    }

    impl Made {
        pub fn new(dir: &Path) -> Made {
            Made { engine: crate::engine::spawn(std::sync::Arc::new(Nothing), Vec::new(), None, Some(dir.to_path_buf())), mice: Default::default(), micout: Default::default(), card_fans: crate::cardfans::CardFans::sample(), dir: dir.to_path_buf() }
        }

        pub fn hands(&self) -> Hands<'_> {
            // Cameras of their own, for as long as the test program runs.
            let cams: &mut crate::camera::Sample = Box::leak(Box::default());
            Hands { engine: &self.engine, mice: &self.mice, cams, micout: &self.micout, card_fans: &self.card_fans, dir: &self.dir, autostart: None, real: false }
        }
    }

    #[test]
    fn each_part_of_the_program_is_told_live() {
        let dir = std::env::temp_dir().join(format!("breakerbox-hands-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let made = Made::new(&dir);
        let mut hands = made.hands();
        // Sound: one channel's level.
        let now = hands.now("micout.json");
        let mut new = now.clone();
        new["channels"][0]["level"] = json!(35);
        hands.set("micout.json", &now, &new).unwrap();
        assert_eq!(crate::micout::MicOut::set(&made.micout).channels[0].level, 35);
        assert_eq!(hands.now("micout.json"), new, "read back as it was set");
        // The lights, through the engine, which keeps its file itself.
        hands.engine.ask(Request::CoolingWarnings { warnings: vec![breakerbox_core::Warning { sensor: "cpu".into(), at: 90.0, fans_full: false }] });
        let now = hands.now("cooling.json");
        let mut new = now.clone();
        new["lighting"]["brightness"] = json!(15);
        hands.set("cooling.json", &now, &new).unwrap();
        let breakerbox_core::Reply::Cooling(cooling) = hands.engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!((cooling.lighting.brightness, cooling.warnings.len()), (15, 1));
        assert_eq!(hands.now("cooling.json"), new);
        assert!(hands.set("cooling.json", &new, &json!({"on": "what"})).is_err());
        // The mouse's own memory, the card's fans, a camera that was never set.
        hands.set("mouse-memory", &json!({}), &json!({"button 5": [0x80, 1, 0, 4], "speeds": [400, 800, 1200, 1600, 3200, 2, 0]})).unwrap();
        assert_eq!((made.mice.look().buttons[4].bytes(), made.mice.look().speeds.unwrap().usual), ([0x80, 1, 0, 4], 2));
        hands.set("mouse-profiles", &json!({}), &json!({"2": null, "1": "First"})).unwrap();
        assert_eq!(made.mice.look().profiles, [(1, "First".to_string())]);
        hands.set("card-fans.json", &json!({}), &json!({"steady": 55})).unwrap();
        assert_eq!(made.card_fans.look().steady, Some(55));
        assert!(hands.set("mouse.json", &json!({"dpi": 800}), &json!({"dpi": null})).is_err(), "there was no speed before");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
