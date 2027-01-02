//! What a mouse's buttons do, as the mouse keeps it in a profile in its
//! own memory. Read from the user's G502 X LIGHTSPEED (2026-12-23): a
//! profile is one sector; each button's job is four bytes, the first
//! button's at byte 0x20, with a second set (for while G-Shift is held)
//! at 0x60, the profile's name at 0xA0, and a check sum in the sector's
//! last two bytes.

use crate::hidpp::{Channel, Device, check_sum, feature};

/// Where the first button's job is, and how long each is.
pub const BUTTONS_AT: usize = 0x20;
const JOB: usize = 4;

/// The G502 X's buttons, in the mouse's own order.
pub const G502_X: [&str; 11] = ["Left button", "Right button", "Wheel click", "Side button, back", "Thumb button", "Side button, forward", "Wheel tilt left", "Wheel tilt right", "Button behind the wheel", "Upper button by the left button", "Lower button by the left button"];

/// The G502s before it (the HERO, the LIGHTSPEED, the first ones) have
/// the same eleven buttons in another order, as the open project
/// libratbag's drawing of them numbers them (read 2026-12-30).
pub const G502_BEFORE: [&str; 11] = [G502_X[0], G502_X[1], G502_X[2], G502_X[3], G502_X[5], G502_X[4], G502_X[10], G502_X[9], G502_X[8], G502_X[7], G502_X[6]];

/// The names of a mouse's buttons, in its own order, where Breakerbox knows them.
pub fn names_of(mouse: &str, buttons: usize) -> Option<&'static [&'static str; 11]> {
    if buttons != G502_X.len() || !mouse.contains("G502") {
        None
    } else if mouse.contains("G502 X") {
        Some(&G502_X)
    } else {
        Some(&G502_BEFORE)
    }
}

/// Which way tilting the wheel scrolls, for the button that is its tilt: `Some(true)` is right.
pub fn tilts(mouse: &str, button: usize) -> Option<bool> {
    let names = if mouse.contains("G502") && !mouse.contains("G502 X") { &G502_BEFORE } else { &G502_X };
    match names.get(button) {
        Some(name) if *name == G502_X[6] => Some(false),
        Some(name) if *name == G502_X[7] => Some(true),
        _ => None,
    }
}

/// One button's job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// A mouse click: 1 left, 2 right, 4 middle, 8 back, 16 forward.
    Click(u16),
    /// A keyboard key by its usual number, with Ctrl, Shift, Alt or Win
    /// held (one bit each: left ones 1, 2, 4, 8; right ones 16 to 128).
    Key { held: u8, key: u8 },
    /// A media key (volume, play and the like), by its usual number.
    Media(u16),
    /// Something the mouse itself does: change DPI, switch profile.
    Mouse(u8),
    Nothing,
    /// A job Breakerbox doesn't know: kept exactly as it is.
    Other([u8; 4]),
}

impl Job {
    pub fn read(bytes: [u8; 4]) -> Job {
        match bytes {
            [0x80, 0x01, high, low] => Job::Click(u16::from_be_bytes([high, low])),
            [0x80, 0x02, held, key] => Job::Key { held, key },
            [0x80, 0x03, high, low] => Job::Media(u16::from_be_bytes([high, low])),
            // (A G502 HERO set up in G HUB fills the last two with 0xFF.)
            [0x90, what, 0, 0] | [0x90, what @ 1..=0x0C, 0xFF, 0xFF] => Job::Mouse(what),
            [0xFF, 0xFF, 0xFF, 0xFF] => Job::Nothing,
            other => Job::Other(other),
        }
    }

    pub fn bytes(self) -> [u8; 4] {
        match self {
            Job::Click(mask) => [0x80, 0x01, (mask >> 8) as u8, mask as u8],
            Job::Key { held, key } => [0x80, 0x02, held, key],
            Job::Media(usage) => [0x80, 0x03, (usage >> 8) as u8, usage as u8],
            Job::Mouse(what) => [0x90, what, 0, 0],
            Job::Nothing => [0xFF; 4],
            Job::Other(bytes) => bytes,
        }
    }

