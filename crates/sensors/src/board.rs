//! The fans plugged into the motherboard: a small chip on the board
//! measures how fast they turn and sets how fast they should. It is
//! reached through PawnIO, the signed driver Setup offers, and its own
//! official module for these chips (`LpcIO.bin`, carried unchanged).
//!
//! Which chip keeps what where is known from LibreHardwareMonitor
//! (MPL-2.0, read 2026-12-30), the library Fan Control uses, and through
//! it from the chips' makers, Nuvoton and ITE. The code is Breakerbox's own.
//!
//! What a header was set to before Breakerbox took it is always kept, and
//! put back when it is let go of: from then on the board decides again.

use std::time::{Duration, Instant};

/// The way to one of the two places such a chip can sit.
pub trait Ports: Send {
    /// Takes the lock every program that does this shares. `false`: busy.
    fn hold(&mut self) -> bool;
    fn release(&mut self);
    /// Lets the chip's own addresses be reached, once it is open.
    fn find(&mut self) -> bool;
    fn read(&mut self, port: u16) -> Option<u8>;
    fn write(&mut self, port: u16, value: u8) -> bool;
}

/// The two places, by the port each answers at.
pub const PLACES: [u16; 2] = [0x2E, 0x4E];
/// Where the chip's own number is, in its settings.
const NUMBER: u8 = 0x20;
const PART: u8 = 0x07;
const ADDRESS: u8 = 0x60;
/// The chip counts a clock between two turns; this over the count is turns a minute.
const CLOCK: f32 = 1.35e6;

/// How a kind of chip is spoken to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Talk {
    /// Nuvoton's usual: a bank chosen first, then the number in it.
    Banks,
    /// Nuvoton's with a small computer of its own (MSI's boards, mostly).
    Pages,
    /// The same on MSI's newest, which wants every change announced.
    Asked,
    Ite,
}

/// How a speed is written down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed {
    /// Thirteen bits of clock between turns.
    Count13,
    /// Sixteen bits of clock between turns, low and high part apart.
    Count16(u16),
    /// Turns a minute as they are; anything up to this is standing still.
    Plain(u16),
}

/// One header: where its speed is, and where it is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Header {
    speed: u16,
    how: Speed,
    set: Option<Set>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Set {
    /// Whether the board or the PC decides, and which bit of it says so
    /// (`None`: the whole of it).
    mode: u16,
    bit: Option<u8>,
    /// The speed asked for, 0 to 255 (or to 127 on ITE's oldest).
    duty: u16,
    /// Where the speed it is given right now can be read.
    now: u16,
}

/// What a header was set to before Breakerbox took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Before {
    pub mode: u8,
    pub duty: u8,
    /// ITE: whether the header was under the chip's control at all.
    pub main: u8,
}

/// How a header stands.
#[derive(Clone, Debug, PartialEq)]
pub struct HeaderNow {
    /// `None` when it couldn't be read this time.
    pub rpm: Option<u16>,
    pub percent: Option<u8>,
    pub can_set: bool,
}

pub struct Chip<P: Ports> {
    ports: P,
    pub name: &'static str,
    talk: Talk,
    at: u16,
    base: u16,
    headers: Vec<Header>,
    /// ITE: the speed asked for has a place of its own.
    fine: bool,
    banked_ite: bool,
    /// Nuvoton's from 2014 on lock their addresses after a sleep.
    locks: bool,
}

/// Whether this is one of MSI's boards whose chip wants changes announced.
fn announces(maker: &str, board: &str) -> bool {
    let (maker, board) = (maker.to_lowercase(), board.to_uppercase());
    (maker.contains("micro-star") || maker.contains("msi")) && ["B840", "B850", "B860", "X870", "Z890"].iter().any(|has| board.contains(has))
}

