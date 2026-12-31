//! The fans plugged into the motherboard, for the Cooling page: listed
//! with the hub's own, and run by the same presets. A thread of its own
//! speaks to the board, since some boards take a tenth of a second to
//! take a change.
//!
//! A fan with no preset is the board's: Breakerbox only reads its speed.
//! What a header was set to before is kept on disk while Breakerbox has
//! it, so it is put back even after a program that was cut short.

use crate::engine::Cooler;
use breakerbox_cooling::keeper::{Lights, Reads};
use breakerbox_cooling::{FanSetting, Now, target};
use breakerbox_core::{Cooling, CoolingState, FanInfo};
use breakerbox_link::Kind;
use breakerbox_sensors::board::{Before, Chip, HeaderNow, Ports};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How the serial of every fan on the board starts.
pub const BOARD: &str = "board:";
const FILE: &str = "board-fans.json";
const EVERY: Duration = Duration::from_secs(1);
/// How often it is checked that the board still leaves a fan to
/// Breakerbox, and what else is running.
const CHECK_EVERY: Duration = Duration::from_secs(5);
/// A change smaller than this waits for the next check.
const SMALL: u8 = 2;

/// The board's headers, by serial.
pub trait Headers: Send {
    /// The chips' names.
    fn about(&self) -> String;
    fn read(&mut self) -> Vec<(String, HeaderNow)>;
    fn before(&mut self, serial: &str) -> Option<Before>;
    fn taken(&mut self, serial: &str) -> Option<bool>;
    fn set(&mut self, serial: &str, percent: u8) -> bool;
    fn give_back(&mut self, serial: &str, before: Before) -> bool;
}

impl<P: Ports> Headers for Vec<Chip<P>> {
    fn about(&self) -> String {
        self.iter().map(|chip| format!("{} at {:#X}", chip.name, chip.base())).collect::<Vec<_>>().join(", ")
    }
    fn read(&mut self) -> Vec<(String, HeaderNow)> {
        self.iter_mut().enumerate().flat_map(|(chip, one)| one.read().into_iter().enumerate().map(move |(header, now)| (format!("{BOARD}{}:{}", chip + 1, header + 1), now)).collect::<Vec<_>>()).collect()
    }
    fn before(&mut self, serial: &str) -> Option<Before> {
        let (chip, header) = place_of(serial)?;
        self.get_mut(chip)?.before(header)
    }
    fn taken(&mut self, serial: &str) -> Option<bool> {
        let (chip, header) = place_of(serial)?;
        self.get_mut(chip)?.taken(header)
    }
    fn set(&mut self, serial: &str, percent: u8) -> bool {
        place_of(serial).and_then(|(chip, header)| Some(self.get_mut(chip)?.set(header, percent))).unwrap_or(false)
    }
    fn give_back(&mut self, serial: &str, before: Before) -> bool {
        place_of(serial).and_then(|(chip, header)| Some(self.get_mut(chip)?.give_back(header, before))).unwrap_or(false)
    }
}

/// Which chip and which header, counted from nothing.
fn place_of(serial: &str) -> Option<(usize, usize)> {
    let (chip, header) = serial.strip_prefix(BOARD)?.split_once(':')?;
    Some((chip.parse::<usize>().ok()?.checked_sub(1)?, header.parse::<usize>().ok()?.checked_sub(1)?))
}

/// The number a fan on the board goes by: a second chip's follow on.
pub fn number_of(serial: &str) -> Option<usize> {
    place_of(serial).map(|(chip, header)| chip * 16 + header + 1)
}

/// Whether headers that read no speed are listed too. Until the program closes.
static ALL: AtomicBool = AtomicBool::new(false);
/// How many of those there are.
static QUIET: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// The board, its chips and every header, for the PC details.
static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How many headers read no speed, and whether they are listed.
pub fn quiet() -> (usize, bool) {
    (QUIET.load(Relaxed), ALL.load(Relaxed))
}

pub fn list_quiet(on: bool) {
    ALL.store(on, Relaxed);
}

/// The board, its chips and every header as last read, a line each.
pub fn told() -> Vec<String> {
    TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
}

#[derive(Default)]
struct State {
    all: Vec<(String, HeaderNow)>,
    /// The speed each fan is to have. One that isn't here is the board's.
    wanted: BTreeMap<String, u8>,
    notes: BTreeMap<String, String>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    stop: AtomicBool,
}

