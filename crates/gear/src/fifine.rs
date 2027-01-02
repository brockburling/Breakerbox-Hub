//! fifine's AM8 Pro microphone: the ring of twelve lights around it.
//! Only its lights. Nothing here sets its volume, its mute or its sound.
//!
//! How the ring is spoken to is known from FIFINE Lite (Holorigg/fifine-lite,
//! GPL-3.0, read 2027-01-01), tried on a real AM8 Pro by its author, and
//! from FIFINE Sleep Lights (literaly980); the code is Breakerbox's own.

use crate::{Kind, Lit, Wire};

const VENDOR: u16 = 0x3142;
const AM8_PRO: u16 = 0x01A8;
/// Every message, with the number in front.
const REPORT: usize = 257;
const LIGHTS: usize = 12;
/// The pattern that keeps showing the colors it was last sent. 1 to 15 are its own.
const SENT: u8 = 16;

pub fn known(vid: u16, pid: u16, usage: (u16, u16), output: usize) -> bool {
    (vid, pid) == (VENDOR, AM8_PRO) && usage == (0xFF00, 0x55AA) && output == REPORT
}

/// A message: its length, then what it says, then an end mark.
fn message(says: &[u8]) -> Vec<u8> {
    let mut whole = vec![0, 0xA5, 0x5A, 0xFE, says.len() as u8];
    whole.extend_from_slice(says);
    whole.push(0x16);
    whole.resize(REPORT, 0);
    whole
}

pub struct Ring {
    wire: Box<dyn Wire>,
    spots: Vec<(f32, f32)>,
    /// The pattern it had before, to be given back.
    own: u8,
    started: bool,
}

impl Ring {
    pub fn new(mut wire: Box<dyn Wire>) -> Ring {
        // Asked what it shows now. One that doesn't say gets its first pattern back later.
        let mut own = 1;
        if wire.write(&message(&[])).is_ok() {
            for _ in 0..3 {
                std::thread::sleep(std::time::Duration::from_millis(20));
                if let Ok(said) = wire.get_input(0, REPORT)
                    && said.len() > 6
                    && said[1..4] == [0xA5, 0x5A, 0xFE]
                    && said[4] > 1
                {
                    own = if (1..SENT).contains(&said[5]) { said[5] } else { 1 };
                    break;
                }
            }
        }
        let spots = (0..LIGHTS)
            .map(|at| {
                let turn = at as f32 / LIGHTS as f32 * std::f32::consts::TAU;
                (0.5 + 0.5 * turn.sin(), 0.5 - 0.5 * turn.cos())
            })
            .collect();
        Ring { wire, spots, own, started: false }
    }
}

impl Lit for Ring {
    fn name(&self) -> &str {
        "fifine AM8 Pro"
    }

    fn kind(&self) -> Kind {
        Kind::Microphone
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let mut says = vec![0x0B, LIGHTS as u8];
        says.extend((0..LIGHTS).flat_map(|at| colors.get(at).copied().unwrap_or_default()));
        self.wire.write(&message(&says))?;
        if !self.started {
            // Kept from here on: without this the ring goes back to its own pattern half a second after the last colors.
            self.wire.write(&message(&[0x00, SENT]))?;
            self.started = true;
        }
        Ok(())
    }

    fn let_go(&mut self) {
        if std::mem::take(&mut self.started) {
            let _ = self.wire.write(&message(&[0x00, self.own]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_gets_its_colors_is_told_to_keep_them_and_gets_its_own_pattern_back() {
        let (wire, bench) = crate::pretend::bench();
        let mut ring = Ring::new(wire);
        let before = bench.written().len();
        ring.show(&[[1, 2, 3]; LIGHTS]).unwrap();
        ring.show(&[[4, 5, 6]; LIGHTS]).unwrap();
        ring.let_go();
        ring.let_go();
        let sent = bench.written()[before..].to_vec();
        assert_eq!(sent.len(), 4, "colors, keep them, colors, its own pattern");
        assert!(sent.iter().all(|report| report.len() == REPORT));
        assert_eq!((&sent[0][..10], sent[0][43]), (&[0, 0xA5, 0x5A, 0xFE, 0x26, 0x0B, 12, 1, 2, 3][..], 0x16));
        assert_eq!(&sent[1][..8], &[0, 0xA5, 0x5A, 0xFE, 2, 0, 16, 0x16]);
        assert_eq!(&sent[3][..8], &[0, 0xA5, 0x5A, 0xFE, 2, 0, 1, 0x16]);
        // Only colors (0B) and patterns (00) are ever sent: never the mute (01) or a volume.
        assert!(sent.iter().all(|report| matches!(report[5], 0x00 | 0x0B)));
        assert!(known(0x3142, 0x01A8, (0xFF00, 0x55AA), 257) && !known(0x3142, 0xA010, (0xFF00, 0x55AA), 257) && !known(0x3142, 0x01A8, (0x000C, 1), 2));
    }
}
