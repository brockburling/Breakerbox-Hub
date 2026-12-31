//! Corsair's fan hubs that aren't the iCUE LINK one: the Commander Pro
//! (and the Obsidian 1000D's built-in one), and the Commander Core,
//! Core XT and ST. Their fans' speeds, and for the Core family the
//! lights too, since those go dark in the mode the speeds are set in.
//!
//! How they are spoken to is known from the open projects liquidctl
//! (GPL-3.0-or-later) and OpenLinkHub (GPL-3.0-or-later), read
//! 2026-12-30; the code is Breakerbox's own. None was tried on a real one.

use crate::nzxt::Turning;
use crate::{Turns, Wire};
use std::sync::Mutex;

pub const VENDOR: u16 = 0x1B1C;

/// One device at a time is asked something and answers: the Commander
/// Pro's lights and its fans are spoken to by two ways into the same
/// device, and an answer says nothing of what it answers.
static TALK: Mutex<()> = Mutex::new(());

/// Sends a message and gives the answer to it. What the device said before, to anyone, is thrown away first.
pub fn ask(wire: &mut dyn Wire, report: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let _turn = TALK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    wire.flush();
    wire.write(report)?;
    wire.read()
}

/// Product, name, and how it is spoken to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Talk {
    Pro,
    /// Whether its first place is a pump; where its lights' list starts in an answer; its first and last port for lights.
    /// The XT has a port for a hub of more lights before its own six: it is left unused.
    Core { pump: bool, lights_at: usize, ports: (u8, u8) },
}

const KNOWN: [(u16, &str, Talk); 5] = [
    (0x0C10, "Corsair Commander Pro", Talk::Pro),
    (0x1D00, "Corsair Obsidian 1000D", Talk::Pro),
    (0x0C1C, "Corsair Commander Core", Talk::Core { pump: true, lights_at: 7, ports: (0, 6) }),
    (0x0C32, "Corsair Commander Core", Talk::Core { pump: true, lights_at: 7, ports: (0, 6) }),
    (0x0C2A, "Corsair Commander Core XT", Talk::Core { pump: false, lights_at: 11, ports: (1, 6) }),
];

/// Whether this is one of them.
pub fn turns(vid: u16, pid: u16) -> bool {
    vid == VENDOR && KNOWN.iter().any(|row| row.0 == pid)
}

/// Opens one: `size` is how long its messages are, as Windows says (with the leading byte).
pub fn open(pid: u16, size: usize, wire: Box<dyn Wire>) -> Result<Box<dyn Turns>, String> {
    let row = KNOWN.iter().find(|row| row.0 == pid).ok_or("not a device Breakerbox knows")?;
    Ok(match row.2 {
        Talk::Pro => Box::new(Pro::new(row.1, wire)?),
        Talk::Core { pump, lights_at, ports } => Box::new(Core::new(row.1, size, pump, lights_at, ports, wire)?),
    })
}

fn report(size: usize, bytes: &[u8]) -> Vec<u8> {
    let mut report = vec![0u8; size.max(bytes.len() + 1)];
    report[1..=bytes.len()].copy_from_slice(bytes);
    report
}

/// The Commander Pro: six fans, each asked for its speed and told its share of full speed.
struct Pro {
    name: &'static str,
    wire: Box<dyn Wire>,
    all: Vec<Turning>,
}

impl Pro {
    fn new(name: &'static str, wire: Box<dyn Wire>) -> Result<Pro, String> {
        let mut pro = Pro { name, wire, all: Vec::new() };
        // Which places have a fan: 0 for none, 1 and 2 for the two kinds of fan.
        let modes = pro.ask(&[0x20])?;
        pro.all = (0..6u8).filter(|fan| modes.get(2 + usize::from(*fan)).is_some_and(|mode| matches!(mode, 1 | 2))).map(|place| Turning { pump: false, place, rpm: None }).collect();
        if pro.all.is_empty() {
            return Err("no fan is plugged into it".into());
        }
        Ok(pro)
    }

