//! Backups of the settings: a folder each in `backups`, beside the
//! settings themselves. Made by a button on the About page and, as often
//! as the user chose, by Breakerbox itself. Going back to one starts
//! Breakerbox again, so every part reads its settings afresh.

use breakerbox_core::write_whole;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// What is backed up: what the user set, and nothing else. Left out are
/// notes of what Breakerbox changed in Windows (the unfiltered devices'
/// names, `new-games.json`, `key-remaps.txt`): those have to stay true
/// to this moment, or it could not undo them. Left out too are pictures
/// and the window's place.
const FILES: &[&str] = &[
    "look.json", "cooling.json", "case.json", "scenes.json", "effects.json", "card-fans.json", "mouse.json", "micout.json", "camera-effects.json", "camera-settings.json", "phones.json", "headsets.json", "controllers.json", "other-lights.json", "profiles.json", "notices.json", "network-lights.json", "keypad.json",
    CHOICE,
];
/// Folders whose files are backed up: saved looks, and VST3 plugins' settings.
const FOLDERS: &[&str] = &["looks", "plugins"];
/// How often Breakerbox makes one by itself.
const CHOICE: &str = "backups.json";
/// The note in each backup that says when and how it was made.
const NOTE: &str = "backup.json";
/// How many of the ones made by itself are kept. The user's own stay until the user removes them.
const KEPT: usize = 10;
const DAY: u64 = 24 * 60 * 60;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Every {
    Never,
    Day,
    #[default]
    Week,
    Month,
}

