//! The log: what Breakerbox finds, does and runs into, written down as it
//! happens (`log.txt` in the settings folder), so a problem on a PC far
//! away can be looked into afterwards.
//!
//! It stays on this PC: nothing is sent anywhere. It holds no serial
//! numbers, no paths of files, nothing typed and nothing heard. A full
//! file becomes `log-older.txt`, so the two together never grow past a
//! couple of megabytes.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

pub const FILE: &str = "log.txt";
const OLDER: &str = "log-older.txt";
/// What the PC has, as last written down: said again in the log only when it has changed.
const PC_FILE: &str = "pc-details.txt";
/// Past this many bytes the file becomes the older one.
const MOST: u64 = 1_000_000;

struct Log {
    dir: PathBuf,
    file: Option<std::fs::File>,
    size: u64,
    /// How each thing last stood, so only a change is written.
    stands: BTreeMap<String, String>,
    /// The devices last seen plugged in, by their numbers.
    devices: Option<BTreeMap<(u16, u16), String>>,
}

/// Something that is being done right now, and may take too long.
struct Doing {
    id: u64,
    what: String,
    since: Instant,
    limit: Duration,
    /// How long it had taken when it was last written about.
    told: Option<Duration>,
}

#[derive(Default)]
struct Watch {
    doing: Mutex<Vec<Doing>>,
    begun: Condvar,
    /// The watcher sleeps until something begins: nothing has for a while.
    asleep: std::sync::atomic::AtomicBool,
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();
static WATCH: OnceLock<Watch> = OnceLock::new();
static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Log {
    fn write(&mut self, part: &str, text: &str) {
        if self.file.is_none() {
            let _ = std::fs::create_dir_all(&self.dir);
            self.file = std::fs::OpenOptions::new().create(true).append(true).open(self.dir.join(FILE)).ok();
            self.size = self.file.as_ref().and_then(|file| file.metadata().ok()).map_or(0, |about| about.len());
        }
        let line = format!("{}  {part}: {}\r\n", crate::backup::clock(), one_line(text));
        if let Some(file) = self.file.as_mut()
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.size += line.len() as u64;
        }
        if self.size > MOST {
            // Let go of before it is renamed: Windows keeps an open file where it is.
            self.file = None;
            let _ = std::fs::remove_file(self.dir.join(OLDER));
            let _ = std::fs::rename(self.dir.join(FILE), self.dir.join(OLDER));
        }
    }
}

/// On one line, and without anything that looks like a path into somebody's own folders.
fn one_line(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = text.to_lowercase();
    // "C:\Users\name\..." keeps its drive and loses the name.
    match lower.find(r"\users\") {
        Some(at) => {
            let name = at + r"\users\".len();
            let end = text[name..].find(['\\', '/', ' ']).map_or(text.len(), |end| name + end);
            format!("{}…{}", &text[..name], &text[end..])
        }
        None => text,
    }
}

/// From now on the log is written in `dir`. Before this, and in a test run, every call does nothing.
pub fn start(dir: PathBuf) {
    if LOG.set(Mutex::new(Log { dir, file: None, size: 0, stands: BTreeMap::new(), devices: None })).is_err() {
        return;
    }
    let _ = WATCH.set(Watch::default());
    say("start", &format!("{} {} started", breakerbox_core::NAME, breakerbox_core::VERSION));
    let _ = std::thread::Builder::new().name("log".into()).spawn(watch);
}

/// Writes a line.
pub fn say(part: &str, text: &str) {
    if let Some(log) = LOG.get() {
        held(log).write(part, text);
    }
}

/// How something stands now. Written only when that has changed.
pub fn stands(what: &str, how: &str) {
    let Some(log) = LOG.get() else { return };
    let mut log = held(log);
    if log.stands.get(what).map(String::as_str) != Some(how) {
        log.stands.insert(what.to_string(), how.to_string());
        log.write(what, how);
    }
}