fn nuvoton(number: [u8; 2], announced: bool) -> Option<(&'static str, Talk, Vec<Header>, bool)> {
    const MODES: [u16; 7] = [0x102, 0x202, 0x302, 0x802, 0x902, 0xA02, 0xB02];
    const DUTIES: [u16; 7] = [0x109, 0x209, 0x309, 0x809, 0x909, 0xA09, 0xB09];
    const OLD: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0x017, 0x029];
    const NEW: [u16; 7] = [0x001, 0x003, 0x011, 0x013, 0x015, 0xA09, 0xB09];
    let set = |place: usize, now: &[u16; 7]| Some(Set { mode: MODES[place], bit: None, duty: DUTIES[place], now: now[place] });
    let counted = |many: usize, now: &[u16; 7]| -> Vec<Header> { [0x4B0u16, 0x4B2, 0x4B4, 0x4B6, 0x4B8, 0x4BA, 0x4CC].into_iter().take(many).enumerate().map(|(place, speed)| Header { speed, how: Speed::Count13, set: set(place, now) }).collect() };
    let plain = |many: usize, from: u16, still: u16, settable: usize| -> Vec<Header> { (0..many).map(|place| Header { speed: from + 2 * place as u16, how: Speed::Plain(still), set: (place < settable).then(|| set(place, &OLD)).flatten() }).collect() };
    let small = || -> Vec<Header> { (0..3).map(|place: u16| Header { speed: 0x030 + 2 * place, how: Speed::Plain(164), set: Some(Set { mode: 0x113 + 0x10 * place, bit: None, duty: 0x119 + 0x10 * place, now: 0x04A + place }) }).collect() };
    let paged = || -> Vec<Header> { (0..16u16).map(|place| Header { speed: 0x140 + 2 * place, how: Speed::Plain(0), set: (place < 8).then_some(Set { mode: 0xA00, bit: Some(place as u8), duty: 0xA28 + place, now: 0x160 + place }) }).collect() };
    Some(match (number[0], number[1]) {
        (0xB4, 0x70..=0x7F) => ("Nuvoton NCT6771F", Talk::Banks, plain(4, 0x656, 20, 3), false),
        (0xC3, 0x30..=0x3F) => ("Nuvoton NCT6776F", Talk::Banks, plain(5, 0x656, 164, 3), false),
        (0xC4, 0x50..=0x5F) => ("Nuvoton NCT610XD", Talk::Banks, small(), false),
        (0xC5, 0x60..=0x6F) => ("Nuvoton NCT6779D", Talk::Banks, counted(5, &OLD), false),
        (0xC8, 0x03) => ("Nuvoton NCT6791D", Talk::Banks, counted(6, &OLD), true),
        (0xC9, 0x11 | 0x13) => ("Nuvoton NCT6792D", Talk::Banks, counted(6, &OLD), true),
        (0xD1, 0x21) => ("Nuvoton NCT6793D", Talk::Banks, counted(6, &OLD), true),
        (0xD3, 0x52) => ("Nuvoton NCT6795D", Talk::Banks, counted(6, &OLD), true),
        (0xD4, 0x23) => ("Nuvoton NCT6796D", Talk::Banks, counted(6, &OLD), true),
        (0xD4, 0x2A) => ("Nuvoton NCT6796D-R", Talk::Banks, counted(7, &OLD), true),
        (0xD4, 0x51) => ("Nuvoton NCT6797D", Talk::Banks, counted(7, &NEW), true),
        (0xD4, 0x2B) => ("Nuvoton NCT6798D", Talk::Banks, counted(7, &NEW), true),
        (0xD8, 0x02) => ("Nuvoton NCT6799D", Talk::Banks, counted(7, &NEW), true),
        (0xD8, 0x06) => ("Nuvoton NCT6701D", Talk::Banks, counted(7, &OLD), true),
        (0xC7, 0x32) => ("Nuvoton NCT6683D", Talk::Pages, paged(), false),
        (0xD4, 0x40 | 0x41) => ("Nuvoton NCT6686D", Talk::Pages, paged(), false),
        (0xD5, 0x92) if announced => {
            // The processor's, the pump's, two small ones, and the case's from the last to the first.
            let one = |speed: u16, mode: u16, bit: u8, duty: u16, now: u16| Header { speed, how: Speed::Plain(0), set: Some(Set { mode, bit: Some(bit), duty, now }) };
            let first = (0..4u16).map(|place| one(0x140 + 2 * place, 0xA00, place as u8, 0xA28 + place, 0x160 + place));
            let case = (0..6u16).map(|place| one(0x15E - 2 * place, 0x80F, 7 - place as u8, 0x265 - place, 0xE05 - place));
            let last = one(0x152, 0x80F, 1, 0x8E9, 0xC93);
            ("Nuvoton NCT6687D-R", Talk::Asked, first.chain(case).chain([last]).collect(), false)
        }
        (0xD5, 0x92) => ("Nuvoton NCT6687D", Talk::Pages, paged(), false),
        _ => return None,
    })
}

struct Ite {
    name: &'static str,
    headers: Vec<Header>,
    fine: bool,
    banks: bool,
}

