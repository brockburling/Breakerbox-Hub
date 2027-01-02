//! Lights on other makers' gear (`breakerbox_gear`): keyboards, mice,
//! mats and headsets that are plugged in. They go with the lights of
//! everything else, unless one has a color of its own. Nothing is listed
//! anywhere while none is connected.
//!
//! A thread of its own finds them and paints them: each at the pace it
//! can take, and only when its look changes.

use breakerbox_core::Lighting;
use breakerbox_cooling::layers::Layer;
use breakerbox_gear::{Kind, Lit};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How often what is plugged in, and what else is running, is looked at.
const LOOK: Duration = Duration::from_secs(4);
/// Devices with pages and keepers of their own in Breakerbox.
const ELSEWHERE: [(u16, u16); 5] = [(0x1B1C, 0x0C3F), (0x1B1C, 0x0C1E), (0x1B1C, 0x1BD4), (0x046D, 0xC53A), (0x26CE, 0x01A2)];

/// One connected device, as the pages show it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gear {
    /// What it goes by in the lighting: the same every time it is plugged in.
    pub key: String,
    pub name: String,
    pub kind: Kind,
    /// What is in the way, if anything is.
    pub says: Option<String>,
    /// The program that has it, if one does.
    pub held_by: Option<&'static str>,
    /// It can follow a moving effect; one that can't gets the steady color.
    pub moves: bool,
    /// There are other ways to light it, to be tried where its colors aren't seen.
    pub can_try: bool,
}

struct Wanted {
    lighting: Lighting,
    layers: Vec<Layer>,
    /// The clock the effects run by.
    began: Instant,
    /// One fan is being shown alone.
    dark: bool,
}

#[derive(Default)]
struct Desk {
    wanted: Mutex<Option<Wanted>>,
    changed: Condvar,
    gear: Mutex<Vec<Gear>>,
    /// The ones that aren't lit, and why, for "Copy PC details".
    unlit: Mutex<Vec<(String, String)>>,
    /// The program is ending; and every device has its own look again.
    ending: std::sync::atomic::AtomicBool,
    ended: std::sync::atomic::AtomicBool,
}

static DESK: OnceLock<Desk> = OnceLock::new();

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What is connected right now.
pub fn look() -> Vec<Gear> {
    DESK.get().map(|desk| held(&desk.gear).clone()).unwrap_or_default()
}

/// Known devices that aren't lit, each with the reason.
pub fn unlit() -> Vec<(String, String)> {
    DESK.get().map(|desk| held(&desk.unlit).clone()).unwrap_or_default()
}

/// How the reason starts for one that another program has.
#[cfg(windows)]
const LEFT_TO: &str = "left to";

/// How the lights are to be. Told by the engine whenever it goes over them.
pub fn follow(lighting: &Lighting, began: Instant, dark: bool) {
    let Some(desk) = DESK.get() else { return };
    let mut wanted = held(&desk.wanted);
    if wanted.as_ref().is_none_or(|has| has.lighting != *lighting || has.dark != dark) {
        *wanted = Some(Wanted { lighting: lighting.clone(), layers: crate::engine::layers_of(lighting), began, dark });
        desk.changed.notify_all();
    }
}