/// The devices plugged in right now, by their numbers and names. What came and went since last time is written.
pub fn devices(now: impl Iterator<Item = (u16, u16, String)>) {
    let Some(log) = LOG.get() else { return };
    let mut now: BTreeMap<(u16, u16), String> = now.fold(BTreeMap::new(), |mut all, (vid, pid, name)| {
        // A device has many parts; the one with a name says what it is.
        let had = all.entry((vid, pid)).or_insert_with(String::new);
        if had.is_empty() {
            *had = name.trim().to_string();
        }
        all
    });
    let mut log = held(log);
    let Some(before) = log.devices.take() else {
        log.devices = Some(now);
        return;
    };
    let named = |ids: &(u16, u16), name: &str| format!("{:04X}:{:04X} {name}", ids.0, ids.1);
    let came: Vec<String> = now.iter().filter(|(ids, _)| !before.contains_key(ids)).map(|(ids, name)| named(ids, name)).collect();
    let went: Vec<String> = before.iter().filter(|(ids, _)| !now.contains_key(ids)).map(|(ids, name)| named(ids, name)).collect();
    for (word, which) in [("plugged in", came), ("unplugged", went)] {
        for one in which {
            log.write("devices", &format!("{word}: {one}"));
        }
    }
    // A name learned once is kept: a sleeping device can lose its own.
    for (ids, name) in &mut now {
        if name.is_empty() {
            *name = before.get(ids).cloned().unwrap_or_default();
        }
    }
    log.devices = Some(now);
}

/// What the PC has: kept beside the log, and written into the log when it isn't what it was.
pub fn pc(details: &str) {
    let Some(log) = LOG.get() else { return };
    let mut log = held(log);
    let file = log.dir.join(PC_FILE);
    if std::fs::read_to_string(&file).is_ok_and(|had| had == details) {
        log.write("pc", "as before (see pc-details.txt)");
        return;
    }
    let _ = breakerbox_core::write_whole(&file, details.as_bytes());
    for line in details.lines().filter(|line| !line.trim().is_empty()) {
        log.write("pc", line);
    }
}

/// The latest lines, the newest last: for "Copy PC details".
pub fn latest(dir: &Path, most: usize) -> Vec<String> {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    let mut text = read(FILE);
    if text.lines().filter(|line| !line.trim().is_empty()).count() < most {
        text = read(OLDER) + &text;
    }
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(most)..].iter().map(|line| line.to_string()).collect()
}

/// Something being done that should be quick. While it lives it is
/// watched: taking longer than its limit is written down when it ends,
/// and already while it hangs.
pub struct Span(Option<u64>);

/// How many times the window was drawn since the start, and how long
/// that took in all: for the line about Breakerbox's own use.
static DRAWN: [std::sync::atomic::AtomicU64; 2] = [std::sync::atomic::AtomicU64::new(0), std::sync::atomic::AtomicU64::new(0)];