fn ite(number: u16) -> Option<Ite> {
    // Its name, how many speeds, how many of them can be set, whether the speed asked for has a place of its own, whether a bank is chosen first.
    let (name, speeds, settable, fine, banks) = match number {
        0x8613 => ("ITE IT8613E", 5, 4, true, false),
        0x8620 => ("ITE IT8620E", 5, 5, true, false),
        0x8625 => ("ITE IT8625E", 6, 6, true, false),
        0x8628 => ("ITE IT8628E", 6, 6, true, false),
        0x8631 => ("ITE IT8631E", 2, 2, true, false),
        0x8638 => ("ITE IT8638E", 2, 2, true, false),
        0x8655 => ("ITE IT8655E", 3, 3, true, true),
        0x8665 => ("ITE IT8665E", 6, 6, true, true),
        0x8686 => ("ITE IT8686E", 6, 5, true, false),
        0x8688 => ("ITE IT8688E", 6, 5, true, false),
        0x8689 => ("ITE IT8689E", 6, 6, true, true),
        0x8696 => ("ITE IT8696E", 6, 6, true, true),
        0x8695 => ("ITE IT87952E", 3, 3, true, false),
        0x8733 => ("ITE IT8792E", 3, 3, true, false),
        0x8721 => ("ITE IT8721F", 5, 3, true, false),
        0x8728 => ("ITE IT8728F", 5, 3, true, false),
        0x8772 => ("ITE IT8772E", 5, 3, true, false),
        0x8718 => ("ITE IT8718F", 5, 3, false, false),
        0x8720 => ("ITE IT8720F", 5, 3, false, false),
        0x8726 => ("ITE IT8726F", 5, 3, false, false),
        0x8771 => ("ITE IT8771E", 5, 3, false, false),
        0x8790 => ("ITE IT8790E", 5, 3, false, false),
        _ => return None,
    };
    let other = matches!(number, 0x8625 | 0x8665);
    let (low, high): ([u16; 6], [u16; 6]) = if other { ([0x0D, 0x0E, 0x0F, 0x80, 0x82, 0x93], [0x18, 0x19, 0x1A, 0x81, 0x83, 0x94]) } else { ([0x0D, 0x0E, 0x0F, 0x80, 0x82, 0x4C], [0x18, 0x19, 0x1A, 0x81, 0x83, 0x4D]) };
    let modes: [u16; 6] = if other { [0x15, 0x16, 0x17, 0x1E, 0x1F, 0x92] } else { [0x15, 0x16, 0x17, 0x7F, 0xA7, 0xAF] };
    let duties: [u16; 6] = [0x63, 0x6B, 0x73, 0x7B, 0xA3, 0xAB];
    let headers = (0..speeds).map(|place| Header { speed: low[place], how: Speed::Count16(high[place]), set: (place < settable).then(|| { let duty = if fine { duties[place] } else { modes[place] }; Set { mode: modes[place], bit: None, duty, now: duty } }) }).collect();
    Some(Ite { name, headers, fine, banks })
}

/// ITE: which of the first three headers the chip runs at all.
const ITE_MAIN: u16 = 0x13;
/// MSI's newest: how a change that was announced stands.
const STANDS: u16 = 0xCF8;
/// Where a change is announced, and said to be complete.
const ANNOUNCE: u16 = 0xA01;

impl<P: Ports> Chip<P> {
    /// Looks for a chip at one place, asking the way each maker's wants
    /// to be asked. Changes nothing that runs.
    pub fn at(at: u16, mut ports: P, maker: &str, board: &str) -> Option<Chip<P>> {
        if !ports.hold() {
            return None;
        }
        let found = Chip::look(at, &mut ports, maker, board);
        ports.release();
        let (name, talk, base, headers, fine, banked_ite, locks) = found?;
        let mut chip = Chip { ports, name, talk, at, base, headers, fine, banked_ite, locks };
        chip.held(|chip| chip.answers()).unwrap_or(false).then_some(chip)
    }

    #[allow(clippy::type_complexity)]
    fn look(at: u16, ports: &mut P, maker: &str, board: &str) -> Option<(&'static str, Talk, u16, Vec<Header>, bool, bool, bool)> {
        let setting = |ports: &mut P, number: u8| -> Option<u8> {
            ports.write(at, number);
            ports.read(at + 1)
        };
        let word = |ports: &mut P, number: u8| -> Option<u16> { Some(u16::from_be_bytes([setting(ports, number)?, setting(ports, number + 1)?])) };
        // The address of the part that has the fans, read twice: another program may be at it.
        let address = |ports: &mut P, part: u8| -> Option<u16> {
            ports.write(at, PART);
            ports.write(at + 1, part);
            let first = word(ports, ADDRESS)?;
            std::thread::sleep(Duration::from_millis(1));
            let base = first & 0xFFF8;
            (word(ports, ADDRESS)? == first && base >= 0x100 && base & 0xF000 == 0).then_some(base)
        };
        // Nuvoton's opens to this knock.
        ports.write(at, 0x87);
        ports.write(at, 0x87);
        let number = [setting(ports, NUMBER)?, setting(ports, NUMBER + 1)?];
        if let Some((name, talk, headers, locks)) = nuvoton(number, announces(maker, board)) {
            let base = ports.find().then(|| address(ports, 0x0B)).flatten();
            if locks && base.is_some() {
                unlock(at, ports);
            }
            ports.write(at, 0xAA);
            return Some((name, talk, base?, headers, false, false, locks));
        }
        ports.write(at, 0xAA);
        // ITE's to this one.
        for knock in [0x87, 0x01, 0x55, if at == PLACES[1] { 0xAA } else { 0x55 }] {
            ports.write(at, knock);
        }
        let known = word(ports, NUMBER).and_then(ite);
        let base = if known.is_some() && ports.find() { address(ports, 0x04) } else { None };
        // The second one stays open on purpose: closing it upsets some boards.
        if at == PLACES[0] {
            ports.write(at, 0x02);
            ports.write(at + 1, 0x02);
        }
        let ite = known?;
        Some((ite.name, Talk::Ite, base?, ite.headers, ite.fine, ite.banks, false))
    }

