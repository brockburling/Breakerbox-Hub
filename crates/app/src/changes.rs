//! Every change the user makes, noted as it is saved, with a way back:
//! the bubbles in the window's corner and "Recent changes" on About.
//!
//! Nearly everything Breakerbox is told ends up in one of its settings
//! files. Whoever saves one says so (`ring`), and once things have been
//! still for a moment the files are compared with how they were. What is
//! kept elsewhere (in the mouse, or by Windows) is said by hand (`said`).
//! Nothing here runs while nothing changes.

mod patch;
mod words;

pub use patch::Op;

use crate::hands::Hands;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How many are kept.
pub const KEPT: usize = 50;
const FILE: &str = "changes.json";
/// How long nothing has to change before a change counts as made.
const STILL: Duration = Duration::from_millis(350);
/// The same setting changed again within this is the same change going on.
const GOES_ON: Duration = Duration::from_secs(6);
/// How long a file gets to show what was just put back.
const CATCH_UP: Duration = Duration::from_secs(4);

/// The settings files that are watched.
const FILES: [&str; 16] = [
    "look.json", "cooling.json", "case.json", "scenes.json", "effects.json", "card-fans.json", "mouse.json", "micout.json", "camera-effects.json", "camera-settings.json", "phones.json", "headsets.json", "controllers.json", "backups.json", "profiles.json", "",
];

/// What one change did to one file, or to one thing kept elsewhere.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Part {
    pub area: String,
    pub ops: Vec<Op>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Change {
    pub id: u64,
    /// When, by the PC's own clock: "Dec 29, 2026, 12:31 AM".
    pub when: String,
    pub what: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub undone: bool,
    pub parts: Vec<Part>,
}