    /// The job in words: "Left click", "F13", "Ctrl+C", "DPI up".
    pub fn says(self) -> String {
        match self {
            Job::Click(1) => "Left click".to_string(),
            Job::Click(2) => "Right click".to_string(),
            Job::Click(4) => "Middle click".to_string(),
            Job::Click(8) => "Back".to_string(),
            Job::Click(16) => "Forward".to_string(),
            Job::Click(mask) => format!("Mouse buttons {mask:#X}"),
            Job::Key { held, key } => {
                const HELD: [&str; 8] = ["Ctrl", "Shift", "Alt", "Win", "Right Ctrl", "Right Shift", "Right Alt", "Right Win"];
                let mut parts: Vec<String> = HELD.iter().enumerate().filter(|(bit, _)| held & (1 << bit) != 0).map(|(_, name)| name.to_string()).collect();
                if key != 0 {
                    parts.push(key_name(key));
                }
                if parts.is_empty() { "Nothing".to_string() } else { parts.join("+") }
            }
            Job::Media(0xE9) => "Volume up".to_string(),
            Job::Media(0xEA) => "Volume down".to_string(),
            Job::Media(0xE2) => "Mute".to_string(),
            Job::Media(0xCD) => "Play or pause".to_string(),
            Job::Media(0xB5) => "Next track".to_string(),
            Job::Media(0xB6) => "Previous track".to_string(),
            Job::Media(usage) => format!("Media key {usage:#X}"),
            Job::Mouse(1) => "Scroll left".to_string(),
            Job::Mouse(2) => "Scroll right".to_string(),
            Job::Mouse(3) => "DPI up".to_string(),
            Job::Mouse(4) => "DPI down".to_string(),
            Job::Mouse(5) => "DPI cycle".to_string(),
            Job::Mouse(6) => "Default DPI".to_string(),
            Job::Mouse(7) => "DPI shift".to_string(),
            Job::Mouse(8) => "Next profile".to_string(),
            Job::Mouse(9) => "Previous profile".to_string(),
            Job::Mouse(10) => "Profile cycle".to_string(),
            Job::Mouse(11) => "G-Shift".to_string(),
            Job::Mouse(what) => format!("Mouse function {what}"),
            Job::Nothing => "Nothing".to_string(),
            Job::Other(bytes) => format!("Something else ({bytes:02X?})"),
        }
    }
}

/// A keyboard key's name, by its usual number.
pub fn key_name(key: u8) -> String {
    const OTHERS: [(u8, &str); 30] = [
        (40, "Enter"),
        (41, "Esc"),
        (42, "Backspace"),
        (43, "Tab"),
        (44, "Space"),
        (45, "-"),
        (46, "="),
        (47, "["),
        (48, "]"),
        (49, "\\"),
        (51, ";"),
        (52, "'"),
        (53, "`"),
        (54, ","),
        (55, "."),
        (56, "/"),
        (57, "Caps Lock"),
        (70, "Print Screen"),
        (71, "Scroll Lock"),
        (72, "Pause"),
        (73, "Insert"),
        (74, "Home"),
        (75, "Page Up"),
        (76, "Delete"),
        (77, "End"),
        (78, "Page Down"),
        (79, "Right arrow"),
        (80, "Left arrow"),
        (81, "Down arrow"),
        (82, "Up arrow"),
    ];
    match key {
        4..=29 => ((b'A' + key - 4) as char).to_string(),
        30..=38 => ((b'1' + key - 30) as char).to_string(),
        39 => "0".to_string(),
        58..=69 => format!("F{}", key - 57),
        104..=115 => format!("F{}", key - 91),
        other => OTHERS.iter().find(|(number, _)| *number == other).map_or_else(|| format!("Key {other}"), |(_, name)| name.to_string()),
    }
}

/// The jobs offered for a button, in order: the mouse's own clicks and
/// functions, then the keys A to Z, the numbers, F1 to F24 and the rest,
/// then the media keys, and nothing.
pub fn choices() -> Vec<Job> {
    let clicks = [1, 2, 4, 8, 16].map(Job::Click);
    let mouse = [3, 4, 5, 7, 10, 1, 2].map(Job::Mouse);
    let keys = (4..=29).chain(30..=39).chain(58..=69).chain(104..=115).chain([40, 41, 42, 43, 44, 73, 74, 75, 76, 77, 78, 80, 79, 82, 81, 70, 71, 72]).map(|key| Job::Key { held: 0, key });
    let media = [0xE9, 0xEA, 0xE2, 0xCD, 0xB5, 0xB6].map(Job::Media);
    clicks.into_iter().chain(mouse).chain(keys).chain(media).chain([Job::Nothing]).collect()
}

/// The pointer speeds a profile holds, at byte 3: five of them, two
/// bytes each with the low one first (0 is a place left empty), after
/// the place of the one the mouse starts at (byte 1) and of the one
/// used while DPI shift is held (byte 2). Read from the user's own
/// profile, which G HUB showed as 800, 1000, 1400, 1750 and 25600.
const SPEEDS_AT: usize = 3;

/// Where a profile's name is.
const NAME_AT: usize = 0xA0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Speeds {
    pub dpi: [u16; 5],
    /// Which of the five the mouse starts at.
    pub usual: u8,
    /// Which is used while a DPI shift button is held.
    pub shift: u8,
}

/// One profile, as its sector of the mouse's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile(pub Vec<u8>);

impl Profile {
    /// `None` for bytes that can't be a profile: too short, or with a
    /// check sum that doesn't fit (such a sector is never written back).
    pub fn read(sector: Vec<u8>, buttons: usize) -> Option<Profile> {
        (sector.len() >= BUTTONS_AT + buttons * JOB + 2 && crate::hidpp::sums_up(&sector)).then_some(Profile(sector))
    }

    pub fn job(&self, button: usize) -> Job {
        let at = BUTTONS_AT + button * JOB;
        Job::read([self.0[at], self.0[at + 1], self.0[at + 2], self.0[at + 3]])
    }

    /// The name the profile was given, if it has one (at 0xA0, two
    /// bytes a letter with the low one first).
    pub fn name(&self) -> Option<String> {
        let letters: Vec<u16> = self.0.get(NAME_AT..)?.as_chunks::<2>().0.iter().take(24).map(|pair| u16::from_le_bytes(*pair)).take_while(|letter| *letter != 0 && *letter != 0xFFFF).collect();
        let name = String::from_utf16_lossy(&letters).trim().to_string();
        (!name.is_empty()).then_some(name)
    }

