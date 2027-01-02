//! The mouse, for the Mouse page: what it is, its battery, its pointer
//! speed and how often it reports. What the user chooses here is kept by
//! Breakerbox (mouse.json) and given to the mouse each time it turns up.
//! Nothing is written into the mouse's own memory.
//!
//! A Logitech mouse has all of the page. Where there is none, a Razer
//! mouse has its pointer speed, report rate and battery here; what is
//! chosen for it is kept under its own numbers, apart from the Logitech
//! mouse's.

use breakerbox_mouse::buttons::{Job, Speeds};
use breakerbox_mouse::mind::Kept;

/// What is said once new jobs are in the mouse.
pub const SAVED: &str = "Saved to the mouse.";
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Default)]
pub enum MouseState {
    /// Not looked yet.
    #[default]
    Looking,
    NotFound,
    /// Its receiver is there, and it isn't answering.
    Asleep,
    /// Another program has it.
    HeldBy(String),
    Here,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct MouseNow {
    pub state: MouseState,
    pub name: String,
    /// Percent, and whether it is charging.
    pub battery: Option<(u8, bool)>,
    pub dpi: Option<u16>,
    /// (lowest, highest, step).
    pub range: Option<(u16, u16, u16)>,
    /// Milliseconds between reports, and the choices.
    pub rate: Option<u8>,
    pub rates: Vec<u8>,
    pub kept: Kept,
    /// Whether the mouse runs from its own memory (the profile stored
    /// in it). `None` for a mouse that stores none.
    pub own_memory: Option<bool>,
    /// Why Breakerbox can't do the buttons' jobs while the memory is off, where it can't.
    pub live_note: Option<String>,
    /// What each button does, as stored in the mouse (empty when that
    /// couldn't be read), and what the last change to them came to.
    pub buttons: Vec<Job>,
    pub buttons_note: Option<String>,
    /// The five pointer speeds stored in the mouse (`None` when they
    /// couldn't be read), and what the last change to them came to.
    pub speeds: Option<Speeds>,
    pub speeds_note: Option<String>,
    /// The profiles stored in the mouse (sector and name), and the one in use.
    pub profiles: Vec<(u16, String)>,
    pub profile: Option<u16>,
    /// Whether the mouse has a place free for one more profile, and
    /// what the last making, naming or removing of one came to.
    pub profiles_room: bool,
    pub profiles_note: Option<String>,
}

/// A change to the profiles the mouse keeps. Each writes to the mouse's own memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileChange {
    /// A new one under this name: a copy of the one in use, which the mouse then switches to.
    Make(String),
    Rename(u16, String),
    Remove(u16),
    /// A removed one back on the mouse's list, as it was (its name is for showing only).
    PutBack(u16, String),
}

pub trait Mice {
    /// How things stood at the last look. Looked at more often for a
    /// while afterwards.
    fn look(&self) -> MouseNow;
    fn set_dpi(&self, dpi: u16);
    fn set_rate(&self, milliseconds: u8);
    /// Has the mouse run from its own memory, or not.
    fn set_own_memory(&self, on: bool);
    /// Gives buttons new jobs, kept in the mouse's own memory.
    fn set_buttons(&self, changes: Vec<(usize, Job)>);
    /// Stores the five pointer speeds in the mouse's own memory.
    fn set_speeds(&self, speeds: Speeds);
    /// Has the mouse use another of its stored profiles.
    fn set_profile(&self, sector: u16);
    /// Makes, names or removes a profile in the mouse's own memory.
    fn change_profiles(&self, change: ProfileChange);
}

/// No mouse at all: a test run touches no device.
pub struct NoMice;

impl Mice for NoMice {
    fn look(&self) -> MouseNow {
        MouseNow { state: MouseState::NotFound, ..Default::default() }
    }
    fn set_dpi(&self, _: u16) {}
    fn set_rate(&self, _: u8) {}
    fn set_own_memory(&self, _: bool) {}
    fn set_buttons(&self, _: Vec<(usize, Job)>) {}
    fn set_speeds(&self, _: Speeds) {}
    fn set_profile(&self, _: u16) {}
    fn change_profiles(&self, _: ProfileChange) {}
}

/// A made-up mouse that does as it is told, for pictures and tests.
pub struct Sample(pub std::cell::RefCell<MouseNow>);

impl Default for Sample {
    fn default() -> Self {
        Sample(std::cell::RefCell::new(MouseNow {
            state: MouseState::Here,
            name: "G502 X LIGHTSPEED".into(),
            battery: Some((81, false)),
            dpi: Some(1000),
            range: Some((100, 25600, 50)),
            rate: Some(1),
            rates: vec![1, 2, 4, 8],
            kept: Kept::default(),
            own_memory: Some(true),
            live_note: None,
            buttons: [[0x80, 1, 0, 1], [0x80, 1, 0, 2], [0x80, 1, 0, 4], [0x80, 1, 0, 8], [0x90, 7, 0, 0], [0x80, 1, 0, 16], [0x90, 1, 0, 0], [0x90, 2, 0, 0], [0x90, 10, 0, 0], [0x80, 2, 0, 105], [0x80, 2, 0, 104]].map(Job::read).to_vec(),
            buttons_note: None,
            speeds: Some(Speeds { dpi: [800, 1000, 1400, 1750, 25600], usual: 1, shift: 0 }),
            speeds_note: None,
            profiles: vec![(1, "Main".to_string()), (2, "Games".to_string())],
            profile: Some(1),
            profiles_room: true,
            profiles_note: None,
        }))
    }
}

