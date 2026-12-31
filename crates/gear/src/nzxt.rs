//! NZXT's coolers and fan controllers: how fast the pump and the fans
//! turn, how warm the liquid is, the speeds they are given, and their
//! lights.
//!
//! How they are spoken to is known from the open projects liquidctl
//! (GPL-3.0-or-later) and OpenRGB (GPL-2.0-or-later), read 2026-12-27;
//! the code is Breakerbox's own. Nothing here has met a real one yet.
//!
//! A Kraken is given a line over the liquid's temperature and not one
//! speed: the speed asked for, and full from `LIQUID_HOT` up. It keeps
//! to that by itself, so a pump is never left slow on hot liquid.

use crate::{Kind, Lit, Wire};

pub const VENDOR: u16 = 0x1E71;
/// From here up a Kraken's pump and fans run at full by themselves.
pub const LIQUID_HOT: u8 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Talk {
    /// Smart Device V1 and Grid+ V3: one report for each fan in turn.
    First,
    /// Smart Device V2 and the RGB & Fan Controllers.
    Second,
    /// Kraken X: a pump, and it reports by itself.
    KrakenX,
    /// Kraken Z and later: a pump and fans, asked each time. The bytes that name them differ.
    KrakenZ,
    Kraken2023,
}

type Row = (u16, &'static str, Talk, u8);

/// Product, name, how it is spoken to, and its fans.
#[rustfmt::skip]
const KNOWN: &[Row] = &[
    (0x1714, "NZXT Smart Device", Talk::First, 3),
    (0x1711, "NZXT Grid+ V3", Talk::First, 6),
    (0x2006, "NZXT Smart Device V2", Talk::Second, 3),
    (0x200D, "NZXT Smart Device V2", Talk::Second, 3),
    (0x200F, "NZXT Smart Device V2", Talk::Second, 3),
    (0x2009, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x200E, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x2010, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x2011, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x2019, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x201F, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x2020, "NZXT RGB & Fan Controller", Talk::Second, 3),
    (0x2007, "NZXT Kraken X", Talk::KrakenX, 0),
    (0x2014, "NZXT Kraken X", Talk::KrakenX, 0),
    (0x3008, "NZXT Kraken Z", Talk::KrakenZ, 1),
    (0x300C, "NZXT Kraken Elite", Talk::Kraken2023, 1),
    (0x300E, "NZXT Kraken", Talk::Kraken2023, 1),
    (0x3012, "NZXT Kraken Elite RGB", Talk::Kraken2023, 1),
    (0x3014, "NZXT Kraken Plus", Talk::Kraken2023, 1),
];

/// Whether this is an NZXT device that turns something.
pub fn turns(vid: u16, pid: u16) -> bool {
    vid == VENDOR && KNOWN.iter().any(|row| row.0 == pid)
}

/// One fan, or the pump.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turning {
    pub pump: bool,
    /// Counted from 0; a pump is 0 and a Kraken's fans are 1.
    pub place: u8,
    pub rpm: Option<u16>,
}

pub struct Nzxt {
    wire: Box<dyn Wire>,
    row: &'static Row,
    all: Vec<Turning>,
    pub liquid: Option<f32>,
}

fn padded(size: usize, start: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0u8; size.max(start.len())];
    bytes[..start.len()].copy_from_slice(start);
    bytes
}

impl Nzxt {
    /// Asks it to say how it is doing twice a second. No speed is changed.
    pub fn new(pid: u16, wire: Box<dyn Wire>) -> Result<Nzxt, String> {
        let row = KNOWN.iter().find(|row| row.0 == pid).ok_or("not a device Breakerbox knows")?;
        let kraken = matches!(row.2, Talk::KrakenX | Talk::KrakenZ | Talk::Kraken2023);
        let mut all: Vec<Turning> = Vec::new();
        if kraken {
            all.push(Turning { pump: true, place: 0, rpm: None });
        }
        all.extend((0..row.3).map(|fan| Turning { pump: false, place: fan + u8::from(kraken), rpm: None }));
        let mut nzxt = Nzxt { wire, row, all, liquid: None };
        let start: &[&[u8]] = match row.2 {
            Talk::First => &[&[0x01, 0x5C], &[0x01, 0x5D]],
            Talk::Second => &[&[0x60, 0x02, 0x01, 0xE8, 1, 0x01, 0xE8, 1], &[0x60, 0x03]],
            _ => &[&[0x70, 0x02, 0x01, 0xB8, 1], &[0x70, 0x01]],
        };
        for one in start {
            nzxt.say(one)?;
        }
        Ok(nzxt)
    }

