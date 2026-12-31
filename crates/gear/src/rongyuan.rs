//! Keyboards built on RongYuan's boards: Akko, MonsGeek, Epomaker,
//! YUNZII, Attack Shark and a great many other brands, which all use the
//! same messages. How they are spoken to is known from OpenRGB,
//! monsgeek-akko-linux and Keylume (read 2026-12-30); the code is
//! Breakerbox's own.
//!
//! They take one color for the whole keyboard, and keep it in their own
//! memory: there is no way to show one that isn't kept. So they get the
//! steady color, only when it is another than they already show, and with
//! a long rest after each, without which they stop listening.

use crate::{Kind, Lit, Wire};
use std::time::{Duration, Instant};

/// How long a message is, with its leading 0.
pub const REPORT: usize = 65;
/// The boards' own maker's number, and the one some borrow from Apple.
const RONGYUAN: u16 = 0x3151;
const APPLE: u16 = 0x05AC;

/// What of RongYuan's own isn't a keyboard on a cable: mice, receivers
/// (which pass messages on in another way), and boxes with a screen.
const NOT_KEYBOARDS: [u16; 18] = [
    0x4011, 0x4026, 0x402A, 0x402E, 0x5007, 0x5020, 0x5027, 0x5032, 0x5035, 0x5038, 0x503A, 0x503D, 0x503E, 0x5040, 0x5043, 0x5048, 0x504A, 0x504B,
];

/// The keyboards that go by another maker's number.
const OTHERS: [(u16, &[u16]); 14] = [
    (0x0461, &[0x4001, 0x4002, 0x4003]),
    (0x046A, &[0x012D, 0x012E, 0x0141]),
    (0x0DB0, &[0x32C0, 0xEBBE]),
    (0x145F, &[0x0379, 0x038D, 0x038E]),
    (0x2EA8, &[0x2124]),
    (0x3299, &[0x273F]),
    (0x331A, &[0x3010]),
    (0x347A, &[0xA236]),
    (0x374A, &[0xA213, 0xA216, 0xA219, 0xA225, 0xA228, 0xA232, 0xA233, 0xA236, 0xA242, 0xA250, 0xA260, 0xA262, 0xA264, 0xA267, 0xA270]),
    (0x379A, &[0x1803, 0x1805, 0x1806]),
    (0x38A9, &[0x0000, 0x0006, 0x0015, 0x0017]),
    (0x38EE, &[0x0001, 0x0003, 0x0005, 0x0009, 0x000A, 0x0016, 0x0040, 0x0046]),
    (0x39AB, &[0x9016]),
    (0x4353, &[0x8008]),
];

/// The way into a device, as Windows lists it.
#[derive(Clone, Copy, Debug)]
pub struct Way<'a> {
    pub vid: u16,
    pub pid: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub feature: usize,
    pub maker: &'a str,
}

/// Whether this is one, and whether the way in is the keyboard's own part
/// (older ones have no other) and not one apart for messages.
pub fn known(way: Way) -> Option<bool> {
    if way.feature != REPORT {
        return None;
    }
    let keyboard = match way.vid {
        RONGYUAN => !NOT_KEYBOARDS.contains(&way.pid),
        // Apple's number is borrowed by others too: only one that says
        // who made it is spoken to.
        APPLE => way.pid == 0x024F && way.maker.to_lowercase().contains("royuan"),
        _ => OTHERS.iter().any(|(vid, pids)| *vid == way.vid && pids.contains(&way.pid)),
    };
    let own_part = match (way.usage_page, way.usage) {
        (0xFFFF | 0xFF00, 2) => false,
        (1, 6) => true,
        _ => return None,
    };
    keyboard.then_some(own_part)
}

const SET: u8 = 0x07;
const GET: u8 = 0x87;
/// The effect that holds one color.
const STEADY: u8 = 1;
const BRIGHTEST: u8 = 4;
/// "This one color". The keyboards sold as Akko and MonsGeek have it the
/// other way around from every other brand: there, 7 is a rainbow. So it is
/// in the maker's own app (read 2026-12-30), and on a real Akko.
const ONE_COLOR: u8 = 7;
const ONE_COLOR_AKKO: u8 = 8;
/// The rest after a color, while the keyboard puts it in its memory.
const REST: Duration = Duration::from_millis(1600);
/// The rest between asking it something and the first color.
const FIRST: Duration = Duration::from_millis(500);

pub struct Board {
    wire: Box<dyn Wire>,
    name: String,
    one_color: u8,
    /// Its look as it was: effect, speed, brightness, choice, and color.
    was: [u8; 7],
    now: [u8; 7],
    ready: Instant,
}

/// A message, with the sum the keyboard checks at the place it expects.
fn message(bytes: &[u8], sum_at: usize) -> [u8; REPORT] {
    let mut report = [0u8; REPORT];
    report[1..1 + bytes.len()].copy_from_slice(bytes);
    let sum = report[1..=sum_at].iter().fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    report[1 + sum_at] = 0xFF - sum;
    report
}

fn look_of(wire: &mut dyn Wire) -> Result<[u8; 7], String> {
    wire.set_feature(&message(&[GET], 7))?;
    for _ in 0..5 {
        if !cfg!(test) {
            std::thread::sleep(Duration::from_millis(80));
        }
        // What comes first can still be the answer to something else.
        if let Ok(said) = wire.get_feature(0, REPORT)
            && said.len() > 8
            && said[1] == GET
        {
            return Ok([said[2], said[3], said[4], said[5], said[6], said[7], said[8]]);
        }
    }
    Err("the keyboard didn't answer".into())
}

