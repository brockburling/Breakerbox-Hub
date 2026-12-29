//! Making one key act as another, with Windows' own table for it (the
//! "Scancode Map"): Windows swaps the keys before any program sees
//! them, with nothing running, so games and their anti-cheat see an
//! ordinary key. It holds plain key-for-key swaps and keys switched
//! off, for every keyboard plugged in, and is read when Windows starts
//! a session: a change shows after signing out or restarting.
//!
//! This file only knows the keys' numbers and the table's shape; the
//! program reads and writes the table itself.

use crate::layout::{K70_PRO, Key};

/// One key made to act as another, each by the number Windows knows
/// the key by. `to` 0 switches the key off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Remap {
    pub from: u16,
    pub to: u16,
}

/// The number Windows knows a key by (its scan code; 0xE0xx for the
/// keys added after the first PC keyboard), from the light under it.
/// `None` for what Windows' table can't move: Pause, Fn, and the
/// keyboard's own buttons.
pub fn code(light: u8) -> Option<u16> {
    const LETTERS: [u16; 26] = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    const PAD: [u16; 11] = [0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x52, 0x53];
    Some(match light {
        4..=29 => LETTERS[usize::from(light - 4)],
        30..=39 => 0x02 + u16::from(light - 30),
        40 => 0x1C,
        41 => 0x01,
        42 => 0x0E,
        43 => 0x0F,
        44 => 0x39,
        45 => 0x0C,
        46 => 0x0D,
        47 => 0x1A,
        48 => 0x1B,
        49 => 0x2B,
        51 => 0x27,
        52 => 0x28,
        53 => 0x29,
        54 => 0x33,
        55 => 0x34,
        56 => 0x35,
        57 => 0x3A,
        58..=67 => 0x3B + u16::from(light - 58),
        68 => 0x57,
        69 => 0x58,
        70 => 0xE037,
        71 => 0x46,
        73 => 0xE052,
        74 => 0xE047,
        75 => 0xE049,
        76 => 0xE053,
        77 => 0xE04F,
        78 => 0xE051,
        79 => 0xE04D,
        80 => 0xE04B,
        81 => 0xE050,
        82 => 0xE048,
        83 => 0x45,
        84 => 0xE035,
        85 => 0x37,
        86 => 0x4A,
        87 => 0x4E,
        88 => 0xE01C,
        89..=99 => PAD[usize::from(light - 89)],
        101 => 0xE05D,
        102 => 0xE020,
        105 => 0x1D,
        106 => 0x2A,
        107 => 0x38,
        108 => 0xE05B,
        109 => 0xE01D,
        110 => 0x36,
        111 => 0xE038,
        123 => 0xE024,
        124 => 0xE022,
        125 => 0xE019,
        126 => 0xE010,
        _ => return None,
    })
}

/// The key with this number, on the K70 PRO.
pub fn key_of(code_wanted: u16) -> Option<&'static Key> {
    K70_PRO.iter().find(|key| code(key.light) == Some(code_wanted))
}

/// A key's name said in full, so that keys with the same legend can be
/// told apart in a list: "Left Shift", "Num 7", "Num Enter".
pub fn full_name(key: &Key) -> String {
    match key.light {
        84..=99 => format!("Num {}", key.name),
        105..=108 => format!("Left {}", key.name),
        109..=111 => format!("Right {}", key.name),
        83 => "Num Lock".to_string(),
        _ => key.name.to_string(),
    }
}

/// Windows' numbers for F13 to F24: keys no keyboard here has, which
/// Windows and programs still know. Handy as jobs for keys: nothing
/// else uses them, so a program can be told to listen for one.
pub const MORE_F: [u16; 12] = [0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6D, 0x6E, 0x76];

/// The same for a key's number; a number no key here has is shown as it
/// is (another program may have put it in Windows' table).
pub fn name_of(code: u16) -> String {
    if let Some(place) = MORE_F.iter().position(|more| *more == code) {
        return format!("F{}", place + 13);
    }
    key_of(code).map_or_else(|| format!("key {code:04X}"), full_name)
}

