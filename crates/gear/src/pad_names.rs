//! What the buttons of plain game controllers are called. Windows only
//! numbers them. The list is made from SDL's controller database (zlib
//! license, taken 2026-12-30), shortened: a line has the maker's and the
//! product's number, each button's number with a letter for its name, and
//! the controller's name.

const LIST: &str = include_str!("pad_names.txt");

/// The letters' meanings, from `A` on, then from `a` on.
const NAMES: [&str; 27] = [
    "Left bumper",
    "Right bumper",
    "Left trigger",
    "Right trigger",
    "Back",
    "Start",
    "Home",
    "Left stick, press",
    "Right stick, press",
    "Up",
    "Down",
    "Left",
    "Right",
    "Extra button",
    "Back paddle 1",
    "Back paddle 2",
    "Back paddle 3",
    "Back paddle 4",
    "Touchpad",
    "A",
    "B",
    "X",
    "Y",
    "Cross",
    "Circle",
    "Square",
    "Triangle",
];

/// A controller's name and its buttons by Windows' number, if it is in the list.
pub fn known(vid: u16, pid: u16) -> Option<(&'static str, Vec<(u32, &'static str)>)> {
    let ids = format!("{vid:04X}{pid:04X}");
    let (codes, name) = LIST.lines().find_map(|line| line.strip_prefix(ids.as_str()))?.split_once(' ')?;
    let mut buttons = Vec::new();
    let mut number = 0;
    for letter in codes.chars() {
        if let Some(digit) = letter.to_digit(10) {
            number = number * 10 + digit;
            continue;
        }
        let place = if letter.is_ascii_uppercase() { letter as usize - 'A' as usize } else { letter as usize - 'a' as usize + 26 };
        buttons.push((number, *NAMES.get(place)?));
        number = 0;
    }
    Some((name, buttons))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_controller_in_the_list_has_a_name_and_named_buttons() {
        let mut before = "";
        for line in LIST.lines() {
            let ids = &line[..8];
            assert!(ids > before, "{line}");
            before = ids;
            let (name, buttons) = known(u16::from_str_radix(&ids[..4], 16).unwrap(), u16::from_str_radix(&ids[4..], 16).unwrap()).unwrap_or_else(|| panic!("{line}"));
            assert!(!name.trim().is_empty() && buttons.len() >= 4 && buttons.iter().all(|(number, _)| (1..=128).contains(number)), "{line}");
        }
        let (name, buttons) = known(0x046D, 0xC216).unwrap();
        assert_eq!((name, buttons[0], buttons[1]), ("Logitech Dual Action", (1, "X"), (2, "A")));
        assert!(known(0x0000, 0x0001).is_none());
    }
}