impl Mice for Sample {
    fn look(&self) -> MouseNow {
        self.0.borrow().clone()
    }
    fn set_dpi(&self, dpi: u16) {
        let mut now = self.0.borrow_mut();
        (now.dpi, now.kept.dpi) = (Some(dpi), Some(dpi));
    }
    fn set_own_memory(&self, on: bool) {
        self.0.borrow_mut().own_memory = Some(on);
    }
    fn set_buttons(&self, changes: Vec<(usize, Job)>) {
        let mut now = self.0.borrow_mut();
        for (button, job) in changes {
            now.buttons[button] = job;
        }
        now.buttons_note = Some(SAVED.to_string());
    }
    fn set_speeds(&self, speeds: Speeds) {
        let mut now = self.0.borrow_mut();
        (now.speeds, now.speeds_note) = (Some(speeds), Some(SAVED.to_string()));
    }
    fn set_profile(&self, sector: u16) {
        self.0.borrow_mut().profile = Some(sector);
    }
    fn change_profiles(&self, change: ProfileChange) {
        let mut now = self.0.borrow_mut();
        match change {
            ProfileChange::Make(name) => {
                let sector = (1..=5).find(|sector| !now.profiles.iter().any(|(has, _)| has == sector)).unwrap_or(5);
                now.profiles.push((sector, name));
                now.profile = Some(sector);
            }
            ProfileChange::Rename(sector, name) => now.profiles.iter_mut().filter(|(has, _)| *has == sector).for_each(|(_, has)| *has = name.clone()),
            ProfileChange::Remove(sector) => now.profiles.retain(|(has, _)| *has != sector),
            ProfileChange::PutBack(sector, name) => {
                if !now.profiles.iter().any(|(has, _)| *has == sector) {
                    now.profiles.push((sector, name));
                    now.profiles.sort_by_key(|(sector, _)| *sector);
                }
            }
        }
        now.profiles_room = now.profiles.len() < 5;
    }
    fn set_rate(&self, milliseconds: u8) {
        let mut now = self.0.borrow_mut();
        (now.rate, now.kept.rate) = (Some(milliseconds), Some(milliseconds));
    }
}