    /// Does something with the lock held.
    fn held<R>(&mut self, with: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if !self.ports.hold() {
            return None;
        }
        let done = with(self);
        self.ports.release();
        Some(done)
    }

    fn get(&mut self, number: u16) -> Option<u8> {
        let [bank, low] = number.to_be_bytes();
        match self.talk {
            Talk::Banks => {
                self.ports.write(self.base + 5, 0x4E);
                self.ports.write(self.base + 6, bank);
                self.ports.write(self.base + 5, low);
            }
            Talk::Pages | Talk::Asked => {
                self.ports.write(self.base + 4, 0xFF);
                self.ports.write(self.base + 4, bank);
                self.ports.write(self.base + 5, low);
            }
            Talk::Ite => {
                self.ports.write(self.base + 5, low);
            }
        }
        self.ports.read(self.base + 6)
    }

    fn put(&mut self, number: u16, value: u8) -> bool {
        // Chosen the way it is read, then written.
        self.get(number).is_some() && self.ports.write(self.base + 6, value)
    }

    /// Whether the chip is there and says it is what it was taken for.
    fn answers(&mut self) -> bool {
        match self.talk {
            Talk::Banks => {
                let (high, low) = if self.name.contains("610") { (0x80FE, 0x00FE) } else { (0x804F, 0x004F) };
                if [self.get(high), self.get(low)] == [Some(0x5C), Some(0xA3)] {
                    return true;
                }
                // Locked again after a sleep: opened once more.
                if !self.locks {
                    return false;
                }
                self.ports.write(self.at, 0x87);
                self.ports.write(self.at, 0x87);
                self.ports.write(self.at, PART);
                self.ports.write(self.at + 1, 0x0B);
                unlock(self.at, &mut self.ports);
                self.ports.write(self.at, 0xAA);
                [self.get(high), self.get(low)] == [Some(0x5C), Some(0xA3)]
            }
            // It has no such word to give: any answer but nothing at all.
            Talk::Pages | Talk::Asked => self.get(0x100).is_some_and(|said| said != 0xFF),
            Talk::Ite => {
                if self.banked_ite && let Some(bank) = self.get(0x06) {
                    self.put(0x06, bank & 0x9F);
                }
                matches!(self.get(0x58), Some(0x90 | 0x7F))
            }
        }
    }

    pub fn base(&self) -> u16 {
        self.base
    }

    pub fn headers(&self) -> usize {
        self.headers.len()
    }

    /// How every header stands. A read. Empty when the chip can't be asked just now.
    pub fn read(&mut self) -> Vec<HeaderNow> {
        self.held(|chip| {
            if !chip.answers() {
                return Vec::new();
            }
            let headers = chip.headers.clone();
            headers
                .into_iter()
                .map(|header| {
                    let rpm = chip.speed(header);
                    // Under its own curve an ITE chip leaves an old number
                    // here that says nothing about the fan.
                    let own_curve = chip.talk == Talk::Ite && header.set.and_then(|set| chip.get(set.mode)).is_none_or(|mode| mode & 0x80 != 0);
                    let percent = header.set.filter(|_| !own_curve).and_then(|set| chip.get(set.now)).map(|now| {
                        let full = if chip.talk == Talk::Ite && !chip.fine { 127.0 } else { 255.0 };
                        (f32::from(now) * 100.0 / full).round().min(100.0) as u8
                    });
                    HeaderNow { rpm, percent, can_set: header.set.is_some() }
                })
                .collect()
        })
        .unwrap_or_default()
    }

    fn speed(&mut self, header: Header) -> Option<u16> {
        let first = self.get(header.speed)?;
        let turns = |count: u32, clock: f32, least: u32, still: u32| if count >= still { Some(0) } else if count < least { None } else { Some((clock / count as f32).round() as u16) };
        match header.how {
            Speed::Count13 => {
                let low = self.get(header.speed + 1)?;
                turns(u32::from(first) << 5 | u32::from(low & 0x1F), CLOCK, 0x15, 0x1FFF)
            }
            Speed::Count16(high) => {
                let high = self.get(high)?;
                turns(u32::from(u16::from_be_bytes([high, first])), CLOCK / 2.0, 0x40, 0xFFFF)
            }
            Speed::Plain(still) => {
                let rpm = u16::from_be_bytes([first, self.get(header.speed + 1)?]);
                // Nothing turns that fast: a place with nothing in it.
                (rpm < 20_000).then_some(if rpm > still { rpm } else { 0 })
            }
        }
    }