impl Every {
    fn seconds(self) -> Option<u64> {
        match self {
            Every::Never => None,
            Every::Day => Some(DAY),
            Every::Week => Some(7 * DAY),
            Every::Month => Some(30 * DAY),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
struct Choice {
    #[serde(default)]
    every: Every,
}

pub fn chosen(dir: &Path) -> Every {
    std::fs::read_to_string(dir.join(CHOICE)).ok().and_then(|text| serde_json::from_str::<Choice>(&text).ok()).unwrap_or_default().every
}

pub fn choose(dir: &Path, every: Every) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    write_whole(&dir.join(CHOICE), &serde_json::to_vec_pretty(&Choice { every })?)?;
    crate::changes::ring();
    Ok(())
}

/// Why a backup was made.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    Asked,
    Scheduled,
    /// The settings as they were just before going back to a backup.
    BeforeRestore,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Note {
    /// Seconds since 1970.
    made: u64,
    /// The same, in the PC's own time and in words.
    says: String,
    why: Why,
    version: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Backup {
    pub folder: PathBuf,
    pub made: u64,
    pub says: String,
    pub why: Why,
}

pub fn folder(dir: &Path) -> PathBuf {
    dir.join("backups")
}

/// The backups there are, the newest first.
pub fn list(dir: &Path) -> Vec<Backup> {
    let Ok(entries) = std::fs::read_dir(folder(dir)) else { return Vec::new() };
    let mut found: Vec<Backup> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_none_or(|ending| ending != "part"))
        .filter_map(|path| {
            let note: Note = serde_json::from_slice(&std::fs::read(path.join(NOTE)).ok()?).ok()?;
            Some(Backup { folder: path, made: note.made, says: note.says, why: note.why })
        })
        .collect();
    found.sort_by(|one, other| (other.made, &other.folder).cmp(&(one.made, &one.folder)));
    found
}

/// Every settings file there is in a folder, by its name there, and what is in it.
fn contents(dir: &Path) -> std::io::Result<Vec<(PathBuf, Vec<u8>)>> {
    let mut names: Vec<PathBuf> = FILES.iter().map(PathBuf::from).filter(|name| dir.join(name).is_file()).collect();
    for inner in FOLDERS {
        let Ok(entries) = std::fs::read_dir(dir.join(inner)) else { continue };
        let mut inside: Vec<PathBuf> = entries.flatten().filter(|entry| entry.path().is_file()).map(|entry| Path::new(inner).join(entry.file_name())).filter(|name| name.extension().is_none_or(|ending| ending != "part")).collect();
        inside.sort();
        names.extend(inside);
    }
    names.into_iter().map(|name| std::fs::read(dir.join(&name)).map(|bytes| (name, bytes))).collect()
}

/// One at a time: the button and the clock could meet.
static MAKING: Mutex<()> = Mutex::new(());

/// Backs the settings up as they are now. `Err` says why it couldn't.
pub fn make(dir: &Path, why: Why) -> Result<Backup, String> {
    make_at(dir, why, now(), &stamp())
}

/// `(for a folder's name, in words)`: "2026-12-27 18.04.12" and "Dec 27, 2026, 6:04 PM".
type Stamp = (String, String);

fn make_at(dir: &Path, why: Why, made: u64, (name, says): &Stamp) -> Result<Backup, String> {
    let _one = MAKING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let all = contents(dir).map_err(|err| format!("Your settings couldn't be read: {err}."))?;
    if all.is_empty() {
        return Err("There are no settings to back up yet.".to_string());
    }
    let place = folder(dir);
    let to = std::iter::once(name.clone()).chain((2..100).map(|number| format!("{name} ({number})"))).map(|name| place.join(name)).find(|to| !to.exists()).ok_or("The backup couldn't be saved.")?;
    let part = PathBuf::from(format!("{}.part", to.display()));
    let write = || -> std::io::Result<()> {
        let _ = std::fs::remove_dir_all(&part);
        std::fs::create_dir_all(&part)?;
        for (name, bytes) in &all {
            let file = part.join(name);
            if let Some(inner) = file.parent() {
                std::fs::create_dir_all(inner)?;
            }
            std::fs::write(file, bytes)?;
        }
        let note = Note { made, says: says.clone(), why, version: env!("CARGO_PKG_VERSION").to_string() };
        std::fs::write(part.join(NOTE), serde_json::to_vec_pretty(&note)?)?;
        // Only a finished one gets a backup's name.
        std::fs::rename(&part, &to)
    };
    write().map_err(|err| {
        let _ = std::fs::remove_dir_all(&part);
        format!("The backup couldn't be saved: {err}.")
    })?;
    for old in list(dir).into_iter().filter(|backup| backup.why != Why::Asked).skip(KEPT) {
        let _ = std::fs::remove_dir_all(old.folder);
    }
    Ok(Backup { folder: to, made, says: says.clone(), why })
}

/// Makes one if it is time for it and anything changed since the last.
fn when_due(dir: &Path, now: u64, stamp: &Stamp) -> bool {
    let Some(every) = chosen(dir).seconds() else { return false };
    if let Some(last) = list(dir).first() {
        // (A clock set back doesn't stop them: a last one from the future counts as old.)
        let recent = last.made <= now && now - last.made < every;
        let same = || matches!((contents(dir), contents(&last.folder)), (Ok(here), Ok(there)) if here == there);
        if recent || same() {
            return false;
        }
    }
    make_at(dir, Why::Scheduled, now, stamp).is_ok()
}

/// Settings files that can't be read any more (a disk error, say) are
/// brought back from the newest backup that has them. The damaged file is
/// kept beside it. Says which ones, for the note of what went wrong.
/// Called before anything reads its settings.
pub fn mend(dir: &Path) -> Vec<String> {
    let whole = |file: &Path| std::fs::read(file).ok().filter(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).is_ok());
    let mut mended = Vec::new();
    for name in FILES {
        let file = dir.join(name);
        // (One that can't be opened at all isn't touched: another program may be holding it.)
        if std::fs::read(&file).is_err() || whole(&file).is_some() {
            continue;
        }
        let _ = std::fs::copy(&file, dir.join(format!("{name}.damaged")));
        let found = list(dir).into_iter().find_map(|backup| Some((whole(&backup.folder.join(name))?, backup.says)));
        mended.push(match found {
            Some((bytes, says)) if write_whole(&file, &bytes).is_ok() => format!("{name} was damaged, and brought back from the backup of {says}"),
            _ => format!("{name} was damaged, and no backup had it"),
        });
    }
    mended
}

/// Looks once an hour whether it is time, for as long as the program runs.
pub fn start(dir: PathBuf) {
    std::thread::spawn(move || {
        // Not while everything else is starting.
        std::thread::sleep(std::time::Duration::from_secs(120));
        loop {
            when_due(&dir, now(), &stamp());
            std::thread::sleep(std::time::Duration::from_secs(60 * 60));
        }
    });
}

/// The backup to go back to once everything has stopped.
static WANTED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Asks for a backup to be gone back to when the program has stopped.
/// The settings of this moment are backed up first; without that, or
/// with a backup that can't be read, nothing is asked for.
pub fn want(dir: &Path, backup: &Backup) -> Result<(), String> {
    readable(&backup.folder)?;
    make(dir, Why::BeforeRestore)?;
    *WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(backup.folder.clone());
    Ok(())
}

/// Goes back to the backup asked for, if one was. Called once nothing in
/// the program writes settings any more. `true` when Breakerbox is to be
/// started again.
pub fn restore_wanted(dir: &Path) -> bool {
    let Some(from) = WANTED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() else { return false };
    if let Err(why) = restore(dir, &from) {
        eprintln!("Breakerbox: the backup couldn't be restored: {why}");
    }
    true
}

/// What is in a backup, if all of it can be used.
fn readable(from: &Path) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let all = contents(from).map_err(|err| format!("That backup couldn't be read: {err}."))?;
    let whole = |(name, bytes): &(PathBuf, Vec<u8>)| name.extension().is_none_or(|ending| ending != "json") || serde_json::from_slice::<serde_json::Value>(bytes).is_ok();
    if all.is_empty() || !all.iter().all(whole) {
        return Err("That backup is damaged, so your settings were left as they are.".to_string());
    }
    Ok(all)
}