/// Gives every device its own look back, where it has one, before the program is gone.
pub fn end() {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(desk) = DESK.get() else { return };
    desk.ending.store(true, Relaxed);
    desk.changed.notify_all();
    let since = Instant::now();
    while !desk.ended.load(Relaxed) && since.elapsed() < Duration::from_millis(800) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The program that has a device's lights itself, if one is running.
pub fn holder(key: &str, running: &[String]) -> Option<&'static str> {
    let runs = |word: &str| running.iter().any(|name| name.to_lowercase().contains(word));
    let all: [(&str, &str); 2] = [("openrgb", "OpenRGB"), ("signalrgb", "SignalRGB")];
    let own: &[(&str, &str)] = match key.split(':').nth(1) {
        Some("1532") => &[("razer synapse", "Razer Synapse"), ("razerappengine", "Razer Synapse"), ("razer central", "Razer Synapse")],
        Some("046d") => &[("lghub_agent", "G HUB")],
        Some("1b1c") => &[("icue", "iCUE")],
        Some("3142") => &[("fifine", "fifine Genie")],
        Some("0cf2") => &[("l-connect", "L-Connect")],
        Some("1038") => &[("steelseriesgg", "SteelSeries GG"), ("steelseriesengine", "SteelSeries GG")],
        Some("054c") => &[("ds4windows", "DS4Windows")],
        Some("1e71") => &[("nzxt cam", "NZXT CAM")],
        Some("1e7d") => &[("roccat", "ROCCAT Swarm"), ("turtle beach swarm", "Swarm II")],
        Some("03f0" | "0951") => &[("ngenuity", "HyperX NGENUITY")],
        Some("048d") => &[("rgbfusion", "RGB Fusion"), ("gcc", "Gigabyte Control Center")],
        Some("046a") => &[("cherry", "CHERRY Utility"), ("iot_driver", "the keyboard's own app")],
        Some("2516") => &[("masterplus", "MasterPlus"), ("masterctrl", "MasterCTRL")],
        Some("10f5") => &[("turtle beach swarm", "Swarm II")],
        Some("258a" | "22d4") => &[("glorious core", "Glorious CORE")],
        Some("3151" | "05ac" | "0461" | "0db0" | "145f" | "2ea8" | "3299" | "331a" | "347a" | "374a" | "379a" | "38a9" | "38ee" | "39ab" | "4353") => &[("iot_driver", "the keyboard's own app")],
        Some("0b05") => &[("armourycrate", "Armoury Crate"), ("lightingservice", "ASUS LightingService")],
        _ => &[],
    };
    all.iter().chain(own).find(|(word, _)| runs(word)).map(|(_, name)| *name)
}

/// The colors a device has from one side to the other, `across` of them, `seconds` in: for a picture of it.
pub fn preview(lighting: &Lighting, key: &str, across: usize, seconds: f32, moves: bool) -> Vec<[u8; 3]> {
    let spots: Vec<(f32, f32)> = (0..across).map(|at| ((at as f32 + 0.5) / across as f32, 0.5)).collect();
    let wanted = Wanted { lighting: Lighting { brightness: 100, ..lighting.clone() }, layers: crate::engine::layers_of(lighting), began: Instant::now(), dark: false };
    colors(&wanted, key, &spots, seconds, moves, false)
}

/// Each light's color `seconds` in.
/// `keyboard`: its lights are keys, lit one by one where an effect goes by the keys pressed.
fn colors(wanted: &Wanted, key: &str, spots: &[(f32, f32)], seconds: f32, moves: bool, keyboard: bool) -> Vec<[u8; 3]> {
    let lighting = &wanted.lighting;
    if lighting.off || wanted.dark {
        return vec![[0; 3]; spots.len()];
    }
    let own = lighting.each.get(key).copied();
    let speed = if lighting.speed == 0 { 3 } else { lighting.speed };
    let bright = u16::from(lighting.brightness.min(100));
    spots
        .iter()
        .map(|spot| {
            let color = if moves {
                let at = if keyboard { breakerbox_cooling::own::Spot::on_keyboard(*spot, spots.len()) } else { (*spot).into() };
                breakerbox_cooling::layers::stack_any(&wanted.layers, &[key], seconds, at)
                    .unwrap_or_else(|| breakerbox_cooling::effects::color_on(crate::engine::effect_of(lighting.effect), own.unwrap_or(lighting.all), seconds, at, speed))
            } else {
                // The steady color: its own, or everything's, or a made effect's first.
                own.unwrap_or_else(|| lighting.own.as_ref().and_then(|made| made.colors.first()).map_or(lighting.all, |(_, [red, green, blue, _])| [*red, *green, *blue]))
            };
            color.map(|part| (u16::from(part) * bright / 100) as u8)
        })
        .collect()
}

struct Held {
    key: String,
    lit: Box<dyn Lit>,
    shown: Option<Vec<[u8; 3]>>,
    at: Option<Instant>,
    /// A device that didn't take a look is left be until the next look around.
    trouble: Option<String>,
    /// Times in all it hasn't taken a look.
    failed: u32,
    /// It was unplugged while Breakerbox had it open: that way in is dead, even once it is back.
    gone: bool,
}