pub fn drawn(took: Duration) {
    DRAWN[0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    DRAWN[1].fetch_add(took.as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
}

pub fn drawings() -> (u64, f64) {
    (DRAWN[0].load(std::sync::atomic::Ordering::Relaxed), DRAWN[1].load(std::sync::atomic::Ordering::Relaxed) as f64 / 1_000_000.0)
}

/// Begins doing `what`, which should take no longer than `limit`.
pub fn doing(what: &str, limit: Duration) -> Span {
    let Some(watch) = WATCH.get() else { return Span(None) };
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut doing = held(&watch.doing);
    doing.push(Doing { id, what: what.to_string(), since: Instant::now(), limit, told: None });
    // (While things go on, the watcher looks by itself every couple of seconds.)
    if watch.asleep.swap(false, std::sync::atomic::Ordering::Relaxed) {
        watch.begun.notify_one();
    }
    Span(Some(id))
}

impl Drop for Span {
    fn drop(&mut self) {
        let (Some(id), Some(watch)) = (self.0, WATCH.get()) else { return };
        let done = {
            let mut doing = held(&watch.doing);
            doing.iter().position(|one| one.id == id).map(|at| doing.swap_remove(at))
        };
        if let Some(done) = done.filter(|done| done.since.elapsed() > done.limit) {
            say("slow", &format!("{} took {}", done.what, lasted(done.since.elapsed())));
        }
    }
}

fn lasted(time: Duration) -> String {
    if time < Duration::from_secs(10) { format!("{:.1} seconds", time.as_secs_f32()) } else { format!("{} seconds", time.as_secs()) }
}

/// When something that hangs is written about again: at its limit, then after 10 seconds, a minute, and every ten minutes.
fn due(limit: Duration, told: Option<Duration>, taken: Duration) -> bool {
    let marks = [limit, Duration::from_secs(10), Duration::from_secs(60)];
    let last_mark = |time: Duration| marks.iter().filter(|mark| **mark <= time && **mark >= limit).count() as u64 + time.as_secs() / 600;
    taken >= limit && told.is_none_or(|told| last_mark(taken) > last_mark(told))
}

/// Looks every couple of seconds at what is being done, for as long as
/// anything is. Asleep once nothing has been for a while.
fn watch() {
    use std::sync::atomic::Ordering::Relaxed;
    let Some(watch) = WATCH.get() else { return };
    let began = Instant::now();
    let (mut hour, mut quiet) = (0, 0u8);
    let mut early_said = false;
    loop {
        let hanging: Vec<String> = {
            let mut doing = held(&watch.doing);
            quiet = if doing.is_empty() { quiet.saturating_add(1) } else { 0 };
            if quiet >= 5 {
                // Nothing to watch: asleep until something begins, or ten minutes are up.
                watch.asleep.store(true, Relaxed);
                doing = watch.begun.wait_timeout(doing, Duration::from_secs(600)).map_or_else(|poisoned| poisoned.into_inner().0, |woken| woken.0);
                watch.asleep.store(false, Relaxed);
                quiet = 0;
            }
            doing
                .iter_mut()
                .filter_map(|one| {
                    let taken = one.since.elapsed();
                    due(one.limit, one.told, taken).then(|| {
                        one.told = Some(taken);
                        format!("{} has taken {} so far", one.what, lasted(taken))
                    })
                })
                .collect()
        };
        for line in hanging {
            say("hanging", &line);
        }
        // Once an hour: how much of the PC Breakerbox itself is using.
        // (And once ten minutes in, so that a short run says something too.)
        let hours = began.elapsed().as_secs() / 3600;
        let early = !early_said && began.elapsed() >= Duration::from_secs(600);
        if hours > hour || early {
            hour = hours;
            early_said = true;
            if let Some((megabytes, seconds)) = crate::platform::own_use() {
                let long = if hours == 0 { format!("{} min", began.elapsed().as_secs() / 60) } else { format!("{hours} h") };
                // Where the work went: the threads that had a whole second or more, the busiest first.
                let most: Vec<String> = crate::platform::own_threads().into_iter().filter(|(_, seconds)| *seconds > 0).take(8).map(|(name, seconds)| format!("{name} {seconds} s")).collect();
                say("use", &format!("running {long}, memory {megabytes} MB, processor time {seconds} s in all{}", if most.is_empty() { String::new() } else { format!(" ({}; window drawn {} times, {:.0} s)", most.join(", "), drawings().0, drawings().1) }));
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_one_line_and_names_nobody() {
        assert_eq!(one_line("two\r\n  lines"), "two lines");
        assert_eq!(one_line(r"couldn't read C:\Users\Somebody\Music\horn.wav: gone"), r"couldn't read C:\Users\…\Music\horn.wav: gone");
        assert_eq!(one_line(r"D:\Games\thing.exe"), r"D:\Games\thing.exe");
    }

    #[test]
    fn something_that_hangs_is_written_about_now_and_then_and_not_all_the_time() {
        let limit = Duration::from_secs(2);
        let secs = Duration::from_secs;
        assert!(!due(limit, None, secs(1)) && due(limit, None, secs(2)));
        assert!(!due(limit, Some(secs(2)), secs(9)) && due(limit, Some(secs(2)), secs(10)));
        assert!(!due(limit, Some(secs(10)), secs(59)) && due(limit, Some(secs(10)), secs(61)));
        assert!(!due(limit, Some(secs(61)), secs(599)) && due(limit, Some(secs(61)), secs(600)) && due(limit, Some(secs(600)), secs(1200)));
        // A limit past ten seconds is its own first mark.
        assert!(!due(secs(30), None, secs(12)) && due(secs(30), None, secs(30)) && due(secs(30), Some(secs(30)), secs(60)));
        assert_eq!((lasted(Duration::from_millis(2340)), lasted(secs(75))), ("2.3 seconds".to_string(), "75 seconds".to_string()));
    }

    #[test]
    fn the_latest_lines_come_from_both_files() {
        let dir = std::env::temp_dir().join(format!("breakerbox-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(latest(&dir, 5).is_empty());
        std::fs::write(dir.join(OLDER), "a\r\nb\r\n").unwrap();
        std::fs::write(dir.join(FILE), "c\r\n\r\nd\r\n").unwrap();
        assert_eq!(latest(&dir, 3), ["b", "c", "d"]);
        assert_eq!(latest(&dir, 1), ["d"]);
        let mut log = Log { dir: dir.clone(), file: None, size: 0, stands: BTreeMap::new(), devices: None };
        log.write("part", "said");
        assert!(latest(&dir, 1)[0].ends_with("  part: said"));
        log.size = MOST + 1;
        log.write("part", "the last of a full file");
        assert!(!dir.join(FILE).exists() && std::fs::read_to_string(dir.join(OLDER)).unwrap().ends_with("the last of a full file\r\n"));
        log.write("part", "new file");
        assert_eq!(latest(&dir, 1).len(), 1);
        drop(log);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