/// Every job a key can be given, in the order they are offered: the
/// letters A to Z, the numbers, F1 to F24, then the rest as they lie
/// on the keyboard, the media keys last.
pub fn choices() -> Vec<(u16, String)> {
    let keys = |lights: &mut dyn Iterator<Item = u8>| -> Vec<u16> { lights.filter_map(code).collect() };
    let letters = keys(&mut (4..=29));
    let numbers = keys(&mut (30..=39));
    let f: Vec<u16> = keys(&mut (58..=69)).into_iter().chain(MORE_F).collect();
    let first: Vec<u16> = letters.into_iter().chain(numbers).chain(f).collect();
    // The media keys come last of all.
    let media = |light: u8| matches!(light, 102 | 123..=126);
    let rest = |wanted: bool| K70_PRO.iter().filter(move |key| media(key.light) == wanted).filter_map(|key| code(key.light)).filter(|code| !first.contains(code)).collect::<Vec<u16>>();
    let rest: Vec<u16> = rest(false).into_iter().chain(rest(true)).collect();
    first.into_iter().chain(rest).map(|code| (code, name_of(code))).collect()
}

/// Windows' table, as it is stored: eight empty bytes, how many entries
/// follow (the closing one counted), each entry the new number then the
/// key's own, and an empty entry to close. Nothing at all for no remaps
/// (the value is then taken away).
pub fn table(remaps: &[Remap]) -> Option<Vec<u8>> {
    if remaps.is_empty() {
        return None;
    }
    let mut bytes = vec![0u8; 8];
    bytes.extend((remaps.len() as u32 + 1).to_le_bytes());
    for remap in remaps {
        bytes.extend(remap.to.to_le_bytes());
        bytes.extend(remap.from.to_le_bytes());
    }
    bytes.extend([0u8; 4]);
    Some(bytes)
}

/// The remaps in a stored table. `None` for bytes that aren't such a
/// table: those are left alone, never written over unread.
pub fn read(bytes: &[u8]) -> Option<Vec<Remap>> {
    if bytes.is_empty() {
        return Some(Vec::new());
    }
    let count = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
    let entries = bytes.get(12..)?;
    if bytes[..8] != [0; 8] || count == 0 || entries.len() != count * 4 || entries[entries.len() - 4..] != [0; 4] {
        return None;
    }
    Some(entries[..entries.len() - 4].as_chunks::<4>().0.iter().map(|entry| Remap { to: u16::from_le_bytes([entry[0], entry[1]]), from: u16::from_le_bytes([entry[2], entry[3]]) }).collect())
}