/// What a device that was unplugged says.
const GONE: &str = "Gone";

/// The file with the way each device is lit, where the usual one wasn't seen.
const WAYS: &str = "light-ways.json";

/// A Logitech device's product number, from what it goes by.
fn product(key: &str) -> Option<u16> {
    u16::from_str_radix(key.strip_prefix("gear:046d:")?, 16).ok()
}

fn ways() -> std::collections::BTreeMap<String, usize> {
    std::fs::read_to_string(breakerbox_core::settings_dir().join(WAYS)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Tries one of the ways to light a device, in that way's own color; `None` ends that.
pub fn try_way(key: &str, way: Option<usize>) {
    if let Some(pid) = product(key) {
        crate::log::say("lights", &format!("{key}: {}", way.map_or_else(|| "the test is over".to_string(), |way| format!("trying way {}", way + 1))));
        breakerbox_gear::logitech::try_way(pid, way);
        wake();
    }
}

/// The page with the test is still open.
pub fn still_trying(key: &str, way: usize) {
    if let Some(pid) = product(key) {
        breakerbox_gear::logitech::try_way(pid, Some(way));
    }
}

/// The user saw this one: it is used from now on.
pub fn use_way(key: &str, way: usize) {
    let Some(pid) = product(key) else { return };
    crate::log::say("lights", &format!("{key}: way {} was seen, and is used from now on", way + 1));
    breakerbox_gear::logitech::use_way(pid, way);
    try_way(key, None);
    let mut all = ways();
    all.insert(key.to_string(), way);
    if let Ok(text) = serde_json::to_string_pretty(&all)
        && let Err(why) = breakerbox_core::write_whole(&breakerbox_core::settings_dir().join(WAYS), text.as_bytes())
    {
        crate::log::say("lights", &format!("{WAYS} couldn't be written: {why}"));
    }
}

/// Has the lights looked at now.
fn wake() {
    if let Some(desk) = DESK.get() {
        let _wanted = held(&desk.wanted);
        desk.changed.notify_all();
    }
}

/// Starts looking for gear. `pretend` puts one of each family there, for pictures.
pub fn start(pretend: bool) {
    if DESK.set(Desk::default()).is_err() {
        return;
    }
    if !pretend {
        for (key, way) in ways() {
            if let Some(pid) = product(&key) {
                breakerbox_gear::logitech::use_way(pid, way);
            }
        }
    }
    let _ = std::thread::Builder::new().name("desk lights".into()).spawn(move || {
        let Some(desk) = DESK.get() else { return };
        let mut held_gear: Vec<Held> = Vec::new();
        let mut refused: Vec<String> = Vec::new();
        let mut looked: Option<Instant> = None;
        let mut running: Vec<String> = Vec::new();
        if pretend {
            held_gear = breakerbox_gear::pretend::one_of_each().into_iter().map(|(key, lit)| Held { key: format!("gear:{key}"), lit, shown: None, at: None, trouble: None, failed: 0, gone: false }).collect();
        }
        loop {
            if desk.ending.load(std::sync::atomic::Ordering::Relaxed) {
                held_gear.iter_mut().for_each(|one| one.lit.let_go());
                desk.ended.store(true, std::sync::atomic::Ordering::Relaxed);
                return;
            }
            if looked.is_none_or(|at| at.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                if !pretend {
                    find(&mut held_gear, &mut refused, &mut running);
                }
                for one in &mut held_gear {
                    one.trouble = None;
                }
            }
            let mut sooner = LOOK;
            {
                let wanted = held(&desk.wanted);
                if let Some(wanted) = wanted.as_ref() {
                    let moving = wanted.lighting.effect != breakerbox_core::LightEffect::Steady || breakerbox_cooling::layers::moving(&wanted.layers);
                    if !held_gear.is_empty() && !pretend {
                        crate::engine::heed(&wanted.lighting);
                    }
                    let seconds = wanted.began.elapsed().as_secs_f32();
                    // The colors are worked out here, and sent once the lock is let go of.
                    let looks: Vec<Turn> = held_gear
                        .iter()
                        .map(|one| {
                            // One in trouble, or another program's, waits for the next look around.
                            if one.trouble.is_some() || holder(&one.key, &running).is_some() {
                                return Turn::Left;
                            }
                            let pace = Duration::from_millis(one.lit.pace());
                            let since = one.at.map_or(pace, |at| at.elapsed());
                            if since < pace { Turn::Soon(pace - since) } else { Turn::Show(colors(wanted, &one.key, one.lit.spots(), seconds, one.lit.moves(), one.lit.kind() == Kind::Keyboard)) }
                        })
                        .collect();
                    drop_and_show(&mut held_gear, looks, moving, &mut sooner);
                }
            }
            let now: Vec<Gear> = held_gear
                .iter()
                .map(|one| (one, holder(&one.key, &running)))
                .map(|(one, held_by)| Gear { key: one.key.clone(), name: one.lit.name().to_string(), kind: one.lit.kind(), moves: one.lit.moves(), can_try: one.lit.can_try(), held_by, says: held_by.map(|app| format!("Paused while {app} is running.")).or_else(|| one.trouble.clone()).or_else(|| one.lit.needs().map(str::to_string)) })
                .collect();
            let mut listed = held(&desk.gear);
            if *listed != now {
                *listed = now;
            }
            drop(listed);
            // With nothing plugged in only the next look around is waited for.
            let wait = if held_gear.is_empty() { LOOK } else { sooner };
            let wanted = held(&desk.wanted);
            let _ = desk.changed.wait_timeout(wanted, wait);
        }
    });
}

/// What one device is to do this time.
enum Turn {
    /// Nothing until the next look around.
    Left,
    /// It has just been told: again after this long.
    Soon(Duration),
    Show(Vec<[u8; 3]>),
}

fn drop_and_show(gear: &mut [Held], looks: Vec<Turn>, moving: bool, sooner: &mut Duration) {
    for (one, look) in gear.iter_mut().zip(looks) {
        let look = match look {
            Turn::Left => continue,
            Turn::Soon(left) => {
                *sooner = (*sooner).min(left);
                continue;
            }
            Turn::Show(look) => look,
        };
        if moving && one.lit.moves() {
            *sooner = (*sooner).min(Duration::from_millis(one.lit.pace()));
        }
        if one.shown.as_ref() == Some(&look) {
            // Most keep a look. Some have to hear it again now and then.
            let Some(again) = one.lit.again().map(Duration::from_millis) else { continue };
            let left = again.saturating_sub(one.at.map_or(again, |at| at.elapsed()));
            if !left.is_zero() {
                *sooner = (*sooner).min(left);
                continue;
            }
        }
        one.at = Some(Instant::now());
        let _showing = crate::log::doing(&format!("sending colors to {}", one.lit.name()), Duration::from_millis(700));
        let done = one.lit.show(&look);
        if let Some(note) = one.lit.note() {
            crate::log::say("lights", &note);
        }
        match done {
            Ok(()) => one.shown = Some(look),
            Err(why) => {
                // (Every few seconds for as long as it lasts: the first few say it all.)
                one.failed += 1;
                if one.failed <= 3 || one.failed.is_multiple_of(50) {
                    crate::log::say("lights", &format!("{} ({}) isn't taking colors ({} times): {why}", one.lit.name(), one.key, one.failed));
                }
                let why = why.split(" (").next().unwrap_or_default();
                one.shown = None;
                one.trouble = Some(if why.contains(GONE) { "The connection to this device was lost. Breakerbox is trying again.".to_string() } else { format!("This device isn't taking colors: {why}.") });
                one.gone = why.contains(GONE);
            }
        }
    }
}

/// Whether each microphone is muted in Windows, written to the log when
/// that changes. Only read, never set: Breakerbox mutes no microphone in
/// Windows. A microphone with a mute button of its own can go quiet with
/// nobody touching it; the log then says when, and whether Windows saw it,
/// beside what was plugged in or unplugged at that time.
#[cfg(windows)]
fn note_mics() {
    for mic in breakerbox_audio::endpoints().unwrap_or_default().iter().filter(|one| one.flow == breakerbox_audio::Flow::Records) {
        if let Ok(level) = mic.level() {
            crate::log::stands(&format!("microphone {}", mic.name), if level.muted { "muted in Windows" } else { "not muted in Windows" });
        }
    }
}

/// Takes in what has been plugged in, and lets go of what is gone.
#[cfg(windows)]
fn find(gear: &mut Vec<Held>, refused: &mut Vec<String>, running: &mut Vec<String>) {
    use breakerbox_devices::{Lister, WindowsLister};
    let _looking = crate::log::doing("looking for lit devices", Duration::from_secs(3));
    let (here, plugged) = breakerbox_gear::look_all(|vid, pid| ELSEWHERE.contains(&(vid, pid)));
    crate::log::devices(plugged.into_iter());
    note_mics();
    let key = |found: &breakerbox_gear::Found| format!("gear:{:04x}:{:04x}", found.vid, found.pid);
    gear.retain(|one| !one.key.starts_with("gear:") || (!one.gone && here.iter().any(|found| key(found) == one.key)));
    elsewhere(gear);
    // One that can't be lit isn't asked again until it is plugged in anew.
    refused.retain(|path| here.iter().any(|found| &found.path == path));
    if let Some(desk) = DESK.get() {
        // The ones left alone for another program are told anew each time.
        held(&desk.unlit).retain(|(one, why)| !why.starts_with(LEFT_TO) && here.iter().any(|found| key(found) == *one));
    }
    if here.is_empty() {
        return;
    }
    *running = WindowsLister.running();
    for found in &here {
        let key = key(found);
        if gear.iter().any(|one| one.key == key) || refused.contains(&found.path) {
            continue;
        }
        if let Some(app) = holder(&key, running) {
            crate::log::stands(&format!("lights {key}"), &format!("left to {app}, which is running"));
            if let Some(desk) = DESK.get() {
                held(&desk.unlit).push((key, format!("{LEFT_TO} {app}")));
            }
            continue;
        }
        match breakerbox_gear::open(found) {
            Ok(lit) => {
                crate::log::say("lights", &format!("lighting {} ({key}), {} lights", lit.name(), lit.spots().len()));
                gear.push(Held { key, lit, shown: None, at: None, trouble: None, failed: 0, gone: false })
            }
            Err(why) => {
                // A wireless one that is asleep or off is asked again, and so is
                // one that was busy with something else.
                if why.starts_with("NoAnswer") {
                    static TIMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                    let times = TIMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if times < 3 || times.is_multiple_of(50) {
                        crate::log::say("lights", &format!("{key}: {why}"));
                    }
                }
                let why = why.split(" (").next().unwrap_or_default().to_string();
                if !why.contains("NotThere") && !why.starts_with("NoAnswer") {
                    refused.push(found.path.clone());
                }
                crate::log::stands(&format!("lights {key}"), &format!("not lit: {why}"));
                if let Some(desk) = DESK.get() {
                    let mut unlit = held(&desk.unlit);
                    unlit.retain(|(one, _)| *one != key);
                    unlit.push((key, why));
                }
            }
        }
    }
    for one in gear.iter() {
        let how = holder(&one.key, running).map_or_else(|| one.trouble.clone().unwrap_or_else(|| "lit".to_string()), |app| format!("paused while {app} is running"));
        crate::log::stands(&format!("lights {}", one.key), &how);
    }
    for one in gear.iter_mut().filter(|one| holder(&one.key, running).is_some()) {
        // Whatever the other program shows, Breakerbox says its colors again afterwards.
        one.shown = None;
    }
}

/// Lights that aren't devices in Windows' list: those of a box of fans
/// the cooling runs, which can only be lit through it. One that stopped
/// taking colors is let go of, and taken in again when it is back.
#[cfg(windows)]
fn elsewhere(gear: &mut Vec<Held>) {
    use crate::nzxtfans::LIGHTS_KEY;
    // Those on the home network the user has in the list and switched on.
    let wanted = crate::netlights::keys();
    gear.retain(|one| !one.key.starts_with(crate::netlights::START) || wanted.contains(&one.key));
    for key in wanted {
        if !gear.iter().any(|one| one.key == key)
            && let Some(lit) = crate::netlights::open(&key)
        {
            crate::log::say("lights", &format!("lighting {} ({}), {} lights", lit.name(), key.split(':').take(2).collect::<Vec<_>>().join(":"), lit.spots().len()));
            gear.push(Held { key, lit, shown: None, at: None, trouble: None, failed: 0, gone: false });
        }
    }
    gear.retain(|one| one.key != LIGHTS_KEY || (one.trouble.is_none() && crate::nzxtfans::lights_here()));
    if !gear.iter().any(|one| one.key == LIGHTS_KEY)
        && let Some(lit) = crate::nzxtfans::lights()
    {
        gear.push(Held { key: LIGHTS_KEY.to_string(), lit, shown: None, at: None, trouble: None, failed: 0, gone: false });
    }
}

#[cfg(not(windows))]
fn find(_: &mut Vec<Held>, _: &mut Vec<String>, _: &mut Vec<String>) {
    let _ = ELSEWHERE;
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::{LightEffect, LightLayer, OwnEffect, OwnPath};

    fn wanted(lighting: Lighting) -> Wanted {
        Wanted { layers: crate::engine::layers_of(&lighting), lighting, began: Instant::now(), dark: false }
    }

    #[test]
    fn gear_goes_with_everything_else_unless_it_has_a_color_of_its_own() {
        let spots = [(0.0, 0.5), (1.0, 0.5)];
        let plain = Lighting { all: [200, 100, 0], brightness: 50, ..Lighting::default() };
        assert_eq!(colors(&wanted(plain.clone()), "gear:a", &spots, 1.0, true, false), [[100, 50, 0]; 2]);
        let own = Lighting { each: [("gear:a".to_string(), [0, 0, 200])].into(), ..plain.clone() };
        assert_eq!((colors(&wanted(own.clone()), "gear:a", &spots, 1.0, true, false), colors(&wanted(own), "gear:b", &spots, 1.0, true, false)), (vec![[0, 0, 100]; 2], vec![[100, 50, 0]; 2]));
        assert_eq!(colors(&wanted(Lighting { off: true, ..plain.clone() }), "gear:a", &spots, 1.0, true, false), [[0; 3]; 2]);
        // An effect runs across its lights; gear that can't follow gets the steady color.
        let rainbow = Lighting { effect: LightEffect::Rainbow, ..plain.clone() };
        let moving = colors(&wanted(rainbow.clone()), "gear:a", &[(0.0, 0.5), (0.4, 0.5)], 1.0, true, false);
        assert_ne!(moving[0], moving[1]);
        assert_eq!(colors(&wanted(rainbow), "gear:a", &spots, 1.0, false, false), [[100, 50, 0]; 2]);
        let made = LightLayer { colors: vec![(0, [0, 200, 0, 255])], brightness: 100, millis: 1000, own: Some(OwnEffect { path: OwnPath::Across, ..OwnEffect::default() }), ..LightLayer::default() };
        assert_eq!(colors(&wanted(Lighting { own: Some(made), ..plain }), "gear:a", &spots, 1.0, false, false), [[0, 100, 0]; 2]);
    }

    #[test]
    fn only_logitech_has_ways_to_try() {
        assert_eq!((product("gear:046d:c08b"), product("gear:04d9:fc4d"), product("net:hue")), (Some(0xC08B), None, None));
    }

    #[test]
    fn a_makers_own_app_is_known_by_its_maker_and_leaves_the_rest_alone() {
        let running: Vec<String> = ["explorer", "RazerAppEngine"].map(String::from).into();
        assert_eq!((holder("gear:1532:0257", &running), holder("gear:3434:0110", &running)), (Some("Razer Synapse"), None));
        assert_eq!(holder("gear:3434:0110", &["OpenRGB".to_string()]), Some("OpenRGB"));
    }
}
