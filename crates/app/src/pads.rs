//! Everything with buttons that isn't a keyboard or a mouse: game
//! controllers (Xbox, PlayStation, and any other Windows lists, the ones
//! made for accessibility included), Stream Decks and MIDI gear. Each
//! button does what the user gave it (`actions`), kept in
//! `controllers.json` by what the device is.
//!
//! Controllers are only listened to: games get everything they send as
//! before. One nobody gave anything to do is not even listened to,
//! except while the Controller page is open.

use crate::actions::{Action, World, is_off, run};
use crate::faces::{Face, draw};
use breakerbox_gear::deck::{Deck, Done, Model};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How often what is plugged in is looked at.
const LOOK: Duration = Duration::from_secs(4);

/// What the user set for one device.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Chosen {
    pub jobs: BTreeMap<u32, Action>,
    /// Stream Deck keys' own looks, and how bright they are.
    pub faces: BTreeMap<u32, Face>,
    pub bright: u8,
}

impl Default for Chosen {
    fn default() -> Chosen {
        Chosen { jobs: BTreeMap::new(), faces: BTreeMap::new(), bright: 70 }
    }
}

impl Chosen {
    /// The face a key shows.
    pub fn face(&self, key: u32) -> (String, [u8; 3]) {
        let face = self.faces.get(&key).cloned().unwrap_or_default();
        (face.label.unwrap_or_else(|| self.jobs.get(&key).map(Action::label).unwrap_or_default()), face.color)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    Pad,
    Deck(Model),
    Midi,
}

/// One device, as the page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    pub key: String,
    pub name: String,
    pub sort: Sort,
    /// Its buttons, by number. MIDI gear's are the ones used so far.
    pub buttons: Vec<(u32, String)>,
    pub down: BTreeSet<u32>,
    pub battery: Option<String>,
    pub says: Option<String>,
    pub chosen: Chosen,
}

struct Table {
    dir: PathBuf,
    pads: Mutex<Vec<Pad>>,
    kept: Mutex<BTreeMap<String, Chosen>>,
    watched: Mutex<Option<Instant>>,
    ending: AtomicBool,
}

static TABLE: OnceLock<Table> = OnceLock::new();

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// What is connected right now.
pub fn look() -> Vec<Pad> {
    TABLE.get().map(|table| held(&table.pads).clone()).unwrap_or_default()
}

/// Said by the Controller page each time it is drawn: buttons light up there as they are pressed.
pub fn watch() {
    if let Some(table) = TABLE.get() {
        *held(&table.watched) = Some(Instant::now());
    }
}

/// Changes what a device's buttons do. Kept at once.
pub fn choose(key: &str, chosen: Chosen) {
    let Some(table) = TABLE.get() else { return };
    if let Some(pad) = held(&table.pads).iter_mut().find(|pad| pad.key == key) {
        pad.chosen = chosen.clone();
    }
    let mut kept = held(&table.kept);
    kept.insert(key.to_string(), chosen);
    save(&table.dir, &kept);
}

