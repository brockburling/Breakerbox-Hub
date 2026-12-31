//! The lights of Gigabyte's motherboards ("RGB Fusion"): the ones on the
//! board, its plain light connectors and its connectors for strips.
//!
//! How the board's chip is spoken to is known from OpenRGB (read
//! 2026-12-30, GPL-2.0-or-later); the code is Breakerbox's own. The
//! message that stores a look in the chip is left out. A strip gets one
//! color along its whole length.

use crate::{Kind, Lit, Wire, grid};

const ITE: u16 = 0x048D;
/// The chips, and the one with three zones more.
const CHIPS: [u16; 4] = [0x8297, 0x8950, 0x5702, NEWEST];
const NEWEST: u16 = 0x5711;
/// The length of its feature report, and that report's number.
const REPORT: usize = 64;
const NUMBER: u8 = 0xCC;

/// Whether this entry of Windows' list is such a chip's part that takes colors.
pub fn known(vid: u16, pid: u16, usage: (u16, u16), feature: usize) -> bool {
    vid == ITE && CHIPS.contains(&pid) && usage == (0xFF89, 0xCC) && feature == REPORT
}

pub struct Board {
    wire: Box<dyn Wire>,
    spots: Vec<(f32, f32)>,
}

/// Where the zones' own messages are, by number.
fn place(zone: usize) -> u8 {
    if zone < 8 { 0x20 + zone as u8 } else { 0x90 + (zone as u8 - 8) }
}

impl Board {
    pub fn new(pid: u16, wire: Box<dyn Wire>) -> Result<Board, String> {
        let zones = if pid == NEWEST { 11 } else { 8 };
        let mut board = Board { wire, spots: grid(1, zones) };
        board.say(&[0x60])?;
        let said = board.wire.get_feature(NUMBER, REPORT)?;
        if said.first() != Some(&NUMBER) || said.len() < REPORT {
            return Err("the board's answer isn't one Breakerbox knows".into());
        }
        // A chip that follows Windows' standard too is told that it isn't used.
        if said[11] & 0x02 != 0 {
            board.say(&[0x48, 0])?;
        }
        // Whatever ran before ends, and strips take their zone's color.
        for zone in 0..zones {
            board.say(&[place(zone)])?;
        }
        board.say(&[0x28, 0xFF, if pid == NEWEST { 0x07 } else { 0 }])?;
        board.say(&[0x31, 0])?;
        board.say(&[0x32, 0])?;
        Ok(board)
    }

    fn say(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut report = [0u8; REPORT];
        report[0] = NUMBER;
        report[1..1 + bytes.len()].copy_from_slice(bytes);
        self.wire.set_feature(&report)
    }
}

impl Lit for Board {
    fn name(&self) -> &str {
        "Gigabyte motherboard"
    }

    fn kind(&self) -> Kind {
        Kind::Other
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        100
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        for (zone, [red, green, blue]) in colors.iter().take(self.spots.len()).enumerate() {
            let which = (1u32 << zone).to_le_bytes();
            // One color, as bright as it says.
            self.say(&[place(zone), which[0], which[1], which[2], which[3], 0, 0, 0, 0, 0, 1, 0xFF, 0, *blue, *green, *red])?;
        }
        let all = ((1u32 << self.spots.len()) - 1).to_le_bytes();
        self.say(&[0x28, all[0], all[1], all[2], all[3]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::bench;

    #[test]
    fn each_zone_gets_its_color_and_then_all_are_shown() {
        for (pid, zones) in [(0x5702, 8), (NEWEST, 11)] {
            let (wire, bench) = bench();
            let mut said = [0u8; REPORT];
            said[0] = NUMBER;
            bench.gives(&said);
            let mut board = Board::new(pid, wire).unwrap();
            let before = bench.features().len();
            board.show(&vec![[1, 2, 3]; zones]).unwrap();
            let sent = &bench.features()[before..];
            assert_eq!((sent.len(), sent[0].len()), (zones + 1, REPORT));
            assert_eq!(sent[2][..18], [0xCC, 0x22, 4, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0xFF, 0, 3, 2, 1, 0]);
            assert_eq!(sent[zones][..4], [0xCC, 0x28, 0xFF, if pid == NEWEST { 7 } else { 0 }]);
            assert!(!bench.features().iter().any(|report| report[1] == 0x5E), "nothing is stored");
        }
        assert!(Board::new(0x5702, bench().0).is_err(), "one that says nothing is left alone");
        assert!(known(ITE, 0x5702, (0xFF89, 0xCC), 64) && !known(ITE, 0x5702, (0xFF89, 0x10), 17));
    }
}
