//! What a device says about itself, in USB's own terms: a USB Audio
//! Class 1.0 device with one stream, two channels of 16-bit sound at
//! 48,000 frames a second. It is either a microphone (programs record
//! from it; the sound comes from Breakerbox) or a speaker (programs
//! play into it; the sound goes to Breakerbox).

use crate::wire::Listed;

/// Frames a second: the same as everywhere inside Breakerbox.
pub const RATE: u32 = 48_000;
pub const CHANNELS: usize = 2;
/// USB hands sound over once a millisecond: this many frames each time.
pub const PACKET_FRAMES: usize = 48;
/// The same in bytes: two channels of two bytes each.
pub const PACKET_BYTES: usize = PACKET_FRAMES * CHANNELS * 2;

/// The endpoint the sound travels by, either way.
pub const SOUND_ENDPOINT: u32 = 1;

/// Which way a device's sound goes, as programs see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// A microphone: programs record what Breakerbox sends.
    Records,
    /// A speaker: Breakerbox gets what programs play.
    Plays,
}

/// pid.codes' numbers for private testing (1209:0001). They may not go
/// out in a release: before this ships, Breakerbox needs a number of
/// its own (pid.codes gives them to open projects).
const VENDOR: u16 = 0x1209;
const MICROPHONE: u16 = 0x0001;
const SPEAKER: u16 = 0x0002;

/// The device refused a request (USB calls it a stall).
#[derive(Debug, PartialEq, Eq)]
pub struct Stall;

pub struct Device {
    way: Way,
    name: String,
    /// Windows remembers a device by its serial, its name and settings
    /// included: the same channel keeps its serial, a renamed one gets
    /// another.
    serial: String,
    /// Which socket of the made-up USB bus it sits in, from 1.
    place: u32,
    configured: u8,
    /// Whether the PC has asked for the sound to flow.
    streaming: bool,
}

impl Device {
    /// `name` is what the microphone or speaker is called. Windows'
    /// sound list shows it with the device's own name after it, in
    /// brackets: "Mic out (Breakerbox)" (seen on the user's PC,
    /// 2026-12-23).
    pub fn new(way: Way, name: &str) -> Device {
        let serial = match way {
            Way::Records => "BREAKERBOX-0002",
            Way::Plays => "BREAKERBOX-P003",
        };
        Device { way, name: name.to_string(), serial: serial.to_string(), place: 1, configured: 0, streaming: false }
    }

    pub fn with_serial(mut self, serial: &str) -> Device {
        self.serial = serial.to_string();
        self
    }

    pub fn placed(mut self, place: u32) -> Device {
        self.place = place.max(1);
        self
    }

    /// The name USB/IP clients ask for it by: "1-1", "1-2", ...
    pub fn bus_name(&self) -> String {
        format!("1-{}", self.place)
    }

    pub fn way(&self) -> Way {
        self.way
    }

    fn product(&self) -> u16 {
        match self.way {
            Way::Records => MICROPHONE,
            Way::Plays => SPEAKER,
        }
    }

    pub fn streaming(&self) -> bool {
        self.streaming
    }

    pub fn listed(&self) -> Listed {
        Listed {
            path: format!("/sys/devices/breakerbox/usb1/{}", self.bus_name()),
            bus_name: self.bus_name(),
            bus: 1,
            number: self.place + 1,
            speed: 2,
            vendor: VENDOR,
            product: self.product(),
            release: 0x0100,
            class: [0, 0, 0],
            interfaces: vec![[1, 1, 0], [1, 2, 0]],
        }
    }

    pub fn device_descriptor(&self) -> Vec<u8> {
        let (vendor, product) = (VENDOR.to_le_bytes(), self.product().to_le_bytes());
        // USB 1.1, class given per interface, 64-byte control packets,
        // release 1.00, strings 1 (maker), 2 (name), 3 (serial), one configuration.
        vec![18, 1, 0x10, 0x01, 0, 0, 0, 64, vendor[0], vendor[1], product[0], product[1], 0x00, 0x01, 1, 2, 3, 1]
    }