/// `remaps` with `from` made to act as `to` (`None` to give the key
/// back its own job). A key has one job: the newest word on it stands.
pub fn with(remaps: &[Remap], from: u16, to: Option<u16>) -> Vec<Remap> {
    let mut remaps: Vec<Remap> = remaps.iter().copied().filter(|remap| remap.from != from).collect();
    if let Some(to) = to.filter(|to| *to != from) {
        remaps.push(Remap { from, to });
    }
    remaps.sort_unstable();
    remaps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_lock_as_left_ctrl_is_stored_the_way_windows_documents_it() {
        // Microsoft's own example: Caps Lock (3A) acting as Left Ctrl (1D).
        let stored = table(&[Remap { from: 0x3A, to: 0x1D }]).unwrap();
        assert_eq!(stored, [0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0x1D, 0, 0x3A, 0, 0, 0, 0, 0]);
        assert_eq!(read(&stored), Some(vec![Remap { from: 0x3A, to: 0x1D }]));
        assert_eq!(table(&[]), None, "no remaps: no table");
        assert_eq!(read(&[]), Some(Vec::new()));
    }

    #[test]
    fn a_table_with_later_keys_and_a_key_switched_off_reads_back_the_same() {
        let remaps = [Remap { from: 0xE05B, to: 0 }, Remap { from: 0xE038, to: 0xE01D }];
        assert_eq!(read(&table(&remaps).unwrap()), Some(remaps.to_vec()));
    }

    #[test]
    fn bytes_that_arent_a_table_are_not_read_as_one() {
        let good = table(&[Remap { from: 0x3A, to: 0x1D }]).unwrap();
        assert_eq!(read(&good[..good.len() - 1]), None, "cut short");
        let mut wrong_count = good.clone();
        wrong_count[8] = 3;
        assert_eq!(read(&wrong_count), None);
        let mut unclosed = good.clone();
        *unclosed.last_mut().unwrap() = 1;
        assert_eq!(read(&unclosed), None);
        assert_eq!(read(&[1, 2, 3]), None);
    }

    #[test]
    fn every_key_windows_can_move_has_a_number_of_its_own() {
        let mut codes: Vec<u16> = K70_PRO.iter().filter_map(|key| code(key.light)).collect();
        assert_eq!(codes.len(), 104 + 5 - 2, "all keys but Pause and Fn, and the five media keys");
        codes.sort_unstable();
        let before = codes.len();
        codes.dedup();
        assert_eq!(codes.len(), before, "two keys share a number");
        for (light, wanted) in [(41, 0x01), (4, 0x1E), (29, 0x2C), (39, 0x0B), (67, 0x44), (108, 0xE05B), (97, 0x49), (98, 0x52)] {
            assert_eq!(code(light), Some(wanted), "light {light}");
        }
        for nothing in [72, 122, 128, 113, 114, 144] {
            assert_eq!(code(nothing), None, "light {nothing} isn't Windows' to move");
        }
    }

    #[test]
    fn keys_are_named_so_they_can_be_told_apart() {
        assert_eq!([0x2A, 0x36, 0x47, 0xE01C, 0x1C, 0x3A, 0xE05B, 0x45].map(name_of), ["Left Shift", "Right Shift", "Num 7", "Num Enter", "Enter", "Caps", "Left Win", "Num Lock"]);
        assert_eq!(name_of(0xE06D), "key E06D");
    }

    #[test]
    fn jobs_are_offered_letters_first_then_numbers_then_f1_to_f24_then_the_rest() {
        let names: Vec<String> = choices().into_iter().map(|(_, name)| name).collect();
        assert_eq!(names[..26].concat(), "ABCDEFGHIJKLMNOPQRSTUVWXYZ");
        assert_eq!(names[26..36].concat(), "1234567890");
        let f: Vec<String> = (1..=24).map(|number| format!("F{number}")).collect();
        assert_eq!(names[36..60], f[..]);
        assert_eq!(names[60], "Esc", "then the rest, from the keyboard's top left");
        assert_eq!(names[names.len() - 5..], ["Mute", "Stop", "Previous", "Play", "Next"], "the media keys last");
        // Each job once, and every key Windows can move among them.
        let mut codes: Vec<u16> = choices().into_iter().map(|(code, _)| code).collect();
        assert_eq!(codes.len(), 107 + 12);
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 107 + 12);
        assert_eq!([0x64, 0x6E, 0x76].map(name_of), ["F13", "F23", "F24"]);
    }

    #[test]
    fn a_key_has_one_job_and_can_be_given_its_own_back() {
        let remaps = with(&[], 0x3A, Some(0x1D));
        let remaps = with(&remaps, 0x3A, Some(0x01));
        assert_eq!(remaps, [Remap { from: 0x3A, to: 0x01 }]);
        let remaps = with(&remaps, 0xE05B, Some(0));
        assert_eq!(remaps, [Remap { from: 0x3A, to: 0x01 }, Remap { from: 0xE05B, to: 0 }]);
        assert_eq!(with(&remaps, 0x3A, None), [Remap { from: 0xE05B, to: 0 }]);
        assert_eq!(with(&[], 0x3A, Some(0x3A)), [], "a key acting as itself is no remap");
    }
}