/// Before the program ends: Stream Decks show their own logo again.
pub fn end() {
    let Some(table) = TABLE.get() else { return };
    table.ending.store(true, Relaxed);
    let since = Instant::now();
    while !held(&table.pads).is_empty() && since.elapsed() < Duration::from_millis(900) {
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn load(dir: &Path) -> BTreeMap<String, Chosen> {
    std::fs::read_to_string(dir.join("controllers.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn save(dir: &Path, kept: &BTreeMap<String, Chosen>) {
    let Ok(text) = serde_json::to_string_pretty(kept) else { return };
    let part = dir.join("controllers.json.part");
    if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, dir.join("controllers.json"));
    }
    crate::changes::ring();
}

/// Something done on a device.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Button(u32, bool),
    /// A dial's step: over as soon as it is made.
    Step(u32),
    /// A knob or slider, 0 to 1.
    Value(u32, f32),
}

/// A knob counts as pressed once it is past the middle.
fn value_down(value: f32) -> bool {
    value > 0.5
}

/// Does what one event asks for, by what the user chose. `down` is what is held.
fn act(world: &dyn World, chosen: &Chosen, down: &mut BTreeMap<u32, Action>, event: Event) {
    let job = |number: u32| chosen.jobs.get(&number).cloned().unwrap_or_default();
    match event {
        Event::Button(number, true) => {
            let action = job(number);
            run(world, &action, true, None);
            down.insert(number, action);
        }
        // What a press began is ended, whatever the button does by now.
        Event::Button(number, false) => {
            if let Some(action) = down.remove(&number) {
                run(world, &action, false, None);
            }
        }
        Event::Step(number) => {
            let action = job(number);
            run(world, &action, true, None);
            run(world, &action, false, None);
        }
        Event::Value(number, value) => {
            let action = job(number);
            if action.follows() {
                run(world, &action, true, Some(value));
            } else if value_down(value) != down.contains_key(&number) {
                act(world, chosen, down, Event::Button(number, value_down(value)));
            }
        }
    }
}

/// The buttons that are in `now` and not in `before`, and the other way round.
fn changes(before: u32, now: u32) -> Vec<Event> {
    (0..32).filter(|bit| (before ^ now) & (1 << bit) != 0).map(|bit| Event::Button(bit, now & (1 << bit) != 0)).collect()
}

/// A dial's press, its step to the left and its step to the right.
pub const DIAL: u32 = 100;
pub const LEFT: u32 = 200;
pub const RIGHT: u32 = 300;
/// The arrows of a plain controller: up, right, down, left.
const ARROWS: u32 = 1000;

fn deck_events(done: Vec<Done>) -> Vec<Event> {
    done.into_iter()
        .flat_map(|done| match done {
            Done::Key(key, down) => vec![Event::Button(key.into(), down)],
            Done::Dial(dial, down) => vec![Event::Button(DIAL + u32::from(dial), down)],
            Done::Turned(dial, steps) => vec![Event::Step(u32::from(dial) + if steps < 0 { LEFT } else { RIGHT }); steps.unsigned_abs().min(20).into()],
        })
        .collect()
}

fn deck_buttons(model: &Model) -> Vec<(u32, String)> {
    let mut all: Vec<(u32, String)> = (0..model.keys()).map(|key| (key.into(), format!("Key {}", key + 1))).collect();
    all.extend((0..model.plain).map(|one| (u32::from(model.keys() + one), if one == 0 { "Left button".to_string() } else { "Right button".to_string() })));
    for dial in 0..model.dials {
        let number = u32::from(dial);
        all.extend([(DIAL + number, format!("Dial {}, press", dial + 1)), (LEFT + number, format!("Dial {}, left", dial + 1)), (RIGHT + number, format!("Dial {}, right", dial + 1))]);
    }
    all
}

/// The arrows held, for a direction of eight.
fn arrows(way: Option<u8>) -> BTreeSet<u32> {
    let way = way.unwrap_or(8);
    [matches!(way, 7 | 0 | 1), matches!(way, 1..=3), matches!(way, 3..=5), matches!(way, 5..=7)].into_iter().zip(ARROWS..).filter(|(on, _)| *on).map(|(_, number)| number).collect()
}

/// A MIDI message as an event; `None` for clocks and the like. Its
/// number holds what it is, its channel and its key or knob.
pub fn midi_event(message: u32) -> Option<Event> {
    let [status, number, value, _] = message.to_le_bytes();
    let id = |kind: u32| kind << 16 | u32::from(status & 0x0F) << 8 | u32::from(number & 0x7F);
    match status & 0xF0 {
        0x90 if value > 0 => Some(Event::Button(id(1), true)),
        0x80 | 0x90 => Some(Event::Button(id(1), false)),
        0xB0 => Some(Event::Value(id(2), f32::from(value & 0x7F) / 127.0)),
        _ => None,
    }
}

/// "Note 60" or "Knob 7", with the channel when it isn't the first.
pub fn midi_name(number: u32) -> String {
    let (kind, channel, which) = (number >> 16, number >> 8 & 0x0F, number & 0x7F);
    let name = if kind == 1 { format!("Note {which}") } else { format!("Knob {which}") };
    if channel == 0 { name } else { format!("{name}, channel {}", channel + 1) }
}

/// Whether a MIDI number is a knob's, which can follow a value.
pub fn is_knob(number: u32) -> bool {
    number >> 16 == 2
}

/// Pretend ones for pictures: one of each sort.
pub fn pretend() {
    let press = |job| Action::press(job);
    use breakerbox_mouse::buttons::Job;
    let deck = breakerbox_gear::deck::model(0x0FD9, 0x0080).expect("a Stream Deck");
    let mut chosen = Chosen::default();
    let keys: [(u32, Action, [u8; 3]); 9] = [
        (0, Action::MuteMic, [38, 42, 56]),
        (1, Action::MuteChannel("Discord".into()), [88, 101, 242]),
        (2, Action::Clip("Airhorn".into()), [240, 160, 30]),
        (3, Action::Scene("Evening".into()), [120, 40, 160]),
        (4, Action::LightsOff, [38, 42, 56]),
        (5, press(Job::Media(0xCD)), [30, 140, 90]),
        (6, Action::Quieter("Music".into()), [30, 60, 110]),
        (7, Action::Louder("Music".into()), [30, 90, 170]),
        (14, Action::Open(r"C:\Games\Star Drifter.exe".into()), [20, 24, 34]),
    ];
    for (key, action, color) in keys {
        chosen.jobs.insert(key, action);
        chosen.faces.insert(key, Face { label: None, color });
    }
    let sony = breakerbox_gear::pads::Sony::Ps5;
    let mut pad = Chosen::default();
    pad.jobs.insert(14, Action::MuteMic);
    pad.jobs.insert(19, press(Job::Key { held: 0, key: 104 }));
    let pads = vec![
        Pad { key: "deck".into(), name: deck.name.into(), sort: Sort::Deck(deck), buttons: deck_buttons(&deck), down: BTreeSet::new(), battery: None, says: None, chosen },
        Pad { key: "sony".into(), name: sony.name().into(), sort: Sort::Pad, buttons: sony.buttons().into_iter().map(|(bit, name)| (bit, name.to_string())).collect(), down: [0].into(), battery: Some("Battery 80 %".into()), says: None, chosen: pad },
    ];
    let _ = TABLE.set(Table { dir: std::env::temp_dir().join("breakerbox-pretend"), pads: Mutex::new(pads), kept: Mutex::default(), watched: Mutex::default(), ending: AtomicBool::new(false) });
}

#[cfg(windows)]
pub use real::start;

#[cfg(windows)]
mod real {
    use super::*;
    use breakerbox_gear::PadSort;
    use breakerbox_gear::pads::{Sony, XBOX_BUTTONS, hear, xbox_held};
    use breakerbox_hid::{Buttons, xbox, xbox_battery};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

    /// What a device is read by.
    enum Ear {
        Sony(Box<dyn breakerbox_gear::Wire>, Sony, bool, u32),
        Xbox(u32, u32),
        Plain(Buttons, BTreeSet<u32>),
        Midi(Port),
    }

    impl Ear {
        /// Waits a moment for something to happen. An error ends it.
        fn listen(&mut self, battery: &mut Option<String>) -> Result<Vec<Event>, String> {
            match self {
                Ear::Sony(wire, sony, air, before) => {
                    let Some(report) = wire.read()? else { return Ok(Vec::new()) };
                    let Some(heard) = hear(*sony, *air, &report) else { return Ok(Vec::new()) };
                    if let Some((percent, charging)) = heard.battery {
                        *battery = Some(if charging { format!("Charging · {percent} %") } else { format!("Battery {percent} %") });
                    }
                    Ok(changes(std::mem::replace(before, heard.held), heard.held))
                }
                Ear::Xbox(place, before) => {
                    std::thread::sleep(Duration::from_millis(8));
                    let (buttons, left, right) = xbox(*place).ok_or("gone")?;
                    let now = xbox_held(buttons, left, right);
                    Ok(changes(std::mem::replace(before, now), now))
                }
                Ear::Plain(buttons, before) => {
                    let Some((numbers, way)) = buttons.held().map_err(|why| format!("{why:?}"))? else { return Ok(Vec::new()) };
                    let now: BTreeSet<u32> = numbers.into_iter().map(u32::from).chain(arrows(way)).collect();
                    let events = before.symmetric_difference(&now).map(|number| Event::Button(*number, now.contains(number))).collect();
                    *before = now;
                    Ok(events)
                }
                Ear::Midi(port) => match port.heard.recv_timeout(Duration::from_millis(300)) {
                    Ok(message) => Ok(std::iter::once(message).chain(port.heard.try_iter()).filter_map(midi_event).collect()),
                    Err(RecvTimeoutError::Timeout) => Ok(Vec::new()),
                    Err(RecvTimeoutError::Disconnected) => Err("gone".into()),
                },
            }
        }
    }

    /// A MIDI input that is open. Closed again when nobody needs it: on
    /// Windows 10 only one program can have it.
    struct Port {
        handle: windows_sys::Win32::Media::Audio::HMIDIIN,
        heard: Receiver<u32>,
        /// What Windows' callback is given; freed after the port is shut.
        teller: *mut Sender<u32>,
    }

    // SAFETY: the handle is Windows' to use from any thread, and the
    // teller is only touched by the callback until the port is shut.
    unsafe impl Send for Port {}

    unsafe extern "system" fn midi_said(_: windows_sys::Win32::Media::Audio::HMIDIIN, what: u32, teller: usize, message: usize, _: usize) {
        /// MIM_DATA: a short message.
        const DATA: u32 = 0x3C3;
        if what == DATA {
            // SAFETY: the `Sender` boxed in `Port::open`, alive until the port is shut.
            let _ = unsafe { &*(teller as *const Sender<u32>) }.send(message as u32);
        }
    }

    impl Port {
        fn open(number: u32) -> Option<Port> {
            use windows_sys::Win32::Media::Audio::{CALLBACK_FUNCTION, midiInClose, midiInOpen, midiInStart};
            let (tell, heard) = channel();
            let teller = Box::into_raw(Box::new(tell));
            let mut handle = std::ptr::null_mut();
            // SAFETY: the callback has the shape Windows asks for, and what it is given outlives the port.
            unsafe {
                if midiInOpen(&mut handle, number, midi_said as *const () as usize, teller as usize, CALLBACK_FUNCTION) != 0 {
                    drop(Box::from_raw(teller));
                    return None;
                }
                if midiInStart(handle) != 0 {
                    midiInClose(handle);
                    drop(Box::from_raw(teller));
                    return None;
                }
            }
            Some(Port { handle, heard, teller })
        }
    }

    impl Drop for Port {
        fn drop(&mut self) {
            use windows_sys::Win32::Media::Audio::{midiInClose, midiInReset};
            // SAFETY: the port first, so the callback isn't called again; then what it was given.
            unsafe {
                midiInReset(self.handle);
                midiInClose(self.handle);
                drop(Box::from_raw(self.teller));
            }
        }
    }

    /// The MIDI inputs there are: Windows' number and name for each.
    fn midi_inputs() -> Vec<(u32, String)> {
        use windows_sys::Win32::Media::Audio::{MIDIINCAPSW, midiInGetDevCapsW, midiInGetNumDevs};
        // SAFETY: Windows fills in the struct it is given with its size.
        unsafe {
            (0..midiInGetNumDevs())
                .filter_map(|number| {
                    let mut about: MIDIINCAPSW = std::mem::zeroed();
                    if midiInGetDevCapsW(number as usize, &mut about, std::mem::size_of::<MIDIINCAPSW>() as u32) != 0 {
                        return None;
                    }
                    let name = about.szPname;
                    let end = name.iter().position(|letter| *letter == 0).unwrap_or(name.len());
                    Some((number, String::from_utf16_lossy(&name[..end])))
                })
                .collect()
        }
    }

    #[test]
    #[ignore = "reads this PC's list of devices"]
    fn controllers_on_this_pc() {
        let found = connected();
        println!("CONTROLLERS {}", found.len());
        for (key, name, _) in found {
            println!("CONTROLLER {key} {name}");
        }
    }

    /// How a device in the list is opened.
    #[derive(Clone)]
    enum Way {
        Hid(breakerbox_gear::FoundPad),
        Xbox(u32),
        Midi(u32),
    }

    /// Everything connected: its key, its name, and how it is opened.
    fn connected() -> Vec<(String, String, Way)> {
        let mut all: Vec<(String, String, Way)> = Vec::new();
        let (pads, adaptive) = breakerbox_gear::pads_here();
        for found in pads {
            let key = format!("pad:{:04x}:{:04x}", found.vid, found.pid);
            // Two of a kind share what they do.
            let again = all.iter().filter(|(has, ..)| has.starts_with(&key)).count();
            let (key, name) = if again == 0 { (key, found.name.clone()) } else { (format!("{key}:{}", again + 1), format!("{} {}", found.name, again + 1)) };
            all.push((key, name, Way::Hid(found)));
        }
        let places: Vec<u32> = (0..4).filter(|place| xbox(*place).is_some()).collect();
        for place in &places {
            // Windows doesn't say which place is which. With one, it is known.
            let name = match (adaptive, places.len()) {
                (true, 1) => "Xbox Adaptive Controller".to_string(),
                (_, 1) => "Xbox controller".to_string(),
                _ => format!("Xbox controller {}", place + 1),
            };
            all.push((format!("xbox:{place}"), name, Way::Xbox(*place)));
        }
        for (number, name) in midi_inputs() {
            all.push((format!("midi:{name}"), name, Way::Midi(number)));
        }
        all
    }

    fn sort_of(way: &Way) -> Sort {
        match way {
            Way::Hid(found) => match found.sort {
                PadSort::Deck(model) => Sort::Deck(model),
                _ => Sort::Pad,
            },
            Way::Xbox(_) => Sort::Pad,
            Way::Midi(_) => Sort::Midi,
        }
    }

    fn buttons_of(way: &Way, chosen: &Chosen) -> Vec<(u32, String)> {
        match way {
            Way::Hid(found) => match &found.sort {
                PadSort::Sony(sony, _) => sony.buttons().into_iter().map(|(bit, name)| (bit, name.to_string())).collect(),
                PadSort::Deck(model) => deck_buttons(model),
                PadSort::Plain => {
                    let mut all: BTreeMap<u32, String> = breakerbox_gear::pad_names::known(found.vid, found.pid).map(|(_, buttons)| buttons.into_iter().map(|(number, name)| (number, name.to_string())).collect()).unwrap_or_default();
                    // The rest are listed as they are first pressed, like a MIDI key.
                    for number in chosen.jobs.keys() {
                        all.entry(*number).or_insert_with(|| plain_name(*number));
                    }
                    all.into_iter().collect()
                }
            },
            Way::Xbox(_) => XBOX_BUTTONS.iter().map(|(bit, name)| (*bit, name.to_string())).collect(),
            Way::Midi(_) => chosen.jobs.keys().map(|number| (*number, midi_name(*number))).collect(),
        }
    }

    fn plain_name(number: u32) -> String {
        match number.checked_sub(ARROWS) {
            Some(arrow) => ["Up", "Right", "Down", "Left"].get(arrow as usize).unwrap_or(&"Arrow").to_string(),
            None => format!("Button {number}"),
        }
    }

    impl Table {
        fn chosen(&self, key: &str) -> Chosen {
            held(&self.kept).get(key).cloned().unwrap_or_default()
        }
        fn page_open(&self) -> bool {
            held(&self.watched).is_some_and(|at| at.elapsed() < Duration::from_secs(2))
        }
        fn there(&self, key: &str) -> bool {
            !self.ending.load(Relaxed) && held(&self.pads).iter().any(|pad| pad.key == key)
        }
        fn with(&self, key: &str, change: impl FnOnce(&mut Pad)) {
            if let Some(pad) = held(&self.pads).iter_mut().find(|pad| pad.key == key) {
                change(pad);
            }
        }
    }

    pub fn start(engine: Arc<crate::engine::Engine>, dir: PathBuf) {
        let kept = load(&dir);
        if TABLE.set(Table { dir: dir.clone(), pads: Mutex::default(), kept: Mutex::new(kept), watched: Mutex::default(), ending: AtomicBool::new(false) }).is_err() {
            return;
        }
        let _ = std::thread::Builder::new().name("controllers".into()).spawn(move || {
            let Some(table) = TABLE.get() else { return };
            let mut threads: Vec<(String, std::thread::JoinHandle<()>)> = Vec::new();
            while !table.ending.load(Relaxed) {
                let here = connected();
                held(&table.pads).retain(|pad| here.iter().any(|(key, ..)| *key == pad.key));
                threads.retain(|(_, thread)| !thread.is_finished());
                for (key, name, way) in here {
                    // One whose thread is still ending waits for the next look.
                    if threads.iter().any(|(has, _)| *has == key) {
                        continue;
                    }
                    let chosen = table.chosen(&key);
                    let pad = Pad { key: key.clone(), name, sort: sort_of(&way), buttons: buttons_of(&way, &chosen), down: BTreeSet::new(), battery: None, says: None, chosen };
                    let mut pads = held(&table.pads);
                    match pads.iter_mut().find(|has| has.key == key) {
                        // Opened anew after some trouble: what the page shows stays.
                        Some(has) => has.down.clear(),
                        None => pads.push(pad),
                    }
                    drop(pads);
                    let world = crate::actions::Here { engine: engine.clone(), dir: dir.clone() };
                    let (theirs, way) = (key.clone(), way.clone());
                    if let Ok(thread) = std::thread::Builder::new().name("controller".into()).spawn(move || keep(table, &theirs, &way, &world)) {
                        threads.push((key, thread));
                    }
                }
                let since = Instant::now();
                while since.elapsed() < LOOK && !table.ending.load(Relaxed) {
                    std::thread::sleep(Duration::from_millis(200));
                }
            }
            for (_, thread) in threads {
                let _ = thread.join();
            }
            held(&table.pads).clear();
        });
    }

    /// Looks after one device until it is gone.
    fn keep(table: &'static Table, key: &str, way: &Way, world: &dyn World) {
        if let Way::Hid(found) = way
            && let PadSort::Deck(_) = found.sort
        {
            return keep_deck(table, key, found, world);
        }
        let mut ear: Option<Ear> = None;
        let mut down: BTreeMap<u32, Action> = BTreeMap::new();
        while table.there(key) {
            let chosen = table.chosen(key);
            // Not listened to while there is nothing to do.
            if !table.page_open() && chosen.jobs.values().all(|action| *action == Action::Nothing) {
                ear = None;
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
            if ear.is_none() {
                ear = open(way);
                let says = ear.is_none().then(|| match way {
                    Way::Midi(_) => "Another program is using this device.".to_string(),
                    _ => "This device can't be opened right now.".to_string(),
                });
                table.with(key, |pad| pad.says = says);
            }
            let Some(open) = ear.as_mut() else {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            };
            let mut battery = None;
            let Ok(events) = open.listen(&mut battery) else { break };
            if let Way::Xbox(place) = way
                && !events.is_empty()
            {
                battery = xbox_battery(*place).map(|level| format!("Battery {}", ["empty", "low", "medium", "full"][usize::from(level.min(3))]));
            }
            if events.is_empty() && battery.is_none() {
                continue;
            }
            table.with(key, |pad| {
                for event in &events {
                    let (number, on) = match event {
                        Event::Button(number, on) => (*number, *on),
                        Event::Value(number, value) => (*number, value_down(*value)),
                        Event::Step(number) => (*number, false),
                    };
                    if on { pad.down.insert(number) } else { pad.down.remove(&number) };
                    if !pad.buttons.iter().any(|(has, _)| *has == number) {
                        pad.buttons.push((number, if pad.sort == Sort::Midi { midi_name(number) } else { plain_name(number) }));
                        pad.buttons.sort_unstable();
                    }
                }
                if battery.is_some() {
                    pad.battery = battery;
                }
            });
            for event in events {
                act(world, &chosen, &mut down, event);
            }
        }
        // Whatever was held is let go of.
        for number in down.keys().copied().collect::<Vec<u32>>() {
            act(world, &Chosen::default(), &mut down, Event::Button(number, false));
        }
        table.with(key, |pad| pad.down.clear());
    }

    fn open(way: &Way) -> Option<Ear> {
        match way {
            Way::Hid(found) => match found.sort {
                PadSort::Sony(sony, air) => {
                    let mut wire = breakerbox_gear::open_wire(&found.path).ok()?;
                    if air {
                        // Asked for this, it goes over to its whole reports.
                        let _ = wire.get_feature(0x05, 41);
                    }
                    Some(Ear::Sony(wire, sony, air, 0))
                }
                _ => Buttons::open(&found.path).ok().map(|mut buttons| {
                    buttons.flush();
                    Ear::Plain(buttons, BTreeSet::new())
                }),
            },
            Way::Xbox(place) => Some(Ear::Xbox(*place, 0)),
            Way::Midi(number) => Port::open(*number).map(Ear::Midi),
        }
    }

    /// Elgato's own app has the keys while it runs.
    fn elgato_runs() -> bool {
        use breakerbox_devices::{Lister, WindowsLister};
        WindowsLister.running().iter().any(|name| matches!(name.to_lowercase().as_str(), "streamdeck" | "stream deck"))
    }

    fn keep_deck(table: &'static Table, key: &str, found: &breakerbox_gear::FoundPad, world: &dyn World) {
        let mut deck: Option<Deck> = None;
        let mut down: BTreeMap<u32, Action> = BTreeMap::new();
        let mut shown = Shown::default();
        let mut looked: Option<Instant> = None;
        while table.there(key) {
            if looked.is_none_or(|at| at.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                let held_by = elgato_runs();
                if held_by {
                    // Left as it is: what is on the keys is the other app's by now.
                    deck = None;
                    shown = Shown::default();
                } else if deck.is_none() {
                    deck = breakerbox_gear::open_wire(&found.path).ok().and_then(|wire| Deck::new(found.vid, found.pid, wire).ok());
                }
                let says = if held_by { Some("Paused while Stream Deck is running.".to_string()) } else { deck.is_none().then(|| "This device can't be opened right now.".to_string()) };
                table.with(key, |pad| pad.says = says);
            }
            let Some(open) = deck.as_mut() else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let chosen = table.chosen(key);
            let Ok(done) = open.listen() else { break };
            let events = deck_events(done);
            table.with(key, |pad| {
                for event in &events {
                    if let Event::Button(number, on) = event {
                        if *on { pad.down.insert(*number) } else { pad.down.remove(number) };
                    }
                }
            });
            for event in events {
                act(world, &chosen, &mut down, event);
            }
            if shown.bring(open, &chosen, world).is_err() {
                break;
            }
        }
        if let Some(mut deck) = deck {
            deck.let_go();
        }
    }
}

/// What a Stream Deck shows, so only what changed is sent.
#[derive(Default)]
struct Shown {
    bright: Option<u8>,
    keys: BTreeMap<u8, (String, [u8; 3], bool)>,
}

impl Shown {
    fn bring(&mut self, deck: &mut Deck, chosen: &Chosen, world: &dyn World) -> Result<(), String> {
        if self.bright != Some(chosen.bright) {
            deck.brightness(chosen.bright)?;
            self.bright = Some(chosen.bright);
        }
        if !deck.model.shows() {
            return Ok(());
        }
        for key in 0..deck.model.keys() {
            let action = chosen.jobs.get(&key.into());
            let (words, color) = chosen.face(key.into());
            // A key with nothing to do and no look of its own is dark.
            let color = if action.is_none() && !chosen.faces.contains_key(&key.into()) { [0; 3] } else { color };
            let look = (words, color, action.is_some_and(|action| is_off(world, action)));
            if self.keys.get(&key) != Some(&look) {
                deck.picture(key, &draw(deck.model.size, &look.0, look.1, look.2))?;
                self.keys.insert(key, look);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Noted;
    use crate::micout::MicOut;
    use crate::mouse_live::Act;
    use breakerbox_mouse::buttons::Job;

    #[test]
    fn a_press_does_its_job_and_ends_it_though_the_job_changed_meanwhile() {
        let world = Noted::default();
        let mut chosen = Chosen::default();
        chosen.jobs.insert(4, Action::press(Job::Key { held: 0, key: 114 }));
        let mut down = BTreeMap::new();
        act(&world, &chosen, &mut down, Event::Button(4, true));
        chosen.jobs.clear();
        act(&world, &chosen, &mut down, Event::Button(4, false));
        act(&world, &chosen, &mut down, Event::Button(9, false));
        assert_eq!(*world.acts.borrow(), [Act::Key(0x6E, true), Act::Key(0x6E, false)]);
        assert_eq!(changes(0b101, 0b110), [Event::Button(0, false), Event::Button(1, true)]);
        assert_eq!(arrows(Some(1)), [ARROWS, ARROWS + 1].into());
        assert!(arrows(None).is_empty());
    }

    #[test]
    fn midi_keys_press_and_knobs_follow_or_press_past_the_middle() {
        assert_eq!(midi_event(0x0064_3C90), Some(Event::Button(1 << 16 | 60, true)));
        assert_eq!((midi_event(0x0000_3C90), midi_event(0x0040_3C81)), (Some(Event::Button(1 << 16 | 60, false)), Some(Event::Button(1 << 16 | 1 << 8 | 60, false))));
        assert_eq!(midi_event(0xF8), None, "a clock");
        let Some(Event::Value(knob, value)) = midi_event(0x007F_07B0) else { panic!("a knob") };
        assert_eq!((midi_name(knob), value, is_knob(knob), midi_name(1 << 16 | 2 << 8 | 5)), ("Knob 7".into(), 1.0, true, "Note 5, channel 3".into()));
        let world = Noted::default();
        let mut set = world.sound.set();
        set.channels = vec![crate::micout::Channel::new("Music")];
        world.sound.change(set);
        let mut chosen = Chosen::default();
        chosen.jobs.insert(knob, Action::Level("Music".into()));
        let mut down = BTreeMap::new();
        act(&world, &chosen, &mut down, Event::Value(knob, 0.4));
        assert_eq!(world.sound.set().channels[0].level, 40);
        // Given a switch instead, it presses once on the way up and lets go on the way down.
        chosen.jobs.insert(knob, Action::MuteMic);
        for value in [0.4, 0.6, 0.9, 0.3, 0.8] {
            act(&world, &chosen, &mut down, Event::Value(knob, value));
        }
        assert!(!world.sound.set().muted, "twice past the middle: on, and off again");
    }

    #[test]
    fn a_pretend_stream_deck_shows_its_keys_once_and_turns_red_when_muted() {
        let world = Noted::default();
        let (wire, seen) = breakerbox_gear::pretend::bench();
        let mut deck = Deck::new(0x0FD9, 0x0080, wire).unwrap();
        let mut chosen = Chosen::default();
        chosen.jobs.insert(0, Action::MuteMic);
        let mut shown = Shown::default();
        shown.bring(&mut deck, &chosen, &world).unwrap();
        let first = seen.written().len();
        assert!(first >= 15 && seen.features()[0][..3] == [0x03, 0x08, 70]);
        shown.bring(&mut deck, &chosen, &world).unwrap();
        assert_eq!(seen.written().len(), first, "nothing changed, nothing sent");
        run(&world, &Action::MuteMic, true, None);
        shown.bring(&mut deck, &chosen, &world).unwrap();
        let sent = seen.written();
        assert!(sent.len() > first && sent[first..].iter().all(|piece| piece[2] == 0), "only the key that changed");
        assert_eq!(deck_events(vec![Done::Turned(1, -2), Done::Key(3, true)]), [Event::Step(LEFT + 1), Event::Step(LEFT + 1), Event::Button(3, true)]);
        assert_eq!((chosen.face(0).0, chosen.face(5).0), ("Mic".to_string(), String::new()));
    }

    #[test]
    fn what_was_chosen_is_kept() {
        let dir = std::env::temp_dir().join(format!("breakerbox-pads-{}", std::process::id()));
        let mut chosen = Chosen { bright: 40, ..Chosen::default() };
        chosen.jobs.insert(100, Action::Louder("Game".into()));
        chosen.faces.insert(2, Face { label: Some("Hi".into()), color: [1, 2, 3] });
        let kept: BTreeMap<String, Chosen> = [("pad:0fd9:0080".to_string(), chosen)].into();
        save(&dir, &kept);
        assert_eq!(load(&dir), kept);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