    fn ask(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        let answer = ask(&mut *self.wire, &report(65, bytes))?.ok_or("it didn't answer")?;
        // Its first word is 0 when it did as asked.
        if answer.get(1) != Some(&0) {
            return Err("it said no".into());
        }
        Ok(answer)
    }
}

impl Turns for Pro {
    fn name(&self) -> &str {
        self.name
    }

    fn turning(&self) -> &[Turning] {
        &self.all
    }

    fn listen(&mut self) -> Result<(), String> {
        for at in 0..self.all.len() {
            let answer = self.ask(&[0x21, self.all[at].place])?;
            self.all[at].rpm = Some(u16::from_be_bytes([answer.get(2).copied().unwrap_or(0), answer.get(3).copied().unwrap_or(0)]));
        }
        Ok(())
    }

    fn set(&mut self, place: u8, percent: u8) -> Result<(), String> {
        self.ask(&[0x23, place, percent.min(100)]).map(|_| ())
    }

    /// It has no way back to a setting of its own: speeds that are safe with nothing watching.
    fn leave_safe(&mut self) {
        let places: Vec<u8> = self.all.iter().map(|one| one.place).collect();
        for place in places {
            let _ = self.set(place, 60);
        }
    }

    fn pace(&self) -> u64 {
        1000
    }
}

/// The Commander Core family. While Breakerbox runs it, it is in the
/// mode in which a program says everything: speeds and lights. Let go
/// of, it is back in its own mode, with the speeds and lights kept in it.
struct Core {
    name: &'static str,
    wire: Box<dyn Wire>,
    size: usize,
    pump: bool,
    all: Vec<Turning>,
    liquid: Option<f32>,
    /// How many lights are on each port that has any.
    lights: Vec<usize>,
}

const OPEN: [u8; 2] = [0x0D, 0x01];
const CLOSE: [u8; 3] = [0x05, 0x01, 0x01];
const READ: [u8; 2] = [0x08, 0x01];
const WRITE: [u8; 2] = [0x06, 0x01];
const SPEEDS: u8 = 0x17;
const SET_SPEEDS: u8 = 0x18;
const FANS: u8 = 0x1A;
const PORTS: u8 = 0x1E;
const LIGHTS: u8 = 0x20;
const HEAT: u8 = 0x21;
const COLORS: u8 = 0x22;

/// Corsair's number for what is on a port for lights, by how many lights it has: a kind of fan, a strip, or a pump's cap.
fn kind_of(lights: usize) -> Option<u8> {
    Some(match lights {
        4 => 3,
        8 => 5,
        10 => 1,
        12 => 4,
        16 => 2,
        21 | 24 | 29 => 8,
        34 => 6,
        _ => return None,
    })
}

impl Core {
    fn new(name: &'static str, size: usize, pump: bool, lights_at: usize, ports: (u8, u8), wire: Box<dyn Wire>) -> Result<Core, String> {
        let mut core = Core { name, wire, size: size.max(65), pump, all: Vec::new(), liquid: None, lights: Vec::new() };
        // Which places have something: before anything is changed, and without the mode being changed.
        core.say(&[0x01, 0x03, 0x00, 0x02], &[])?;
        let made = core.set_up(lights_at, ports);
        if made.is_err() {
            core.leave_safe();
        }
        made.map(|()| core)
    }