    pub fn name(&self) -> &'static str {
        self.row.1
    }

    /// The pump and the fans, as last heard.
    pub fn turning(&self) -> &[Turning] {
        &self.all
    }

    fn say(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.wire.write(&padded(if self.row.2 == Talk::First { 65 } else { 64 }, bytes))
    }

    /// Takes in what it says of itself. Waits for a report, half a second at most each.
    pub fn hear(&mut self) -> Result<(), String> {
        if matches!(self.row.2, Talk::KrakenZ | Talk::Kraken2023) {
            self.say(&[0x74, 0x01])?;
        }
        // The first kind tells of one fan at a time.
        let times = if self.row.2 == Talk::First { usize::from(self.row.3) } else { 2 };
        for _ in 0..times {
            match self.wire.read()? {
                Some(report) => self.take_in(&report),
                None => break,
            }
        }
        Ok(())
    }

    fn take_in(&mut self, report: &[u8]) {
        let byte = |at: usize| report.get(at).copied().unwrap_or(0);
        let two = |low: usize| u16::from_le_bytes([byte(low), byte(low + 1)]);
        match (self.row.2, byte(0), byte(1)) {
            (Talk::First, ..) => {
                let fan = usize::from(byte(15) >> 4);
                if let Some(one) = self.all.get_mut(fan) {
                    one.rpm = Some(u16::from_be_bytes([byte(3), byte(4)]));
                }
            }
            (Talk::Second, 0x67, 0x02) => {
                for (at, one) in self.all.iter_mut().enumerate() {
                    // 0 where nothing is plugged in.
                    one.rpm = (byte(16 + at) != 0).then(|| two(24 + at * 2));
                }
            }
            (Talk::KrakenX | Talk::KrakenZ | Talk::Kraken2023, 0x75, 0x01 | 0x02) => {
                // Both bytes full is its own way of saying it doesn't know.
                self.liquid = (two(15) != 0xFFFF).then(|| f32::from(byte(15)) + f32::from(byte(16)) / 10.0);
                for one in &mut self.all {
                    one.rpm = Some(two(if one.pump { 17 } else { 23 }));
                }
            }
            _ => {}
        }
    }

    /// Gives one of them a speed, in percent.
    pub fn give(&mut self, place: u8, percent: u8) -> Result<(), String> {
        let percent = percent.min(100);
        match self.row.2 {
            Talk::First => self.say(&[0x02, 0x4D, place, 0, percent]),
            Talk::Second => {
                let mut bytes = vec![0x62, 0x01, 1 << place, 0, 0, 0];
                bytes[3 + usize::from(place).min(2)] = percent;
                self.say(&bytes)
            }
            how => {
                let pump = place == 0;
                let named: [u8; 3] = match (how, pump) {
                    (Talk::Kraken2023, true) => [1, 1, 0],
                    (Talk::Kraken2023, false) => [2, 1, 1],
                    (_, true) => [1, 0, 0],
                    (_, false) => [2, 0, 0],
                };
                let least = if pump { 20 } else { 0 };
                let mut bytes = vec![0x72, named[0], named[1], named[2]];
                bytes.extend((20..=59).map(|liquid| if liquid >= LIQUID_HOT { 100 } else { percent.max(least) }));
                self.say(&bytes)
            }
        }
    }

    /// Before Breakerbox lets go: speeds that are safe with nothing
    /// watching. These have no way back to a setting of their own.
    pub fn leave(&mut self) {
        let places: Vec<(u8, bool)> = self.all.iter().map(|one| (one.place, one.pump)).collect();
        for (place, pump) in places {
            let _ = self.give(place, if pump { 80 } else { 60 });
        }
    }
}

impl crate::Turns for Nzxt {
    fn name(&self) -> &str {
        self.row.1
    }

    fn turning(&self) -> &[Turning] {
        &self.all
    }

    fn liquid(&self) -> Option<f32> {
        self.liquid
    }

    fn listen(&mut self) -> Result<(), String> {
        self.hear()
    }

    fn set(&mut self, place: u8, percent: u8) -> Result<(), String> {
        self.give(place, percent)
    }