    pub fn configuration(&self) -> Vec<u8> {
        let rate = RATE.to_le_bytes();
        let packet = (PACKET_BYTES as u16).to_le_bytes();
        let mut all: Vec<u8> = Vec::new();
        // The configuration: two interfaces, powered by itself.
        all.extend_from_slice(&[9, 2, 0, 0, 2, 1, 0, 0xC0, 0]);
        // Interface 0, audio control: what the device is made of.
        all.extend_from_slice(&[9, 4, 0, 0, 0, 1, 1, 0, 2]);
        //   Its header: audio class 1.0, 30 bytes of parts, one stream (interface 1).
        all.extend_from_slice(&[9, 0x24, 1, 0x00, 0x01, 30, 0, 1, 1]);
        match self.way {
            Way::Records => {
                //   Part 1, where sound comes in: a microphone (0x0201), two channels (left, right), named by string 4.
                all.extend_from_slice(&[12, 0x24, 2, 1, 0x01, 0x02, 0, CHANNELS as u8, 0x03, 0x00, 0, 4]);
                //   Part 2, where it goes: to the PC over USB (0x0101), fed by part 1.
                all.extend_from_slice(&[9, 0x24, 3, 2, 0x01, 0x01, 0, 1, 0]);
            }
            Way::Plays => {
                //   Part 1, where sound comes in: from the PC over USB (0x0101), two channels (left, right), named by string 4.
                all.extend_from_slice(&[12, 0x24, 2, 1, 0x01, 0x01, 0, CHANNELS as u8, 0x03, 0x00, 0, 4]);
                //   Part 2, where it goes: a speaker (0x0301), fed by part 1, named by string 4.
                all.extend_from_slice(&[9, 0x24, 3, 2, 0x01, 0x03, 0, 1, 4]);
            }
        }
        // Interface 1, the stream. Setting 0: nothing flows.
        all.extend_from_slice(&[9, 4, 1, 0, 0, 1, 2, 0, 0]);
        //   Setting 1: sound flows, through one endpoint.
        all.extend_from_slice(&[9, 4, 1, 1, 1, 1, 2, 0, 0]);
        //   It belongs to the part that faces the PC, one frame of delay, plain numbers (PCM).
        let (faces_pc, endpoint, timing) = match self.way {
            // To the PC, on the device's own clock.
            Way::Records => (2, 0x80 | SOUND_ENDPOINT as u8, 0x05),
            // From the PC, the device following the pace it is given.
            Way::Plays => (1, SOUND_ENDPOINT as u8, 0x09),
        };
        all.extend_from_slice(&[7, 0x24, 1, faces_pc, 1, 0x01, 0x00]);
        //   Two channels, two bytes a value, 16 bits used, one rate.
        all.extend_from_slice(&[11, 0x24, 2, 1, CHANNELS as u8, 2, 16, 1, rate[0], rate[1], rate[2]]);
        //   The endpoint: timed packets, every millisecond.
        all.extend_from_slice(&[9, 5, endpoint, timing, packet[0], packet[1], 1, 0, 0]);
        //   Nothing about it can be set (no rate or pitch control).
        all.extend_from_slice(&[7, 0x25, 1, 0, 0, 0, 0]);
        let total = (all.len() as u16).to_le_bytes();
        all[2..4].copy_from_slice(&total);
        all
    }

    /// String 0 is the language list; 1 the maker, 2 the device, 3 its
    /// serial, 4 the microphone's or speaker's name.
    pub fn string(&self, index: u8) -> Option<Vec<u8>> {
        let text = match index {
            0 => return Some(vec![4, 3, 0x09, 0x04]),
            1 => "Breakerbox",
            // Windows names an output "Speakers (the device's name)" and takes
            // no notice of string 4 there (seen 2026-12-23: "Speakers (3-
            // Breakerbox)"), so a speaker's own name has to be the device's.
            2 => match self.way {
                // Windows numbers devices that share a name ("4-
                // Breakerbox", seen 2026-12-23), so only Mic out is
                // plain "Breakerbox"; another microphone is "Breakerbox Hub".
                Way::Records if self.name == "Mic out" => "Breakerbox",
                // (A third would be numbered by Windows if it shared a name: "2- Breakerbox Hub".)
                Way::Records if self.name == "Second mix" => "Breakerbox Mixer",
                Way::Records => "Breakerbox Hub",
                Way::Plays => self.name.as_str(),
            },
            3 => self.serial.as_str(),
            4 => self.name.as_str(),
            _ => return None,
        };
        // A descriptor's length is one byte: 126 units at most.
        let units: Vec<u16> = text.encode_utf16().take(126).collect();
        let mut out = vec![(2 + units.len() * 2) as u8, 3];
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        Some(out)
    }

