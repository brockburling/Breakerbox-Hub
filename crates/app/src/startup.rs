//! Apps that start with Windows: which there are, switching each on and
//! off the way Task Manager does (Windows keeps the entry and a note
//! beside it, so nothing is lost), and what each costs.
//!
//! What they cost is read from Windows' own list of running programs
//! (processor time, memory and what each has read and written), in one
//! question for all of them. No program is ever opened to be asked, so
//! a game's anti-cheat has nothing to mind.
//!
//! What an app costs at startup is measured by Breakerbox itself, when
//! it starts with Windows too: each app's first minute, added up. An app
//! that started before Breakerbox is still counted in full, since
//! Windows counts from each program's own start.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const FILE: &str = "startup-costs.json";
/// An app's first minute counts as its startup.
const FIRST: i64 = 60 * SECOND;
/// Apps that start later than this after signing in weren't started by Windows.
const WITHIN: i64 = 150 * SECOND;
/// Windows counts time in tenths of a microsecond.
const SECOND: i64 = 10_000_000;

/// Where Windows keeps an entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// This user's own list, and the two for everyone on the PC.
    UserRun,
    MachineRun,
    MachineRun32,
    /// The Startup folders: this user's, and everyone's.
    UserFolder,
    MachineFolder,
    /// An app from the Microsoft Store: its package's family.
    Package(String),
}

impl Place {
    /// Whether changing it takes Windows' permission.
    fn for_everyone(&self) -> bool {
        matches!(self, Place::MachineRun | Place::MachineRun32 | Place::MachineFolder)
    }

    fn word(&self) -> &'static str {
        match self {
            Place::MachineRun => "run",
            Place::MachineRun32 => "run32",
            Place::MachineFolder => "folder",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub place: Place,
    /// Its name in Windows' list.
    pub name: String,
    /// What a person would call it.
    pub title: String,
    /// The program that goes on running, by its file's name.
    pub program: String,
    pub file: Option<PathBuf>,
    pub on: bool,
    /// Set by whoever manages this PC.
    pub fixed: bool,
}

/// What an app's start took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cost {
    /// Thousandths of a second of processor time.
    pub busy_ms: u64,
    /// Bytes read and written.
    pub moved: u64,
    /// How long after signing in the app was started, in thousandths of a second.
    pub after_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    Low,
    Medium,
    High,
}

impl Cost {
    pub fn weight(&self) -> Weight {
        const MB: u64 = 1_000_000;
        if self.busy_ms >= 5_000 || self.moved >= 400 * MB {
            Weight::High
        } else if self.busy_ms >= 1_000 || self.moved >= 80 * MB {
            Weight::Medium
        } else {
            Weight::Low
        }
    }
}

/// What an app uses while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Use {
    /// Percent of the whole processor, over the last two seconds.
    pub now: f32,
    /// The same, on average since the app was started.
    pub usual: f32,
    /// Bytes of memory nobody else shares.
    pub memory: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub entries: Vec<Entry>,
    /// By the program's name, in lower case.
    pub costs: BTreeMap<String, Cost>,
    pub uses: BTreeMap<String, Use>,
    pub ready: bool,
    pub busy: bool,
    pub note: String,
}

/// One running program, as Windows lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Running {
    pub number: u64,
    pub parent: u64,
    /// The file's name, in lower case.
    pub name: String,
    /// When it was started, and the processor time it has had since.
    pub began: i64,
    pub busy: i64,
    pub memory: u64,
    pub moved: u64,
}

/// Whether a program started by an app is a part of that app: one with
/// a name of the same beginning, or one of the helpers many apps bring.
/// A game started by its launcher isn't.
fn part_of(helper: &str, app: &str) -> bool {
    const HELPERS: [&str; 9] = ["helper", "crash", "webview", "renderer", "cefsharp", "qtwebengine", "updater", "subprocess", "conhost"];
    let stem = |name: &str| name.trim_end_matches(".exe").chars().filter(|letter| letter.is_alphanumeric()).collect::<String>();
    let (helper, app) = (stem(helper), stem(app));
    let same = helper.chars().zip(app.chars()).take_while(|(one, other)| one == other).count();
    same >= 4 && same * 2 >= app.len() || helper == app || HELPERS.iter().any(|word| helper.contains(word))
}

/// Every running program that belongs to an app: the app's own, and the helpers those have started.
fn family<'a>(program: &str, all: &'a [Running]) -> Vec<&'a Running> {
    let program = program.to_lowercase();
    let mut found: Vec<&Running> = all.iter().filter(|one| one.name == program).collect();
    let mut at = 0;
    while at < found.len() {
        let parent = found[at];
        for one in all {
            // (A number is used again once its program is gone: a real child is younger than its parent.)
            if one.parent == parent.number && one.began >= parent.began && part_of(&one.name, &program) && !found.iter().any(|has| has.number == one.number) {
                found.push(one);
            }
        }
        at += 1;
    }
    found
}