    /// What a header is set to now, to be put back later. A read.
    pub fn before(&mut self, header: usize) -> Option<Before> {
        let set = self.headers.get(header)?.set?;
        self.held(|chip| {
            let main = if chip.talk == Talk::Ite && header < 3 { chip.get(ITE_MAIN)? & (1 << header) } else { 0 };
            let mode = chip.get(set.mode)?;
            Some(Before { mode: set.bit.map_or(mode, |bit| mode & (1 << bit)), duty: chip.get(set.duty)?, main })
        })
        .flatten()
    }

    /// Whether the PC decides this header's speed, going by how it is set. A read.
    pub fn taken(&mut self, header: usize) -> Option<bool> {
        let set = self.headers.get(header)?.set?;
        let ite = self.talk == Talk::Ite;
        self.held(|chip| {
            let mode = chip.get(set.mode)?;
            Some(match set.bit {
                Some(bit) => mode & (1 << bit) != 0,
                None if ite => mode & 0x80 == 0,
                None => mode & 0xF0 == 0,
            })
        })
        .flatten()
    }

    /// Has a header run at this speed. Whether the chip took it.
    pub fn set(&mut self, header: usize, percent: u8) -> bool {
        let Some(set) = self.headers.get(header).and_then(|header| header.set) else { return false };
        let duty = (f32::from(percent.min(100)) * 2.55).round() as u8;
        self.held(|chip| {
            if !chip.answers() {
                return false;
            }
            let ite_low = if chip.name.contains("8689") { Some(0x7F) } else { chip.get(set.mode).map(|mode| mode & 0x7F) };
            match (chip.talk, set.bit) {
                (Talk::Ite, _) => {
                    if header < 3 {
                        let Some(main) = chip.get(ITE_MAIN) else { return false };
                        if main & (1 << header) == 0 && !chip.put(ITE_MAIN, main | (1 << header)) {
                            return false;
                        }
                    }
                    if chip.fine { ite_low.is_some_and(|mode| chip.put(set.mode, mode)) && chip.put(set.duty, duty) } else { chip.put(set.duty, duty >> 1) }
                }
                (Talk::Asked, Some(bit)) => chip.announced(set, 1 << bit, 1 << bit, duty),
                (Talk::Pages, Some(bit)) => {
                    let Some(mode) = chip.get(set.mode) else { return false };
                    chip.between(|chip| chip.put(set.mode, mode | 1 << bit) && chip.put(set.duty, duty))
                }
                _ => chip.put(set.mode, 0) && chip.put(set.duty, duty),
            }
        })
        .unwrap_or(false)
    }

    /// Puts a header back to what it was: the board decides again.
    pub fn give_back(&mut self, header: usize, before: Before) -> bool {
        let Some(set) = self.headers.get(header).and_then(|header| header.set) else { return false };
        self.held(|chip| {
            if !chip.answers() {
                return false;
            }
            match (chip.talk, set.bit) {
                (Talk::Ite, _) => {
                    let mut done = chip.put(set.mode, before.mode);
                    if chip.fine {
                        done &= chip.put(set.duty, before.duty);
                    }
                    if header < 3 && let Some(main) = chip.get(ITE_MAIN) {
                        done &= chip.put(ITE_MAIN, main & !(1 << header) | before.main);
                    }
                    done
                }
                (Talk::Asked, Some(bit)) => chip.announced(set, 1 << bit, before.mode, before.duty),
                (Talk::Pages, Some(bit)) => {
                    let Some(mode) = chip.get(set.mode) else { return false };
                    chip.between(|chip| chip.put(set.duty, before.duty) && chip.put(set.mode, mode & !(1 << bit) | before.mode))
                }
                _ => chip.put(set.duty, before.duty) && chip.put(set.mode, before.mode),
            }
        })
        .unwrap_or(false)
    }

    /// Nuvoton's with a computer of its own: a change is begun and ended.
    fn between(&mut self, change: impl FnOnce(&mut Self) -> bool) -> bool {
        self.put(ANNOUNCE, 0x80);
        std::thread::sleep(Duration::from_millis(50));
        let done = change(self);
        self.put(ANNOUNCE, 0x40);
        std::thread::sleep(Duration::from_millis(50));
        done
    }