    /// The same profile under another name (24 letters at most) and
    /// the check sum made to fit again. Nothing else in it changes.
    pub fn named(&self, name: &str) -> Profile {
        let mut bytes = self.0.clone();
        let mut letters = name.trim().encode_utf16().take(24);
        for place in 0..24 {
            let at = NAME_AT + place * 2;
            if at + 2 <= bytes.len() - 2 {
                bytes[at..at + 2].copy_from_slice(&letters.next().unwrap_or(0).to_le_bytes());
            }
        }
        let end = bytes.len() - 2;
        let sum = check_sum(&bytes[..end]).to_be_bytes();
        bytes[end..].copy_from_slice(&sum);
        Profile(bytes)
    }

    pub fn speeds(&self) -> Speeds {
        let dpi = std::array::from_fn(|place| u16::from_le_bytes([self.0[SPEEDS_AT + place * 2], self.0[SPEEDS_AT + place * 2 + 1]]));
        Speeds { dpi, usual: self.0[1], shift: self.0[2] }
    }

    /// The same profile with its pointer speeds changed and the check
    /// sum made to fit again. Nothing else in it changes.
    pub fn with_speeds(&self, speeds: Speeds) -> Profile {
        let mut bytes = self.0.clone();
        (bytes[1], bytes[2]) = (speeds.usual, speeds.shift);
        for (place, dpi) in speeds.dpi.iter().enumerate() {
            bytes[SPEEDS_AT + place * 2..SPEEDS_AT + place * 2 + 2].copy_from_slice(&dpi.to_le_bytes());
        }
        let end = bytes.len() - 2;
        let sum = check_sum(&bytes[..end]).to_be_bytes();
        bytes[end..].copy_from_slice(&sum);
        Profile(bytes)
    }

    /// The same profile with one button's job changed and the check sum
    /// made to fit again. Nothing else in it changes.
    pub fn with(&self, button: usize, job: Job) -> Profile {
        let mut bytes = self.0.clone();
        let at = BUTTONS_AT + button * JOB;
        bytes[at..at + JOB].copy_from_slice(&job.bytes());
        let end = bytes.len() - 2;
        let sum = check_sum(&bytes[..end]).to_be_bytes();
        bytes[end..].copy_from_slice(&sum);
        Profile(bytes)
    }
}

/// The profile the mouse is using: which sector it is in, and the
/// profile itself. A read. `Err` says why there is none to show.
pub fn in_use<C: Channel>(mouse: &mut Device<C>) -> Result<(u16, Profile, usize), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    let memory = mouse.memory().map_err(wrong)?.ok_or("This mouse keeps no buttons of its own.")?;
    let place = mouse.place_of(feature::PROFILES).map_err(wrong)?.ok_or("This mouse keeps no buttons of its own.")?;
    let said = mouse.ask(place, 4, &[]).map_err(wrong)?;
    let sector = u16::from_be_bytes([said[0], said[1]]);
    // Only a profile of the user's own: the ones the mouse was made
    // with (from 0x0100) can't be written.
    if sector == 0 || sector > u16::from(memory.sectors) {
        return Err("The mouse is using a built-in profile, which can't be changed.".to_string());
    }
    let buttons = usize::from(memory.buttons);
    let profile = Profile::read(mouse.sector(sector, memory.sector_size).map_err(wrong)?, buttons).ok_or("The mouse's stored buttons couldn't be read.")?;
    Ok((sector, profile, buttons))
}

/// The profiles of the user's own kept in the mouse: each one's sector
/// and its name ("Profile 2" for one with none). Reads only. A place
/// that holds no profile is left out.
pub fn profiles<C: Channel>(mouse: &mut Device<C>) -> Result<Vec<(u16, String)>, String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    let memory = mouse.memory().map_err(wrong)?.ok_or("This mouse keeps no profiles of its own.")?;
    // The mouse's own list says which places are in use; a mouse whose
    // list can't be read is taken at its sectors' word, as before.
    let list = List::read(mouse.sector(0, memory.sector_size).map_err(wrong)?);
    let mut found = Vec::new();
    for sector in 1..=u16::from(memory.profiles.min(memory.sectors)) {
        if list.as_ref().is_some_and(|list| !list.on(sector)) {
            continue;
        }
        let Ok(bytes) = mouse.sector(sector, memory.sector_size) else { continue };
        if let Some(profile) = Profile::read(bytes, usize::from(memory.buttons)) {
            found.push((sector, profile.name().unwrap_or_else(|| format!("Profile {sector}"))));
        }
    }
    Ok(found)
}

/// The mouse's list of its profiles (its sector 0): four bytes a
/// place (the sector, two bytes; whether it is in use; 0xFF), ended by
/// 0xFFFF, and its check sum at the very end. Seen on the user's G502 X,
/// 2026-12-25: five places, the first in use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List(pub Vec<u8>);

impl List {
    /// `None` for bytes that aren't such a list: a check sum that
    /// doesn't fit, or no place in it at all.
    pub fn read(sector: Vec<u8>) -> Option<List> {
        let list = List(sector);
        (crate::hidpp::sums_up(&list.0) && !list.places().is_empty()).then_some(list)
    }