/// Puts a backup's settings in place of the ones there are. If that
/// fails part of the way, the ones there were are put back.
fn restore(dir: &Path, from: &Path) -> Result<(), String> {
    let wanted = readable(from)?;
    let before = contents(dir).map_err(|err| err.to_string())?;
    let put = |all: &[(PathBuf, Vec<u8>)], others: &[(PathBuf, Vec<u8>)]| -> std::io::Result<()> {
        for (name, bytes) in all {
            let file = dir.join(name);
            if let Some(inner) = file.parent() {
                std::fs::create_dir_all(inner)?;
            }
            write_whole(&file, bytes)?;
        }
        // What wasn't there yet when the backup was made.
        for (name, _) in others.iter().filter(|(name, _)| !all.iter().any(|(has, _)| has == name)) {
            std::fs::remove_file(dir.join(name))?;
        }
        Ok(())
    };
    // Changes noted before belong to the settings there were.
    let _ = std::fs::remove_file(dir.join("changes.json"));
    put(&wanted, &before).map_err(|err| {
        let _ = put(&before, &wanted.iter().filter(|(name, _)| dir.join(name).exists()).cloned().collect::<Vec<_>>());
        err.to_string()
    })
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The same in words, as "Dec 27, 2026, 9:05 PM".
pub fn clock_said() -> String {
    stamp().1
}

/// This moment by the PC's own clock, as "2026-12-27 21.05.09".
pub fn clock() -> String {
    stamp().0
}

/// This moment by the PC's own clock.
fn stamp() -> Stamp {
    #[cfg(windows)]
    {
        // SAFETY: Windows only writes into the structure it is given.
        let time = unsafe {
            let mut time: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut time);
            time
        };
        told(time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
    }
    #[cfg(not(windows))]
    {
        let now = now();
        (now.to_string(), now.to_string())
    }
}

#[cfg(any(windows, test))]
fn told(year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16) -> Stamp {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let named = MONTHS[usize::from(month.clamp(1, 12)) - 1];
    let twelve = (hour + 11) % 12 + 1;
    (format!("{year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}"), format!("{named} {day}, {year}, {twelve}:{minute:02} {}", if hour < 12 { "AM" } else { "PM" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("breakerbox-backup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("looks")).unwrap();
        std::fs::write(dir.join("look.json"), "{\"a\":1}").unwrap();
        std::fs::write(dir.join("looks").join("Night.json"), "{}").unwrap();
        std::fs::write(dir.join("new-games.json"), "[1]").unwrap();
        std::fs::write(dir.join("window.json"), "{}").unwrap();
        dir
    }

    fn at(number: u64) -> Stamp {
        (format!("stamp {number:04}"), "then".to_string())
    }

    #[test]
    fn the_time_is_said_the_way_people_say_it() {
        assert_eq!(told(2026, 12, 27, 18, 4, 9), ("2026-12-27 18.04.09".to_string(), "Dec 27, 2026, 6:04 PM".to_string()));
        assert_eq!((told(2027, 1, 2, 0, 30, 0).1, told(2027, 1, 2, 12, 0, 0).1), ("Jan 2, 2027, 12:30 AM".to_string(), "Jan 2, 2027, 12:00 PM".to_string()));
    }

    #[test]
    fn a_damaged_file_comes_back_from_the_newest_backup_that_has_it() {
        let dir = place("mend");
        make_at(&dir, Why::Asked, 100, &at(1)).unwrap();
        assert!(mend(&dir).is_empty(), "nothing is wrong yet");
        std::fs::write(dir.join("look.json"), [0u8; 12]).unwrap();
        std::fs::write(dir.join("mouse.json"), "").unwrap();
        let mended = mend(&dir);
        assert_eq!(mended, ["look.json was damaged, and brought back from the backup of then", "mouse.json was damaged, and no backup had it"]);
        assert_eq!(std::fs::read_to_string(dir.join("look.json")).unwrap(), "{\"a\":1}");
        assert!(dir.join("look.json.damaged").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_backup_holds_what_the_user_set_and_going_back_brings_exactly_that() {
        let dir = place("back");
        let made = make_at(&dir, Why::Asked, 100, &at(1)).unwrap();
        assert!(made.folder.join("look.json").is_file() && made.folder.join("looks").join("Night.json").is_file());
        assert!(!made.folder.join("new-games.json").exists() && !made.folder.join("window.json").exists(), "what was changed in Windows isn't a setting");
        std::fs::write(dir.join("look.json"), "{\"a\":2}").unwrap();
        std::fs::write(dir.join("effects.json"), "{}").unwrap();
        std::fs::write(dir.join("new-games.json"), "[2]").unwrap();
        restore(&dir, &made.folder).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("look.json")).unwrap(), "{\"a\":1}");
        assert!(!dir.join("effects.json").exists(), "it wasn't there then");
        assert_eq!(std::fs::read_to_string(dir.join("new-games.json")).unwrap(), "[2]", "left alone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_backup_changes_nothing() {
        let dir = place("damaged");
        let made = make_at(&dir, Why::Asked, 100, &at(1)).unwrap();
        std::fs::write(made.folder.join("look.json"), "{half").unwrap();
        std::fs::write(dir.join("look.json"), "{\"a\":2}").unwrap();
        assert!(restore(&dir, &made.folder).is_err() && want(&dir, &made).is_err());
        assert_eq!(std::fs::read_to_string(dir.join("look.json")).unwrap(), "{\"a\":2}");
        assert_eq!(list(&dir).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_is_made_when_it_is_time_and_something_changed() {
        let dir = place("due");
        assert_eq!(chosen(&dir), Every::Week, "on from the start");
        assert!(when_due(&dir, 1000, &at(1)), "the first, right away");
        std::fs::write(dir.join("look.json"), "{\"a\":2}").unwrap();
        assert!(!when_due(&dir, 1000 + 6 * DAY, &at(2)), "a week isn't over");
        assert!(when_due(&dir, 1000 + 7 * DAY, &at(3)));
        assert!(!when_due(&dir, 1000 + 30 * DAY, &at(4)), "nothing changed since");
        choose(&dir, Every::Never).unwrap();
        assert!(!when_due(&dir, 1000 + 90 * DAY, &at(5)));
        choose(&dir, Every::Day).unwrap();
        assert!(when_due(&dir, 1000 + 8 * DAY, &at(6)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_oldest_made_by_itself_go_and_the_users_own_stay() {
        let dir = place("kept");
        make_at(&dir, Why::Asked, 1, &at(1)).unwrap();
        for number in 2..=14 {
            make_at(&dir, Why::Scheduled, number, &at(number)).unwrap();
        }
        let all = list(&dir);
        assert_eq!((all.len(), all[0].made, all.last().unwrap().why), (KEPT + 1, 14, Why::Asked));
        assert_eq!(make_at(&dir, Why::Asked, 14, &at(14)).unwrap().folder, folder(&dir).join("stamp 0014 (2)"), "never over another");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