    /// MSI's newest: a change is asked for, waited for, made, and has to
    /// be accepted.
    fn announced(&mut self, set: Set, mask: u8, mode: u8, duty: u8) -> bool {
        const LOCKED: u8 = 0x40;
        const OPEN: u8 = 0x08;
        const REFUSED: u8 = 0x10;
        const CHECKED: u8 = 0x20;
        for _ in 0..3 {
            let open = |stands: u8| stands & LOCKED == 0 && stands & OPEN != 0;
            if !self.get(STANDS).is_some_and(open) {
                if !self.until(|chip| chip.get(STANDS).is_some_and(|stands| stands & OPEN == 0) && chip.get(ANNOUNCE).is_some_and(|asked| asked & 0x80 == 0)) {
                    return false;
                }
                let Some(asked) = self.get(ANNOUNCE) else { return false };
                self.put(ANNOUNCE, asked & 0x7F | 0x80);
                std::thread::sleep(Duration::from_millis(10));
                if !self.until(|chip| chip.get(STANDS).is_some_and(open)) {
                    return false;
                }
            }
            let Some(now) = self.get(set.mode) else { return false };
            self.put(set.mode, now & !mask | mode);
            self.put(set.duty, duty);
            let Some(asked) = self.get(ANNOUNCE) else { return false };
            self.put(ANNOUNCE, asked & 0xBF | 0x40);
            std::thread::sleep(Duration::from_millis(10));
            if self.until(|chip| chip.get(STANDS).is_some_and(|stands| stands & CHECKED != 0)) && self.get(STANDS).is_some_and(|stands| stands & REFUSED == 0) {
                return true;
            }
        }
        false
    }