    fn set_up(&mut self, lights_at: usize, ports: (u8, u8)) -> Result<(), String> {
        let fans = self.read(FANS)?;
        let count = usize::from(fans.get(6).copied().unwrap_or(0)).min(8);
        // 7: there and turning. 2: there, standing still.
        self.all = (0..count).filter(|at| matches!(fans.get(7 + at), Some(7 | 2))).map(|at| Turning { pump: self.pump && at == 0, place: at as u8, rpm: None }).collect();
        if self.all.is_empty() {
            return Err("nothing is plugged into it".into());
        }
        // The ports for lights are woken, which takes it half a second, and then say what is on them.
        for port in ports.0..=ports.1 {
            self.say(&[0x14, port, 0x01], &[])?;
        }
        #[cfg(not(test))]
        std::thread::sleep(std::time::Duration::from_millis(500));
        let lights = self.read(LIGHTS)?;
        // What is on each port: how many lights, where it says (2) that something is there and Breakerbox knows the kind by its count.
        let on_port: Vec<Option<(usize, u8)>> = (0..=usize::from(ports.1 - ports.0))
            .map(|port| {
                let at = lights_at + port * 4;
                let two = |at: usize| Some(u16::from_le_bytes([*lights.get(at)?, *lights.get(at + 1)?]));
                let count = (two(at)? == 2).then(|| two(at + 2)).flatten().map(usize::from)?;
                Some((count, kind_of(count)?))
            })
            .collect();
        self.lights = on_port.iter().flatten().map(|(count, _)| *count).collect();
        // Colors go by a way in of their own, opened once.
        self.say(&CLOSE, &[COLORS])?;
        self.say(&[0x0D, 0x00], &[COLORS])?;
        // Each port is told what is on it, or that nothing is: the colors then go to the lights in that order.
        let mut told = vec![0x0D, 0x00, 0x07];
        if ports.0 > 0 {
            told.push(0);
        }
        for port in &on_port {
            match port {
                Some((_, kind)) => told.extend([1, *kind]),
                None => told.push(0),
            }
        }
        self.write(PORTS, &Core::framed(None, &told))?;
        Ok(())
    }

    fn say(&mut self, command: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0x08];
        bytes.extend_from_slice(command);
        bytes.extend_from_slice(data);
        self.wire.flush();
        self.wire.write(&report(self.size, &bytes))?;
        // An answer starts with 0 and says what it answers.
        for _ in 0..4 {
            match self.wire.read()? {
                Some(answer) if answer.get(1) == Some(&0) && answer.get(2) == command.first() => return Ok(answer),
                Some(_) => continue,
                None => break,
            }
        }
        Err("it didn't answer".into())
    }

    /// Asks for one of the lists it keeps.
    fn read(&mut self, list: u8) -> Result<Vec<u8>, String> {
        self.say(&CLOSE, &[list])?;
        self.say(&OPEN, &[list])?;
        let answer = self.say(&READ, &[list]);
        self.say(&CLOSE, &[list])?;
        answer
    }

    /// Writes into one of its lists, and gives what it said to that.
    fn write(&mut self, list: u8, framed: &[u8]) -> Result<Vec<u8>, String> {
        self.say(&CLOSE, &[list])?;
        self.say(&OPEN, &[list])?;
        let answer = self.say(&WRITE, framed);
        self.say(&CLOSE, &[list])?;
        answer
    }

    /// What goes into one of its lists: how long, the kind of thing where the list has kinds, and the thing.
    fn framed(kind: Option<[u8; 2]>, data: &[u8]) -> Vec<u8> {
        let mut bytes = ((data.len() + kind.map_or(0, |kind| kind.len())) as u16).to_le_bytes().to_vec();
        bytes.extend_from_slice(&[0, 0]);
        bytes.extend(kind.into_iter().flatten());
        bytes.extend_from_slice(data);
        bytes
    }
}

impl Turns for Core {
    fn name(&self) -> &str {
        self.name
    }

    fn turning(&self) -> &[Turning] {
        &self.all
    }

    fn liquid(&self) -> Option<f32> {
        self.liquid
    }

    fn listen(&mut self) -> Result<(), String> {
        let speeds = self.read(SPEEDS)?;
        for one in &mut self.all {
            let at = 7 + usize::from(one.place) * 2;
            one.rpm = speeds.get(at..at + 2).map(|two| u16::from_le_bytes([two[0], two[1]]));
        }
        if self.pump {
            // The first of its temperatures is the liquid's: a 0 says it is known, then tenths of a degree.
            let heat = self.read(HEAT)?;
            self.liquid = heat.get(7..10).filter(|first| first[0] == 0).map(|first| f32::from(u16::from_le_bytes([first[1], first[2]])) / 10.0).filter(|celsius| (5.0..100.0).contains(celsius));
        }
        Ok(())
    }