impl Board {
    /// Asks how it is lit. Nothing is changed.
    pub fn new(name: String, maker: &str, mut wire: Box<dyn Wire>) -> Result<Board, String> {
        let was = look_of(wire.as_mut())?;
        // The effects and the brightness it can have: anything else isn't one of these.
        if was[0] > 0x20 || was[2] > BRIGHTEST {
            return Err("the keyboard's answer isn't one Breakerbox knows".into());
        }
        let brand = format!("{name} {maker}").to_lowercase();
        let swapped = brand.contains("akko") || brand.contains("monsgeek");
        Ok(Board { wire, name, one_color: if swapped { ONE_COLOR_AKKO } else { ONE_COLOR }, was, now: was, ready: Instant::now() + FIRST })
    }

    fn put(&mut self, look: [u8; 7]) -> Result<(), String> {
        if look == self.now {
            return Ok(());
        }
        if !cfg!(test) {
            std::thread::sleep(self.ready.saturating_duration_since(Instant::now()));
        }
        let mut bytes = [SET; 8];
        bytes[1..].copy_from_slice(&look);
        let sent = self.wire.set_feature(&message(&bytes, 8));
        self.ready = Instant::now() + REST;
        sent?;
        self.now = look;
        Ok(())
    }
}

impl Lit for Board {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        Kind::Keyboard
    }

    fn spots(&self) -> &[(f32, f32)] {
        &[(0.5, 0.5)]
    }

    fn pace(&self) -> u64 {
        REST.as_millis() as u64
    }

    fn moves(&self) -> bool {
        false
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let [red, green, blue] = colors.first().copied().unwrap_or_default();
        // Dark is the brightness at nothing: some have no "off".
        let bright = if [red, green, blue] == [0; 3] { 0 } else { BRIGHTEST };
        self.put([STEADY, self.was[1], bright, self.one_color, red, green, blue])
    }

    fn let_go(&mut self) {
        let _ = self.put(self.was);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::rongyuan_keyboard;

    #[test]
    fn messages_carry_the_sum_the_keyboards_check() {
        // Both as written down by the projects that watched real ones.
        assert_eq!(message(&[0xF7], 7)[..9], [0, 0xF7, 0, 0, 0, 0, 0, 0, 8]);
        assert_eq!(message(&[7, 1, 4, 4, 7, 255, 0, 0], 8)[8..10], [0, 0xFF - (7 + 1 + 4 + 4 + 7 + 255u16) as u8]);
    }

    #[test]
    fn a_keyboard_is_lit_only_when_the_color_changes_and_gets_its_own_look_back() {
        let (wire, bench) = rongyuan_keyboard();
        let mut board = Board::new("Gaming Keyboard".into(), "ROYUAN", wire).unwrap();
        assert_eq!(bench.features().len(), 1, "only asked");
        assert!(!board.moves());
        board.show(&[[200, 0, 10]]).unwrap();
        board.show(&[[200, 0, 10]]).unwrap();
        assert_eq!(bench.features().len(), 2, "the same color was sent twice");
        assert_eq!(bench.features()[1][1..9], [7, 1, 3, 4, 7, 200, 0, 10]);
        board.show(&[[0; 3]]).unwrap();
        assert_eq!(bench.features()[2][1..9], [7, 1, 3, 0, 7, 0, 0, 0]);
        board.let_go();
        assert_eq!(bench.features()[3][1..9], [7, 4, 3, 2, 8, 9, 8, 7]);
        // The brands with the choices the other way around.
        for (name, maker) in [("AKKO Multi-modes Keyboard-B", "ROYUAN"), ("Keyboard", "MonsGeek")] {
            let (wire, bench) = rongyuan_keyboard();
            Board::new(name.into(), maker, wire).unwrap().show(&[[1, 2, 3]]).unwrap();
            assert_eq!(bench.features()[1][5], 8);
        }
        assert!(Board::new("Silent".into(), "", crate::pretend::bench().0).is_err());
    }

    #[test]
    fn only_keyboards_that_are_sure_to_be_these_are_spoken_to() {
        let way = Way { vid: RONGYUAN, pid: 0x5002, usage_page: 0xFFFF, usage: 2, feature: REPORT, maker: "" };
        assert_eq!(known(way), Some(false));
        assert_eq!(known(Way { usage_page: 1, usage: 6, pid: 0x4003, ..way }), Some(true));
        assert_eq!(known(Way { vid: 0x38EE, pid: 3, ..way }), Some(false));
        for not in [
            Way { feature: 0, ..way },
            Way { usage: 1, ..way },
            Way { pid: 0x4026, ..way },
            Way { vid: 0x38EE, pid: 0x7777, ..way },
            // Apple's own keyboard, and a Keychron that borrows its number.
            Way { vid: APPLE, pid: 0x024F, usage_page: 1, usage: 6, maker: "Keychron", ..way },
        ] {
            assert_eq!(known(not), None, "{not:?}");
        }
        assert_eq!(known(Way { vid: APPLE, pid: 0x024F, usage_page: 1, usage: 6, maker: "ROYUAN", ..way }), Some(true));
    }
}