/// How a report rate reads: 1 ms between reports is 1000 a second.
pub fn rate_label(milliseconds: u8) -> String {
    format!("{} Hz", 1000 / u32::from(milliseconds.max(1)))
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct OnDisk {
    #[serde(default)]
    dpi: Option<u16>,
    #[serde(default)]
    rate: Option<u8>,
    #[serde(default)]
    live: Option<bool>,
    /// What was chosen for another maker's mouse, by what it goes by ("1532:0084"): its speed and its rate.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    others: std::collections::BTreeMap<String, (Option<u16>, Option<u8>)>,
}

fn on_disk(dir: &Path) -> OnDisk {
    std::fs::read_to_string(dir.join("mouse.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write(dir: &Path, all: &OnDisk) {
    let Ok(text) = serde_json::to_string_pretty(all) else { return };
    let part = dir.join("mouse.json.part");
    if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, dir.join("mouse.json"));
    }
    crate::changes::ring();
}

/// What was chosen for another maker's mouse.
pub fn load_other(dir: &Path, key: &str) -> Kept {
    let (dpi, rate) = on_disk(dir).others.get(key).copied().unwrap_or_default();
    Kept { dpi, rate, live: None }
}

pub fn save_other(dir: &Path, key: &str, kept: &Kept) {
    let mut all = on_disk(dir);
    all.others.insert(key.to_string(), (kept.dpi, kept.rate));
    write(dir, &all);
}

pub fn load(dir: &Path) -> Kept {
    let kept = on_disk(dir);
    Kept { dpi: kept.dpi, rate: kept.rate, live: kept.live }
}

/// Written beside the old file, then swapped in. What is kept for other makers' mice stays.
pub fn save(dir: &Path, kept: &Kept) {
    write(dir, &OnDisk { dpi: kept.dpi, rate: kept.rate, live: kept.live, others: on_disk(dir).others });
}

/// The real mouse, looked after on a thread of its own for as long as
/// the program runs, window or no window.
pub fn open(dir: PathBuf) -> std::rc::Rc<dyn Mice> {
    std::rc::Rc::new(real::Worker::start(dir))
}

mod real {
    use super::{Mice, MouseNow, MouseState, load, save};
    use crate::mat::{Parts, parts_of};
    use crate::mouse_live::{Live, acts_as, next_speed};
    use breakerbox_core::{Kind, Maker};
    use breakerbox_devices::{Lister, WindowsLister, holder};
    use breakerbox_mouse::buttons::{Job, Speeds};
    use breakerbox_mouse::hidpp::{Device, SettingsFrom, feature};
    use breakerbox_mouse::mind::{Hand, Kept, Minder, Read, snap};
    use std::path::PathBuf;
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// Receivers a wireless Logitech gaming mouse sits behind (as device 1).
    const RECEIVERS: [u16; 8] = [0xC53A, 0xC547, 0xC539, 0xC53D, 0xC53F, 0xC541, 0xC545, 0xC54D];
    /// Gaming mice plugged in by cable, which answer as 0xFF. (The numbers
    /// are from the open projects libratbag and Solaar, 2026-12-30.)
    const PLUGGED: [u16; 28] = [
        // The G502s: X, X LIGHTSPEED, X PLUS, HERO, LIGHTSPEED, Proteus Spectrum and the first.
        0xC099, 0xC098, 0xC095, 0xC08B, 0xC08D, 0xC332, 0xC07D,
        // G PRO, PRO Wireless and SUPERLIGHT.
        0xC085, 0xC08C, 0xC088, 0xC094,
        // G102 and G203, G302, G303, G402, G403.
        0xC084, 0xC092, 0xC09D, 0xC07F, 0xC080, 0xC097, 0xC07E, 0xC083, 0xC08F, 0xC082,
        // G703, G705, G900, G903, MX518.
        0xC087, 0xC090, 0xC096, 0xC081, 0xC086, 0xC091, 0xC08E,
    ];
    /// How often the mouse is looked at while the page is open, and
    /// while it isn't.
    const WATCHED: Duration = Duration::from_secs(1);
    const UNWATCHED: Duration = Duration::from_secs(10);
    const WATCHED_FOR: Duration = Duration::from_secs(5);

    enum Ask {
        Dpi(u16),
        Rate(u8),
        OwnMemory(bool),
        Buttons(Vec<(usize, Job)>),
        Speeds(Speeds),
        Profile(u16),
        Profiles(super::ProfileChange),
        /// A button set to change the speed or the profile went down (or up).
        Pressed(u8, bool),
        /// The program is ending.
        End,
    }

    pub struct Worker {
        now: Arc<Mutex<MouseNow>>,
        looked: Arc<Mutex<Instant>>,
        asks: Option<Sender<Ask>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    impl Worker {
        pub fn start(dir: PathBuf) -> Worker {
            let kept = load(&dir);
            let now = Arc::new(Mutex::new(MouseNow { kept, ..Default::default() }));
            let looked = Arc::new(Mutex::new(Instant::now()));
            let (asks, asked) = channel();
            let thread = {
                let (now, looked, back) = (now.clone(), looked.clone(), asks.clone());
                std::thread::Builder::new().name("mouse".into()).spawn(move || run(dir, kept, now, looked, asked, back)).ok()
            };
            Worker { now, looked, asks: Some(asks), thread }
        }
    }

    impl Mice for Worker {
        fn look(&self) -> MouseNow {
            *self.looked.lock().unwrap() = Instant::now();
            self.now.lock().unwrap().clone()
        }
        fn set_dpi(&self, dpi: u16) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Dpi(dpi));
            }
        }
        fn set_rate(&self, milliseconds: u8) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Rate(milliseconds));
            }
        }
        fn set_own_memory(&self, on: bool) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::OwnMemory(on));
            }
        }
        fn set_buttons(&self, changes: Vec<(usize, Job)>) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Buttons(changes));
            }
        }
        fn set_speeds(&self, speeds: Speeds) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Speeds(speeds));
            }
        }
        fn set_profile(&self, sector: u16) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Profile(sector));
            }
        }
        fn change_profiles(&self, change: super::ProfileChange) {
            if let Some(asks) = &self.asks {
                let _ = asks.send(Ask::Profiles(change));
            }
        }
    }

    impl Drop for Worker {
        fn drop(&mut self) {
            // The thread is told to end, and waited for: it gives the mouse back to its own memory.
            if let Some(asks) = self.asks.take() {
                let _ = asks.send(Ask::End);
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// An open mouse, and what was learned about it once.
    struct Found {
        mouse: Device<Parts>,
        name: String,
        range: Option<(u16, u16, u16)>,
        rates: Vec<u8>,
        /// The buttons' jobs as stored in the mouse, read once and again
        /// after each change.
        buttons: Vec<Job>,
        speeds: Option<Speeds>,
        profiles: Vec<(u16, String)>,
        profile: Option<u16>,
        /// A place is free for one more profile: read when the mouse is found and after each change.
        room: bool,
        /// Where it is plugged in, and the number it answers under.
        product: u16,
        index: u8,
        /// Breakerbox doing its buttons' jobs, while it does.
        live: Option<Live>,
        /// Only listening, for the picture on the Mouse page: while that
        /// page is open and the mouse does its buttons itself.
        ears: Option<Live>,
    }

    impl Found {
        /// Starts or stops listening for the picture's sake. The buttons go on doing what they do.
        fn listen(&mut self, wanted: bool) {
            let has = self.ears.as_ref().is_some_and(Live::running);
            if wanted && !has {
                self.ears = None;
                if let Ok(Some(place)) = self.mouse.report_buttons(true) {
                    self.ears = Live::start((self.product, self.index, place), &self.name, Vec::new(), |_, _| {});
                }
            } else if !wanted && self.ears.take().is_some() {
                let _ = (0..3).any(|_| self.mouse.report_buttons(false).is_ok());
            }
        }

        /// Has the PC do the buttons' jobs: the mouse stops following its
        /// own memory, reports its buttons, and keeps quiet the ones that
        /// have another job. Nothing is written into it.
        fn go_live(&mut self, back: &Sender<Ask>) -> Result<(), String> {
            let wrong = |err: breakerbox_mouse::hidpp::Error| format!("The mouse refused the change: {err:?}.");
            (self.live, self.ears) = (None, None);
            // Not read when the mouse turned up (it was busy, say): asked for again.
            if self.buttons.is_empty() {
                self.read_profile();
            }
            if self.buttons.is_empty() {
                return Err("The mouse's buttons couldn't be read, so it stays on its own memory.".to_string());
            }
            // Able to report its buttons at all? Asked before anything is changed.
            if self.mouse.place_of(feature::BUTTON_SPY).map_err(wrong)?.is_none() {
                return Err("This mouse can't hand its buttons to the PC, so it stays on its own memory.".to_string());
            }
            self.mouse.set_settings_from(SettingsFrom::Pc).map_err(wrong)?;
            let place = self.mouse.report_buttons(true).map_err(wrong)?.ok_or("The mouse refused the change.")?;
            if !self.act_as(acts_as(&self.name, &self.buttons)) {
                return Err("The mouse refused the change.".to_string());
            }
            let back = back.clone();
            self.live = Live::start((self.product, self.index, place), &self.name, self.buttons.clone(), move |what, down| {
                let _ = back.send(Ask::Pressed(what, down));
            });
            if self.live.is_none() { Err("The mouse's buttons can't be listened to.".to_string()) } else { Ok(()) }
        }

        /// The mouse back on its own memory, acting for itself.
        fn go_back(&mut self) {
            (self.live, self.ears) = (None, None);
            // An answer can go missing, so each is asked again until the mouse
            // says it is so: a button left silent would stay that way.
            if !self.buttons.is_empty() && matches!(self.mouse.place_of(feature::BUTTON_SPY), Ok(Some(_)) | Err(_)) {
                let _ = (0..3).any(|_| self.mouse.report_buttons(false).is_ok());
                self.act_as(std::array::from_fn(|button| if button < self.buttons.len() { button as u8 + 1 } else { 0 }));
            }
            self.follow(SettingsFrom::Mouse);
        }

        /// Does something with the mouse's stored profiles. With its memory
        /// off the mouse won't say which profile it is on (it says none),
        /// so nothing can be read from it or saved to it: it is put back
        /// on its memory for that moment, and then left as it was.
        fn on_memory<R>(&mut self, with: impl FnOnce(&mut Device<Parts>) -> R) -> R {
            let off = (0..3).find_map(|_| self.mouse.settings_from().ok()).flatten() == Some(SettingsFrom::Pc);
            if !off {
                return with(&mut self.mouse);
            }
            let dpi = self.mouse.dpi().ok().flatten();
            self.follow(SettingsFrom::Mouse);
            let done = with(&mut self.mouse);
            self.follow(SettingsFrom::Pc);
            if let Some(dpi) = dpi {
                let _ = self.mouse.set_dpi(dpi);
            }
            if self.live.is_some() {
                let _ = (0..3).any(|_| self.mouse.report_buttons(true).is_ok());
            }
            done
        }

        /// Has the mouse follow its own memory or the PC, and makes sure of it.
        fn follow(&mut self, whose: SettingsFrom) {
            for _ in 0..4 {
                let _ = self.mouse.set_settings_from(whose);
                if self.mouse.settings_from().ok().flatten().is_none_or(|now| now == whose) {
                    break;
                }
            }
        }

        /// The buttons and speeds of the profile in use, as stored in the mouse.
        fn read_profile(&mut self) {
            (self.buttons, self.speeds, self.profile) = self.on_memory(buttons_of);
        }

        /// Sets which button each acts as, and makes sure of it.
        fn act_as(&mut self, map: [u8; 16]) -> bool {
            (0..4).any(|_| {
                let _ = self.mouse.set_acts_as(&map);
                self.mouse.acts_as().ok().flatten() == Some(map)
            })
        }

        /// The buttons' jobs have changed: the listener and the mouse are told.
        fn new_jobs(&mut self) {
            if let Some(live) = &self.live {
                live.set(self.buttons.clone());
                self.act_as(acts_as(&self.name, &self.buttons));
            }
        }
    }

    fn buttons_of(mouse: &mut Device<Parts>) -> (Vec<Job>, Option<Speeds>, Option<u16>) {
        breakerbox_mouse::buttons::in_use(mouse).map(|(sector, profile, buttons)| ((0..buttons).map(|button| profile.job(button)).collect(), Some(profile.speeds()), Some(sector))).unwrap_or_default()
    }

    impl Hand for Found {
        fn read(&mut self) -> Option<Read> {
            let dpi = self.mouse.dpi().ok()?;
            let rate = self.mouse.report_rate().ok()?.map(|(now, _)| now);
            Some(Read { dpi, rate })
        }
        fn set_dpi(&mut self, dpi: u16) -> bool {
            self.mouse.set_dpi(dpi).unwrap_or(false)
        }
        fn set_rate(&mut self, milliseconds: u8) -> bool {
            self.mouse.set_report_rate(milliseconds).unwrap_or(false)
        }
    }

    /// Has the mouse use another of its profiles: its buttons and speeds are that profile's then. A mouse whose buttons Breakerbox does follows its memory for the moment it takes.
    fn switch(found: &mut Found, sector: u16, back: &Sender<Ask>) -> Result<(), String> {
        let live = found.live.is_some();
        if live {
            found.go_back();
        }
        let done = breakerbox_mouse::buttons::take_up(&mut found.mouse, sector);
        found.read_profile();
        if live {
            found.go_live(back)?;
        }
        done
    }

    /// On the user's PC only, reads only: which profile the mouse says it is using, and whether its buttons can be read, as it stands now.
    #[test]
    #[ignore]
    fn mouse_profile_in_use_on_this_pc() {
        let mut mouse = Device::new(parts_of(0xC53A).expect("no receiver"), 1);
        // With `BREAKERBOX_MOUSE_CHANGES=yes`, the same with its memory off for a moment.
        let changes = std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref() == Ok("yes");
        for turn in 0..if changes { 5 } else { 40 } {
            std::thread::sleep(Duration::from_millis(300));
            if changes && turn == 2 {
                println!("MEMORY OFF {:?}", mouse.set_settings_from(SettingsFrom::Pc));
            }
            let place = mouse.place_of(feature::PROFILES);
            let said = place.clone().ok().flatten().map(|place| mouse.ask(place, 4, &[]).map(|said| said[..4].to_vec()));
            println!("STANDS {:?} IN USE {said:?} READ {:?}", mouse.settings_from(), breakerbox_mouse::buttons::in_use(&mut mouse).map(|(sector, _, buttons)| (sector, buttons)));
        }
        if changes {
            println!("MEMORY ON {:?} {:?}", mouse.set_settings_from(SettingsFrom::Mouse), mouse.settings_from());
        }
    }

    /// For a test: the mouse taken off its own memory, as a Breakerbox cut short leaves it.
    #[cfg(test)]
    pub fn off_memory() {
        if let Some(mut found) = find().1 {
            found.follow(SettingsFrom::Pc);
        }
    }

    /// For a test: whether the mouse follows its own memory, and which button each acts as. Reads.
    #[cfg(test)]
    pub fn stands() -> Option<(bool, [u8; 16])> {
        let mut found = find().1?;
        Some((found.mouse.settings_from().ok()?? == SettingsFrom::Mouse, found.mouse.acts_as().ok()??))
    }

    /// Whether any place a mouse could be is plugged in, and the mouse
    /// itself when it answers.
    fn find() -> (bool, Option<Found>) {
        let mut plugged = false;
        for (product, index) in RECEIVERS.map(|product| (product, 1)).into_iter().chain(PLUGGED.map(|product| (product, 0xFF))) {
            let Some(parts) = parts_of(product) else { continue };
            plugged = true;
            let mut mouse = Device::new(parts, index);
            // A mouse has a pointer speed: a mat or a keyboard behind
            // the same kind of receiver doesn't.
            if !matches!(mouse.place_of(feature::DPI), Ok(Some(_))) {
                continue;
            }
            let name = mouse.name().ok().flatten().unwrap_or_else(|| "Mouse".to_string());
            let range = mouse.dpi_choices().ok().flatten().and_then(|choices| choices.range);
            let rates = mouse.report_rate().ok().flatten().map(|(_, rates)| rates).unwrap_or_default();
            let profiles = breakerbox_mouse::buttons::profiles(&mut mouse).unwrap_or_default();
            let room = breakerbox_mouse::buttons::room(&mut mouse);
            let mut found = Found { mouse, name, range, rates, buttons: Vec::new(), speeds: None, profiles, profile: None, room, product, index, live: None, ears: None };
            // An answer can go missing: asked for once more where nothing came.
            for _ in 0..2 {
                if found.buttons.is_empty() {
                    found.read_profile();
                }
            }
            return (true, Some(found));
        }
        (plugged, None)
    }

    /// Another maker's mouse: only its speed, rate and battery.
    struct Other {
        /// What it goes by in mouse.json.
        key: String,
        mouse: breakerbox_gear::razer::Mouse,
        kept: Kept,
        minder: Minder,
        battery: Option<(u8, bool)>,
        battery_at: Option<Instant>,
        /// As it was last seen: shown, marked asleep, while it doesn't answer.
        last: Option<MouseNow>,
    }

    /// Looks after another maker's mouse for one round, where one is
    /// plugged in: what the page is to show. `None` where there is none.
    fn other_round(other: &mut Option<Other>, dir: &std::path::Path) -> Option<MouseNow> {
        let Some((product, path)) = breakerbox_gear::razer_mouse_here() else {
            *other = None;
            return None;
        };
        let key = format!("1532:{product:04x}");
        // Never while Razer's own program has it.
        if let Some(app) = crate::desk::holder(&format!("gear:{key}"), &WindowsLister.running()) {
            *other = None;
            return Some(MouseNow { state: MouseState::HeldBy(app.to_string()), ..Default::default() });
        }
        if other.as_ref().is_none_or(|has| has.key != key) {
            let mouse = breakerbox_gear::open_razer_mouse(product, &path)?;
            crate::log::say("mouse", &format!("{} ({key}) found", mouse.name()));
            *other = Some(Other { kept: super::load_other(dir, &key), key, mouse, minder: Minder::default(), battery: None, battery_at: None, last: None });
        }
        let other = other.as_mut()?;
        let Some(read) = other.minder.round(&mut other.mouse, &other.kept) else {
            // Asleep, or switched off: as it was last seen, with what was chosen for it.
            return Some(match &other.last {
                Some(last) => MouseNow { state: MouseState::Asleep, dpi: other.kept.dpi.or(last.dpi), rate: other.kept.rate.or(last.rate), ..last.clone() },
                None => MouseNow { state: MouseState::Asleep, name: other.mouse.name().to_string(), kept: other.kept, ..Default::default() },
            });
        };
        // The battery changes slowly: asked for twice a minute.
        if other.battery_at.is_none_or(|at| at.elapsed() >= Duration::from_secs(30)) {
            other.battery_at = Some(Instant::now());
            other.battery = other.mouse.battery().or(other.battery);
        }
        let told = MouseNow { state: MouseState::Here, name: other.mouse.name().to_string(), battery: other.battery, dpi: read.dpi, range: Some(other.mouse.range()), rate: read.rate, rates: other.mouse.rates(), kept: other.kept, ..Default::default() };
        other.last = Some(told.clone());
        Some(told)
    }

    fn run(dir: PathBuf, mut kept: Kept, now: Arc<Mutex<MouseNow>>, looked: Arc<Mutex<Instant>>, asked: Receiver<Ask>, back: Sender<Ask>) {
        let mut found: Option<Found> = None;
        let mut other: Option<Other> = None;
        let mut minder = Minder::default();
        let mut buttons_note: Option<String> = None;
        let mut profiles_note: Option<String> = None;
        let mut speeds_note: Option<String> = None;
        // The mouse as it was last seen: shown, marked asleep, while it
        // doesn't answer.
        let mut last: Option<MouseNow> = None;
        // The speed to go back to when DPI shift is let go.
        let mut before_shift: Option<u16> = None;
        let mut live_note: Option<String> = None;
        let mut next = Instant::now();
        loop {
            let ask = match asked.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(ask) => Some(ask),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => Some(Ask::End),
            };
            if matches!(ask, Some(Ask::End)) {
                // Without Breakerbox the mouse runs on its own memory again.
                if kept.live == Some(true) {
                    // One that missed its last look is looked for once more.
                    if found.is_none() && holder(Maker::Logitech, Kind::Mouse, &WindowsLister.running()).is_none() {
                        found = find().1;
                    }
                    if let Some(found) = found.as_mut() {
                        found.go_back();
                    }
                } else if let Some(found) = found.as_mut() {
                    found.listen(false);
                }
                return;
            }
            // Speed buttons act at once, with none of the looking around below.
            if let (Some(Ask::Pressed(what, down)), Some(found)) = (&ask, found.as_mut())
                && let 3..=7 = *what
            {
                if let Some(speeds) = found.speeds {
                    let now = found.mouse.dpi().ok().flatten().unwrap_or(speeds.dpi[0]);
                    let to = match (*what, *down) {
                        (7, true) => {
                            before_shift = Some(now);
                            speeds.dpi.get(usize::from(speeds.shift)).copied()
                        }
                        (7, false) => before_shift.take(),
                        (6, true) => speeds.dpi.get(usize::from(speeds.usual)).copied(),
                        (what, true) => next_speed(&speeds.dpi, now, what),
                        _ => None,
                    };
                    if let Some(dpi) = to.filter(|dpi| *dpi != 0) {
                        found.set_dpi(dpi);
                    }
                }
                continue;
            }
            // Never while Logitech's own program has the mouse.
            let held = holder(Maker::Logitech, Kind::Mouse, &WindowsLister.running());
            if held.is_some() {
                found = None;
                minder.gone();
            }
            // Another maker's mouse, where that is the one on the page: what is chosen is its own.
            let mut ask = ask;
            if let (None, Some(other)) = (&found, other.as_mut()) {
                use breakerbox_mouse::mind::Hand;
                match ask {
                    Some(Ask::Dpi(dpi)) => {
                        let dpi = snap(dpi, other.mouse.range());
                        other.kept.dpi = Some(dpi);
                        super::save_other(&dir, &other.key, &other.kept);
                        other.mouse.set_dpi(dpi);
                        ask = None;
                    }
                    Some(Ask::Rate(milliseconds)) if other.mouse.rates().contains(&milliseconds) => {
                        other.kept.rate = Some(milliseconds);
                        super::save_other(&dir, &other.key, &other.kept);
                        other.mouse.set_rate(milliseconds);
                        ask = None;
                    }
                    _ => {}
                }
            }
            match ask {
                Some(Ask::Dpi(dpi)) => {
                    let dpi = found.as_ref().and_then(|found| found.range).map_or(dpi, |range| snap(dpi, range));
                    kept.dpi = Some(dpi);
                    save(&dir, &kept);
                    if let Some(found) = found.as_mut() {
                        found.set_dpi(dpi);
                    }
                }
                // Only a rate the mouse has.
                Some(Ask::Rate(milliseconds)) if found.as_ref().is_none_or(|found| found.rates.contains(&milliseconds)) => {
                    kept.rate = Some(milliseconds);
                    save(&dir, &kept);
                    if let Some(found) = found.as_mut() {
                        found.set_rate(milliseconds);
                    }
                }
                Some(Ask::Buttons(changes)) => {
                    buttons_note = Some(match found.as_mut() {
                        Some(found) => match found.on_memory(|mouse| breakerbox_mouse::buttons::change(mouse, &changes)) {
                            Ok(profile) => {
                                found.buttons = (0..found.buttons.len()).map(|button| profile.job(button)).collect();
                                found.new_jobs();
                                super::SAVED.to_string()
                            }
                            Err(why) => why,
                        },
                        None => "The mouse isn't answering, so nothing was saved.".to_string(),
                    });
                }
                Some(Ask::Speeds(mut speeds)) => {
                    speeds_note = Some(match found.as_mut() {
                        Some(found) => {
                            // Each one a speed the sensor has; an empty place stays empty.
                            if let Some(range) = found.range {
                                speeds.dpi = speeds.dpi.map(|dpi| if dpi == 0 { 0 } else { snap(dpi, range) });
                            }
                            match found.on_memory(|mouse| breakerbox_mouse::buttons::change_speeds(mouse, speeds)) {
                                Ok(profile) => {
                                    found.speeds = Some(profile.speeds());
                                    super::SAVED.to_string()
                                }
                                Err(why) => why,
                            }
                        }
                        None => "The mouse isn't answering, so nothing was saved.".to_string(),
                    });
                }
                Some(Ask::Profile(sector)) => {
                    if let Some(found) = found.as_mut() {
                        buttons_note = switch(found, sector, &back).err();
                    }
                }
                Some(Ask::Profiles(change)) => {
                    use breakerbox_mouse::buttons::{make, profiles, put_back, remove, rename};
                    profiles_note = Some(match found.as_mut() {
                        Some(found) => {
                            let done = match change {
                                // The new one is switched to, so its buttons and speeds are what the page shows.
                                super::ProfileChange::Make(name) => found.on_memory(|mouse| make(mouse, &name)).and_then(|sector| switch(found, sector, &back)),
                                super::ProfileChange::Rename(sector, name) => found.on_memory(|mouse| rename(mouse, sector, &name)),
                                super::ProfileChange::Remove(sector) => found.on_memory(|mouse| remove(mouse, sector)),
                                super::ProfileChange::PutBack(sector, _) => found.on_memory(|mouse| put_back(mouse, sector)),
                            };
                            found.profiles = profiles(&mut found.mouse).unwrap_or_default();
                            found.room = breakerbox_mouse::buttons::room(&mut found.mouse);
                            found.read_profile();
                            found.new_jobs();
                            done.map_or_else(|why| why, |()| super::SAVED.to_string())
                        }
                        None => "The mouse isn't answering, so nothing was saved.".to_string(),
                    });
                }
                Some(Ask::OwnMemory(on)) => {
                    kept.live = Some(!on);
                    save(&dir, &kept);
                    live_note = None;
                    if let Some(found) = found.as_mut() {
                        if on {
                            found.go_back();
                        } else {
                            live_note = found.go_live(&back).err();
                            if live_note.is_some() {
                                // It stays on its own memory, where its buttons do work.
                                found.go_back();
                                kept.live = Some(false);
                                save(&dir, &kept);
                            }
                        }
                    }
                }
                // Next profile, previous profile, or round and round.
                Some(Ask::Pressed(what @ 8..=10, true)) => {
                    if let Some(found) = found.as_mut()
                        && !found.profiles.is_empty()
                    {
                        let count = found.profiles.len();
                        let at = found.profiles.iter().position(|(sector, _)| Some(*sector) == found.profile).unwrap_or(0);
                        let to = found.profiles[if what == 9 { (at + count - 1) % count } else { (at + 1) % count }].0;
                        if Some(to) != found.profile {
                            buttons_note = switch(found, to, &back).err();
                        }
                    }
                }
                _ => {}
            }
            let mut told = MouseNow { kept, buttons_note: buttons_note.clone(), speeds_note: speeds_note.clone(), profiles_note: profiles_note.clone(), ..Default::default() };
            if let Some(app) = held {
                told.state = MouseState::HeldBy(app.to_string());
            } else {
                let mut plugged = true;
                if found.is_none() {
                    (plugged, found) = find();
                }
                let read = found.as_mut().and_then(|found| minder.round(found, &kept));
                match (found.as_mut(), read) {
                    (Some(found), Some(read)) => {
                        told.state = MouseState::Here;
                        told.name = found.name.clone();
                        (told.dpi, told.rate, told.range, told.rates) = (read.dpi, read.rate, found.range, found.rates.clone());
                        // A battery answer that went missing: as it last was.
                        let battery = found.mouse.battery().ok().flatten().and_then(|battery| Some((battery.percent?, battery.charging)));
                        told.battery = battery.or(last.as_ref().and_then(|last| last.battery));
                        // An answer that went missing: as it last was.
                        let mut own = found.mouse.settings_from().ok().flatten().map(|from| from == SettingsFrom::Mouse);
                        // Left without its memory by something else (a Breakerbox that
                        // was cut short): taken as the user's choice.
                        if kept.live.is_none() && own == Some(false) {
                            kept.live = Some(true);
                            save(&dir, &kept);
                        }
                        // Just turned up, or back from being switched off (it then follows its own memory again): its buttons are taken over once more.
                        if kept.live == Some(true) && own.is_some() && (own == Some(true) || !found.live.as_ref().is_some_and(Live::running)) {
                            // (One that didn't take it just now is asked again at the next look.)
                            let went = found.go_live(&back);
                            crate::log::stands("mouse buttons", &went.as_ref().err().map_or_else(|| "done by Breakerbox".to_string(), |why| format!("not taken: {why} {}", breakerbox_mouse::hidpp::missed())));
                            if went.is_ok() {
                                own = Some(false);
                            }
                        }
                        if own == Some(true) {
                            let open = looked.lock().unwrap().elapsed() < WATCHED_FOR;
                            found.listen(open);
                        }
                        crate::log::stands("mouse", &format!("{} answers, on-board memory {}", found.name, match own {
                            Some(true) => "on",
                            Some(false) => "off",
                            None => "unknown",
                        }));
                        told.live_note = live_note.clone();
                        told.own_memory = own.or(last.as_ref().and_then(|last| last.own_memory));
                        // Not read yet, on a mouse that stores them: asked for again at each look.
                        if found.buttons.is_empty() && own.is_some() {
                            found.read_profile();
                        }
                        told.buttons = found.buttons.clone();
                        told.speeds = found.speeds;
                        (told.profiles, told.profile) = (found.profiles.clone(), found.profile);
                        // (The one in use can be missing from the mouse's own list: seen on a G502 HERO.)
                        if let Some(used) = found.profile.filter(|used| !told.profiles.is_empty() && told.profiles.iter().all(|(sector, _)| sector != used)) {
                            told.profiles.insert(0, (used, format!("Profile {used}")));
                        }
                        told.profiles_room = found.room;
                        last = Some(told.clone());
                    }
                    _ => {
                        // Asked again from scratch next time: it may
                        // have been unplugged, or be another mouse.
                        found = None;
                        if !plugged {
                            last = None;
                        }
                        // With no Logitech mouse plugged in, another maker's has the page.
                        let theirs = if plugged { None } else { other_round(&mut other, &dir) };
                        if plugged {
                            other = None;
                        }
                        if plugged {
                            crate::log::stands("mouse", "plugged in, gives no answer");
                        }
                        told = match &last {
                            _ if theirs.is_some() => theirs.unwrap_or_default(),
                            Some(last) => MouseNow { state: MouseState::Asleep, kept, dpi: kept.dpi.or(last.dpi), rate: kept.rate.or(last.rate), ..last.clone() },
                            None => MouseNow { state: if plugged { MouseState::Asleep } else { MouseState::NotFound }, kept, ..Default::default() },
                        };
                    }
                }
            }
            crate::notices::mouse(told.battery.filter(|_| told.state == MouseState::Here).map(|(percent, charging)| (told.name.clone(), percent, charging)));
            *now.lock().unwrap() = told;
            let watched = looked.lock().unwrap().elapsed() < WATCHED_FOR;
            next = Instant::now() + if watched { WATCHED } else { UNWATCHED };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_chosen_for_the_mouse_is_there_again_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-mouse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir), Kept::default());
        save(&dir, &Kept { dpi: Some(1600), rate: Some(2), live: Some(true) });
        assert_eq!(load(&dir), Kept { dpi: Some(1600), rate: Some(2), live: Some(true) });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On the user's PC only (`--ignored`): the real mouse through the
    /// worker. Reads only, unless `BREAKERBOX_MOUSE_CHANGES=yes`: then the
    /// pointer speed goes up one step and back.
    #[test]
    #[ignore]
    fn mouse_worker_on_this_pc() {
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-mouse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mice = open(dir.clone());
        let until = |wanted: &dyn Fn(&MouseNow) -> bool| {
            let began = Instant::now();
            loop {
                let now = mice.look();
                if wanted(&now) || began.elapsed() > Duration::from_secs(6) {
                    return (now, began.elapsed());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        let (now, took) = until(&|now| now.state == MouseState::Here);
        println!("MOUSE after {took:?}: {now:?}");
        assert_eq!(now.state, MouseState::Here, "the mouse can't be reached: wake it, and close G HUB");
        if std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref() != Ok("yes") {
            return;
        }
        let (was, (_, _, step)) = (now.dpi.expect("a speed"), now.range.expect("a range"));
        mice.set_dpi(was + step);
        let (now, took) = until(&|now| now.dpi == Some(was + step));
        println!("CHANGED after {took:?}: {:?}", now.dpi);
        mice.set_dpi(was);
        let (back, took) = until(&|now| now.dpi == Some(was));
        println!("BACK after {took:?}: {:?}", back.dpi);
        assert_eq!((now.dpi, back.dpi), (Some(was + step), Some(was)));
        drop(mice);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On the user's PC only, with `BREAKERBOX_MOUSE_CHANGES=yes`: Breakerbox takes the real mouse's buttons over, and gives the mouse back to its own memory when it ends. No button has to be pressed, and nothing is written into the mouse.
    #[test]
    #[ignore]
    fn mouse_buttons_taken_over_and_given_back_on_this_pc() {
        use std::time::{Duration, Instant};
        if std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref() != Ok("yes") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        println!("AT FIRST {:?}", real::stands());
        // Started while the mouse is already off its memory (a Breakerbox that was cut short): its buttons are still read, and can still be saved.
        real::off_memory();
        {
            let mice = open(dir.clone());
            let began = Instant::now();
            while mice.look().buttons.is_empty() && began.elapsed() < Duration::from_secs(8) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let now = mice.look();
            println!("CUT SHORT: buttons {} speeds {:?} profile {:?} memory {:?} note {:?}", now.buttons.len(), now.speeds, now.profile, now.own_memory, now.live_note);
            assert_eq!((now.buttons.len(), now.profile.is_some()), (11, true));
            // The same job as it has: nothing in the mouse comes out different.
            mice.set_buttons(vec![(10, now.buttons[10])]);
            std::thread::sleep(Duration::from_secs(3));
            println!("SAVED {:?} STANDS {:?}", mice.look().buttons_note, real::stands());
            assert_eq!(mice.look().buttons_note.as_deref(), Some(SAVED));
        }
        println!("AFTER {:?}", real::stands());
        let _ = std::fs::remove_dir_all(&dir);
        for turn in ["asked for", "by itself at the next start", "again", "and again"] {
            let mice = open(dir.clone());
            let until = |wanted: &dyn Fn(&MouseNow) -> bool| {
                let began = Instant::now();
                while !wanted(&mice.look()) && began.elapsed() < Duration::from_secs(8) {
                    std::thread::sleep(Duration::from_millis(50));
                }
                (mice.look(), began.elapsed())
            };
            until(&|now| now.state == MouseState::Here);
            if turn == "asked for" {
                mice.set_own_memory(false);
            }
            let (now, took) = until(&|now| now.own_memory == Some(false));
            println!("{turn}: memory {:?} after {took:?}, note {:?}, buttons {:?}", now.own_memory, now.live_note, now.buttons.iter().map(|job| job.says()).collect::<Vec<_>>());
            let during = real::stands();
            println!("DURING {during:?}");
            drop(mice);
            let after = real::stands();
            println!("AFTER {after:?}");
            if turn == "and again" {
                // On its own memory with the page open: it still reports its buttons, for the picture.
                let _ = std::fs::remove_dir_all(&dir);
                let mice = open(dir.clone());
                let began = Instant::now();
                while began.elapsed() < Duration::from_secs(20) {
                    mice.look();
                    if crate::mouse_live::pressed() != 0 {
                        println!("LIT {:011b} at {:?}", crate::mouse_live::pressed(), began.elapsed());
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                println!("WITH MEMORY ON {:?}", mice.look().own_memory);
            }
            assert_eq!(now.own_memory, Some(false));
            assert_eq!(during, Some((false, crate::mouse_live::acts_as(&now.name, &now.buttons))));
            assert!(after.is_some_and(|(own, acts)| own && acts[..11] == [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_report_rate_reads_as_reports_a_second() {
        assert_eq!([1, 2, 4, 8].map(rate_label), ["1000 Hz", "500 Hz", "250 Hz", "125 Hz"]);
    }
}