    fn set(&mut self, place: u8, percent: u8) -> Result<(), String> {
        // One place, at a share of full speed (the 0), so many percent.
        let wanted = Core::framed(Some([0x07, 0x00]), &[1, place, 0, percent.min(100), 0]);
        let mut done = self.write(SET_SPEEDS, &wanted);
        // Said again where it wasn't taken.
        for _ in 0..3 {
            if done.as_ref().is_ok_and(|answer| answer.get(3) == Some(&0)) {
                break;
            }
            #[cfg(not(test))]
            std::thread::sleep(std::time::Duration::from_millis(100));
            done = self.write(SET_SPEEDS, &wanted);
        }
        done.map(|_| ())
    }

    /// Its own mode again: it goes by the speeds and lights kept in it.
    fn leave_safe(&mut self) {
        let _ = self.say(&[0x01, 0x03, 0x00, 0x01], &[]);
    }

    fn pace(&self) -> u64 {
        1000
    }

    fn lights(&self) -> &[usize] {
        &self.lights
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let flat: Vec<u8> = colors.iter().flatten().copied().collect();
        let framed = Core::framed(Some([0x12, 0x00]), &flat);
        // As much as fits in a message at a time: the first says it is the start, the rest that they go on.
        for (number, piece) in framed.chunks(self.size - 4).enumerate() {
            self.say(if number == 0 { &[0x06, 0x00] } else { &[0x07, 0x00] }, piece)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{answering, bench};

    #[test]
    fn the_commander_pro_is_asked_each_fans_speed_and_told_its_share() {
        assert!(turns(VENDOR, 0x0C10) && !turns(VENDOR, 0x0C3F) && !turns(0x1E71, 0x0C10));
        // Fans on the first and the third place; then 1200 and 900 turns a minute.
        let (wire, said) = answering(&[&[0, 0, 2, 0, 1, 0, 0, 0], &[0, 0, 0x04, 0xB0], &[0, 0, 0x03, 0x84], &[0, 0], &[0, 0], &[0, 0]]);
        let mut pro = open(0x0C10, 65, wire).unwrap();
        assert_eq!((pro.name(), pro.turning().len(), pro.liquid(), pro.lights().len()), ("Corsair Commander Pro", 2, None, 0));
        pro.listen().unwrap();
        assert_eq!(pro.turning().iter().map(|one| (one.place, one.rpm)).collect::<Vec<_>>(), [(0, Some(1200)), (2, Some(900))]);
        pro.set(2, 140).unwrap();
        pro.leave_safe();
        let sent = said.written();
        assert_eq!((sent[0].len(), &sent[0][..3], &sent[2][..3]), (65, &[0, 0x20, 0][..], &[0, 0x21, 2][..]));
        assert_eq!((&sent[3][..4], &sent[4][..4], &sent[5][..4]), (&[0, 0x23, 2, 100][..], &[0, 0x23, 0, 60][..], &[0, 0x23, 2, 60][..]));
        // One with no fan on it, or that says nothing, isn't taken.
        assert!(open(0x0C10, 65, answering(&[&[0, 0, 0, 0, 0, 0, 0, 0]]).0).is_err() && open(0x0C10, 65, bench().0).is_err());
    }

    /// What a Commander Core says to each message of a start: every answer starts with 0 and the message's first word.
    fn core_answers(lists: &[(u8, &[u8])]) -> Vec<Vec<u8>> {
        let plain = |word: u8| vec![0, 0, word, 0];
        let mut answers = vec![plain(0x01)];
        let read = |list: u8| {
            let said = lists.iter().find(|(has, _)| *has == list).map_or(&[][..], |(_, said)| said);
            let mut answer = vec![0, 0, 0x08, 0, 0, 0];
            answer.extend_from_slice(said);
            vec![plain(0x05), plain(0x0D), answer, plain(0x05)]
        };
        answers.extend(read(FANS));
        answers.extend((0..7).map(|_| plain(0x14)));
        answers.extend(read(LIGHTS));
        answers.extend([plain(0x05), plain(0x0D)]);
        // The ports being told what is on them.
        answers.extend([plain(0x05), plain(0x0D), plain(0x06), plain(0x05)]);
        answers
    }

    #[test]
    fn the_commander_core_is_run_in_the_programs_mode_and_given_back_in_its_own() {
        // A pump and two fans, the third place empty; 29 lights on the pump and 8 on the first fan, and on the next port something Breakerbox doesn't know.
        let mut lights = vec![7u8];
        lights.extend([2, 0, 29, 0, 2, 0, 8, 0, 3, 0, 0, 0, 2, 0, 7, 0]);
        let mut answers = core_answers(&[(FANS, &[4, 7, 7, 1, 2]), (LIGHTS, &lights)]);
        // Then a listen: speeds and the liquid's temperature (31.5 degrees).
        let plain = |word: u8| vec![0, 0, word, 0];
        for said in [&[4u8, 0x60, 0x09, 0xB0, 0x04, 0, 0, 0, 0][..], &[2, 0, 0x3B, 0x01, 1, 0, 0][..]] {
            let mut answer = vec![0, 0, 0x08, 0, 0, 0];
            answer.extend_from_slice(said);
            answers.extend([plain(0x05), plain(0x0D), answer, plain(0x05)]);
        }
        // A speed taken at once, colors in two pieces, and the word to go back.
        answers.extend([plain(0x05), plain(0x0D), plain(0x06), plain(0x05), plain(0x06), plain(0x07), plain(0x01)]);
        let answers: Vec<&[u8]> = answers.iter().map(Vec::as_slice).collect();
        let (wire, bench) = answering(&answers);
        let mut core = open(0x0C1C, 97, wire).unwrap();
        assert_eq!(core.turning().iter().map(|one| (one.pump, one.place)).collect::<Vec<_>>(), [(true, 0), (false, 1), (false, 3)]);
        assert_eq!(core.lights(), [29, 8]);
        core.listen().unwrap();
        assert_eq!((core.turning()[0].rpm, core.turning()[1].rpm, core.turning()[2].rpm, core.liquid()), (Some(2400), Some(1200), Some(0), Some(31.5)));
        core.set(1, 55).unwrap();
        core.show(&[[1, 2, 3]; 37]).unwrap();
        core.leave_safe();
        let sent = bench.written();
        assert_eq!((sent[0].len(), &sent[0][..6]), (97, &[0, 0x08, 0x01, 0x03, 0x00, 0x02][..]), "the program's mode first");
        // The ports: a pump's cap, an eight-light fan, and nothing on the five others.
        let ports = sent.iter().position(|message| message[2..4] == WRITE).unwrap();
        assert_eq!((&sent[ports - 1][2..5], &sent[ports][4..20]), (&[0x0D, 0x01, PORTS][..], &[12, 0, 0, 0, 0x0D, 0x00, 0x07, 1, 8, 1, 5, 0, 0, 0, 0, 0][..]));
        let set = sent.iter().rposition(|message| message[2..4] == WRITE).unwrap();
        assert_eq!(&sent[set][4..15], &[7, 0, 0, 0, 0x07, 0x00, 1, 1, 0, 55, 0][..]);
        // 37 lights are 111 bytes and 6 before them: 93 in the first message, the rest in the next.
        assert_eq!((&sent[set + 2][2..10], &sent[set + 3][2..4], sent[set + 3][4 + 23], sent[set + 3][4 + 24]), (&[0x06, 0x00, 113, 0, 0, 0, 0x12, 0x00][..], &[0x07, 0x00][..], 3, 0));
        assert_eq!(&sent.last().unwrap()[..6], &[0, 0x08, 0x01, 0x03, 0x00, 0x01][..], "its own mode last");
    }

    #[test]
    fn a_commander_core_with_nothing_on_it_is_given_back_at_once() {
        let answers = core_answers(&[(FANS, &[6, 1, 1, 1, 1, 1, 1])]);
        let mut answers: Vec<&[u8]> = answers.iter().map(Vec::as_slice).take(5).collect();
        // (Up to where it says what is on it; then the word to go back.)
        answers.push(&[0, 0, 0x01, 0]);
        let (wire, bench) = answering(&answers);
        assert!(open(0x0C2A, 385, wire).is_err());
        assert_eq!(&bench.written().last().unwrap()[..6], &[0, 0x08, 0x01, 0x03, 0x00, 0x01][..]);
    }
}
