//! USB/IP's messages, version 1.1.1, as bytes. Every number travels
//! big end first.

use std::io::{self, Read};

pub const VERSION: u16 = 0x0111;
/// The port USB/IP clients look on unless told another.
pub const PORT: u16 = 3240;

/// "The request was unlinked", as Linux numbers it.
pub const UNLINKED: i32 = -104;
/// "The device refused that request" (a stall).
pub const REFUSED: i32 = -32;

/// The most a single request may carry or ask for here. A sound device
/// needs far less; anything bigger is a broken or hostile client.
const MOST_BYTES: u32 = 1 << 20;
const MOST_PACKETS: u32 = 1024;

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// What a client opens a connection with.
#[derive(Debug, PartialEq, Eq)]
pub enum Opening {
    /// "Which devices do you have?"
    List,
    /// "Give me this one", by its bus name ("1-1").
    Import(String),
}

pub fn read_opening(from: &mut impl Read) -> io::Result<Opening> {
    let mut head = [0u8; 8];
    from.read_exact(&mut head)?;
    if u16::from_be_bytes([head[0], head[1]]) != VERSION {
        return Err(bad("not USB/IP 1.1.1"));
    }
    match u16::from_be_bytes([head[2], head[3]]) {
        0x8005 => Ok(Opening::List),
        0x8003 => {
            let mut name = [0u8; 32];
            from.read_exact(&mut name)?;
            let end = name.iter().position(|byte| *byte == 0).unwrap_or(name.len());
            Ok(Opening::Import(String::from_utf8_lossy(&name[..end]).into_owned()))
        }
        _ => Err(bad("not a question this server knows")),
    }
}

/// A device as the list and the import answer describe it.
#[derive(Clone, Debug)]
pub struct Listed {
    pub path: String,
    pub bus_name: String,
    pub bus: u32,
    pub number: u32,
    /// 2 is full speed (12 Mbit/s), which is plenty for sound.
    pub speed: u32,
    pub vendor: u16,
    pub product: u16,
    pub release: u16,
    /// Class, subclass, protocol.
    pub class: [u8; 3],
    /// Class, subclass, protocol of each interface.
    pub interfaces: Vec<[u8; 3]>,
}

impl Listed {
    fn record(&self, with_interfaces: bool) -> Vec<u8> {
        let mut out = Vec::with_capacity(312 + self.interfaces.len() * 4);
        for (text, room) in [(&self.path, 256usize), (&self.bus_name, 32)] {
            let mut field = vec![0u8; room];
            let bytes = text.as_bytes();
            let fits = bytes.len().min(room - 1);
            field[..fits].copy_from_slice(&bytes[..fits]);
            out.extend_from_slice(&field);
        }
        for value in [self.bus, self.number, self.speed] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        for value in [self.vendor, self.product, self.release] {
            out.extend_from_slice(&value.to_be_bytes());
        }
        out.extend_from_slice(&self.class);
        // The configuration in use, how many there are, how many interfaces.
        out.extend_from_slice(&[1, 1, self.interfaces.len() as u8]);
        if with_interfaces {
            for interface in &self.interfaces {
                out.extend_from_slice(interface);
                out.push(0);
            }
        }
        out
    }
}

/// The answer to `Opening::List`.
pub fn list_reply(devices: &[Listed]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&0x0005u16.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&(devices.len() as u32).to_be_bytes());
    for device in devices {
        out.extend_from_slice(&device.record(true));
    }
    out
}

/// The answer to `Opening::Import`: the device, or a refusal.
pub fn import_reply(device: Option<&Listed>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&VERSION.to_be_bytes());
    out.extend_from_slice(&0x0003u16.to_be_bytes());
    out.extend_from_slice(&u32::from(device.is_none()).to_be_bytes());
    if let Some(device) = device {
        out.extend_from_slice(&device.record(false));
    }
    out
}

/// One packet's place in a transfer made of timed packets (sound is).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub offset: u32,
    pub length: u32,
    pub actual: u32,
    pub status: i32,
}

/// A request to the device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submit {
    pub seq: u32,
    /// True when the device is to send (a microphone's sound), false
    /// when it is being sent something.
    pub incoming: bool,
    pub endpoint: u32,
    /// How many bytes are wanted, or were sent along.
    pub length: u32,
    pub setup: [u8; 8],
    /// What came with the request, when it is outgoing.
    pub sent: Vec<u8>,
    /// Empty unless the transfer is made of timed packets.
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Submit(Submit),
    /// "Forget request `which`."
    Unlink { seq: u32, which: u32 },
}

pub fn read_command(from: &mut impl Read) -> io::Result<Command> {
    let mut head = [0u8; 48];
    from.read_exact(&mut head)?;
    let (command, seq, direction, endpoint) = (number(&head[0..]), number(&head[4..]), number(&head[12..]), number(&head[16..]));
    match command {
        1 => {
            let (length, packets) = (number(&head[24..]), number(&head[32..]));
            // "No packets" is written as 0 by some clients and as all ones by others.
            let packets = if packets == u32::MAX { 0 } else { packets };
            if length > MOST_BYTES || packets > MOST_PACKETS {
                return Err(bad("a request too large for a sound device"));
            }
            let incoming = direction == 1;
            let mut setup = [0u8; 8];
            setup.copy_from_slice(&head[40..48]);
            let mut sent = vec![0u8; if incoming { 0 } else { length as usize }];
            from.read_exact(&mut sent)?;
            let mut slots = Vec::with_capacity(packets as usize);
            for _ in 0..packets {
                let mut slot = [0u8; 16];
                from.read_exact(&mut slot)?;
                slots.push(Slot { offset: number(&slot[0..]), length: number(&slot[4..]), actual: number(&slot[8..]), status: number(&slot[12..]) as i32 });
            }
            Ok(Command::Submit(Submit { seq, incoming, endpoint, length, setup, sent, slots }))
        }
        2 => Ok(Command::Unlink { seq, which: number(&head[20..]) }),
        _ => Err(bad("not a command this server knows")),
    }
}