    /// Each place: its sector, and whether it is in use.
    pub fn places(&self) -> Vec<(u16, bool)> {
        self.0[..self.0.len().saturating_sub(2)].as_chunks::<4>().0.iter().take_while(|place| place[..2] != [0xFF, 0xFF]).map(|place| (u16::from_be_bytes([place[0], place[1]]), place[2] != 0)).collect()
    }

    pub fn on(&self, sector: u16) -> bool {
        self.places().iter().any(|(has, on)| *has == sector && *on)
    }

    /// The same list with one place switched on or off, and the check sum made to fit again.
    pub fn with(&self, sector: u16, on: bool) -> List {
        let mut bytes = self.0.clone();
        if let Some(at) = self.places().iter().position(|(has, _)| *has == sector) {
            bytes[at * 4 + 2] = u8::from(on);
        }
        let end = bytes.len() - 2;
        let sum = check_sum(&bytes[..end]).to_be_bytes();
        bytes[end..].copy_from_slice(&sum);
        List(bytes)
    }
}

/// The mouse's list, read; and how big its sectors are.
fn list_of<C: Channel>(mouse: &mut Device<C>) -> Result<(List, u16, usize), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    let memory = mouse.memory().map_err(wrong)?.ok_or("This mouse keeps no profiles of its own.")?;
    let list = List::read(mouse.sector(0, memory.sector_size).map_err(wrong)?).ok_or("The mouse's list of profiles couldn't be read, so it was left alone.")?;
    Ok((list, memory.sector_size, usize::from(memory.buttons)))
}

/// Writes a changed list, reads it back, and puts the old one back if
/// the mouse didn't keep it.
fn keep_list<C: Channel>(mouse: &mut Device<C>, before: &List, wanted: &List) -> Result<(), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    mouse.write_sector(0, &wanted.0).map_err(wrong)?;
    if mouse.sector(0, before.0.len() as u16).map_err(wrong)? != wanted.0 {
        let _ = mouse.write_sector(0, &before.0);
        return Err("The mouse didn't keep the change, so its list of profiles was put back.".to_string());
    }
    Ok(())
}

/// Whether the mouse has a place free for one more profile. A read.
pub fn room<C: Channel>(mouse: &mut Device<C>) -> bool {
    list_of(mouse).is_ok_and(|(list, _, _)| list.places().iter().any(|(_, on)| !on))
}

/// Makes a profile in the first free place: a copy of the one in use,
/// under the name given. Says which sector it is in. Writes that
/// sector, reads it back, and only then switches its place on in the
/// mouse's list. `Err` when there is no free place or no name.
pub fn make<C: Channel>(mouse: &mut Device<C>, name: &str) -> Result<u16, String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    if name.trim().is_empty() {
        return Err("A profile needs a name.".to_string());
    }
    let (list, size, _) = list_of(mouse)?;
    let (_, in_use, _) = in_use(mouse)?;
    let (sector, _) = list.places().into_iter().find(|(_, on)| !on).ok_or("The mouse has no room for another profile: remove one first.")?;
    let wanted = in_use.named(name);
    mouse.write_sector(sector, &wanted.0).map_err(wrong)?;
    if mouse.sector(sector, size).map_err(wrong)? != wanted.0 {
        return Err("The mouse didn't keep the new profile, so its list was left as it was.".to_string());
    }
    keep_list(mouse, &list, &list.with(sector, true))?;
    Ok(sector)
}

/// Gives a profile another name. Only one that is in use in the mouse's list.
pub fn rename<C: Channel>(mouse: &mut Device<C>, sector: u16, name: &str) -> Result<(), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    if name.trim().is_empty() {
        return Err("A profile needs a name.".to_string());
    }
    let (list, size, buttons) = list_of(mouse)?;
    if !list.on(sector) {
        return Err("The mouse has no such profile.".to_string());
    }
    let before = Profile::read(mouse.sector(sector, size).map_err(wrong)?, buttons).ok_or("That profile couldn't be read, so it was left alone.")?;
    let wanted = before.named(name);
    if wanted == before {
        return Ok(());
    }
    mouse.write_sector(sector, &wanted.0).map_err(wrong)?;
    if mouse.sector(sector, size).map_err(wrong)? != wanted.0 {
        let _ = mouse.write_sector(sector, &before.0);
        return Err("The mouse didn't keep the name, so what it had stored was put back.".to_string());
    }
    Ok(())
}

/// Takes a profile off the mouse's list (its place is free again; what
/// was in it stays until another is made there). Never the one the
/// mouse is using, and never the last one.
pub fn remove<C: Channel>(mouse: &mut Device<C>, sector: u16) -> Result<(), String> {
    let (list, _, _) = list_of(mouse)?;
    let (using, _, _) = in_use(mouse)?;
    if !list.on(sector) {
        return Err("The mouse has no such profile.".to_string());
    }
    if using == sector {
        return Err("The mouse is using that profile: switch to another first.".to_string());
    }
    if list.places().iter().filter(|(_, on)| *on).count() <= 1 {
        return Err("The mouse has to keep one profile.".to_string());
    }
    keep_list(mouse, &list, &list.with(sector, false))
}