impl Change {
    /// In one line: "Game volume: 60% → 40%".
    pub fn line(&self) -> String {
        match (self.from.is_empty(), self.to.is_empty()) {
            (true, true) => self.what.clone(),
            (true, false) => format!("{}: {}", self.what, self.to),
            (false, true) => format!("{}: {} → none", self.what, self.from),
            (false, false) => format!("{}: {} → {}", self.what, self.from, self.to),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Kept {
    #[serde(default = "yes")]
    bubbles: bool,
    #[serde(default)]
    all: Vec<Change>,
}

fn yes() -> bool {
    true
}

struct Book {
    dir: Option<PathBuf>,
    /// The files as they were when they were last compared.
    base: BTreeMap<String, Value>,
    /// What a file is to say once something put back has reached it, and since when that is waited for.
    awaited: BTreeMap<String, (Value, Instant)>,
    /// What is kept elsewhere and has changed: how it was, and is.
    elsewhere: BTreeMap<String, (Value, Value)>,
    /// What something was before Breakerbox first set it, where that isn't in the file.
    first: BTreeMap<String, Value>,
    /// The mouse is held down on something: it is still being changed.
    held: bool,
    rung: Option<Instant>,
    /// Newest last.
    all: Vec<Change>,
    /// When each change was made or gone on with, this run.
    touched: BTreeMap<u64, Instant>,
    bubbles: bool,
    window: Option<eframe::egui::Context>,
}

static BOOK: Mutex<Book> = Mutex::new(Book { dir: None, base: BTreeMap::new(), awaited: BTreeMap::new(), elsewhere: BTreeMap::new(), first: BTreeMap::new(), held: false, rung: None, all: Vec::new(), touched: BTreeMap::new(), bubbles: true, window: None });
static RUNG: Condvar = Condvar::new();

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read(dir: &Path, file: &str) -> Value {
    std::fs::read_to_string(dir.join(file)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Value::Null)
}

/// Starts noting changes to the settings in `dir`.
pub fn start(dir: PathBuf) {
    open(dir);
    let _ = std::thread::Builder::new().name("changes".into()).spawn(|| {
        let mut book = book();
        loop {
            book = match book.rung {
                None => RUNG.wait(book).unwrap_or_else(|poisoned| poisoned.into_inner()),
                Some(at) if at.elapsed() < STILL || book.held => RUNG.wait_timeout(book, Duration::from_millis(120)).unwrap_or_else(|poisoned| poisoned.into_inner()).0,
                Some(_) => {
                    book.rung = None;
                    if book.settle() {
                        // Something put back hasn't reached its file yet.
                        book.rung = Some(Instant::now());
                    }
                    book
                }
            };
        }
    });
}

fn open(dir: PathBuf) {
    let mut book = book();
    book.base = FILES.iter().filter(|file| !file.is_empty()).map(|file| (file.to_string(), read(&dir, file))).collect();
    let kept: Kept = serde_json::from_value(read(&dir, FILE)).unwrap_or(Kept { bubbles: true, all: Vec::new() });
    (book.all, book.bubbles, book.dir) = (kept.all, kept.bubbles, Some(dir));
    book.touched.clear();
    (book.awaited, book.elsewhere, book.rung) = Default::default();
}

/// Said by whoever has just saved settings.
pub fn ring() {
    book().rung = Some(Instant::now());
    RUNG.notify_all();
}

/// Said by whoever has changed something that isn't in a settings file.
pub fn said(area: &str, before: Value, after: Value) {
    #[cfg(test)]
    if !TESTING.get() {
        return;
    }
    let mut book = book();
    if book.dir.is_none() || before == after {
        return;
    }
    let (was, is) = book.elsewhere.entry(area.to_string()).or_insert_with(|| (Value::Object(Default::default()), Value::Object(Default::default())));
    if let (Some(was), Some(is), Value::Object(before), Value::Object(after)) = (was.as_object_mut(), is.as_object_mut(), before, after) {
        // The first word on how it was stands.
        for (key, value) in before {
            was.entry(key).or_insert(value);
        }
        is.extend(after);
    }
    book.rung = Some(Instant::now());
    drop(book);
    RUNG.notify_all();
}

/// What a setting was before Breakerbox ever set it: the file says
/// nothing about it, so there would be no way back.
pub fn first_was(area: &str, path: &[&str], value: Value) {
    book().first.entry(format!("{area}/{}", path.join("/"))).or_insert(value);
}

/// For a picture: a few made-up changes.
pub fn pretend() {
    let mut book = book();
    for (what, from, to) in [("Back fan preset", "Quiet", "Balanced"), ("Color for everything", "#FFC800", "#8FA8FF"), ("Profile", "Work", "Streaming"), ("Game volume", "60%", "40%")] {
        book.note(words::Said { what: what.into(), from: from.into(), to: to.into() }, Vec::new());
        std::thread::sleep(Duration::from_millis(3));
    }
    book.all[1].undone = true;
    // Seen as made just as the window opens.
    let soon = Instant::now() + Duration::from_secs(2);
    book.touched.values_mut().for_each(|at| *at = soon);
}

/// Said by the window at each draw: whether the mouse is held down.
pub fn held(down: bool) {
    let mut book = book();
    if book.held && !down {
        book.rung = book.rung.map(|_| Instant::now());
    }
    book.held = down;
}

/// The window that shows the bubbles, or none.
pub fn window(ctx: Option<eframe::egui::Context>) {
    let mut book = book();
    book.held = false;
    book.window = ctx;
}

pub fn bubbles() -> bool {
    book().bubbles
}

pub fn set_bubbles(on: bool) {
    let mut book = book();
    book.bubbles = on;
    book.keep();
}

/// All that are kept, newest first.
pub fn all() -> Vec<Change> {
    #[cfg(test)]
    if !TESTING.get() {
        return Vec::new();
    }
    book().all.iter().rev().cloned().collect()
}

/// The ones made, or gone on with, since the window opened: how long ago, newest first.
pub fn lately(within: Duration) -> Vec<(Change, Instant)> {
    #[cfg(test)]
    if !TESTING.get() {
        return Vec::new();
    }
    let book = book();
    let mut found: Vec<(Change, Instant)> = book.all.iter().filter_map(|change| Some((change.clone(), *book.touched.get(&change.id)?))).filter(|(_, at)| at.elapsed() < within).collect();
    found.reverse();
    found
}

/// The newest one that can be undone, and the one undone last.
pub fn next_undo() -> Option<u64> {
    book().all.iter().rev().find(|change| !change.undone).map(|change| change.id)
}

pub fn next_redo() -> Option<u64> {
    // Undone one after another from the newest down, they come back from the oldest up.
    let book = book();
    let newest_done = book.all.iter().rposition(|change| !change.undone);
    book.all.iter().skip(newest_done.map_or(0, |at| at + 1)).find(|change| change.undone).map(|change| change.id)
}

/// Undoes a change, or does it again if it was undone.
pub fn turn(id: u64, hands: &mut Hands) -> Result<(), String> {
    let change = book().all.iter().find(|change| change.id == id).cloned().ok_or("That change isn't kept anymore.")?;
    let back = !change.undone;
    // All of it is worked out before any of it is done.
    let mut wanted = Vec::new();
    for part in &change.parts {
        let now = if part.area.ends_with(".json") { hands.now(&part.area) } else { Value::Object(Default::default()) };
        let mut new = now.clone();
        patch::apply(&mut new, &part.ops, back).map_err(|()| "What this changed isn't there anymore.".to_string())?;
        wanted.push((part.area.clone(), now, new));
    }
    for (area, now, new) in &wanted {
        // Before it is done: the file may be saved the same moment.
        await_file(area, new);
        if let Err(why) = hands.set(area, now, new) {
            book().awaited.remove(area);
            return Err(why);
        }
    }
    let mut book = book();
    if let Some(change) = book.all.iter_mut().find(|change| change.id == id) {
        change.undone = back;
    }
    book.touched.insert(id, Instant::now());
    book.keep();
    drop(book);
    ring();
    Ok(())
}

/// What a file is about to say because of something done here: that isn't a change to note again.
fn await_file(area: &str, new: &Value) {
    if area.ends_with(".json") {
        book().awaited.insert(area.to_string(), (new.clone(), Instant::now()));
    }
}

/// Does several files' changes at once, as one change under one name.
pub fn together(what: &str, from: &str, to: &str, wanted: Vec<(String, Value, Value)>, hands: &mut Hands) -> Result<(), String> {
    let mut parts = Vec::new();
    let mut trouble = None;
    for (area, now, new) in wanted {
        let ops = patch::between(&now, &new);
        if ops.is_empty() {
            continue;
        }
        await_file(&area, &new);
        match hands.set(&area, &now, &new) {
            Ok(()) => parts.push(Part { area, ops }),
            Err(why) => {
                book().awaited.remove(&area);
                trouble = Some(why);
            }
        }
    }
    if !parts.is_empty() {
        let mut book = book();
        book.note(words::Said { what: what.into(), from: from.into(), to: to.into() }, parts);
        book.keep();
        drop(book);
        ring();
    }
    trouble.map_or(Ok(()), Err)
}

impl Book {
    /// Compares everything with how it was. `true` when something is still waited for.
    fn settle(&mut self) -> bool {
        let Some(dir) = self.dir.clone() else { return false };
        let mut noted = false;
        for file in FILES.iter().filter(|file| !file.is_empty()) {
            let now = read(&dir, file);
            if let Some((wanted, since)) = self.awaited.get(*file) {
                if now != *wanted && since.elapsed() < CATCH_UP {
                    continue;
                }
                self.awaited.remove(*file);
                self.base.insert(file.to_string(), now);
                continue;
            }
            let was = self.base.insert(file.to_string(), now.clone()).unwrap_or(Value::Null);
            noted |= self.compare(file, &was, &now);
        }
        for (area, (was, is)) in std::mem::take(&mut self.elsewhere) {
            noted |= self.compare(&area, &was, &is);
        }
        if noted {
            self.keep();
            if let Some(window) = &self.window {
                window.request_repaint();
            }
        }
        !self.awaited.is_empty()
    }

    fn compare(&mut self, area: &str, was: &Value, is: &Value) -> bool {
        // A file that is there for the first time is one full of usual values: what is in it was set just now.
        let empty = match is {
            Value::Object(map) => Value::Object(map.iter().filter_map(|(key, value)| match value {
                Value::Array(_) => Some((key.clone(), Value::Array(Vec::new()))),
                _ => None,
            }).collect()),
            _ => Value::Null,
        };
        let was = if was.is_null() { &empty } else { was };
        let mut ops = patch::between(was, is);
        // A fan found for the first time is given a preset and a place by Breakerbox itself.
        let found = ops.iter().any(|op| matches!(op.path.first(), Some(patch::Step::Key(key)) if key == "seen"));
        ops.retain(|op| !words::skipped(area, op) && !(found && op.before.is_none()));
        if area == "case.json" && ops.iter().all(|op| op.before.is_none() && !keys(&op.path).contains("own-")) {
            return false;
        }
        for op in ops.iter_mut().filter(|op| op.before.is_none()) {
            op.before = self.first.get(&format!("{area}/{}", keys(&op.path))).cloned();
        }
        let Some(said) = words::describe(area, &ops, was, is) else { return false };
        // The same thing again: the change goes on, from where it began.
        if let Some(last) = self.all.last_mut()
            && !last.undone
            && self.touched.get(&last.id).is_some_and(|at| at.elapsed() < GOES_ON)
            && let [part] = last.parts.as_mut_slice()
            && part.area == area
            && part.ops.len() == ops.len()
            && part.ops.iter().zip(&ops).all(|(has, new)| has.path == new.path && has.at.is_none() && new.at.is_none())
            && part.ops.iter().zip(&ops).any(|(has, new)| has.before != new.after)
        {
            for (has, new) in part.ops.iter_mut().zip(ops) {
                has.after = new.after;
            }
            last.to = said.to;
            self.touched.insert(last.id, Instant::now());
            return true;
        }
        self.note(said, vec![Part { area: area.to_string(), ops }]);
        true
    }

    fn note(&mut self, said: words::Said, parts: Vec<Part>) {
        let id = self.all.iter().map(|change| change.id).max().unwrap_or(0) + 1;
        self.all.push(Change { id, when: crate::backup::clock_said(), what: said.what, from: said.from, to: said.to, undone: false, parts });
        let over = self.all.len().saturating_sub(KEPT);
        self.all.drain(..over);
        self.touched.retain(|id, _| self.all.iter().any(|change| change.id == *id));
        self.touched.insert(id, Instant::now());
    }

    fn keep(&self) {
        let Some(dir) = &self.dir else { return };
        let Ok(text) = serde_json::to_string(&Kept { bubbles: self.bubbles, all: self.all.clone() }) else { return };
        let part = dir.join(format!("{FILE}.part"));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join(FILE));
        }
    }
}

fn keys(path: &[patch::Step]) -> String {
    path.iter()
        .map(|step| match step {
            patch::Step::Key(key) => key.clone(),
            patch::Step::Item(_, name) => name.to_string(),
            patch::Step::At(at) => at.to_string(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
thread_local! {
    /// Whether this thread's test has the book.
    static TESTING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Tests share the one book: they take turns with it.
#[cfg(test)]
pub fn for_a_test(dir: PathBuf) -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    TESTING.set(true);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    open(dir);
    turn
}

/// Compares now, with no waiting.
#[cfg(test)]
pub fn settle_now() {
    let mut book = book();
    book.settle();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hands::tests::Made;
    use crate::mouse::Mice;
    use serde_json::json;

    fn write(dir: &Path, file: &str, value: Value) {
        std::fs::write(dir.join(file), value.to_string()).unwrap();
    }

    #[test]
    fn a_change_is_noted_undone_done_again_and_still_there_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("breakerbox-changes-{}", std::process::id()));
        let turn_taken = for_a_test(dir.clone());
        write(&dir, "mouse.json", json!({"dpi": 800, "rate": 1}));
        open(dir.clone());
        write(&dir, "mouse.json", json!({"dpi": 1200, "rate": 1}));
        settle_now();
        // Dragged on: still the one change.
        write(&dir, "mouse.json", json!({"dpi": 1600, "rate": 1}));
        settle_now();
        let noted = all();
        assert_eq!(noted.iter().map(Change::line).collect::<Vec<_>>(), ["Pointer speed: 800 DPI → 1600 DPI"]);
        write(&dir, "mouse.json", json!({"dpi": 1600, "rate": 2}));
        settle_now();
        assert_eq!((all().len(), lately(Duration::from_secs(5)).len()), (2, 2));

        // Undone, with the later change to the rate left alone.
        let made = Made::new(&dir);
        turn(noted[0].id, &mut made.hands()).unwrap();
        assert_eq!(made.mice.look().dpi, Some(800));
        assert!(all()[1].undone && !all()[0].undone);
        // The mouse says so in its file, and that isn't a change of its own.
        write(&dir, "mouse.json", json!({"dpi": 800, "rate": 2}));
        settle_now();
        assert_eq!(all().len(), 2);
        open(dir.clone());
        assert!(all()[1].undone, "forgotten by a restart");
        turn(noted[0].id, &mut made.hands()).unwrap();
        assert_eq!((made.mice.look().dpi, all()[1].undone), (Some(1600), false));
        let _ = std::fs::remove_dir_all(&dir);
        drop(turn_taken);
    }

    #[test]
    fn only_the_last_fifty_are_kept_and_the_newest_is_undone_first() {
        let dir = std::env::temp_dir().join(format!("breakerbox-fifty-{}", std::process::id()));
        let turn_taken = for_a_test(dir.clone());
        for at in 0..60 {
            said("volumes", json!({format!("app{at}.exe"): 10}), json!({format!("app{at}.exe"): 20}));
            settle_now();
        }
        assert_eq!((all().len(), all()[0].line().as_str()), (KEPT, "app59 volume: 10% → 20%"));
        let made = Made::new(&dir);
        for expected in ["app59 volume", "app58 volume"] {
            let id = next_undo().unwrap();
            assert_eq!(all().iter().find(|change| change.id == id).unwrap().what, expected);
            turn(id, &mut made.hands()).unwrap();
        }
        let again = next_redo().unwrap();
        assert_eq!(all().iter().find(|change| change.id == again).unwrap().what, "app58 volume");
        let _ = std::fs::remove_dir_all(&dir);
        drop(turn_taken);
    }

    #[test]
    fn what_was_there_before_breakerbox_set_it_is_the_way_back() {
        let dir = std::env::temp_dir().join(format!("breakerbox-first-{}", std::process::id()));
        let turn_taken = for_a_test(dir.clone());
        first_was("mouse.json", &["dpi"], json!(1000));
        write(&dir, "mouse.json", json!({"dpi": 1600}));
        settle_now();
        assert_eq!(all()[0].line(), "Pointer speed: 1000 DPI → 1600 DPI");
        book().first.clear();
        let _ = std::fs::remove_dir_all(&dir);
        drop(turn_taken);
    }
}