/// The answer to a request: how it went, what the device sends back
/// (`data`, for an incoming request) or how much it took (`taken`, for
/// an outgoing one), and each timed packet's outcome.
pub fn submit_reply(seq: u32, status: i32, taken: u32, data: &[u8], slots: &[Slot]) -> Vec<u8> {
    let mut out = Vec::with_capacity(48 + data.len() + slots.len() * 16);
    for value in [3, seq, 0, 0, 0] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&status.to_be_bytes());
    let actual = if data.is_empty() { taken } else { data.len() as u32 };
    // Then: the frame it started in (not kept here), the packets, how many failed.
    for value in [actual, 0, slots.len() as u32, slots.iter().filter(|slot| slot.status != 0).count() as u32] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&[0u8; 8]);
    out.extend_from_slice(data);
    for slot in slots {
        for value in [slot.offset, slot.length, slot.actual, slot.status as u32] {
            out.extend_from_slice(&value.to_be_bytes());
        }
    }
    out
}

/// The answer to an unlink: `UNLINKED` when the request was still
/// waiting and is now forgotten, 0 when it had already been answered.
pub fn unlink_reply(seq: u32, status: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(48);
    for value in [4, seq, 0, 0, 0] {
        out.extend_from_slice(&value.to_be_bytes());
    }
    out.extend_from_slice(&status.to_be_bytes());
    out.extend_from_slice(&[0u8; 24]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_version_is_turned_away() {
        let hello = [0x01, 0x06, 0x80, 0x05, 0, 0, 0, 0];
        assert!(read_opening(&mut &hello[..]).is_err());
    }

    #[test]
    fn an_import_names_its_device() {
        let mut hello = vec![0x01, 0x11, 0x80, 0x03, 0, 0, 0, 0];
        let mut name = [0u8; 32];
        name[..3].copy_from_slice(b"1-1");
        hello.extend_from_slice(&name);
        assert_eq!(read_opening(&mut &hello[..]).unwrap(), Opening::Import("1-1".to_string()));
    }

    #[test]
    fn a_request_for_timed_packets_is_read_with_its_slots() {
        let mut bytes = Vec::new();
        // Submit, number 7, device, incoming, endpoint 1; flags, 384 bytes, frame, 2 packets, interval; setup.
        for value in [1u32, 7, 0x0001_0002, 1, 1, 0, 384, 0, 2, 1] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        bytes.extend_from_slice(&[0u8; 8]);
        for offset in [0u32, 192] {
            for value in [offset, 192, 0, 0] {
                bytes.extend_from_slice(&value.to_be_bytes());
            }
        }
        let Command::Submit(submit) = read_command(&mut &bytes[..]).unwrap() else { panic!("a submit") };
        assert_eq!((submit.seq, submit.incoming, submit.endpoint, submit.length), (7, true, 1, 384));
        assert_eq!(submit.slots, vec![Slot { offset: 0, length: 192, actual: 0, status: 0 }, Slot { offset: 192, length: 192, actual: 0, status: 0 }]);
    }

    #[test]
    fn an_outgoing_request_brings_its_bytes() {
        let mut bytes = Vec::new();
        for value in [1u32, 9, 0, 0, 0, 0, 3, 0, u32::MAX, 0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        bytes.extend_from_slice(&[0x21, 1, 0, 1, 0, 0, 3, 0]);
        bytes.extend_from_slice(&[0x80, 0xBB, 0]);
        let Command::Submit(submit) = read_command(&mut &bytes[..]).unwrap() else { panic!("a submit") };
        assert_eq!((submit.sent.as_slice(), submit.slots.len()), (&[0x80u8, 0xBB, 0][..], 0));
    }

    #[test]
    fn a_huge_request_is_turned_away() {
        let mut bytes = Vec::new();
        for value in [1u32, 9, 0, 0, 0, 0, 0x4000_0000, 0, 0, 0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
        bytes.extend_from_slice(&[0u8; 8]);
        assert!(read_command(&mut &bytes[..]).is_err());
    }

    #[test]
    fn answers_are_the_sizes_the_protocol_gives() {
        assert_eq!(unlink_reply(3, UNLINKED).len(), 48);
        assert_eq!(submit_reply(3, 0, 0, &[1, 2, 3], &[]).len(), 51);
        let listed = Listed { path: "p".into(), bus_name: "1-1".into(), bus: 1, number: 2, speed: 2, vendor: 1, product: 2, release: 3, class: [0; 3], interfaces: vec![[1, 1, 0], [1, 2, 0]] };
        assert_eq!(list_reply(std::slice::from_ref(&listed)).len(), 12 + 312 + 8);
        assert_eq!(import_reply(Some(&listed)).len(), 8 + 312);
        assert_eq!(import_reply(None).len(), 8);
    }
}