    fn until(&mut self, so: impl Fn(&mut Self) -> bool) -> bool {
        let since = Instant::now();
        while since.elapsed() < Duration::from_secs(1) {
            if so(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }
}

/// Lets the chip's own addresses be reached. The chip is open and the
/// part with the fans chosen.
fn unlock<P: Ports>(at: u16, ports: &mut P) {
    ports.write(at, 0x28);
    if let Some(locks) = ports.read(at + 1)
        && locks & 0x10 != 0
    {
        ports.write(at, 0x28);
        ports.write(at + 1, locks & !0x10);
    }
}

/// The real way in, through PawnIO.
#[cfg(windows)]
pub struct Real {
    driver: crate::pawnio::real::Driver,
}

#[cfg(windows)]
impl Ports for Real {
    fn hold(&mut self) -> bool {
        self.driver.hold()
    }
    fn release(&mut self) {
        self.driver.release();
    }
    fn find(&mut self) -> bool {
        self.driver.call("ioctl_find_bars", &[], false).is_some()
    }
    fn read(&mut self, port: u16) -> Option<u8> {
        self.driver.call("ioctl_pio_inb", &[port.into()], true).map(|said| said as u8)
    }
    fn write(&mut self, port: u16, value: u8) -> bool {
        self.driver.call("ioctl_pio_outb", &[port.into(), value.into()], false).is_some()
    }
}

/// The fan chips on this PC's motherboard. Empty without PawnIO, without
/// Windows' permission, or where there is none Breakerbox knows.
#[cfg(windows)]
pub fn chips(maker: &str, board: &str) -> Vec<Chip<Real>> {
    const MODULE: &[u8] = include_bytes!("../../../third_party/pawnio/modules/LpcIO.bin");
    PLACES
        .into_iter()
        .enumerate()
        .filter_map(|(slot, at)| {
            let mut driver = crate::pawnio::real::Driver::open_under(MODULE, Some(r"Global\Access_ISABUS.HTP.Method")).ok()?;
            driver.call("ioctl_select_slot", &[slot as u64], false)?;
            Chip::at(at, Real { driver }, maker, board)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    /// A made-up chip at one place, for both makers' ways of asking.
    #[derive(Default)]
    struct Made {
        ite: bool,
        paged: bool,
        base: u16,
        open: bool,
        knocks: Vec<u8>,
        setting: u8,
        settings: BTreeMap<u8, u8>,
        has: BTreeMap<u16, u8>,
        bank: u8,
        low: u8,
        wrote: Vec<(u16, u8)>,
        holds: i32,
        unlocked_touch: bool,
        found: bool,
    }

    #[derive(Clone)]
    struct Bench(Arc<Mutex<Made>>);

    impl Ports for Bench {
        fn hold(&mut self) -> bool {
            self.0.lock().unwrap().holds += 1;
            true
        }
        fn release(&mut self) {
            self.0.lock().unwrap().holds -= 1;
        }
        fn find(&mut self) -> bool {
            let mut made = self.0.lock().unwrap();
            made.found = made.open;
            made.open
        }
        fn read(&mut self, port: u16) -> Option<u8> {
            let mut made = self.0.lock().unwrap();
            made.unlocked_touch |= made.holds != 1;
            if port == 0x2F {
                return Some(if made.open { made.settings.get(&made.setting).copied().unwrap_or(0) } else { 0xFF });
            }
            (made.found && port == made.base + 6).then(|| {
                let number = if made.ite { u16::from(made.low) } else { u16::from_be_bytes([made.bank, made.low]) };
                made.has.get(&number).copied().unwrap_or(0)
            })
        }
        fn write(&mut self, port: u16, value: u8) -> bool {
            let mut made = self.0.lock().unwrap();
            made.unlocked_touch |= made.holds != 1;
            match port {
                0x2E if made.open => {
                    if value == 0xAA && !made.ite { made.open = false } else { made.setting = value }
                }
                0x2E => {
                    made.knocks.push(value);
                    let right: &[u8] = if made.ite { &[0x87, 0x01, 0x55, 0x55] } else { &[0x87, 0x87] };
                    if made.knocks.ends_with(right) {
                        made.open = true;
                        made.knocks.clear();
                    }
                }
                0x2F => {
                    let setting = made.setting;
                    if made.ite && setting == 0x02 { made.open = false } else if made.open { made.settings.insert(setting, value); }
                }
                port if made.found && port == made.base + 4 && made.paged => made.bank = value,
                port if made.found && port == made.base + 5 => made.low = value,
                port if made.found && port == made.base + 6 => {
                    if !made.ite && !made.paged && made.low == 0x4E {
                        made.bank = value;
                    } else {
                        let number = if made.ite { u16::from(made.low) } else { u16::from_be_bytes([made.bank, made.low]) };
                        made.has.insert(number, value);
                        made.wrote.push((number, value));
                    }
                }
                _ => return false,
            }
            true
        }
    }

    fn made(number: u16, ite: bool, paged: bool, has: &[(u16, u8)]) -> Bench {
        let [high, low] = number.to_be_bytes();
        let settings = [(0x20, high), (0x21, low), (0x60, 0x02), (0x61, 0x90), (0x28, 0x10)].into();
        Bench(Arc::new(Mutex::new(Made { ite, paged, base: 0x290, settings, has: has.iter().copied().collect(), ..Made::default() })))
    }

    fn chip(bench: &Bench, maker: &str, board: &str) -> Chip<Bench> {
        Chip::at(0x2E, bench.clone(), maker, board).expect("the made-up chip")
    }

    #[test]
    fn a_nuvoton_chip_is_found_read_set_and_put_back() {
        // Two fans: 1350 turns (a count of 1000 = 31 and 8) under the board's own curve, and one standing still.
        let bench = made(0xD802, false, false, &[(0x804F, 0x5C), (0x004F, 0xA3), (0x4B0, 31), (0x4B1, 8), (0x4B2, 0xFF), (0x4B3, 0x1F), (0x102, 0x40), (0x109, 0x99), (0x001, 0x80)]);
        let mut chip = chip(&bench, "ASRock", "X670E Steel Legend");
        assert_eq!((chip.name, chip.headers()), ("Nuvoton NCT6799D", 7));
        assert_eq!(bench.0.lock().unwrap().settings[&0x28], 0, "its addresses were left locked");
        assert!(bench.0.lock().unwrap().wrote.is_empty(), "looking changed something");
        let now = chip.read();
        assert_eq!((&now[0], now[1].rpm), (&HeaderNow { rpm: Some(1350), percent: Some(50), can_set: true }, Some(0)));
        assert!(bench.0.lock().unwrap().wrote.is_empty(), "reading changed something");
        let before = chip.before(0).unwrap();
        assert_eq!((before, chip.taken(0)), (Before { mode: 0x40, duty: 0x99, main: 0 }, Some(false)));
        assert!(chip.set(0, 60));
        assert_eq!((chip.taken(0), bench.0.lock().unwrap().wrote.clone()), (Some(true), vec![(0x102, 0), (0x109, 153)]));
        assert!(chip.give_back(0, before));
        let made = bench.0.lock().unwrap();
        assert_eq!((made.has[&0x102], made.has[&0x109]), (0x40, 0x99));
        assert!(!made.unlocked_touch && made.holds == 0, "the lock wasn't held once for each");
    }

    #[test]
    fn an_ite_chip_is_too_with_its_main_switch() {
        // 1000 turns: a count of 675.
        let bench = made(0x8688, true, false, &[(0x58, 0x90), (0x0D, 0xA3), (0x18, 0x02), (0x0E, 0xFF), (0x19, 0xFF), (0x13, 0x02), (0x15, 0x82), (0x63, 0x40)]);
        let mut chip = chip(&bench, "Gigabyte", "B550");
        assert_eq!((chip.name, chip.read()[0].rpm, chip.read()[1].rpm), ("ITE IT8688E", Some(1000), Some(0)));
        assert_eq!(chip.read()[0].percent, None, "its number means nothing under the board's own curve");
        let before = chip.before(0).unwrap();
        assert_eq!(before, Before { mode: 0x82, duty: 0x40, main: 0 });
        assert!(chip.set(0, 100));
        assert_eq!(chip.read()[0].percent, Some(100));
        {
            let made = bench.0.lock().unwrap();
            assert_eq!((made.has[&0x13], made.has[&0x15], made.has[&0x63]), (0x03, 0x02, 255));
        }
        assert_eq!(chip.taken(0), Some(true));
        assert!(chip.give_back(0, before));
        let made = bench.0.lock().unwrap();
        assert_eq!((made.has[&0x13], made.has[&0x15], made.has[&0x63]), (0x02, 0x82, 0x40), "the second header's switch stays");
    }

    fn kept(bench: &Bench) -> (u8, u8) {
        let made = bench.0.lock().unwrap();
        (made.has[&0xA00], made.has[&0xA28])
    }

    #[test]
    fn msis_have_a_bit_for_each_header() {
        let bench = made(0xD592, false, true, &[(0x100, 40), (0x140, 0x04), (0x141, 0xB0), (0x160, 128), (0xA00, 0x02), (0xA28, 77)]);
        let mut chip = chip(&bench, "Micro-Star International Co., Ltd.", "MAG B650 TOMAHAWK");
        assert_eq!((chip.name, chip.read()[0].rpm, chip.read()[0].percent), ("Nuvoton NCT6687D", Some(1200), Some(50)));
        let before = chip.before(0).unwrap();
        assert!(chip.set(0, 40));
        assert_eq!(kept(&bench), (0x03, 102));
        assert!(chip.give_back(0, before));
        assert_eq!(kept(&bench), (0x02, 77));
        assert!(announces("Micro-Star International Co., Ltd.", "MPG X870E CARBON WIFI") && !announces("ASUSTeK", "PROART X870E"));
    }

    #[test]
    fn nothing_there_and_a_stranger_are_left_alone() {
        for number in [0xFFFF, 0x0000, 0x1234] {
            let bench = made(number, false, false, &[]);
            assert!(Chip::at(0x2E, bench.clone(), "", "").is_none());
            assert!(bench.0.lock().unwrap().wrote.is_empty() && bench.0.lock().unwrap().holds == 0);
        }
    }

    /// Needs the user's PC: finds its chips and reads every header a few
    /// times. Changes no speed.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's motherboard through PawnIO"]
    fn board_fans_on_this_pc() {
        let mut chips = chips(&std::env::var("BREAKERBOX_BOARD_MAKER").unwrap_or_default(), &std::env::var("BREAKERBOX_BOARD").unwrap_or_default());
        println!("CHIPS {:?}", chips.iter().map(|chip| (chip.name, format!("{:#X}", chip.base), chip.headers())).collect::<Vec<_>>());
        for _ in 0..3 {
            for chip in &mut chips {
                let began = Instant::now();
                let now = chip.read();
                println!("{} in {:?}", chip.name, began.elapsed());
                for (place, header) in now.iter().enumerate() {
                    println!("  {} {:?} {:?} % set {} taken {:?} before {:?}", place + 1, header.rpm, header.percent, header.can_set, chip.taken(place), chip.before(place));
                }
            }
            std::thread::sleep(Duration::from_secs(1));
        }
        assert!(!chips.is_empty(), "no chip was found");
    }

    /// Needs the user's word each time: header 1 at 60 % for ten seconds,
    /// and then the board's again, whatever happens in between.
    #[cfg(windows)]
    #[test]
    #[ignore = "changes a fan's speed on this PC"]
    fn one_header_is_set_and_given_back_on_this_pc() {
        struct Lent {
            chip: Chip<Real>,
            before: Before,
        }
        impl Drop for Lent {
            fn drop(&mut self) {
                let back = (0..5).any(|_| {
                    let done = self.chip.give_back(0, self.before) && self.chip.taken(0) == Some(false);
                    if !done {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    done
                });
                println!("GIVEN BACK {back}, now {:?}", self.chip.before(0));
            }
        }
        let mut chip = chips("", "").into_iter().next().expect("a chip");
        assert_eq!(chip.taken(0), Some(false), "somebody else has the header");
        let say = |chip: &mut Chip<Real>, when: &str| {
            let now = chip.read().into_iter().next().expect("header 1");
            println!("{when}: {:?} RPM, {:?} %", now.rpm, now.percent);
            now
        };
        for _ in 0..3 {
            say(&mut chip, "before");
            std::thread::sleep(Duration::from_secs(1));
        }
        let before = chip.before(0).expect("how it was");
        println!("WAS {before:?}");
        let mut lent = Lent { chip, before };
        assert!(lent.chip.set(0, 60), "it wasn't taken");
        for second in 1..=10 {
            std::thread::sleep(Duration::from_secs(1));
            let now = say(&mut lent.chip, &format!("at 60 %, second {second}"));
            // A pump or fan that all but stops is given back right away.
            assert!(now.rpm.is_some_and(|rpm| rpm > 400), "it nearly stopped");
        }
        println!("TAKEN {:?}", lent.chip.taken(0));
        drop(lent);
        let mut chip = chips("", "").into_iter().next().expect("a chip");
        for _ in 0..8 {
            say(&mut chip, "after");
            std::thread::sleep(Duration::from_secs(1));
        }
        assert_eq!(chip.taken(0), Some(false), "the board doesn't have it back");
    }
}
