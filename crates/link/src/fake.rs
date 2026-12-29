//! A stand-in hub for tests: it answers messages the way the real one
//! does, and remembers what it was sent.

use crate::frames::{DEVICES, READ_SIZE, SPEEDS, TEMPERATURES};
use crate::hub::{Transport, TransportError};
use std::collections::BTreeMap;

/// One thing plugged into the stand-in hub.
#[derive(Clone, Debug)]
pub struct Thing {
    /// The hub's number for what it is (1 a fan, 7 a cooler).
    pub kind: u8,
    pub model: u8,
    pub serial: String,
    pub rpm: i16,
    pub celsius: f32,
}

impl Thing {
    pub fn new(kind: u8, serial: &str, rpm: i16, celsius: f32) -> Thing {
        Thing { kind, model: 0, serial: serial.to_string(), rpm, celsius }
    }
}

#[derive(Default)]
pub struct Scripted {
    /// What is plugged in, by channel (counted from 1).
    pub things: BTreeMap<u8, Thing>,
    /// Every message it was sent, whole.
    pub sent: Vec<Vec<u8>>,
    /// The speeds it has been set to, by channel, in percent.
    pub set: BTreeMap<u8, u8>,
    /// The colours it has been given: three bytes a light.
    pub colours: Vec<u8>,
    colours_wanted: usize,
    colour_door_open: bool,
    /// Whether a program is in charge of it.
    pub in_charge: bool,
    /// How many writes it will refuse before taking one.
    pub refuse_writes: u32,
    /// How many of the next questions it says no to, though a program is in charge.
    pub refuse_reads: u32,
    /// Unplugged.
    pub gone: bool,
    /// Answers every read as if asked about something else.
    pub answer_wrongly: bool,
    /// Whether the lock tools share is held right now, how many turns
    /// have been taken, and whether a message ever came without it.
    pub locked: bool,
    pub turns: u32,
    pub spoken_to_unlocked: bool,
    /// Another tool has the lock and isn't letting go.
    pub lock_is_busy: bool,
    open: Option<u8>,
}

impl Scripted {
    pub fn plug(&mut self, channel: u8, thing: Thing) {
        self.things.insert(channel, thing);
    }

    /// Shuts the door for colors, as the hub might by itself.
    pub fn shut_colours(&mut self) {
        self.colour_door_open = false;
    }

    pub fn unplug(&mut self, channel: u8) {
        self.things.remove(&channel);
    }

    /// The highest channel with something on it: the hub lists every
    /// place up to there.
    fn places(&self) -> u8 {
        self.things.keys().next_back().copied().unwrap_or(0)
    }

    fn answer(kind: [u8; 2], body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0u8; READ_SIZE];
        bytes[4..6].copy_from_slice(&kind);
        bytes[6..6 + body.len()].copy_from_slice(body);
        bytes
    }

    /// One three-byte entry for each place, from place 0 (the hub itself,
    /// which has nothing to say): nothing there is marked 1.
    fn numbers(&self, of: impl Fn(&Thing) -> i16) -> Vec<u8> {
        let mut body = vec![self.places() + 1];
        for channel in 0..=self.places() {
            match self.things.get(&channel) {
                Some(thing) => {
                    body.push(0);
                    body.extend_from_slice(&of(thing).to_le_bytes());
                }
                None => body.extend_from_slice(&[1, 0, 0]),
            }
        }
        body
    }

    fn read(&self) -> Vec<u8> {
        let kind_for = |kind: [u8; 2]| if self.answer_wrongly { [0xEE, 0xEE] } else { kind };
        match self.open {
            Some(0x17) => Self::answer(kind_for(SPEEDS), &self.numbers(|thing| thing.rpm)),
            Some(0x21) => Self::answer(kind_for(TEMPERATURES), &self.numbers(|thing| (thing.celsius * 10.0).round() as i16)),
            Some(0x36) => {
                let mut body = vec![self.places()];
                for channel in 1..=self.places() {
                    match self.things.get(&channel) {
                        Some(thing) => {
                            body.extend_from_slice(&[0, 0, thing.kind, thing.model, 0, 0, 0, thing.serial.len() as u8]);
                            body.extend_from_slice(thing.serial.as_bytes());
                        }
                        None => body.extend_from_slice(&[0; 8]),
                    }
                }
                Self::answer(kind_for(DEVICES), &body)
            }
            _ => vec![0u8; READ_SIZE],
        }
    }
}

impl Transport for Scripted {
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>, TransportError> {
        if self.gone {
            return Err(TransportError::Gone);
        }
        self.sent.push(packet.to_vec());
        self.spoken_to_unlocked |= !self.locked;
        // Every answer repeats the first byte of what was asked.
        let mut plain = vec![0u8; READ_SIZE];
        plain[2] = packet[3];
        // Working by itself it answers the firmware question and takes
        // the order to hand over, and says no (3) to the rest, leaving
        // whatever its last answer held.
        let refused = |mut answer: Vec<u8>| {
            answer[3] = 3;
            answer[4..8].copy_from_slice(&[3, 11, 0x86, 0x02]);
            Ok(answer)
        };
        match &packet[3..] {
            [0x08, 0x01, ..] | [0x06, ..] | [0x07, ..] if !self.in_charge => return refused(plain),
            [0x08, 0x01, ..] if self.refuse_reads > 0 => {
                self.refuse_reads -= 1;
                return refused(plain);
            }
            [0x02, 0x13, ..] => plain[4..8].copy_from_slice(&[3, 11, 0x86, 0x02]),
            [0x01, 0x03, 0x00, 0x02, ..] => self.in_charge = true,
            [0x01, 0x03, 0x00, 0x01, ..] => self.in_charge = false,
            [0x0D, 0x01, door, ..] => self.open = Some(*door),
            [0x05, 0x01, 0x01, ..] => self.open = None,
            [0x08, 0x01, ..] => {
                let mut answer = self.read();
                answer[2] = 0x08;
                return Ok(answer);
            }
            [0x0D, 0x00, 0x22, ..] => self.colour_door_open = true,
            [0x06, 0x00, low, high, 0, 0, 0x12, 0x00, colours @ ..] if self.colour_door_open => {
                self.colours_wanted = (u16::from_le_bytes([*low, *high]) as usize).saturating_sub(2);
                self.colours = colours[..colours.len().min(self.colours_wanted).min(502)].to_vec();
            }
            [0x06, 0x00, ..] if !self.colour_door_open => return refused(plain),
            [0x07, 0x00, more @ ..] if self.colour_door_open => {
                let room = self.colours_wanted.saturating_sub(self.colours.len());
                self.colours.extend_from_slice(&more[..more.len().min(room).min(508)]);
            }
            [0x06, 0x01, _, _, 0, 0, 0x07, 0x00, count, targets @ ..] if self.open == Some(0x18) => {
                if self.refuse_writes > 0 {
                    self.refuse_writes -= 1;
                    plain[3] = 1;
                } else {
                    for target in targets.chunks(4).take(*count as usize) {
                        self.set.insert(target[0], target[2]);
                    }
                }
            }
            _ => {}
        }
        Ok(plain)
    }

    fn lock(&mut self) -> Result<(), TransportError> {
        if self.lock_is_busy {
            return Err(TransportError::NoAnswer);
        }
        self.locked = true;
        self.turns += 1;
        Ok(())
    }

    fn unlock(&mut self) {
        self.locked = false;
    }
}