impl Shared {
    fn held(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// What is in the way of using the board's chip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InTheWay {
    /// An anti-cheat that doesn't stand the driver: it is let go of whole.
    AntiCheat,
    /// Another fan program, by name: the fans are left to it.
    Program(&'static str),
}

/// What is running that Breakerbox makes way for. FACEIT is the one
/// anti-cheat known to refuse PawnIO (read up 2026-12-30); the others run
/// beside Fan Control and its like, which use the same driver.
pub fn in_the_way(running: &[String]) -> Option<InTheWay> {
    let runs = |word: &str| running.iter().any(|name| name.to_lowercase().starts_with(word));
    if runs("faceit") {
        return Some(InTheWay::AntiCheat);
    }
    [("fancontrol", "Fan Control"), ("argusmonitor", "Argus Monitor"), ("speedfan", "SpeedFan")].into_iter().find(|(word, _)| runs(word)).map(|(_, name)| InTheWay::Program(name))
}

type Kept = BTreeMap<String, (u8, u8, u8)>;

struct Hand {
    file: Option<PathBuf>,
    /// What each header Breakerbox has was set to before.
    before: BTreeMap<String, Before>,
    /// The speed each was last given, and when.
    given: BTreeMap<String, (u8, Instant)>,
    /// How many checks in a row the board had a fan back.
    lost: BTreeMap<String, u8>,
}

impl Hand {
    fn new(file: Option<PathBuf>) -> Hand {
        Hand { file, before: BTreeMap::new(), given: BTreeMap::new(), lost: BTreeMap::new() }
    }

    /// Puts back what a Breakerbox that was cut short left behind. After a
    /// restart of the PC the board has already done so itself.
    fn mend(&mut self, board: &mut dyn Headers) {
        let Some(file) = &self.file else { return };
        let Some(kept) = std::fs::read_to_string(file).ok().and_then(|text| serde_json::from_str::<Kept>(&text).ok()) else { return };
        for (serial, (mode, duty, main)) in kept {
            if board.before(&serial).is_some_and(|now| now.mode != mode) {
                board.give_back(&serial, Before { mode, duty, main });
            }
        }
        let _ = std::fs::remove_file(file);
    }

    /// Whether it was kept: nothing is taken before it can be put back.
    fn keep(&self) -> bool {
        let Some(file) = &self.file else { return true };
        if self.before.is_empty() {
            let _ = std::fs::remove_file(file);
            return true;
        }
        let kept: Kept = self.before.iter().map(|(serial, before)| (serial.clone(), (before.mode, before.duty, before.main))).collect();
        serde_json::to_string(&kept).ok().is_some_and(|text| breakerbox_core::write_whole(file, text.as_bytes()).is_ok())
    }

    fn take(&mut self, board: &mut dyn Headers, serial: &str) -> bool {
        if self.before.contains_key(serial) {
            return true;
        }
        let Some(before) = board.before(serial) else { return false };
        self.before.insert(serial.to_string(), before);
        if self.keep() {
            return true;
        }
        self.before.remove(serial);
        false
    }

    /// Hands back every fan that isn't wanted any more.
    fn let_go(&mut self, board: &mut dyn Headers, wanted: &BTreeMap<String, u8>) {
        let done: Vec<String> = self.before.keys().filter(|serial| !wanted.contains_key(*serial)).cloned().collect();
        for serial in &done {
            let before = self.before[serial];
            // One that isn't taken back the first time is tried again.
            if (0..3).any(|_| board.give_back(serial, before)) {
                self.before.remove(serial);
                self.given.remove(serial);
                self.lost.remove(serial);
            }
        }
        if !done.is_empty() {
            self.keep();
        }
    }

    /// One go: every wanted fan at its speed. Gives back what there is to say about each.
    fn round(&mut self, board: &mut dyn Headers, wanted: &BTreeMap<String, u8>, check: bool) -> BTreeMap<String, String> {
        self.let_go(board, wanted);
        for (serial, percent) in wanted {
            if check && self.given.contains_key(serial) {
                match board.taken(serial) {
                    Some(false) => {
                        *self.lost.entry(serial.clone()).or_default() += 1;
                        self.given.remove(serial);
                    }
                    Some(true) => {
                        self.lost.remove(serial);
                    }
                    None => {}
                }
            }
            let due = self.given.get(serial).is_none_or(|(had, at)| had != percent && (had.abs_diff(*percent) >= SMALL || *percent == 100 || at.elapsed() >= CHECK_EVERY));
            if due && self.take(board, serial) && board.set(serial, *percent) {
                self.given.insert(serial.clone(), (*percent, Instant::now()));
            }
        }
        wanted.keys().filter(|serial| self.lost.get(*serial).is_some_and(|times| *times >= 3)).map(|serial| (serial.clone(), "The motherboard keeps taking this fan back.".to_string())).collect()
    }
}

/// Keeps what there is to say about the board for the PC details.
fn tell(about: String, all: &[(String, HeaderNow)]) {
    let mut lines = vec![format!("Fan chip: {about}")];
    lines.extend(all.iter().map(|(serial, now)| {
        let number = |value: Option<String>| value.unwrap_or_else(|| "?".into());
        let percent = match now.percent {
            Some(percent) => format!("{percent} %"),
            None if now.can_set => "the motherboard decides".into(),
            None => "speed only".into(),
        };
        format!("  {}: {} RPM, {percent}", serial.trim_start_matches(BOARD), number(now.rpm.map(|rpm| rpm.to_string())))
    }));
    *TOLD.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = lines;
}

/// The thread's work: until it is told to stop.
fn keep(mut open: impl FnMut() -> Box<dyn Headers>, shared: &Shared, file: Option<PathBuf>, mut other: impl FnMut() -> Option<InTheWay>) {
    let mut hand = Hand::new(file);
    let mut board: Option<Box<dyn Headers>> = None;
    let mut mended = false;
    let mut checked: Option<Instant> = None;
    let mut way = None;
    let nothing = BTreeMap::new();
    let mut looked: Option<Instant> = None;
    while !shared.stop.load(Relaxed) {
        let check = checked.is_none_or(|at| at.elapsed() >= CHECK_EVERY);
        if check {
            checked = Some(Instant::now());
            way = other();
        }
        if way == Some(InTheWay::AntiCheat) {
            if let Some(mut board) = board.take() {
                hand.let_go(board.as_mut(), &nothing);
            }
            let mut state = shared.held();
            state.all.clear();
            state.notes.clear();
            tell("left alone while FACEIT is running".to_string(), &[]);
            drop(state);
        } else {
            let first = board.is_none();
            let board = board.get_or_insert_with(&mut open);
            if first {
                let about = board.about();
                tell(if about.is_empty() { "none found".to_string() } else { about }, &[]);
            }
            if !std::mem::replace(&mut mended, true) {
                hand.mend(board.as_mut());
            }
            let wanted = shared.held().wanted.clone();
            let notes = match way {
                Some(InTheWay::Program(name)) => {
                    hand.let_go(board.as_mut(), &nothing);
                    wanted.keys().map(|serial| (serial.clone(), format!("{name} is running, so this fan is left to {name}."))).collect()
                }
                _ => hand.round(board.as_mut(), &wanted, check),
            };
            if looked.is_none_or(|at| at.elapsed() >= EVERY) {
                looked = Some(Instant::now());
                let all = board.read();
                let mut state = shared.held();
                // A read another program was in the way of leaves the last one standing.
                if !all.is_empty() {
                    tell(board.about(), &all);
                    state.all = all;
                }
                state.notes = notes;
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if let Some(board) = board.as_mut() {
        hand.let_go(board.as_mut(), &nothing);
    }
}

/// The hub's fans, or whatever there is, with the board's beside them.
pub struct WithBoard {
    inner: Box<dyn Cooler>,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    last: BTreeMap<String, u8>,
    /// Headers something has been seen turning on: an empty one isn't listed.
    seen: BTreeSet<String>,
}

impl WithBoard {
    pub fn new(inner: Box<dyn Cooler>, open: impl FnMut() -> Box<dyn Headers> + Send + 'static, file: Option<PathBuf>, other: impl FnMut() -> Option<InTheWay> + Send + 'static) -> WithBoard {
        let shared = Arc::new(Shared::default());
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("board fans".into()).spawn(move || keep(open, &theirs, file, other)).ok();
        WithBoard { inner, shared, thread, last: BTreeMap::new(), seen: BTreeSet::new() }
    }
}

impl Drop for WithBoard {
    fn drop(&mut self) {
        // The thread hands every fan back before it ends.
        self.shared.stop.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Cooler for WithBoard {
    fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Cooling {
        let mut cooling = self.inner.round(wanted, holder, settings, reads);
        let mut state = self.shared.held();
        if !wanted {
            state.wanted.clear();
            self.last.clear();
            return cooling;
        }
        let mut fans = Vec::new();
        let mut speeds = BTreeMap::new();
        let (mut quiet, all) = (0, ALL.load(Relaxed));
        for (serial, now) in &state.all {
            let own = settings.iter().find(|setting| setting.serial == *serial).filter(|_| now.can_set);
            if now.rpm.is_some_and(|rpm| rpm > 0) || own.is_some() {
                self.seen.insert(serial.clone());
            }
            if !self.seen.contains(serial) {
                quiet += usize::from(now.can_set);
                if !(all && now.can_set) {
                    continue;
                }
            }
            let asked = own.map(|setting| target(setting, Kind::Fan, &Now { gpu: reads.gpu, cpu: reads.cpu, coolant: cooling.coolant, own_probe: None, load: reads.load }, self.last.get(serial).copied()));
            if let Some(percent) = asked {
                speeds.insert(serial.clone(), percent);
            }
            let channel = number_of(serial).unwrap_or(0).min(255) as u8;
            fans.push(FanInfo { channel, pump: false, serial: serial.clone(), name: None, rules: Vec::new(), preset: None, rpm: now.rpm, celsius: None, percent: asked.or(now.percent), note: state.notes.get(serial).cloned() });
        }
        QUIET.store(quiet, Relaxed);
        self.last = speeds.clone();
        // A fan that couldn't be read this time keeps the speed it has.
        if !state.all.is_empty() {
            state.wanted = speeds;
        }
        drop(state);
        // Where another program has the hub, the page lists the hub's fans as last seen.
        if !fans.is_empty() && matches!(cooling.state, CoolingState::InCharge | CoolingState::NoHub) {
            cooling.state = CoolingState::InCharge;
            cooling.fans.extend(fans);
        }
        cooling
    }

    fn show(&mut self, serial: Option<&str>) {
        self.inner.show(serial);
    }
    fn lights(&mut self, lights: &Lights) {
        self.inner.lights(lights);
    }
    fn paint(&mut self) -> bool {
        self.inner.paint()
    }
    fn speeds(&mut self) -> Vec<(String, u16)> {
        let mut speeds = self.inner.speeds();
        speeds.extend(self.shared.held().all.iter().filter_map(|(serial, now)| Some((serial.clone(), now.rpm?))));
        speeds
    }
    fn colors_sent(&self) -> u32 {
        self.inner.colors_sent()
    }
    fn troubles(&self) -> (u32, u32) {
        self.inner.troubles()
    }
}

/// The real board's, beside `inner`.
#[cfg(windows)]
pub fn beside(inner: Box<dyn Cooler>) -> WithBoard {
    use breakerbox_devices::Lister;
    let about = |what: &str| breakerbox_install::Key { hive: breakerbox_install::Hive::LocalMachine, path: r"HARDWARE\DESCRIPTION\System\BIOS".to_string() }.text(what).unwrap_or_default();
    let (maker, board) = (about("BaseBoardManufacturer"), about("BaseBoardProduct"));
    let open = move || Box::new(breakerbox_sensors::board::chips(&maker, &board)) as Box<dyn Headers>;
    WithBoard::new(inner, open, Some(breakerbox_core::settings_dir().join(FILE)), || in_the_way(&breakerbox_devices::WindowsLister.running()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_cooling::{Curve, Follows, Rule};

    /// Two headers with a fan on the first, which do as they are told.
    #[derive(Clone, Default)]
    struct Made(Arc<Mutex<BTreeMap<String, (u8, u8)>>>, Arc<AtomicBool>);

    impl Made {
        fn new() -> Made {
            Made(Arc::new(Mutex::new([("board:1:1".to_string(), (4, 128)), ("board:1:2".to_string(), (4, 90))].into())), Arc::default())
        }
        fn has(&self, serial: &str) -> (u8, u8) {
            self.0.lock().unwrap()[serial]
        }
    }

    impl Headers for Made {
        fn about(&self) -> String {
            "made up".into()
        }
        fn read(&mut self) -> Vec<(String, HeaderNow)> {
            self.0.lock().unwrap().iter().map(|(serial, (_, duty))| (serial.clone(), HeaderNow { rpm: Some(if serial.ends_with('1') { 1000 } else { 0 }), percent: Some(duty / 2), can_set: true })).collect()
        }
        fn before(&mut self, serial: &str) -> Option<Before> {
            self.0.lock().unwrap().get(serial).map(|(mode, duty)| Before { mode: *mode, duty: *duty, main: 0 })
        }
        fn taken(&mut self, serial: &str) -> Option<bool> {
            Some(self.0.lock().unwrap().get(serial)?.0 == 0)
        }
        fn set(&mut self, serial: &str, percent: u8) -> bool {
            // A board that won't have it takes the fan straight back.
            let mode = if self.1.load(Relaxed) { 4 } else { 0 };
            self.0.lock().unwrap().insert(serial.into(), (mode, percent));
            true
        }
        fn give_back(&mut self, serial: &str, before: Before) -> bool {
            self.0.lock().unwrap().insert(serial.into(), (before.mode, before.duty));
            true
        }
    }

    struct Hub(CoolingState);
    impl Cooler for Hub {
        fn round(&mut self, wanted: bool, _: Option<&str>, _: &[FanSetting], _: &Reads) -> Cooling {
            Cooling::only(if wanted { self.0.clone() } else { CoolingState::Off })
        }
        fn show(&mut self, _: Option<&str>) {}
        fn lights(&mut self, _: &Lights) {}
    }

    fn follows_gpu(serial: &str) -> FanSetting {
        FanSetting { serial: serial.into(), rules: vec![Rule { follows: Follows::Gpu, curve: Curve::new(vec![(40.0, 30), (80.0, 90)]) }], tuning: Default::default() }
    }

    fn until(what: &str, mut so: impl FnMut() -> bool) {
        let began = Instant::now();
        while !so() {
            assert!(began.elapsed() < Duration::from_secs(10), "waited in vain: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_board_fan_is_the_boards_until_it_has_a_preset_and_again_afterwards() {
        let dir = std::env::temp_dir().join(format!("breakerbox-board-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        let made = Made::new();
        let theirs = made.clone();
        let mut cooler = WithBoard::new(Box::new(Hub(CoolingState::NoHub)), move || Box::new(theirs.clone()), Some(file.clone()), || None);
        let reads = Reads { gpu: Some(60.0), ..Reads::default() };
        until("the fans are read", || !cooler.round(true, None, &[], &reads).fans.is_empty());
        let cooling = cooler.round(true, None, &[], &reads);
        assert_eq!((cooling.state, cooling.fans.len(), cooling.fans[0].rpm, cooling.fans[0].percent), (CoolingState::InCharge, 1, Some(1000), Some(64)), "the empty header is listed, or a hub is needed");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!((made.has("board:1:1"), file.exists()), ((4, 128), false), "a fan nobody gave a preset was touched");
        // A preset: 60 % at 60 degrees.
        until("the preset is followed", || {
            cooler.round(true, None, &[follows_gpu("board:1:1")], &reads);
            made.has("board:1:1") == (0, 60)
        });
        assert!(file.exists() && made.has("board:1:2") == (4, 90));
        // Taken off again, and the same at the end.
        until("the board has the fan back", || {
            cooler.round(true, None, &[], &reads);
            made.has("board:1:1") == (4, 128)
        });
        until("the preset is followed again", || {
            cooler.round(true, None, &[follows_gpu("board:1:1")], &reads);
            made.has("board:1:1") == (0, 60)
        });
        drop(cooler);
        assert_eq!((made.has("board:1:1"), file.exists()), ((4, 128), false), "kept after the end");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_a_program_cut_short_left_is_put_back_and_a_restarted_pc_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("breakerbox-board-mend-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(FILE);
        let mut made = Made::new();
        made.set("board:1:1", 20);
        // The second is as it was: the user has since changed its speed on the board.
        std::fs::write(&file, r#"{"board:1:1":[4,128,0],"board:1:2":[4,50,0]}"#).unwrap();
        Hand::new(Some(file.clone())).mend(&mut made);
        assert_eq!((made.has("board:1:1"), made.has("board:1:2"), file.exists()), ((4, 128), (4, 90), false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_board_that_takes_a_fan_back_is_told_of_and_small_changes_wait() {
        let mut made = Made::new();
        let mut hand = Hand::new(None);
        let wanted = |percent: u8| BTreeMap::from([("board:1:1".to_string(), percent)]);
        hand.round(&mut made, &wanted(50), false);
        hand.round(&mut made, &wanted(51), false);
        assert_eq!(made.has("board:1:1").1, 50, "one point is sent on its own");
        hand.round(&mut made, &wanted(53), false);
        assert_eq!(made.has("board:1:1").1, 53);
        made.1.store(true, Relaxed);
        hand.given.clear();
        let notes: Vec<usize> = (0..4).map(|_| hand.round(&mut made, &wanted(60), true).len()).collect();
        assert_eq!(notes, [0, 0, 0, 1], "said too soon, or not at all");
    }

    #[test]
    fn other_fan_programs_and_faceit_are_made_way_for_and_nothing_else() {
        let of = |name: &str| in_the_way(&["explorer".to_string(), name.to_string()]);
        assert_eq!((of("FanControl"), of("FACEITClient")), (Some(InTheWay::Program("Fan Control")), Some(InTheWay::AntiCheat)));
        assert!(of("EasyAntiCheat_EOS").is_none() && of("BEService").is_none() && of("vgc").is_none());
        assert_eq!((place_of("board:2:3"), number_of("board:2:3"), place_of("board:0:1"), place_of("FAN-A")), (Some((1, 2)), Some(19), None, None));
    }
}
