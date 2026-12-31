//! Hubs that light case fans and strips: Corsair's older ones (Lighting
//! Node, Commander Pro) and Lian Li's Uni Hub. Only their lights: the
//! fans' speeds stay as they are.
//!
//! How they are spoken to is known from OpenRGB (read 2026-12-30,
//! GPL-2.0-or-later); the code is Breakerbox's own.

use crate::{Kind, Lit, Wire};

const CORSAIR: u16 = 0x1B1C;
const ENE: u16 = 0x0CF2;

/// Corsair's: what each is called.
const NODES: [(u16, &str); 5] = [(0x0C0B, "Corsair Lighting Node Pro"), (0x0C1A, "Corsair Lighting Node Core"), (0x0C10, "Corsair Commander Pro"), (0x0C23, "Corsair LT100"), (0x1D04, "Corsair Spec Omega case")];
/// Lian Li's: what each is called, and how many rings of lights it has places for.
const UNI: [(u16, &str, u8); 4] = [(0xA103, "Lian Li Uni Hub SL V2", 4), (0xA104, "Lian Li Uni Hub AL V2", 4), (0xA105, "Lian Li Uni Hub SL V2", 4), (0xA102, "Lian Li Uni Hub SL-Infinity", 8)];

/// Whether this entry of Windows' list is one of them, at the part that takes colors.
pub fn known(vid: u16, pid: u16, usage: (u16, u16), output: usize) -> bool {
    match vid {
        CORSAIR => NODES.iter().any(|(has, _)| *has == pid) && output == NODE_REPORT,
        ENE => UNI.iter().any(|(has, ..)| *has == pid) && usage == (0xFF72, 0xA1),
        _ => false,
    }
}

pub fn open(vid: u16, pid: u16, wire: Box<dyn Wire>) -> Result<Box<dyn Lit>, String> {
    if vid == CORSAIR {
        let (_, name) = NODES.iter().find(|(has, _)| *has == pid).ok_or("not a hub Breakerbox knows")?;
        return Ok(Box::new(Node::new(name, wire)?));
    }
    let (pid, name, rings) = UNI.iter().find(|(has, ..)| *has == pid).ok_or("not a hub Breakerbox knows")?;
    Ok(Box::new(Uni { name, rings: *rings, infinity: *pid == 0xA102, wire, spots: across(FANS * RING, FANS * RING) }))
}

/// So many lights in a row, the row starting over every `round` of them.
fn across(count: usize, round: usize) -> Vec<(f32, f32)> {
    (0..count).map(|at| ((at % round) as f32 / (round - 1) as f32, 0.5)).collect()
}

const NODE_REPORT: usize = 65;
/// It doesn't tell how many lights are on it. As many as one byte can count to in fifties; what isn't there is ignored.
const ON_EACH: usize = 150;
const CHANNELS: usize = 2;

/// Corsair's. Left alone for some seconds it goes back to its own effect.
struct Node {
    name: &'static str,
    wire: Box<dyn Wire>,
    spots: Vec<(f32, f32)>,
}

impl Node {
    fn new(name: &'static str, wire: Box<dyn Wire>) -> Result<Node, String> {
        // Three fans' worth of lights to one length of an effect.
        let mut node = Node { name, wire, spots: across(ON_EACH * CHANNELS, 48) };
        // Its version: only a question, to see that it answers.
        crate::commander::ask(&mut *node.wire, &report(&[0x02]))?.ok_or("the hub didn't answer")?;
        Ok(node)
    }

    fn say(&mut self, bytes: &[u8]) -> Result<(), String> {
        // Each message is answered. What it says isn't needed. (One at a time: a Commander Pro's fans are asked the same way.)
        crate::commander::ask(&mut *self.wire, &report(bytes)).map(|_| ())
    }
}

fn report(bytes: &[u8]) -> [u8; NODE_REPORT] {
    let mut report = [0u8; NODE_REPORT];
    report[1..=bytes.len()].copy_from_slice(bytes);
    report
}

impl Lit for Node {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> Kind {
        Kind::Hub
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        120
    }

    fn again(&self) -> Option<u64> {
        Some(5000)
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        for (channel, lights) in colors.chunks(ON_EACH).take(CHANNELS).enumerate() {
            // The PC has it (2), said each time; then all the reds, greens and blues of fifty lights at a time.
            self.say(&[0x38, channel as u8, 2])?;
            for (piece, lights) in lights.chunks(50).enumerate() {
                for part in 0..3 {
                    let mut bytes = vec![0x32, channel as u8, (piece * 50) as u8, lights.len() as u8, part as u8];
                    bytes.extend(lights.iter().map(|color| color[part]));
                    self.say(&bytes)?;
                }
            }
        }
        self.say(&[0x33, 0xFF])
    }