/// Puts a removed profile back on the mouse's list: the undoing of
/// `remove`. Only its place in the list is written; what the sector
/// holds must still read whole as a profile, or nothing is changed.
pub fn put_back<C: Channel>(mouse: &mut Device<C>, sector: u16) -> Result<(), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    let (list, size, buttons) = list_of(mouse)?;
    if list.on(sector) {
        return Ok(());
    }
    if !list.places().iter().any(|(has, _)| *has == sector) {
        return Err("The mouse has no such place for a profile.".to_string());
    }
    if Profile::read(mouse.sector(sector, size).map_err(wrong)?, buttons).is_none() {
        return Err("That profile is no longer in the mouse, so it couldn't be put back.".to_string());
    }
    keep_list(mouse, &list, &list.with(sector, true))
}

/// Has the mouse use another of its stored profiles. Nothing in its
/// memory is written. Only a sector that holds a profile that reads
/// whole is taken up.
pub fn take_up<C: Channel>(mouse: &mut Device<C>, sector: u16) -> Result<(), String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    if !profiles(mouse)?.iter().any(|(has, _)| *has == sector) {
        return Err("The mouse has no such profile.".to_string());
    }
    let place = mouse.place_of(feature::PROFILES).map_err(wrong)?.ok_or("This mouse keeps no profiles of its own.")?;
    mouse.ask(place, 3, &sector.to_be_bytes()).map_err(wrong)?;
    Ok(())
}

/// Gives buttons new jobs in the profile the mouse is using, and has
/// the mouse take the profile up again. The profile is read fresh,
/// changed, written, and read back: if what comes back isn't what was
/// written, the profile as it was is written again and `Err` says so.
/// A profile must keep a left click somewhere, or the mouse couldn't
/// be used to undo it.
pub fn change<C: Channel>(mouse: &mut Device<C>, changes: &[(usize, Job)]) -> Result<Profile, String> {
    let (sector, before, buttons) = in_use(mouse)?;
    let mut wanted = before.clone();
    for (button, job) in changes {
        if *button >= buttons {
            return Err("The mouse has no such button.".to_string());
        }
        wanted = wanted.with(*button, *job);
    }
    if !(0..buttons).any(|button| wanted.job(button) == Job::Click(1)) {
        return Err("One button has to stay Left click.".to_string());
    }
    keep(mouse, sector, before, wanted)
}

/// Stores new pointer speeds in the profile the mouse is using, with
/// the same care as `change`. The speed it starts at and the DPI shift
/// speed must each be one of the five that isn't left empty.
pub fn change_speeds<C: Channel>(mouse: &mut Device<C>, speeds: Speeds) -> Result<Profile, String> {
    let set = |place: u8| speeds.dpi.get(usize::from(place)).is_some_and(|dpi| *dpi != 0);
    if !set(speeds.usual) || !set(speeds.shift) {
        return Err("The starting speed and the DPI shift speed each have to be one of the speeds that is set.".to_string());
    }
    let (sector, before, _) = in_use(mouse)?;
    let wanted = before.with_speeds(speeds);
    keep(mouse, sector, before, wanted)
}

