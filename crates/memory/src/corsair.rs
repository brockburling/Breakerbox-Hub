//! Corsair memory with lights (the user's VENGEANCE RGB DDR5).
//!
//! A stick's light controller is found by two reads. Only then is it
//! asked what it is, and only a stick that answers as a known Corsair
//! product, with a sound checksum, is ever sent colors. The colors go
//! straight to the lights and are not saved on the stick.

use crate::Smbus;

/// Where a stick's light controller can be. Nothing else on the wire is
/// ever spoken to.
pub const ADDRESSES: [u8; 16] = [0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F];

const CORSAIR: u16 = 0x1B1C;
/// VENGEANCE RGB DDR5, by product number: ten lights each.
const VENGEANCE_DDR5: [u16; 6] = [0x0700, 0x0701, 0x0900, 0x0901, 0x0910, 0x0911];
const VENGEANCE_LIGHTS: usize = 10;
/// Colors can be sent straight to the lights from this version on.
const DIRECT_FROM: u8 = 4;

const SELECT_INFO: u8 = 0x61;
const START: u8 = 0x21;
const NEXT_BYTE: u8 = 0x40;
const CHECKSUM: u8 = 0x42;
const COLORS: u8 = 0x31;

/// The checksum the sticks use: CRC-8, polynomial 7, starting at 0.
pub fn crc8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |mut crc, byte| {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 { (crc << 1) ^ 0x07 } else { crc << 1 };
        }
        crc
    })
}

/// A memory stick whose lights Breakerbox can set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stick {
    pub address: u8,
    pub product: u16,
    pub protocol: u8,
    pub lights: usize,
}

/// Whether a light controller answers at `address`: reads only.
fn answers(bus: &mut impl Smbus, address: u8) -> bool {
    matches!(bus.read_byte(address, 0x43), Ok(0x1A..=0x1C)) && matches!(bus.read_byte(address, 0x44), Ok(0x01 | 0x03 | 0x04))
}

impl Stick {
    /// Looks at one address. `None` for anything but a stick Breakerbox
    /// knows how to light: nothing there, something else there, a
    /// checksum that doesn't hold, or a product not on the list.
    pub fn find(bus: &mut impl Smbus, address: u8) -> Option<Stick> {
        if !ADDRESSES.contains(&address) || !answers(bus, address) {
            return None;
        }
        bus.write_byte(address, SELECT_INFO, 0).ok()?;
        bus.write_byte(address, START, 0).ok()?;
        let mut info = [0u8; 32];
        for byte in &mut info {
            *byte = bus.read_byte(address, NEXT_BYTE).ok()?;
        }
        if bus.read_byte(address, CHECKSUM).ok()? != crc8(&info) {
            return None;
        }
        let maker = u16::from_le_bytes([info[0], info[1]]);
        let product = u16::from_le_bytes([info[2], info[3]]);
        let protocol = info[28];
        (maker == CORSAIR && VENGEANCE_DDR5.contains(&product) && protocol >= DIRECT_FROM).then_some(Stick { address, product, protocol, lights: VENGEANCE_LIGHTS })
    }

    /// Every stick on the wire that Breakerbox knows how to light.
    pub fn find_all(bus: &mut impl Smbus) -> Vec<Stick> {
        ADDRESSES.iter().filter_map(|address| Stick::find(bus, *address)).collect()
    }

    /// The bytes that set the lights: how many, each light's red, green
    /// and blue, and the checksum of all of that. Lights not given a
    /// color are dark.
    pub fn packet(&self, colors: &[[u8; 3]]) -> Vec<u8> {
        let mut packet = vec![self.lights as u8];
        for light in 0..self.lights {
            packet.extend(colors.get(light).copied().unwrap_or([0, 0, 0]));
        }
        packet.push(crc8(&packet));
        packet
    }

    /// Sets the lights, first to last. Not saved on the stick: its own
    /// effect is back at the next power on.
    pub fn set(&self, bus: &mut impl Smbus, colors: &[[u8; 3]]) -> Result<(), i32> {
        let packet = self.packet(colors);
        // Ten lights are exactly one block. A stick with more would need
        // a second one, which no stick on the list has.
        if packet.len() > 32 {
            return Err(-1);
        }
        bus.write_block(self.address, COLORS, &packet)
    }
}

#[cfg(test)]
pub(crate) mod made_up {
    use super::*;
    use std::collections::BTreeMap;

