//! Game controllers: which buttons are held, out of what they send, and
//! the light bar of Sony's.
//!
//! Sony's are known from the Linux kernel's own driver for them
//! (hid-playstation, GPL-2.0-or-later, read 2026-12-27); the code is
//! Breakerbox's own. Controllers are only listened to: what they send
//! goes on to games just as before.

use crate::{Kind, Lit, Wire};

pub const SONY: u16 = 0x054C;

/// The buttons of a Sony controller, in the order of the bits `Heard` uses.
pub const SONY_BUTTONS: [&str; 23] = [
    "Cross", "Circle", "Square", "Triangle", "L1", "R1", "L2", "R2", "Create", "Options", "L3", "R3", "PS", "Touchpad", "Mute", "Up", "Right", "Down", "Left", "Left Fn", "Right Fn", "Left paddle", "Right paddle",
];

/// Which way a Sony controller is spoken to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sony {
    Ps4,
    Ps5,
    /// The DualSense Edge: four more buttons.
    Edge,
}

pub fn sony(vid: u16, pid: u16) -> Option<Sony> {
    match (vid, pid) {
        // DualShock 4, first and second, and Sony's wireless adapter for it.
        (SONY, 0x05C4 | 0x09CC | 0x0BA0) => Some(Sony::Ps4),
        (SONY, 0x0CE6) => Some(Sony::Ps5),
        (SONY, 0x0DF2) => Some(Sony::Edge),
        _ => None,
    }
}

impl Sony {
    pub fn name(self) -> &'static str {
        match self {
            Sony::Ps4 => "DualShock 4",
            Sony::Ps5 => "DualSense",
            Sony::Edge => "DualSense Edge",
        }
    }

    /// The buttons it has: each one's bit, and its name.
    pub fn buttons(self) -> Vec<(u32, &'static str)> {
        let has = |at: usize| match self {
            Sony::Ps4 => at != 14 && at < 19,
            Sony::Ps5 => at < 19,
            Sony::Edge => true,
        };
        SONY_BUTTONS.iter().enumerate().filter(|(at, _)| has(*at)).map(|(at, name)| (at as u32, if self == Sony::Ps4 && at == 8 { "Share" } else { name })).collect()
    }
}

/// What one report says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    /// A bit for each button held, as `SONY_BUTTONS` has them.
    pub held: u32,
    /// Percent, and whether it is charging. Not said in the short reports.
    pub battery: Option<(u8, bool)>,
}

/// Over Bluetooth its reports aren't the 64 bytes they are by cable.
pub fn over_the_air(input_size: usize) -> bool {
    input_size != 64
}

/// Reads one report of a Sony controller; `None` for a report of another sort.
pub fn hear(sony: Sony, air: bool, report: &[u8]) -> Option<Heard> {
    let number = *report.first()?;
    // Where the common part starts; the short reports over the air are laid out as the PS4's.
    let (from, short) = match (sony, air, number) {
        (_, false, 0x01) => (1, false),
        (_, true, 0x01) => (1, true),
        (Sony::Ps4, true, 0x11) => (3, false),
        (Sony::Ps5 | Sony::Edge, true, 0x31) => (2, false),
        _ => return None,
    };
    let newer = sony != Sony::Ps4 && !short;
    let at = from + if newer { 7 } else { 4 };
    let [first, second, third] = report.get(at..at + 3)?.try_into().ok()?;
    let mut held = 0u32;
    let mut put = |bit: u32, on: bool| held |= u32::from(on) << bit;
    for (bit, mask) in [(2, 0x10), (0, 0x20), (1, 0x40), (3, 0x80)] {
        put(bit, first & mask != 0);
    }
    for bit in 0..8 {
        put(4 + bit, second & (1 << bit) != 0);
    }
    put(12, third & 1 != 0);
    put(13, third & 2 != 0);
    if newer {
        put(14, third & 4 != 0);
        if sony == Sony::Edge {
            for bit in 0..4 {
                put(19 + bit, third & (0x10 << bit) != 0);
            }
        }
    }
    // The cross of arrows is a direction, clockwise from up; 8 is none.
    let way = first & 0x0F;
    put(15, matches!(way, 7 | 0 | 1));
    put(16, matches!(way, 1..=3));
    put(17, matches!(way, 3..=5));
    put(18, matches!(way, 5..=7));
    let battery = if short {
        None
    } else if newer {
        report.get(from + 52).map(|status| ((status & 0x0F).min(10) * 10, status >> 4 == 1 || status >> 4 == 2))
    } else {
        report.get(from + 29).map(|status| ((status & 0x0F).min(10) * 10, status & 0x10 != 0))
    };
    Some(Heard { held, battery })
}