    /// Answers a control request (`setup` is USB's eight bytes; `sent`
    /// is what came with an outgoing one). The answer is cut to the
    /// length asked for.
    pub fn control(&mut self, setup: [u8; 8], _sent: &[u8]) -> Result<Vec<u8>, Stall> {
        let (kind, request) = (setup[0], setup[1]);
        let value = u16::from_le_bytes([setup[2], setup[3]]);
        let index = u16::from_le_bytes([setup[4], setup[5]]);
        let wanted = usize::from(u16::from_le_bytes([setup[6], setup[7]]));
        let mut answer = match (kind, request) {
            // Describe yourself.
            (0x80, 6) => match (value >> 8, value as u8) {
                (1, _) => self.device_descriptor(),
                (2, 0) => self.configuration(),
                (3, which) => self.string(which).ok_or(Stall)?,
                _ => return Err(Stall),
            },
            // Status: the device powers itself; an interface or endpoint has nothing to report.
            (0x80, 0) => vec![1, 0],
            (0x81 | 0x82, 0) => vec![0, 0],
            (0x80, 8) => vec![self.configured],
            (0x00, 9) if value <= 1 => {
                self.configured = value as u8;
                self.streaming = false;
                Vec::new()
            }
            // An interface's setting: the stream's is "flowing" (1) or not (0).
            (0x01, 11) if index == 1 && value <= 1 => {
                self.streaming = value == 1;
                Vec::new()
            }
            (0x01, 11) if index == 0 && value == 0 => Vec::new(),
            (0x81, 10) if index == 1 => vec![u8::from(self.streaming)],
            (0x81, 10) if index == 0 => vec![0],
            // "Un-stall this endpoint": never stalled, so done.
            (0x02, 1) => Vec::new(),
            _ => return Err(Stall),
        };
        answer.truncate(wanted);
        Ok(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(kind: u8, request: u8, value: u16, index: u16, length: u16) -> [u8; 8] {
        let (value, index, length) = (value.to_le_bytes(), index.to_le_bytes(), length.to_le_bytes());
        [kind, request, value[0], value[1], index[0], index[1], length[0], length[1]]
    }

    /// Walks the configuration part by part: every part says its own
    /// length, and the lengths have to add up to the whole.
    fn parts(all: &[u8]) -> Vec<&[u8]> {
        let (mut at, mut found) = (0, Vec::new());
        while at < all.len() {
            let length = usize::from(all[at]);
            assert!(length >= 2 && at + length <= all.len(), "a part runs past the end");
            found.push(&all[at..at + length]);
            at += length;
        }
        found
    }

    #[test]
    fn the_configuration_adds_up() {
        let all = Device::new(Way::Records, "Mic out").configuration();
        assert_eq!(usize::from(u16::from_le_bytes([all[2], all[3]])), all.len());
        let parts = parts(&all);
        assert_eq!(parts.len(), 11);
        // The control interface's parts are as long together as its header says.
        let header = parts[2];
        let control: usize = parts[2..5].iter().map(|part| part.len()).sum();
        assert_eq!(usize::from(u16::from_le_bytes([header[5], header[6]])), control);
        // The endpoint carries exactly one millisecond of sound.
        let endpoint = parts[9];
        assert_eq!((endpoint[1], endpoint[2], usize::from(u16::from_le_bytes([endpoint[4], endpoint[5]]))), (5, 0x81, PACKET_BYTES));
        assert_eq!(PACKET_BYTES, 192);
    }

    #[test]
    fn a_speaker_takes_sound_from_the_pc() {
        let all = Device::new(Way::Plays, "Game").configuration();
        assert_eq!(usize::from(u16::from_le_bytes([all[2], all[3]])), all.len());
        let parts = parts(&all);
        assert_eq!(parts.len(), 11);
        // Sound comes in from the PC (0x0101) and goes to a speaker (0x0301) with the name.
        assert_eq!((&parts[3][4..6], &parts[4][4..6], parts[4][8]), (&[0x01, 0x01][..], &[0x01, 0x03][..], 4));
        // The stream belongs to the part that faces the PC, and its endpoint points away from the PC's side.
        assert_eq!((parts[7][3], parts[9][2], parts[9][3]), (1, 0x01, 0x09));
        // A different device to Windows than the microphone.
        assert_ne!(Device::new(Way::Plays, "Game").device_descriptor(), Device::new(Way::Records, "Game").device_descriptor());
        assert_ne!(Device::new(Way::Plays, "Game").string(3), Device::new(Way::Records, "Game").string(3));
        // And it is the device itself that carries a speaker's name.
        assert_eq!(Device::new(Way::Plays, "Game").string(2), Device::new(Way::Plays, "Game").string(4));
    }

    #[test]
    fn devices_side_by_side_differ_in_place_and_serial() {
        let (game, music) = (Device::new(Way::Plays, "Game").placed(2).with_serial("A"), Device::new(Way::Plays, "Music").placed(3).with_serial("B"));
        assert_eq!((game.bus_name(), music.bus_name()), ("1-2".to_string(), "1-3".to_string()));
        assert_ne!(game.listed().number, music.listed().number);
        assert_ne!(game.string(3), music.string(3));
    }

    #[test]
    fn it_gives_its_name() {
        let mut mic = Device::new(Way::Records, "Mic out");
        let name = mic.control(asks(0x80, 6, 0x0304, 0x0409, 255), &[]).unwrap();
        let units: Vec<u16> = name[2..].chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        assert_eq!((usize::from(name[0]), name[1], String::from_utf16(&units).unwrap()), (name.len(), 3, "Mic out".to_string()));
    }

    #[test]
    fn answers_are_cut_to_the_length_asked_for() {
        let mut mic = Device::new(Way::Records, "Mic out");
        assert_eq!(mic.control(asks(0x80, 6, 0x0100, 0, 8), &[]).unwrap().len(), 8);
        assert_eq!(mic.control(asks(0x80, 6, 0x0100, 0, 64), &[]).unwrap().len(), 18);
        assert_eq!(mic.control(asks(0x80, 6, 0x0200, 0, 9), &[]).unwrap().len(), 9);
    }

    #[test]
    fn the_stream_is_switched_by_its_interface_setting() {
        let mut mic = Device::new(Way::Records, "Mic out");
        assert!(!mic.streaming());
        mic.control(asks(0x00, 9, 1, 0, 0), &[]).unwrap();
        mic.control(asks(0x01, 11, 1, 1, 0), &[]).unwrap();
        assert!(mic.streaming());
        assert_eq!(mic.control(asks(0x81, 10, 0, 1, 1), &[]).unwrap(), vec![1]);
        mic.control(asks(0x01, 11, 0, 1, 0), &[]).unwrap();
        assert!(!mic.streaming());
    }

    #[test]
    fn what_it_doesnt_know_it_refuses() {
        let mut mic = Device::new(Way::Records, "Mic out");
        // A descriptor only faster devices have, a string that isn't there, a maker's own request.
        assert_eq!(mic.control(asks(0x80, 6, 0x0600, 0, 10), &[]), Err(Stall));
        assert_eq!(mic.control(asks(0x80, 6, 0x03EE, 0, 18), &[]), Err(Stall));
        assert_eq!(mic.control(asks(0xC0, 1, 0, 4, 16), &[]), Err(Stall));
    }
}