    fn let_go(&mut self) {
        for channel in 0..CHANNELS as u8 {
            let _ = self.say(&[0x38, channel, 1]);
        }
        let _ = self.say(&[0x33, 0xFF]);
    }
}

const FANS: usize = 6;
const RING: usize = 16;
const UNI_REPORT: usize = 353;

/// Lian Li's. Whether a look is written into its memory isn't known, so it
/// gets the steady color, and only when that changes.
struct Uni {
    name: &'static str,
    rings: u8,
    infinity: bool,
    wire: Box<dyn Wire>,
    spots: Vec<(f32, f32)>,
}

impl Uni {
    fn say(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut report = vec![0u8; UNI_REPORT];
        report[0] = 0xE0;
        report[1..=bytes.len()].copy_from_slice(bytes);
        self.wire.write(&report)?;
        #[cfg(not(test))]
        std::thread::sleep(std::time::Duration::from_millis(5));
        Ok(())
    }
}

/// The most its fans' power allows, all three parts together.
fn within([red, green, blue]: [u8; 3]) -> [u8; 3] {
    const MOST: u32 = 460;
    let all = u32::from(red) + u32::from(green) + u32::from(blue);
    if all <= MOST { [red, green, blue] } else { [red, green, blue].map(|part| (u32::from(part) * MOST / all) as u8) }
}

impl Lit for Uni {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> Kind {
        Kind::Hub
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        500
    }

    fn moves(&self) -> bool {
        false
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        for ring in 0..self.rings {
            // How many fans are on it: as many as fit.
            if self.infinity {
                self.say(&[0x10, 0x60, 1 + ring / 2, 4])?;
            } else {
                self.say(&[0x10, 0x60, (ring << 4) + FANS as u8])?;
            }
            // Red, blue, green: its own order.
            let lights = colors.iter().take(FANS * RING).flat_map(|color| {
                let [red, green, blue] = within(*color);
                [red, blue, green]
            });
            let bytes: Vec<u8> = std::iter::once(0x30 + ring).chain(lights).collect();
            self.say(&bytes)?;
            // Each light as it was told, at full brightness.
            self.say(&[0x10 + ring, 0x01, 0x02, 0, 0])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{answering, bench};

    #[test]
    fn corsairs_hub_gets_each_channels_colors_part_by_part_and_is_given_back() {
        assert!(known(CORSAIR, 0x0C10, (0xFF00, 1), 65) && !known(CORSAIR, 0x0C3F, (0xFF00, 1), 65), "the iCUE LINK hub has a keeper of its own");
        assert!(open(CORSAIR, 0x0C10, bench().0).is_err(), "one that says nothing is left alone");
        let (wire, bench) = answering(&[&[0, 1, 0]]);
        let mut node = open(CORSAIR, 0x0C10, wire).unwrap();
        let count = node.spots().len();
        node.show(&vec![[1, 2, 3]; count]).unwrap();
        let sent = bench.written();
        assert_eq!(sent.len(), 1 + 2 * (1 + 9) + 1);
        assert_eq!(sent[1][..4], [0, 0x38, 0, 2]);
        assert_eq!(sent[3][..8], [0, 0x32, 0, 0, 50, 1, 2, 2]);
        assert_eq!(sent[20][..7], [0, 0x32, 1, 100, 50, 2, 3]);
        assert_eq!(sent[21][..3], [0, 0x33, 0xFF]);
        node.let_go();
        assert_eq!(bench.written()[22][..4], [0, 0x38, 0, 1]);
    }

    #[test]
    fn lian_lis_hub_gets_its_rings_within_the_power_there_is() {
        let (wire, bench) = bench();
        let mut uni = open(ENE, 0xA103, wire).unwrap();
        assert!(!uni.moves());
        uni.show(&[[255, 200, 100]; 96]).unwrap();
        let sent = bench.written();
        assert_eq!((sent.len(), sent[0].len()), (12, UNI_REPORT));
        assert_eq!(sent[3][..4], [0xE0, 0x10, 0x60, 0x16]);
        // 555 in all is brought down to 460, in the order red, blue, green.
        assert_eq!(sent[4][..5], [0xE0, 0x31, 211, 82, 165]);
        assert_eq!(sent[5][..6], [0xE0, 0x11, 1, 2, 0, 0]);
        let (wire, bench) = crate::pretend::bench();
        open(ENE, 0xA102, wire).unwrap().show(&[[1, 1, 1]; 96]).unwrap();
        assert_eq!((bench.written().len(), &bench.written()[21][..5]), (24, &[0xE0, 0x10, 0x60, 4, 4][..]));
        assert_eq!(within([10, 20, 30]), [10, 20, 30]);
    }
}