    fn leave_safe(&mut self) {
        self.leave();
    }
}

/// How many lights each thing has that can hang on a channel, by the number NZXT gives it.
fn lights_of(thing: u8) -> usize {
    match thing {
        0x01 | 0x04 | 0x0A => 10,
        0x02 | 0x05 | 0x0B | 0x0C | 0x10 | 0x17 | 0x18 | 0x19 => 8,
        0x06 => 6,
        0x08 => 14,
        0x09 => 15,
        0x11 => 1,
        0x13 | 0x14 => 18,
        0x15 | 0x16 => 20,
        0x1C => 16,
        0x1D..=0x1F | 0x2A => 24,
        _ => 0,
    }
}

/// Product, name, and its channels for lights. (The Kraken Plus takes
/// its colors another way, and is left out.)
#[rustfmt::skip]
const LIT: &[(u16, &str, u8)] = &[
    (0x2001, "NZXT HUE 2", 4), (0x2002, "NZXT HUE 2 Ambient", 2),
    (0x2005, "NZXT motherboard", 2), (0x200B, "NZXT motherboard", 2),
    (0x2006, "NZXT Smart Device V2", 2), (0x200D, "NZXT Smart Device V2", 2), (0x200F, "NZXT Smart Device V2", 2),
    (0x2007, "NZXT Kraken X", 3), (0x2014, "NZXT Kraken X", 3), (0x3012, "NZXT Kraken Elite RGB", 2),
    (0x2009, "NZXT RGB & Fan Controller", 2), (0x2010, "NZXT RGB & Fan Controller", 2), (0x200E, "NZXT RGB & Fan Controller", 2),
    (0x2011, "NZXT RGB & Fan Controller", 6), (0x2019, "NZXT RGB & Fan Controller", 6), (0x2020, "NZXT RGB & Fan Controller", 6),
    (0x201F, "NZXT RGB & Fan Controller", 6), (0x2022, "NZXT RGB & Fan Controller", 6),
];

pub fn lit(vid: u16, pid: u16) -> bool {
    vid == VENDOR && LIT.iter().any(|row| row.0 == pid)
}

/// An NZXT device's lights.
pub struct Lights {
    wire: Box<dyn Wire>,
    name: &'static str,
    /// The lights on each channel.
    counts: Vec<usize>,
    spots: Vec<(f32, f32)>,
}

impl Lights {
    pub fn new(pid: u16, mut wire: Box<dyn Wire>) -> Result<Lights, String> {
        let row = LIT.iter().find(|row| row.0 == pid).ok_or("not a device Breakerbox knows")?;
        wire.write(&padded(64, &[0x20, 0x03]))?;
        // Among what it says by itself, the answer.
        let said = (0..12).find_map(|_| wire.read().ok().flatten().filter(|said| said.starts_with(&[0x21, 0x03]))).ok_or("it didn't say what it has")?;
        let mut counts = Vec::new();
        let mut spots = Vec::new();
        for channel in 0..usize::from(row.2) {
            let things: Vec<usize> = (0..6).map(|at| lights_of(said.get(0x0F + channel * 6 + at).copied().unwrap_or(0))).filter(|lights| *lights > 0).collect();
            // Each thing gets the whole of an effect across it.
            let all: Vec<(f32, f32)> = things.iter().flat_map(|lights| (0..*lights).map(move |at| (at as f32 / (*lights - 1).max(1) as f32, 0.5))).take(40).collect();
            counts.push(all.len());
            spots.extend(all);
        }
        if spots.is_empty() { Err("it has no lights".to_string()) } else { Ok(Lights { wire, name: row.1, counts, spots }) }
    }
}

impl Lit for Lights {
    fn name(&self) -> &str {
        self.name
    }

    fn kind(&self) -> Kind {
        Kind::Other
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let mut from = 0;
        for (channel, count) in self.counts.iter().enumerate().filter(|(_, count)| **count > 0) {
            let own = colors.get(from..from + count).ok_or("too few colors")?;
            from += count;
            // Green first, twenty at a time, and then the word to show them.
            for (group, some) in own.chunks(20).enumerate() {
                let bytes: Vec<u8> = [0x22, 0x10 | group as u8, 1 << channel, 0].into_iter().chain(some.iter().flat_map(|[red, green, blue]| [*green, *red, *blue])).collect();
                self.wire.write(&padded(64, &bytes))?;
            }
            self.wire.write(&padded(64, &[0x22, 0xA0, 1 << channel, 0, 0x01, 0, 0, 0x28, 0, 0, 0x80, 0, 0x32, 0, 0, 0x01]))?;
        }
        Ok(())
    }