/// Adds up each app's first minute, from looks taken along the way.
#[derive(Default)]
struct Starts {
    /// By app, each of its programs as last seen within its first minute.
    seen: BTreeMap<String, BTreeMap<(u64, i64), Running>>,
}

impl Starts {
    fn look(&mut self, programs: &[String], all: &[Running], signed_in: i64, now: i64) {
        for program in programs {
            for one in family(program, all) {
                if one.began - signed_in > WITHIN || one.began < signed_in {
                    continue;
                }
                let kept = self.seen.entry(program.to_lowercase()).or_default();
                // The first look past its first minute is the last one taken in, so a program first seen late is counted too.
                let key = (one.number, one.began);
                if now - one.began <= FIRST + 2 * SECOND || !kept.contains_key(&key) {
                    kept.insert(key, one.clone());
                }
            }
        }
    }

    fn costs(&self, signed_in: i64) -> BTreeMap<String, Cost> {
        let cost = |programs: &BTreeMap<(u64, i64), Running>| Cost {
            busy_ms: programs.values().map(|one| one.busy).sum::<i64>().max(0) as u64 / 10_000,
            moved: programs.values().map(|one| one.moved).sum(),
            after_ms: programs.values().map(|one| one.began - signed_in).min().unwrap_or(0).max(0) as u64 / 10_000,
        };
        self.seen.iter().map(|(program, programs)| (program.clone(), cost(programs))).collect()
    }
}

/// What each app uses, from two looks `apart` (in Windows' time) on a processor with so many cores.
fn uses(programs: &[String], before: &[Running], all: &[Running], now: i64, apart: i64, cores: usize) -> BTreeMap<String, Use> {
    let whole = |busy: i64, time: i64| if time > 0 { (busy.max(0) as f64 / time as f64 / cores.max(1) as f64 * 100.0).min(100.0) as f32 } else { 0.0 };
    let mut found = BTreeMap::new();
    for program in programs {
        let family = family(program, all);
        let Some(oldest) = family.iter().map(|one| one.began).min() else { continue };
        let since: i64 = family.iter().map(|one| one.busy - before.iter().find(|was| (was.number, was.began) == (one.number, one.began)).map_or(one.busy, |was| was.busy)).sum();
        let busy: i64 = family.iter().map(|one| one.busy).sum();
        found.insert(program.to_lowercase(), Use { now: whole(since, apart), usual: whole(busy, now - oldest), memory: family.iter().map(|one| one.memory).sum() });
    }
    found
}

/// The program a line in Windows' list starts, with its path. An app
/// that is started by its own updater (`Update.exe --processStart
/// Discord.exe`) is the app, not the updater.
fn program_in(line: &str) -> (String, Option<PathBuf>) {
    let line = line.trim();
    let (path, told) = match line.strip_prefix('"') {
        Some(rest) => rest.split_once('"').unwrap_or((rest, "")),
        None => match line.to_ascii_lowercase().find(".exe") {
            Some(end) => line.split_at(end + 4),
            None => line.split_once(' ').unwrap_or((line, "")),
        },
    };
    let file = |path: &str| path.rsplit(['\\', '/']).next().unwrap_or_default().to_string();
    if let Some((_, after)) = told.split_once("--processStart") {
        let real = after.trim_start_matches(['=', ' ']).trim_start_matches('"');
        let real = real.split(['"', ' ']).next().unwrap_or_default();
        if real.to_lowercase().ends_with(".exe") {
            return (file(real), Some(PathBuf::from(path)));
        }
    }
    (file(path), Some(PathBuf::from(path)))
}

/// Windows' note beside an entry: whether it is on. No note means on.
fn note_says_on(note: Option<&[u8]>) -> bool {
    note.and_then(|note| note.first()).is_none_or(|first| first & 1 == 0)
}

/// The note Windows itself writes: on, or off since a moment.
fn note(on: bool, now: i64) -> [u8; 12] {
    let mut note = [0u8; 12];
    note[0] = if on { 2 } else { 3 };
    if !on {
        note[4..].copy_from_slice(&now.to_le_bytes());
    }
    note
}