    /// A made-up wire: what sits at each address, and every write made.
    #[derive(Default)]
    pub struct Wire {
        pub sticks: BTreeMap<u8, [u8; 32]>,
        /// Things that are not light controllers: a read gives this byte.
        pub others: BTreeMap<u8, u8>,
        pub next: BTreeMap<u8, usize>,
        pub writes: Vec<(u8, u8, Vec<u8>)>,
    }

    pub fn info(product: u16, protocol: u8) -> [u8; 32] {
        let mut info = [0u8; 32];
        info[..2].copy_from_slice(&0x1B1Cu16.to_le_bytes());
        info[2..4].copy_from_slice(&product.to_le_bytes());
        info[28] = protocol;
        info
    }

    impl Smbus for Wire {
        fn read_byte(&mut self, address: u8, command: u8) -> Result<u8, i32> {
            if let Some(byte) = self.others.get(&address) {
                return Ok(*byte);
            }
            let info = self.sticks.get(&address).ok_or(-6)?;
            Ok(match command {
                0x43 => 0x1B,
                0x44 => 0x04,
                0x40 => {
                    let at = self.next.entry(address).or_default();
                    *at += 1;
                    info[(*at - 1) % 32]
                }
                0x42 => crc8(info),
                _ => 0,
            })
        }
        fn write_byte(&mut self, address: u8, command: u8, value: u8) -> Result<(), i32> {
            self.writes.push((address, command, vec![value]));
            if command == 0x21 {
                self.next.insert(address, 0);
            }
            Ok(())
        }
        fn write_block(&mut self, address: u8, command: u8, data: &[u8]) -> Result<(), i32> {
            self.writes.push((address, command, data.to_vec()));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::made_up::{Wire, info};
    use super::*;

    #[test]
    fn the_checksum_is_the_plain_crc_8() {
        assert_eq!(crc8(b"123456789"), 0xF4);
        assert_eq!(crc8(&[]), 0);
    }

    #[test]
    fn the_users_sticks_are_found_with_ten_lights_each() {
        let mut wire = Wire::default();
        wire.sticks.insert(0x19, info(0x0700, 4));
        wire.sticks.insert(0x1B, info(0x0911, 5));
        let found = Stick::find_all(&mut wire);
        assert_eq!(found, vec![Stick { address: 0x19, product: 0x0700, protocol: 4, lights: 10 }, Stick { address: 0x1B, product: 0x0911, protocol: 5, lights: 10 }]);
    }

    #[test]
    fn nothing_is_ever_written_to_anything_that_isnt_a_light_controller() {
        let mut wire = Wire::default();
        // Each stick's record of itself, its power chip, and something
        // unknown sitting where a light controller could be.
        for address in (0x50..=0x57).chain(0x48..=0x4F) {
            wire.others.insert(address, 0x1B);
        }
        wire.others.insert(0x5A, 0x00);
        wire.others.insert(0x1C, 0xFF);
        assert!(Stick::find_all(&mut wire).is_empty());
        assert!(Stick::find(&mut wire, 0x50).is_none());
        assert!(wire.writes.is_empty(), "something was written: {:02X?}", wire.writes);
    }

    #[test]
    fn a_stick_breakerbox_doesnt_know_or_that_answers_wrongly_is_left_dark() {
        let mut wire = Wire::default();
        wire.sticks.insert(0x58, info(0x0100, 4)); // DDR4: another way of speaking
        wire.sticks.insert(0x59, info(0x0700, 3)); // too old to take colors straight
        let mut spoiled = info(0x0700, 4);
        spoiled[1] = 0x00; // not Corsair's number
        wire.sticks.insert(0x5A, spoiled);
        assert!(Stick::find_all(&mut wire).is_empty());
        assert!(wire.writes.iter().all(|(_, command, _)| *command == 0x61 || *command == 0x21), "more than asking what it is: {:02X?}", wire.writes);
    }

    #[test]
    fn colors_go_as_one_block_with_the_count_first_and_the_checksum_last() {
        let mut wire = Wire::default();
        wire.sticks.insert(0x19, info(0x0700, 4));
        let stick = Stick::find(&mut wire, 0x19).unwrap();
        wire.writes.clear();
        stick.set(&mut wire, &[[255, 0, 0], [1, 2, 3]]).unwrap();
        let (address, command, sent) = wire.writes.pop().expect("one write");
        assert!(wire.writes.is_empty());
        assert_eq!((address, command, sent.len()), (0x19, 0x31, 32));
        assert_eq!(&sent[..7], &[10, 255, 0, 0, 1, 2, 3]);
        assert!(sent[7..31].iter().all(|byte| *byte == 0), "lights given no color are dark");
        assert_eq!(sent[31], crc8(&sent[..31]));
    }
}