    fn pace(&self) -> u64 {
        100
    }
}

#[cfg(test)]
mod tests {
    use crate::Turns;
    use super::*;
    use crate::pretend::{answering, bench};

    #[test]
    fn a_kraken_says_how_it_is_and_never_runs_slow_on_hot_liquid() {
        let mut report = vec![0u8; 64];
        (report[0], report[1], report[15], report[16]) = (0x75, 0x01, 33, 4);
        report[17..19].copy_from_slice(&2150u16.to_le_bytes());
        report[23..25].copy_from_slice(&900u16.to_le_bytes());
        let (wire, bench) = answering(&[&report]);
        let mut kraken = Nzxt::new(0x3008, wire).unwrap();
        kraken.listen().unwrap();
        assert_eq!((kraken.liquid, kraken.turning().iter().map(|one| (one.pump, one.rpm)).collect::<Vec<_>>()), (Some(33.4), vec![(true, Some(2150)), (false, Some(900))]));
        kraken.set(0, 5).unwrap();
        kraken.set(1, 45).unwrap();
        let sent = bench.written();
        let (pump, fan) = (&sent[sent.len() - 2], &sent[sent.len() - 1]);
        assert_eq!((&pump[..5], pump[4 + 29], pump[4 + 30], pump[43]), (&[0x72, 1, 0, 0, 20][..], 20, 100, 100), "a pump is never under 20, and full at 50 degrees");
        assert_eq!((&fan[..5], fan.len()), (&[0x72, 2, 0, 0, 45][..], 64));
    }

    #[test]
    fn a_fan_controller_tells_what_is_plugged_in_and_sets_one_fan_at_a_time() {
        let mut report = vec![0u8; 64];
        (report[0], report[1], report[16], report[18]) = (0x67, 0x02, 2, 1);
        report[24..26].copy_from_slice(&1200u16.to_le_bytes());
        report[28..30].copy_from_slice(&800u16.to_le_bytes());
        let (wire, bench) = answering(&[&report]);
        let mut hub = Nzxt::new(0x2009, wire).unwrap();
        hub.listen().unwrap();
        assert_eq!(hub.turning().iter().map(|one| one.rpm).collect::<Vec<_>>(), [Some(1200), None, Some(800)]);
        hub.set(2, 70).unwrap();
        assert_eq!(bench.written().last().unwrap()[..6], [0x62, 0x01, 4, 0, 0, 70]);
        // The first kind tells of its fans one by one.
        let mut second = vec![0u8; 21];
        (second[3], second[4], second[15]) = (0x03, 0xE8, 0x11);
        let (wire, bench) = answering(&[&second]);
        let mut old = Nzxt::new(0x1714, wire).unwrap();
        old.listen().unwrap();
        assert_eq!(old.turning()[1].rpm, Some(1000));
        old.leave_safe();
        assert_eq!((bench.written().last().unwrap()[..5].to_vec(), bench.written().last().unwrap().len()), (vec![0x02, 0x4D, 2, 0, 60], 65));
    }

    #[test]
    fn its_lights_are_counted_from_what_hangs_on_it() {
        let mut said = vec![0u8; 64];
        // A header with two fans of 18, the ring and the logo.
        (said[0], said[1], said[15], said[16], said[21], said[27]) = (0x21, 0x03, 0x13, 0x13, 0x10, 0x11);
        let (wire, bench) = answering(&[&[0x75, 0x01], &said]);
        let mut lights = Lights::new(0x2007, wire).unwrap();
        assert_eq!(lights.spots().len(), 36 + 8 + 1);
        lights.show(&[[1, 2, 3]; 45]).unwrap();
        let sent = bench.written();
        assert_eq!((sent.len(), &sent[1][..7], &sent[2][..4], &sent[3][..3]), (8, &[0x22, 0x10, 1, 0, 2, 1, 3][..], &[0x22, 0x11, 1, 0][..], &[0x22, 0xA0, 1][..]));
        assert!(Lights::new(0x2007, bench_silent()).is_err());
    }

    fn bench_silent() -> Box<dyn Wire> {
        bench().0
    }
}