/// A Store app's startup task in the app's own manifest: what it runs, and what it is called.
fn task_in(manifest: &str, task: &str) -> Option<(String, String)> {
    let word = |text: &str, name: &str| text.split_once(&format!("{name}=\"")).and_then(|(_, rest)| rest.split_once('"')).map(|(word, _)| word.to_string());
    let at = manifest.find(&format!("TaskId=\"{task}\""))?;
    let tag = &manifest[manifest[..at].rfind('<')?..];
    let tag = &tag[..tag.find('>')?];
    let extension = &manifest[manifest[..at].rfind("windows.startupTask").and_then(|found| manifest[..found].rfind('<'))?..at];
    let program = word(&extension[..extension.find('>')?], "Executable").or_else(|| manifest.split_once("<Application ").and_then(|(_, rest)| word(rest, "Executable")))?;
    Some((program, word(tag, "DisplayName").unwrap_or_default()))
}

enum Ask {
    /// The page is being looked at.
    Look,
    Set(Entry, bool),
}

struct Startup {
    asks: Mutex<Sender<Ask>>,
    view: Arc<Mutex<View>>,
}

static STARTUP: OnceLock<Startup> = OnceLock::new();

fn held(view: &Mutex<View>) -> std::sync::MutexGuard<'_, View> {
    view.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts the thread that measures, if Windows has just started, and then waits to be asked.
pub fn start(dir: PathBuf) {
    let (asks, asked) = std::sync::mpsc::channel();
    let view = Arc::new(Mutex::new(View { costs: std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default(), ..View::default() }));
    let shared = view.clone();
    let _ = std::thread::Builder::new().name("startup apps".into()).spawn(move || {
        #[cfg(windows)]
        run(&dir, &shared, &asked);
        #[cfg(not(windows))]
        let _ = (dir, shared, asked);
    });
    let _ = STARTUP.set(Startup { asks: Mutex::new(asks), view });
}

fn ask(what: Ask) {
    if let Some(startup) = STARTUP.get() {
        let _ = startup.asks.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).send(what);
    }
}

/// What the page shows. Asking keeps the numbers fresh.
pub fn look() -> View {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if last.is_none_or(|at| at.elapsed() >= Duration::from_secs(1)) {
        *last = Some(Instant::now());
        ask(Ask::Look);
    }
    STARTUP.get().map(|startup| held(&startup.view).clone()).unwrap_or_default()
}

pub fn set(entry: &Entry, on: bool) {
    if let Some(startup) = STARTUP.get() {
        let mut view = held(&startup.view);
        (view.busy, view.note) = (true, String::new());
    }
    ask(Ask::Set(entry.clone(), on));
}

