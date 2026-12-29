//! A motherboard's own lights, for ASRock boards that are lit over USB
//! ("Polychrome USB": the X670E Steel Legend and its kin, USB 26CE:01A2).
//! A plain USB device like a keyboard: nothing in Windows' core is needed.
//!
//! How the board is spoken to is known from the open project OpenRGB
//! (its ASRockPolychromeUSBController, read on 2026-12-25); the code is
//! Breakerbox's own. A message is 64 bytes after a leading 0; the
//! answer comes back the same length.
//!
//! Nothing here is kept by the board after it loses power: the one
//! message that stores (`0x12`) is never sent.

pub const VENDOR: u16 = 0x26CE;
pub const PRODUCT: u16 = 0x01A2;

/// The board's places for lights, by the number it knows each by.
pub const ZONES: [&str; 8] = ["RGB header 1", "RGB header 2", "Addressable header 1", "Addressable header 2", "Chipset", "I/O cover", "Board", "Addressable header 3 or audio"];

/// A count of lights that means "this place isn't on this board".
pub const NOT_THERE: u8 = 0x1E;

const SET_ZONE: u8 = 0x10;
const READ_ZONE: u8 = 0x11;
const READ_HEADER: u8 = 0x14;

/// What a header question asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// Which places the board has: one bit each, in `ZONES`' order.
    Present = 0x01,
    /// How many lights each place has.
    Counts = 0x02,
    /// Which places have red and green the other way round.
    Swapped = 0x03,
}

/// The effect that holds one color still.
pub const STEADY: u8 = 0x01;
/// Every light dark.
pub const OFF: u8 = 0x00;

fn message(command: u8) -> Vec<u8> {
    let mut bytes = vec![0u8; 65];
    bytes[1] = command;
    bytes
}

/// Asks one of the header questions. Changes nothing.
pub fn ask_header(about: About) -> Vec<u8> {
    let mut bytes = message(READ_HEADER);
    bytes[3] = about as u8;
    bytes
}

/// Asks how one place is set. Changes nothing.
pub fn ask_zone(zone: u8) -> Vec<u8> {
    let mut bytes = message(READ_ZONE);
    bytes[3] = zone;
    bytes
}

/// Sets one place (or, with `all`, every place at once) to an effect
/// and a color. `swapped` is the board's own mark for this place: with
/// it the place takes red, green, blue; WITHOUT it, green comes before
/// red. (Seen on the user's board on 2026-12-25: no place marked, and
/// cyan sent red first came out purple.) Not kept through a power cut.
pub fn set_zone(zone: u8, effect: u8, color: [u8; 3], speed: u8, swapped: bool, all: bool) -> Vec<u8> {
    let mut bytes = message(SET_ZONE);
    bytes[3] = zone;
    bytes[4] = effect;
    let [red, green, blue] = color;
    (bytes[5], bytes[6], bytes[7]) = if swapped { (red, green, blue) } else { (green, red, blue) };
    bytes[8] = speed;
    bytes[9] = 0xFF;
    bytes[16] = u8::from(all);
    bytes
}

/// How one place is set, from the board's answer (given without its
/// leading byte): effect, the three color bytes as sent, and speed.
/// `None` when the answer is too short or is about another place.
pub fn zone_from(answer: &[u8], zone: u8) -> Option<(u8, [u8; 3], u8)> {
    let at = answer.get(3..9)?;
    (at[0] == zone).then(|| (at[1], [at[2], at[3], at[4]], at[5]))
}

/// The bytes a header answer carries, from the board's answer (given
/// without its leading byte).
pub fn header_from(answer: &[u8]) -> &[u8] {
    answer.get(4..).unwrap_or(&[])
}

/// The places a board has, from its two answers: each one's number,
/// name and count of lights.
pub fn places(present: u8, counts: &[u8]) -> Vec<(u8, &'static str, u8)> {
    (0..8u8).filter(|zone| present & (1 << zone) != 0).filter_map(|zone| Some((zone, ZONES[usize::from(zone)], *counts.get(usize::from(zone))?))).filter(|(_, _, count)| *count != NOT_THERE).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_are_laid_out_as_the_board_expects_and_change_nothing() {
        let asked = ask_header(About::Counts);
        assert_eq!((asked.len(), asked[0], asked[1], asked[3]), (65, 0, 0x14, 0x02));
        assert!(asked.iter().enumerate().all(|(at, byte)| *byte == 0 || at == 1 || at == 3));
        let asked = ask_zone(5);
        assert_eq!((asked[1], asked[3]), (0x11, 5));
    }

    #[test]
    fn a_color_goes_out_in_the_order_the_place_takes_it() {
        let set = set_zone(4, STEADY, [10, 20, 30], 0, false, false);
        // A place the board hasn't marked takes green first.
        assert_eq!((set[1], set[3], set[4], &set[5..10], set[16]), (0x10, 4, 0x01, &[20, 10, 30, 0, 0xFF][..], 0));
        let swapped = set_zone(4, STEADY, [10, 20, 30], 0, true, true);
        assert_eq!((&swapped[5..8], swapped[16]), (&[10, 20, 30][..], 1));
    }

    #[test]
    fn answers_are_read_and_a_board_says_which_places_it_has() {
        // As the real board sends it (seen 2026-12-25), less the leading byte: three zeros, place, effect, three colors, speed.
        let answer = [0, 0, 0, 5, 0x01, 200, 100, 50, 3, 0];
        assert_eq!(zone_from(&answer, 5), Some((0x01, [200, 100, 50], 3)));
        assert_eq!(zone_from(&answer, 4), None, "about another place");
        assert_eq!(zone_from(&[0x11, 0], 5), None);
        assert_eq!(header_from(&[0, 0, 0, 2, 9, 8, 7]), &[9, 8, 7]);
        // Places 2, 4 and 6 present; place 4 says it isn't there after all.
        assert_eq!(places(0b0101_0100, &[0, 0, 60, 0, NOT_THERE, 0, 12, 0]), [(2, "Addressable header 1", 60), (6, "Board", 12)]);
        // The user's own board, as it answered: no second RGB header and no I/O cover lights.
        let own = places(0xDD, &[1, 1, 0x50, 0x50, 6, 7, 15, 0x50]);
        assert_eq!(own.iter().map(|(zone, _, count)| (*zone, *count)).collect::<Vec<_>>(), [(0, 1), (2, 80), (3, 80), (4, 6), (6, 15), (7, 80)]);
    }
}