/// Writes a changed profile, reads it back, and puts the old one back
/// if the mouse didn't keep it; then has the mouse take it up.
fn keep<C: Channel>(mouse: &mut Device<C>, sector: u16, before: Profile, wanted: Profile) -> Result<Profile, String> {
    let wrong = |err: crate::hidpp::Error| format!("{err:?}");
    if wanted == before {
        return Ok(before);
    }
    let size = before.0.len() as u16;
    mouse.write_sector(sector, &wanted.0).map_err(wrong)?;
    let kept = mouse.sector(sector, size).map_err(wrong)?;
    if kept != wanted.0 {
        let _ = mouse.write_sector(sector, &before.0);
        return Err("The mouse didn't keep the change, so what it had stored was put back.".to_string());
    }
    // Taken up again, so the change works at once.
    let place = mouse.place_of(feature::PROFILES).map_err(wrong)?.ok_or("This mouse keeps no buttons of its own.")?;
    let _ = mouse.ask(place, 3, &sector.to_be_bytes());
    Ok(wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mouse's memory, made up: it answers the questions about its
    /// profiles and keeps what is written to it.
    struct MadeUp {
        sectors: Vec<Vec<u8>>,
        in_use: u16,
        writing: Option<(usize, usize)>,
        answer: Option<Vec<u8>>,
        /// Forgets what it is told to keep.
        forgetful: bool,
        taken_up: Vec<u16>,
    }

    impl MadeUp {
        fn with(profile: &Profile) -> MadeUp {
            MadeUp { sectors: vec![vec![0xFF; 255], profile.0.clone(), profile.0.clone(), vec![0xFF; 255], vec![0xFF; 255], vec![0xFF; 255]], in_use: 1, writing: None, answer: None, forgetful: false, taken_up: Vec::new() }
        }
    }

    impl Channel for &mut MadeUp {
        fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
            let (place, function, bytes) = (report[2], report[3] >> 4, &report[4..]);
            let said: Vec<u8> = match (place, function) {
                (0, 0) if bytes[..2] == [0x81, 0x00] => vec![8],
                (0, 0) => vec![0],
                (8, 0) => vec![1, 3, 1, 5, 2, 11, 16, 0, 255],
                (8, 3) => {
                    self.in_use = u16::from_be_bytes([bytes[0], bytes[1]]);
                    self.taken_up.push(self.in_use);
                    vec![]
                }
                (8, 4) => self.in_use.to_be_bytes().to_vec(),
                (8, 5) => {
                    let (sector, from) = (usize::from(u16::from_be_bytes([bytes[0], bytes[1]])), usize::from(u16::from_be_bytes([bytes[2], bytes[3]])));
                    self.sectors[sector][from..from + 16].to_vec()
                }
                (8, 6) => {
                    self.writing = Some((usize::from(u16::from_be_bytes([bytes[0], bytes[1]])), 0));
                    vec![]
                }
                (8, 7) => {
                    let (sector, at) = self.writing.expect("told where first");
                    let fits = (255 - at).min(16);
                    if !self.forgetful {
                        self.sectors[sector][at..at + fits].copy_from_slice(&bytes[..fits]);
                    }
                    self.writing = Some((sector, at + fits));
                    vec![]
                }
                (8, 8) => vec![],
                other => panic!("not asked for in this test: {other:?}"),
            };
            let mut answer = report[..4].to_vec();
            answer.extend(said);
            answer.resize(20, 0);
            self.answer = Some(answer);
            Ok(())
        }
        fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(self.answer.take())
        }
    }

    #[test]
    fn the_older_g502s_have_the_same_buttons_in_an_order_of_their_own() {
        let mut sorted = [G502_X, G502_BEFORE];
        sorted.iter_mut().for_each(|names| names.sort_unstable());
        assert_eq!(sorted[0], sorted[1]);
        let hero = names_of("G502 HERO Gaming Mouse", 11).unwrap();
        assert_eq!((hero[4], hero[5], hero[7]), ("Side button, forward", "Thumb button", "Upper button by the left button"));
        assert_eq!(names_of("G502 X LIGHTSPEED", 11), Some(&G502_X));
        assert!(names_of("PRO Wireless", 8).is_none() && names_of("G502 HERO Gaming Mouse", 8).is_none());
        assert_eq!([6, 7, 9, 10].map(|button| tilts("G502 HERO Gaming Mouse", button)), [None, None, Some(true), Some(false)]);
        assert_eq!([6, 7, 9, 10].map(|button| tilts("G502 X LIGHTSPEED", button)), [Some(false), Some(true), None, None]);
    }

    #[test]
    fn a_buttons_new_job_is_written_to_the_profile_in_use_and_taken_up() {
        let before = main_profile();
        let mut made_up = MadeUp::with(&before);
        let mut mouse = Device::new(&mut made_up, 1);
        assert_eq!(in_use(&mut mouse).map(|(sector, profile, buttons)| (sector, profile == before, buttons)), Ok((1, true, 11)));
        let after = change(&mut mouse, &[(9, Job::Key { held: 0, key: 104 }), (3, Job::Click(8))]).expect("changed");
        assert_eq!((after.job(9).says(), after.job(3).says()), ("F13".to_string(), "Back".to_string()));
        assert_eq!(made_up.sectors[1], after.0, "kept in the mouse");
        assert_eq!(made_up.sectors[2], before.0, "another profile is left alone");
        assert_eq!(made_up.taken_up, [1]);
    }

    #[test]
    fn the_five_speeds_read_as_g_hub_showed_them_and_new_ones_change_only_their_own_bytes() {
        let before = main_profile();
        assert_eq!(before.speeds(), Speeds { dpi: [800, 1000, 1400, 1750, 25600], usual: 1, shift: 0 });
        let mut made_up = MadeUp::with(&before);
        let mut mouse = Device::new(&mut made_up, 1);
        let wanted = Speeds { dpi: [400, 1000, 1600, 3200, 0], usual: 2, shift: 0 };
        let after = change_speeds(&mut mouse, wanted).expect("changed");
        assert_eq!(after.speeds(), wanted);
        let differing: Vec<usize> = (0..before.0.len()).filter(|place| before.0[*place] != after.0[*place]).collect();
        assert!(differing.iter().all(|place| (1..13).contains(place) || *place >= before.0.len() - 2), "{differing:?}");
        assert!((0..11).all(|button| after.job(button) == before.job(button)), "a button changed");
        // A starting or shift speed that is left empty is refused, and nothing is written.
        for refused in [Speeds { usual: 4, ..wanted }, Speeds { shift: 4, ..wanted }, Speeds { usual: 9, ..wanted }] {
            assert!(change_speeds(&mut mouse, refused).is_err());
        }
        assert_eq!(made_up.sectors[1], after.0);
    }

    /// The list as the user's mouse had it: five places, the first in use.
    fn list_as_seen() -> Vec<u8> {
        let mut bytes = vec![0xFF; 255];
        for place in 0..5u8 {
            bytes[usize::from(place) * 4..usize::from(place) * 4 + 4].copy_from_slice(&[0, place + 1, u8::from(place == 0), 0xFF]);
        }
        let sum = check_sum(&bytes[..253]).to_be_bytes();
        bytes[253..].copy_from_slice(&sum);
        bytes
    }

    #[test]
    fn the_mouses_own_list_is_read_as_it_was_seen_on_the_users_mouse() {
        let seen = list_as_seen();
        // Its check sum on the real mouse was 40 37.
        assert_eq!(&seen[253..], &[0x40, 0x37]);
        let list = List::read(seen).expect("a list");
        assert_eq!(list.places(), [(1, true), (2, false), (3, false), (4, false), (5, false)]);
        let more = list.with(3, true);
        assert!(more.on(3) && !more.on(2) && crate::hidpp::sums_up(&more.0));
        assert_eq!(List::read(vec![0xFF; 255]), None, "not a list");
    }

    #[test]
    fn a_profile_is_made_named_and_removed_through_the_mouses_own_list() {
        let main = main_profile().named("Main");
        let mut made_up = MadeUp::with(&main);
        made_up.sectors[0] = list_as_seen();
        let mut mouse = Device::new(&mut made_up, 1);
        // Only what the list says is in use is shown, though sector 2 holds a profile too.
        assert_eq!(profiles(&mut mouse), Ok(vec![(1, "Main".to_string())]));
        assert!(room(&mut mouse));
        // Made in the first free place, as a copy of the one in use.
        assert_eq!(make(&mut mouse, " Tarkov "), Ok(2));
        assert_eq!(profiles(&mut mouse), Ok(vec![(1, "Main".to_string()), (2, "Tarkov".to_string())]));
        assert!(make(&mut mouse, "  ").is_err());
        assert_eq!(rename(&mut mouse, 2, "Raids"), Ok(()));
        assert!(rename(&mut mouse, 4, "Nobody").is_err(), "a place that isn't in use");
        assert_eq!(profiles(&mut mouse).map(|found| found[1].1.clone()), Ok("Raids".to_string()));
        // The one in use stays; so does the last one.
        assert!(remove(&mut mouse, 1).is_err());
        assert_eq!(remove(&mut mouse, 2), Ok(()));
        assert!(remove(&mut mouse, 2).is_err());
        assert_eq!(profiles(&mut mouse), Ok(vec![(1, "Main".to_string())]));
        // Put back as it was, name and all; a place that never held one is refused.
        assert_eq!(put_back(&mut mouse, 2), Ok(()));
        assert_eq!(profiles(&mut mouse), Ok(vec![(1, "Main".to_string()), (2, "Raids".to_string())]));
        assert_eq!(put_back(&mut mouse, 2), Ok(()), "already there");
        assert!(put_back(&mut mouse, 4).is_err(), "nothing whole is stored there");
        assert!(put_back(&mut mouse, 9).is_err(), "no such place");
        assert_eq!(remove(&mut mouse, 2), Ok(()));
        // Nothing but the name differs between the copy and what it was made from.
        let copy = Profile(made_up.sectors[2].clone());
        assert!((0..11).all(|button| copy.job(button) == main.job(button)) && copy.speeds() == main.speeds());
        // A mouse that forgets: nothing is switched on in its list.
        let mut forgetful = MadeUp::with(&main);
        forgetful.sectors[0] = list_as_seen();
        forgetful.forgetful = true;
        let mut mouse = Device::new(&mut forgetful, 1);
        assert!(make(&mut mouse, "Lost").is_err());
        assert_eq!(forgetful.sectors[0], list_as_seen());
    }

    #[test]
    fn the_stored_profiles_are_listed_by_name_and_another_can_be_taken_up() {
        let mut named = main_profile().0;
        for (place, letter) in "Tarkov".encode_utf16().enumerate() {
            named[NAME_AT + place * 2..NAME_AT + place * 2 + 2].copy_from_slice(&letter.to_le_bytes());
        }
        named[NAME_AT + 12..NAME_AT + 14].copy_from_slice(&[0, 0]);
        let end = named.len() - 2;
        let sum = check_sum(&named[..end]).to_be_bytes();
        named[end..].copy_from_slice(&sum);
        let mut made_up = MadeUp::with(&main_profile());
        made_up.sectors[2] = named;
        let before = made_up.sectors.clone();
        let mut mouse = Device::new(&mut made_up, 1);
        // The three empty places are left out.
        assert_eq!(profiles(&mut mouse), Ok(vec![(1, "Profile 1".to_string()), (2, "Tarkov".to_string())]));
        assert!(take_up(&mut mouse, 4).is_err() && take_up(&mut mouse, 0).is_err());
        assert_eq!(take_up(&mut mouse, 2), Ok(()));
        assert_eq!(in_use(&mut mouse).map(|(sector, _, _)| sector), Ok(2));
        assert_eq!((made_up.taken_up.clone(), made_up.sectors == before), (vec![2], true), "nothing is written");
    }

    #[test]
    fn a_change_the_mouse_doesnt_keep_or_that_leaves_no_left_click_is_refused() {
        let before = main_profile();
        let mut made_up = MadeUp::with(&before);
        let mut mouse = Device::new(&mut made_up, 1);
        assert_eq!(change(&mut mouse, &[(0, Job::Nothing)]), Err("One button has to stay Left click.".to_string()));
        assert_eq!(change(&mut mouse, &[(11, Job::Nothing)]), Err("The mouse has no such button.".to_string()));
        assert_eq!(made_up.sectors[1], before.0, "nothing was written");
        made_up.forgetful = true;
        let mut mouse = Device::new(&mut made_up, 1);
        assert!(change(&mut mouse, &[(9, Job::Nothing)]).is_err_and(|why| why.contains("didn't keep")));
        assert!(made_up.taken_up.is_empty());
        // A profile the mouse was made with is never written.
        made_up.in_use = 0x0101;
        let mut mouse = Device::new(&mut made_up, 1);
        assert!(change(&mut mouse, &[(9, Job::Nothing)]).is_err_and(|why| why.contains("built-in")));
    }

    /// The start of the user's own "Main" profile, as read from the mouse.
    fn main_profile() -> Profile {
        let mut bytes = vec![0xFFu8; 255];
        bytes[..0x20].copy_from_slice(&[0x01, 0x01, 0x00, 0x20, 0x03, 0xE8, 0x03, 0x78, 0x05, 0xD6, 0x06, 0x00, 0x64, 0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x3C, 0x00, 0x2C, 0x01]);
        let jobs: [[u8; 4]; 11] = [[0x80, 1, 0, 1], [0x80, 1, 0, 2], [0x80, 1, 0, 4], [0x80, 2, 0, 0x72], [0x80, 2, 0x40, 0], [0x80, 2, 0, 0x73], [0x90, 1, 0, 0], [0x90, 2, 0, 0], [0x90, 0x0A, 0, 0], [0x80, 2, 0, 0x69], [0x80, 2, 0, 0x68]];
        for (button, job) in jobs.iter().enumerate() {
            bytes[BUTTONS_AT + button * 4..BUTTONS_AT + button * 4 + 4].copy_from_slice(job);
        }
        let sum = check_sum(&bytes[..253]).to_be_bytes();
        bytes[253..].copy_from_slice(&sum);
        Profile::read(bytes, 11).expect("a profile")
    }

    #[test]
    fn a_g502_heros_dpi_and_tilt_buttons_are_known_whatever_fills_them_out() {
        let says: Vec<String> = [3u8, 4, 7, 1, 2, 10].map(|what| Job::read([0x90, what, 0xFF, 0xFF]).says()).to_vec();
        assert!(says.iter().all(|says| !says.starts_with("Something else") && !says.starts_with("Mouse function")), "{says:?}");
        assert_eq!((says[3].as_str(), says[4].as_str()), ("Scroll left", "Scroll right"));
    }

    #[test]
    fn the_users_own_buttons_read_as_g_hub_showed_them() {
        let profile = main_profile();
        let says: Vec<String> = (0..11).map(|button| profile.job(button).says()).collect();
        assert_eq!(says, ["Left click", "Right click", "Middle click", "F23", "Right Alt", "F24", "Scroll left", "Scroll right", "Profile cycle", "F14", "F13"]);
    }

    #[test]
    fn every_job_is_stored_and_read_back_the_same() {
        for job in choices().into_iter().chain([Job::Key { held: 0b11, key: 6 }, Job::Other([0x00, 0x01, 0x02, 0x03]), Job::Mouse(0x10)]) {
            assert_eq!(Job::read(job.bytes()), job, "{job:?}");
        }
        assert_eq!(Job::Key { held: 0b11, key: 6 }.says(), "Ctrl+Shift+C");
        assert_eq!([Job::Key { held: 0, key: 104 }, Job::Key { held: 0, key: 115 }, Job::Key { held: 0, key: 39 }].map(Job::says), ["F13", "F24", "0"]);
    }

    #[test]
    fn changing_one_button_changes_only_its_four_bytes_and_the_check_sum() {
        let before = main_profile();
        let after = before.with(9, Job::Key { held: 0, key: 104 });
        assert_eq!(after.job(9), Job::Key { held: 0, key: 104 });
        assert!(crate::hidpp::sums_up(&after.0));
        let changed: Vec<usize> = (0..255).filter(|at| before.0[*at] != after.0[*at]).collect();
        assert!(changed.iter().all(|at| (0x44..0x48).contains(at) || *at >= 253), "{changed:?}");
        assert_eq!(after.with(9, before.job(9)), before, "and back again is the profile as it was");
    }

    #[test]
    fn a_sector_that_doesnt_sum_up_or_is_too_short_is_no_profile() {
        let mut bytes = main_profile().0;
        bytes[40] ^= 1;
        assert_eq!(Profile::read(bytes, 11), None);
        assert_eq!(Profile::read(vec![0; 20], 11), None);
    }

    #[test]
    fn the_jobs_on_offer_start_with_the_mouses_own_and_include_f13_to_f24() {
        let says: Vec<String> = choices().into_iter().map(Job::says).collect();
        assert_eq!(says[..5], ["Left click", "Right click", "Middle click", "Back", "Forward"]);
        let a = says.iter().position(|job| job == "A").unwrap();
        assert_eq!(says[a..a + 26].concat(), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        let f1 = says.iter().position(|job| job == "F1").unwrap();
        assert_eq!(says[f1 + 12], "F13");
        assert_eq!(says[f1 + 23], "F24");
        assert_eq!(says.last().map(String::as_str), Some("Nothing"));
    }
}