/// The check that messages over the air end with, over `0xA2` and the message.
fn crc(message: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in std::iter::once(&0xA2u8).chain(message) {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// The message that sets the light bar.
fn light(sony: Sony, air: bool, turn: u8, [red, green, blue]: [u8; 3]) -> Vec<u8> {
    let (mut bytes, from) = match (sony, air) {
        (Sony::Ps4, false) => (vec![0u8; 32], 1),
        (Sony::Ps4, true) => (vec![0u8; 78], 3),
        (_, false) => (vec![0u8; 63], 1),
        (_, true) => (vec![0u8; 78], 3),
    };
    if sony == Sony::Ps4 {
        (bytes[0], bytes[from]) = (if air { 0x11 } else { 0x05 }, 0x02);
        bytes[from + 5..from + 8].copy_from_slice(&[red, green, blue]);
        if air {
            // A check at the end, and a report every four thousandths of a second.
            bytes[1] = 0xC4;
        }
    } else {
        bytes[0] = if air { 0x31 } else { 0x02 };
        if air {
            (bytes[1], bytes[2]) = (turn << 4, 0x10);
        }
        // Only the light bar is set; the first time also ends the blue it starts with.
        (bytes[from + 1], bytes[from + 38], bytes[from + 41]) = (0x04, 0x02, 0x02);
        bytes[from + 44..from + 47].copy_from_slice(&[red, green, blue]);
    }
    if air {
        let check = crc(&bytes[..74]);
        bytes[74..].copy_from_slice(&check.to_le_bytes());
    }
    bytes
}

/// A Sony controller's light bar.
pub struct Bar {
    wire: Box<dyn Wire>,
    sony: Sony,
    air: bool,
    turn: u8,
}

impl Bar {
    pub fn new(vid: u16, pid: u16, input_size: usize, wire: Box<dyn Wire>) -> Result<Bar, String> {
        let sony = sony(vid, pid).ok_or("not a device Breakerbox knows")?;
        Ok(Bar { wire, sony, air: over_the_air(input_size), turn: 0 })
    }
}

impl Lit for Bar {
    fn name(&self) -> &str {
        self.sony.name()
    }

    fn kind(&self) -> Kind {
        Kind::Controller
    }

    fn spots(&self) -> &[(f32, f32)] {
        &[(0.5, 0.5)]
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        self.turn = (self.turn + 1) & 0x0F;
        self.wire.write(&light(self.sony, self.air, self.turn, colors.first().copied().unwrap_or_default()))
    }
}

/// The buttons of an Xbox controller, and of anything that says it is
/// one, by the bits Windows gives them. The triggers are the last two.
pub const XBOX_BUTTONS: [(u32, &str); 16] = [
    (12, "A"), (13, "B"), (14, "X"), (15, "Y"), (8, "LB"), (9, "RB"), (16, "LT"), (17, "RT"), (5, "View"), (4, "Menu"), (6, "Left stick"), (7, "Right stick"), (0, "Up"), (3, "Right"), (1, "Down"), (2, "Left"),
];

/// Windows' bits, with the two triggers beside them once they are pulled a third of the way.
pub fn xbox_held(buttons: u16, left: u8, right: u8) -> u32 {
    u32::from(buttons) | u32::from(left > 85) << 16 | u32::from(right > 85) << 17
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::bench;

    #[test]
    fn a_dualsense_is_heard_by_cable_and_over_the_air() {
        let mut report = vec![0u8; 64];
        // Cross, up and right; L1; mute; 80 percent and charging.
        (report[0], report[8], report[9], report[10], report[53]) = (0x01, 0x20 | 1, 0x01, 0x04, 0x18);
        let heard = hear(Sony::Ps5, false, &report).unwrap();
        assert_eq!((heard.held, heard.battery), (1 | 1 << 4 | 1 << 14 | 1 << 15 | 1 << 16, Some((80, true))));
        let mut air = vec![0u8; 78];
        air[0] = 0x31;
        air[2..65].copy_from_slice(&report[1..64]);
        assert_eq!(hear(Sony::Ps5, true, &air), Some(heard));
        // The short report before it is told to say more; nothing held.
        let mut short = vec![0u8; 78];
        (short[0], short[5]) = (0x01, 0x08);
        assert_eq!(hear(Sony::Ps5, true, &short), Some(Heard { held: 0, battery: None }));
        assert_eq!(hear(Sony::Ps5, false, &[0x05, 0, 0]), None);
        // The Edge's paddles, which the plain one doesn't have.
        report[10] = 0x80;
        assert_eq!((hear(Sony::Edge, false, &report).unwrap().held >> 19, hear(Sony::Ps5, false, &report).unwrap().held >> 19), (8, 0));
    }

    #[test]
    fn a_dualshock_4_is_heard_too() {
        let mut report = vec![0u8; 64];
        // Triangle, left; R2 and options; touchpad; half full.
        (report[0], report[5], report[6], report[7], report[30]) = (0x01, 0x80 | 6, 0x28, 0x02, 0x05);
        assert_eq!(hear(Sony::Ps4, false, &report), Some(Heard { held: 1 << 3 | 1 << 18 | 1 << 7 | 1 << 9 | 1 << 13, battery: Some((50, false)) }));
        assert_eq!((Sony::Ps4.buttons().len(), Sony::Ps5.buttons().len(), Sony::Edge.buttons().len()), (18, 19, 23));
        assert!(Sony::Ps4.buttons().contains(&(8, "Share")));
    }

    #[test]
    fn the_light_bar_gets_its_color_with_a_check_over_the_air() {
        let (wire, seen) = bench();
        Bar::new(SONY, 0x0CE6, 64, wire).unwrap().show(&[[1, 2, 3]]).unwrap();
        let sent = &seen.written()[0];
        assert_eq!((sent.len(), sent[0], sent[2], &sent[45..48]), (63, 0x02, 0x04, &[1, 2, 3][..]));
        let (wire, seen) = bench();
        Bar::new(SONY, 0x09CC, 547, wire).unwrap().show(&[[4, 5, 6]]).unwrap();
        let sent = &seen.written()[0];
        assert_eq!((sent.len(), sent[0], sent[3], &sent[8..11]), (78, 0x11, 0x02, &[4, 5, 6][..]));
        assert_eq!(u32::from_le_bytes(sent[74..].try_into().unwrap()), crc(&sent[..74]));
        // The check itself, against values worked out elsewhere (zlib).
        assert_eq!((crc(&[]), crc(&[0x31, 0x10])), (0xEADA2D49, 0xFE5747CA));
    }

    #[test]
    fn an_xbox_trigger_counts_once_it_is_pulled() {
        assert_eq!((xbox_held(0x1000, 0, 200), xbox_held(0, 60, 0)), (1 << 12 | 1 << 17, 0));
        assert!(XBOX_BUTTONS.iter().all(|(bit, _)| *bit < 18));
    }
}