#[cfg(windows)]
fn run(dir: &Path, view: &Mutex<View>, asked: &Receiver<Ask>) {
    let programs = |entries: &[Entry]| entries.iter().map(|entry| entry.program.clone()).filter(|program| !program.is_empty()).collect::<Vec<_>>();
    // Just signed in: every app's first minute is followed.
    let first = real::running();
    let signed_in = first.iter().filter(|one| matches!(one.name.as_str(), "sihost.exe" | "explorer.exe")).map(|one| one.began).min();
    let mut starts = signed_in.filter(|at| real::now() - at < WITHIN).map(|at| (at, Starts::default(), programs(&real::entries())));
    let mut before: (i64, Vec<Running>) = (0, Vec::new());
    let mut listed: Option<Instant> = None;
    let mut watched: Option<Instant> = None;
    loop {
        let watching = watched.is_some_and(|at| at.elapsed() < Duration::from_secs(4));
        let heard = if starts.is_some() || watching {
            match asked.recv_timeout(Duration::from_secs(2)) {
                Ok(heard) => Some(heard),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            // Nobody looks and nothing is measured: this thread sleeps until asked.
            match asked.recv() {
                Ok(heard) => Some(heard),
                Err(_) => return,
            }
        };
        match heard {
            Some(Ask::Look) => {
                if !watching {
                    (before, listed) = ((0, Vec::new()), None);
                }
                watched = Some(Instant::now());
            }
            Some(Ask::Set(entry, on)) => {
                let went = real::set(&entry, on);
                crate::log::say("startup", &format!("{} {}: {}", entry.title, if on { "on" } else { "off" }, went.as_ref().err().map_or("done", |why| why.as_str())));
                let entries = real::entries();
                let mut view = held(view);
                (view.entries, view.busy, view.note) = (entries, false, went.err().unwrap_or_default());
                continue;
            }
            None => {}
        }
        let now = real::now();
        // Asked again within a moment (the page asks once a second): the last look is fresh enough.
        if now - before.0 < 2 * SECOND - SECOND / 10 && !before.1.is_empty() {
            continue;
        }
        let all = real::running();
        if let Some((at, seen, programs)) = &mut starts {
            seen.look(programs, &all, *at, now);
            if now - *at > WITHIN + FIRST {
                let costs = seen.costs(*at);
                let mut view = held(view);
                // One that didn't start this time keeps what was measured before.
                view.costs.extend(costs);
                if let Ok(text) = serde_json::to_string_pretty(&view.costs) {
                    let _ = std::fs::write(dir.join(FILE), text);
                }
                let most: Vec<String> = view.costs.iter().filter(|(_, cost)| cost.weight() > Weight::Low).map(|(program, cost)| format!("{program} {:.1} s, {} MB", cost.busy_ms as f64 / 1000.0, cost.moved / 1_000_000)).collect();
                crate::log::say("startup", &format!("measured {} apps that started with Windows; the heavier ones: {}", programs.len(), if most.is_empty() { "none".to_string() } else { most.join("; ") }));
                drop(view);
                starts = None;
            }
        }
        if watched.is_some_and(|at| at.elapsed() < Duration::from_secs(4)) {
            if listed.is_none_or(|at| at.elapsed() > Duration::from_secs(10)) {
                listed = Some(Instant::now());
                let entries = real::entries();
                for entry in &entries {
                    if let Some(file) = &entry.file {
                        crate::appicons::learn(&entry.program, &file.to_string_lossy());
                    }
                }
                held(view).entries = entries;
            }
            let programs = programs(&held(view).entries);
            let cores = std::thread::available_parallelism().map_or(1, usize::from);
            let uses = uses(&programs, &before.1, &all, now, now - before.0, cores);
            let mut view = held(view);
            (view.uses, view.ready) = (uses, !before.1.is_empty());
        }
        before = (now, all);
    }
}

/// `--startup-app on|off "place|name"`: started by Breakerbox itself
/// with Windows' permission, for an entry that is for everyone on the
/// PC. Only an entry Windows lists is touched.
#[cfg(windows)]
pub fn act(on: bool, which: &str) -> Result<(), String> {
    let entry = real::entries().into_iter().find(|entry| entry.place.for_everyone() && format!("{}|{}", entry.place.word(), entry.name) == which).ok_or("not in Windows' list")?;
    real::write(&entry, on)
}

#[cfg(windows)]
mod real {
    use super::*;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME};
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_BINARY, REG_DWORD, REG_OPTION_NON_VOLATILE, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegEnumKeyExW, RegEnumValueW, RegGetValueW, RegOpenKeyExW,
        RegSetValueExW,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
    const NOTES: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
    const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    pub fn now() -> i64 {
        let mut time = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
        // SAFETY: Windows fills in the one struct it is given.
        unsafe { GetSystemTimeAsFileTime(&mut time) };
        (i64::from(time.dwHighDateTime) << 32) | i64::from(time.dwLowDateTime)
    }

    /// Every running program, from one question to Windows. None is opened.
    pub fn running() -> Vec<Running> {
        use windows_sys::Wdk::System::SystemInformation::{NtQuerySystemInformation, SystemProcessInformation};
        // (Asked for in eights of a byte, so that every number in it lies as Windows means it to.)
        let mut room: Vec<u64> = vec![0; 64 * 1024];
        let mut needed = 0u32;
        for _ in 0..6 {
            // SAFETY: a buffer passed with its size in bytes; Windows writes no further.
            let said = unsafe { NtQuerySystemInformation(SystemProcessInformation, room.as_mut_ptr().cast(), (room.len() * 8) as u32, &mut needed) };
            if said >= 0 {
                break;
            }
            // Too small (the list has grown): with room to spare.
            if said as u32 != 0xC000_0004 {
                return Vec::new();
            }
            room = vec![0; needed as usize / 8 + 16 * 1024];
        }
        // SAFETY: the same memory, seen as the bytes it is.
        let bytes: &[u8] = unsafe { std::slice::from_raw_parts(room.as_ptr().cast(), room.len() * 8) };
        read(bytes, bytes.as_ptr() as u64)
    }

    /// Takes the list apart. `base` is where it lies in memory: names are kept in it by address.
    fn read(bytes: &[u8], base: u64) -> Vec<Running> {
        let long = |at: usize| bytes.get(at..at + 8).map_or(0, |eight| u64::from_le_bytes(eight.try_into().unwrap_or_default()));
        let mut found = Vec::new();
        let mut at = 0usize;
        while at + 256 <= bytes.len() {
            let next = (long(at) & 0xFFFF_FFFF) as usize;
            let length = (long(at + 56) & 0xFFFF) as usize;
            let from = long(at + 64).wrapping_sub(base) as usize;
            let name = from.checked_add(length).and_then(|to| bytes.get(from..to)).map(|name| String::from_utf16_lossy(&name.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two)).collect::<Vec<_>>())).unwrap_or_default();
            if !name.is_empty() {
                found.push(Running {
                    number: long(at + 80),
                    parent: long(at + 88),
                    name: name.to_lowercase(),
                    began: long(at + 32) as i64,
                    busy: (long(at + 40) + long(at + 48)) as i64,
                    memory: long(at + 8),
                    moved: long(at + 232) + long(at + 240),
                });
            }
            if next == 0 {
                break;
            }
            at += next;
        }
        found
    }

    fn open(hive: HKEY, path: &str) -> Option<HKEY> {
        let mut key: HKEY = std::ptr::null_mut();
        // SAFETY: a zero-ended name; the key is closed by whoever asked.
        (unsafe { RegOpenKeyExW(hive, wide(path).as_ptr(), 0, KEY_READ, &mut key) } == ERROR_SUCCESS).then_some(key)
    }

    /// The names of a key's values, or of the keys inside it.
    fn names(hive: HKEY, path: &str, keys: bool) -> Vec<String> {
        let Some(key) = open(hive, path) else { return Vec::new() };
        let mut found = Vec::new();
        for at in 0..10_000 {
            let mut name = [0u16; 1024];
            let mut length = name.len() as u32;
            // SAFETY: an open key, and a buffer passed with its length.
            let went = unsafe {
                if keys {
                    RegEnumKeyExW(key, at, name.as_mut_ptr(), &mut length, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                } else {
                    RegEnumValueW(key, at, name.as_mut_ptr(), &mut length, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
                }
            };
            if went != ERROR_SUCCESS {
                break;
            }
            found.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        // SAFETY: opened above, closed once.
        unsafe { RegCloseKey(key) };
        found
    }

    fn value(hive: HKEY, path: &str, name: &str, kind: u32) -> Option<Vec<u8>> {
        let mut room = vec![0u8; 8192];
        let mut size = room.len() as u32;
        // SAFETY: zero-ended names, and a buffer passed with its size.
        let went = unsafe { RegGetValueW(hive, wide(path).as_ptr(), wide(name).as_ptr(), kind, std::ptr::null_mut(), room.as_mut_ptr().cast(), &mut size) };
        (went == ERROR_SUCCESS).then(|| {
            room.truncate(size as usize);
            room
        })
    }

    fn text(hive: HKEY, path: &str, name: &str) -> Option<String> {
        let bytes = value(hive, path, name, RRF_RT_REG_SZ)?;
        Some(String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|two| u16::from_le_bytes(*two)).take_while(|unit| *unit != 0).collect::<Vec<_>>()))
    }

    fn number(hive: HKEY, path: &str, name: &str) -> Option<u32> {
        value(hive, path, name, RRF_RT_REG_DWORD)?.try_into().ok().map(u32::from_le_bytes)
    }

    /// Where the note beside an entry is kept.
    fn note_of(place: &Place) -> Option<(HKEY, String)> {
        Some(match place {
            Place::UserRun => (HKEY_CURRENT_USER, format!(r"{NOTES}\Run")),
            Place::UserFolder => (HKEY_CURRENT_USER, format!(r"{NOTES}\StartupFolder")),
            Place::MachineRun => (HKEY_LOCAL_MACHINE, format!(r"{NOTES}\Run")),
            Place::MachineRun32 => (HKEY_LOCAL_MACHINE, format!(r"{NOTES}\Run32")),
            Place::MachineFolder => (HKEY_LOCAL_MACHINE, format!(r"{NOTES}\StartupFolder")),
            Place::Package(_) => return None,
        })
    }

    /// What a program's file calls itself ("Steam", "Discord").
    fn described(file: &Path) -> Option<String> {
        let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: a zero-ended path; the room is as large as Windows asked for, and what is found in it is read within its length.
        unsafe {
            let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
            if size == 0 {
                return None;
            }
            let mut room = vec![0u8; size as usize];
            if GetFileVersionInfoW(path.as_ptr(), 0, size, room.as_mut_ptr().cast()) == 0 {
                return None;
            }
            let (mut at, mut length) = (std::ptr::null_mut(), 0u32);
            if VerQueryValueW(room.as_ptr().cast(), wide(r"\VarFileInfo\Translation").as_ptr(), &mut at, &mut length) == 0 || length < 4 {
                return None;
            }
            let (language, page) = (*at.cast::<u16>(), *at.cast::<u16>().add(1));
            for what in ["FileDescription", "ProductName"] {
                if VerQueryValueW(room.as_ptr().cast(), wide(&format!(r"\StringFileInfo\{language:04x}{page:04x}\{what}")).as_ptr(), &mut at, &mut length) != 0 && length > 1 {
                    let said = String::from_utf16_lossy(std::slice::from_raw_parts(at.cast::<u16>(), length as usize - 1));
                    let said = said.trim_matches(['\0', ' ']).to_string();
                    if !said.is_empty() {
                        return Some(said);
                    }
                }
            }
            None
        }
    }

    /// The name to show: what the file calls itself, unless that says nothing.
    fn titled(name: &str, program: &str, file: Option<&Path>) -> String {
        let plain = name.trim_end_matches(".lnk");
        let own = file.and_then(described).filter(|own| own.len() <= 40 && !["electron", "update", "setup", "launcher"].iter().any(|word| own.to_lowercase() == *word) && !own.to_lowercase().ends_with(".exe"));
        // (An updater's file describes the updater, not the app it starts.)
        let updater = file.and_then(|file| file.file_name()).is_some_and(|has| !has.to_string_lossy().eq_ignore_ascii_case(program));
        own.filter(|_| !updater).unwrap_or_else(|| plain.to_string())
    }

    /// Everything Windows starts when the user signs in.
    pub fn entries() -> Vec<Entry> {
        let mut found = Vec::new();
        for (place, hive, path) in [(Place::UserRun, HKEY_CURRENT_USER, RUN), (Place::MachineRun, HKEY_LOCAL_MACHINE, RUN), (Place::MachineRun32, HKEY_LOCAL_MACHINE, RUN32)] {
            for name in names(hive, path, false) {
                let Some(line) = text(hive, path, &name).filter(|line| !line.trim().is_empty() && !name.is_empty()) else { continue };
                let (program, file) = program_in(&line);
                found.push(Entry { title: titled(&name, &program, file.as_deref()), place: place.clone(), name, program, file, on: true, fixed: false });
            }
        }
        let folders = [(Place::UserFolder, std::env::var_os("APPDATA")), (Place::MachineFolder, std::env::var_os("ProgramData"))];
        for (place, root) in folders {
            let Some(folder) = root.map(|root| PathBuf::from(root).join(r"Microsoft\Windows\Start Menu\Programs\Startup")) else { continue };
            for file in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|one| one.path()) {
                let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                if name.eq_ignore_ascii_case("desktop.ini") {
                    continue;
                }
                let real = if name.to_lowercase().ends_with(".lnk") { breakerbox_install::shortcut::target(&file).ok().filter(|to| !to.as_os_str().is_empty()) } else { Some(file.clone()) };
                let program = real.as_ref().and_then(|real| real.file_name()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                found.push(Entry { title: titled(&name, &program, real.as_deref()), place: place.clone(), name, program, file: real, on: true, fixed: false });
            }
        }
        for entry in &mut found {
            if let Some((hive, path)) = note_of(&entry.place) {
                entry.on = note_says_on(value(hive, &path, &entry.name, RRF_RT_REG_BINARY).as_deref());
            }
        }
        found.extend(store_apps());
        found
    }

    /// Apps from the Microsoft Store that can start with Windows.
    fn store_apps() -> Vec<Entry> {
        let (data, packages) = (format!(r"{STORE}\SystemAppData"), format!(r"{STORE}\Repository\Packages"));
        let mut roots: Option<Vec<(String, String)>> = None;
        let mut found = Vec::new();
        for package in names(HKEY_CURRENT_USER, &data, true) {
            for task in names(HKEY_CURRENT_USER, &format!(r"{data}\{package}"), true) {
                let Some(state) = number(HKEY_CURRENT_USER, &format!(r"{data}\{package}\{task}"), "State") else { continue };
                // The package's folder, by its family: "Name_Version_…_Publisher" belongs to "Name_Publisher".
                let roots = roots.get_or_insert_with(|| {
                    let family = |full: &str| Some(format!("{}_{}", full.split('_').next()?, full.rsplit('_').next()?));
                    names(HKEY_CURRENT_USER, &packages, true).into_iter().filter_map(|full| Some((family(&full)?, text(HKEY_CURRENT_USER, &format!(r"{packages}\{full}"), "PackageRootFolder")?))).collect()
                });
                // One whose app is gone leaves its note behind: not listed.
                let Some((file, title)) = roots.iter().filter(|(family, _)| family.eq_ignore_ascii_case(&package)).find_map(|(_, root)| {
                    let (program, title) = task_in(&std::fs::read_to_string(Path::new(root).join("AppxManifest.xml")).ok()?, &task)?;
                    Some((Path::new(root).join(program.replace('/', "\\")), title))
                }) else { continue };
                let program = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
                let plain = package.split('_').next().and_then(|name| name.rsplit('.').next()).unwrap_or(&package).to_string();
                let title = if title.is_empty() || title.starts_with("ms-resource") { titled(&plain, &program, Some(&file)) } else { title };
                found.push(Entry { place: Place::Package(package.clone()), name: task, title, program, file: Some(file), on: matches!(state, 2 | 4), fixed: matches!(state, 3 | 4) });
            }
        }
        found
    }

    /// Switches one on or off: the user's own here, one for everyone by way of Windows' question.
    pub fn set(entry: &Entry, on: bool) -> Result<(), String> {
        if !entry.place.for_everyone() {
            return write(entry, on);
        }
        // (A name can't hold a quote mark on its way through the command line.)
        if entry.name.contains('"') {
            return Err("This one can only be changed in Task Manager.".into());
        }
        let told = format!("--startup-app {} \"{}|{}\"", if on { "on" } else { "off" }, entry.place.word(), entry.name);
        match std::env::current_exe().and_then(|exe| breakerbox_install::run_elevated(&exe, &told)) {
            Ok(0) => Ok(()),
            Ok(_) => Err(format!("Windows wouldn't change {}.", entry.title)),
            Err(error) => Err(format!("{} wasn't changed: {error}.", entry.title)),
        }
    }

    pub fn write(entry: &Entry, on: bool) -> Result<(), String> {
        let (hive, path, name, kind, bytes): (HKEY, String, &str, u32, Vec<u8>) = match (&entry.place, note_of(&entry.place)) {
            // 2 is on, 1 is "the user switched it off".
            (Place::Package(package), _) => (HKEY_CURRENT_USER, format!(r"{STORE}\SystemAppData\{package}\{}", entry.name), "State", REG_DWORD, (if on { 2u32 } else { 1 }).to_le_bytes().to_vec()),
            (_, Some((hive, path))) => (hive, path, &entry.name, REG_BINARY, note(on, now()).to_vec()),
            (_, None) => return Err("not in Windows' list".into()),
        };
        // SAFETY: zero-ended names; the bytes are passed with their length; the key is closed again.
        let went = unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            let made = RegCreateKeyExW(hive, wide(&path).as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE, std::ptr::null(), &mut key, std::ptr::null_mut());
            if made != ERROR_SUCCESS {
                made
            } else {
                let went = RegSetValueExW(key, wide(name).as_ptr(), 0, kind, bytes.as_ptr(), bytes.len() as u32);
                RegCloseKey(key);
                went
            }
        };
        if went == ERROR_SUCCESS { Ok(()) } else { Err(format!("Windows wouldn't change {}: {}.", entry.title, std::io::Error::from_raw_os_error(went as i32))) }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn windows_list_of_programs_has_this_one_with_its_use() {
            let began = Instant::now();
            let mut sum = 0u64;
            while began.elapsed() < Duration::from_millis(200) {
                sum = std::hint::black_box(sum.wrapping_add(1));
            }
            let all = running();
            let own = all.iter().find(|one| one.number == u64::from(std::process::id())).expect("this program is in the list");
            assert!(own.name.ends_with(".exe") && own.busy > SECOND / 10 && own.memory > 500_000 && own.began < now() && own.began > now() - 3600 * SECOND, "{own:?}");
            assert!(all.iter().any(|one| one.name == "explorer.exe" || one.name == "svchost.exe"));
        }

        #[test]
        #[ignore = "reads what starts with Windows on this PC, changing nothing"]
        fn what_starts_on_this_pc() {
            let (entries, all) = (entries(), running());
            std::thread::sleep(Duration::from_secs(2));
            let after = running();
            let programs: Vec<String> = entries.iter().map(|entry| entry.program.clone()).collect();
            let uses = uses(&programs, &all, &after, now(), 2 * SECOND, std::thread::available_parallelism().map_or(1, usize::from));
            for entry in &entries {
                println!("STARTS {} [{:?} {}] {} on={} fixed={} {:?}", entry.title, entry.place, entry.name, entry.program, entry.on, entry.fixed, uses.get(&entry.program.to_lowercase()));
            }
            let signed_in = after.iter().filter(|one| one.name == "sihost.exe").map(|one| one.began).min();
            println!("SIGNED IN {:?} s ago, {} programs", signed_in.map(|at| (now() - at) / SECOND), after.len());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(number: u64, parent: u64, name: &str, began: i64, busy: i64) -> Running {
        Running { number, parent, name: name.into(), began: began * SECOND, busy: busy * SECOND, memory: 100, moved: 10 }
    }

    #[test]
    fn a_line_in_windows_list_gives_the_app_it_starts() {
        assert_eq!(program_in(r#""C:\Program Files (x86)\Steam\steam.exe" -silent"#).0, "steam.exe");
        assert_eq!(program_in(r#"C:\Users\me\AppData\Local\Discord\Update.exe --processStart Discord.exe"#), ("Discord.exe".into(), Some(r"C:\Users\me\AppData\Local\Discord\Update.exe".into())));
        assert_eq!(program_in(r#""C:\a b\Update.exe" --processStart "Slack.exe" --process-start-args "--startup""#).0, "Slack.exe");
        assert_eq!(program_in(r"C:\Program Files\One Two\App.exe /min").0, "App.exe");
    }

    #[test]
    fn windows_notes_are_read_and_written_as_windows_does() {
        assert!(note_says_on(None) && note_says_on(Some(&[2, 0, 0])) && note_says_on(Some(&[6])) && !note_says_on(Some(&[3, 0])) && !note_says_on(Some(&[7])));
        assert!(note_says_on(Some(&note(true, 5))) && !note_says_on(Some(&note(false, 5))));
        assert_eq!((note(true, 5), note(false, 5)), ([2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], [3, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn an_apps_helpers_count_as_the_app_and_a_game_from_a_launcher_does_not() {
        let all = [
            program(1, 0, "steam.exe", 10, 5),
            program(2, 1, "steamwebhelper.exe", 12, 3),
            program(3, 2, "steamwebhelper.exe", 13, 1),
            program(4, 1, "eldenring.exe", 50, 900),
            program(5, 1, "steamwebhelper.exe", 4, 70),
            program(6, 0, "msedgewebview2.exe", 20, 8),
        ];
        let numbers: Vec<u64> = family("Steam.exe", &all).iter().map(|one| one.number).collect();
        assert_eq!(numbers, [1, 2, 3], "not the game, not a program older than its parent, not someone else's web view");
        assert!(part_of("discord.exe", "discord.exe") && part_of("crashpad_handler.exe", "discord.exe") && !part_of("notepad.exe", "discord.exe"));
    }

    #[test]
    fn an_apps_first_minute_is_added_up_and_what_comes_later_is_not() {
        let apps = ["Steam.exe".to_string(), "Late.exe".to_string()];
        let mut starts = Starts::default();
        let signed_in = 100 * SECOND;
        starts.look(&apps, &[program(1, 0, "steam.exe", 105, 2), program(2, 1, "steamwebhelper.exe", 110, 1)], signed_in, 120 * SECOND);
        // The helper is gone by now and still counts; Steam has worked on.
        starts.look(&apps, &[program(1, 0, "steam.exe", 105, 6)], signed_in, 160 * SECOND);
        // Past its first minute: no longer its startup. And one started by hand much later isn't Windows' doing.
        starts.look(&apps, &[program(1, 0, "steam.exe", 105, 50), program(9, 0, "late.exe", 400, 9)], signed_in, 410 * SECOND);
        let costs = starts.costs(signed_in);
        assert_eq!(costs.len(), 1);
        assert_eq!(costs["steam.exe"], Cost { busy_ms: 7_000, moved: 20, after_ms: 5_000 });
        assert_eq!(costs["steam.exe"].weight(), Weight::High);
        assert_eq!((Cost { busy_ms: 1_500, ..Cost::default() }.weight(), Cost { moved: 1_000, ..Cost::default() }.weight()), (Weight::Medium, Weight::Low));
    }

    #[test]
    fn what_an_app_uses_is_its_share_of_the_whole_processor() {
        let apps = ["Steam.exe".to_string(), "Gone.exe".to_string()];
        let before = [program(1, 0, "steam.exe", 0, 10)];
        let after = [program(1, 0, "steam.exe", 0, 11), program(2, 1, "steamwebhelper.exe", 99, 1)];
        let uses = uses(&apps, &before, &after, 100 * SECOND, 2 * SECOND, 4);
        // One second of work in two, on four cores; a helper that is new isn't counted for what it did before.
        assert_eq!((uses["steam.exe"].now, uses["steam.exe"].usual, uses["steam.exe"].memory, uses.len()), (12.5, 3.0, 200, 1));
    }

    #[test]
    fn a_store_apps_manifest_names_what_it_starts() {
        let manifest = r#"<Package><Applications><Application Id="App" Executable="app\Main.exe"><Extensions><uap5:Extension Category="windows.startupTask" Executable="app\Tray.exe" EntryPoint="Windows.FullTrustApplication"><uap5:StartupTask TaskId="ChatTask" Enabled="true" DisplayName="Chat"/></uap5:Extension></Extensions></Application></Applications></Package>"#;
        assert_eq!(task_in(manifest, "ChatTask"), Some((r"app\Tray.exe".into(), "Chat".into())));
        assert_eq!(task_in(&manifest.replace(r#" Executable="app\Tray.exe""#, ""), "ChatTask"), Some((r"app\Main.exe".into(), "Chat".into())));
        assert_eq!(task_in(manifest, "Other"), None);
    }
}
