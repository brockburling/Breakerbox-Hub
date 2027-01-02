//! The settings a Redragon M908 Impact keeps in its own memory: what
//! each of its twenty buttons does, its five pointer speeds and how
//! often it reports, for each of five profiles.
//!
//! Where each of them lies is known from the open project mouse_m908
//! (read 2027-01-01, GPL-3.0-or-later), which lists this mouse as known
//! completely; the code is Breakerbox's own. The memory is read and
//! written by address. Only what the user changes is written, and only
//! once everything read from the mouse makes sense; each change is read
//! back, and what was there before is put back where it didn't hold.

use crate::Wire;
use breakerbox_mouse::buttons::Job;
use std::sync::{Mutex, MutexGuard};

pub const VENDOR: u16 = 0x04D9;
pub const M908: u16 = 0xFC4D;
pub const BUTTONS: usize = 20;
pub const PROFILES: u8 = 5;

/// What the buttons go by, in the mouse's own order.
pub const NAMES: [&str; BUTTONS] = [
    "Left button", "Right button", "Wheel click", "Fire button", "DPI up button", "DPI down button", "Side button 1", "Side button 2", "Side button 3", "Side button 4", "Side button 5", "Side button 6", "Side button 7", "Side button 8",
    "Side button 9", "Side button 10", "Side button 11", "Side button 12", "Wheel up", "Wheel down",
];

/// The mouse's lights and its settings go by the same door: one at a time.
static TURN: Mutex<()> = Mutex::new(());

pub fn turn() -> MutexGuard<'static, ()> {
    TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Which profile is in use, and where each profile's parts lie.
const PROFILE_AT: u16 = 0x2C;
const RATES_AT: u16 = 0x32;
const SPEEDS_AT: [u16; 5] = [0x44, 0x104, 0x1B4, 0x264, 0x314];
const BUTTONS_AT: [u16; 5] = [0x82, 0x142, 0x1F2, 0x2A2, 0x352];

/// Where a button's four bytes lie. The wheel's two come after a gap.
fn button_at(profile: u8, button: usize) -> u16 {
    BUTTONS_AT[usize::from(profile)] + if button < 18 { button as u16 * 4 } else { 0x58 + (button as u16 - 18) * 4 }
}

/// The mouse's numbers for 200 to 6200 DPI, a hundred apart. Above that
/// it takes the number of half the speed, and is told to double it.
const SPEED_CODES: [u8; 61] = [
    0x04, 0x06, 0x09, 0x0B, 0x0D, 0x0F, 0x12, 0x14, 0x16, 0x18, 0x1B, 0x1D, 0x1F, 0x21, 0x24, 0x26, 0x28, 0x2B, 0x2D, 0x2F, 0x31, 0x34, 0x36, 0x38, 0x3A, 0x3D, 0x3F, 0x41, 0x43, 0x46, 0x48, 0x4A, 0x4D, 0x4F, 0x51, 0x53, 0x56, 0x58,
    0x5A, 0x5C, 0x5F, 0x61, 0x63, 0x66, 0x68, 0x6A, 0x6C, 0x6F, 0x71, 0x73, 0x75, 0x78, 0x7A, 0x7C, 0x7F, 0x81, 0x83, 0x85, 0x87, 0x8A, 0x8C,
];
pub const SLOWEST: u16 = 200;
pub const FASTEST: u16 = 12_400;

/// The nearest speed the mouse has.
pub fn nearest(dpi: u16) -> u16 {
    let dpi = dpi.clamp(SLOWEST, FASTEST);
    if dpi <= 6250 { ((dpi + 50) / 100 * 100).min(6200) } else { ((dpi + 100) / 200 * 200).max(6400) }
}

fn speed_bytes(dpi: u16) -> [u8; 2] {
    let dpi = nearest(dpi);
    let (half, doubled) = if dpi > 6200 { (dpi / 2, 1) } else { (dpi, 0) };
    [SPEED_CODES[usize::from(half / 100 - 2)], doubled]
}

fn speed_from([code, doubled]: [u8; 2]) -> Option<u16> {
    let at = SPEED_CODES.iter().position(|has| *has == code)? as u16;
    (doubled < 2).then(|| (at + 2) * 100 * (u16::from(doubled) + 1))
}

/// A button's job from the mouse's own bytes.
pub fn job_from(bytes: [u8; 4]) -> Job {
    match bytes {
        [0x81, 0, 0, 0] => Job::Click(1),
        [0x82, 0, 0, 0] => Job::Click(2),
        [0x83, 0, 0, 0] => Job::Click(4),
        [0x84, 0, 0, 0] => Job::Click(8),
        [0x85, 0, 0, 0] => Job::Click(16),
        [0x8A, 0, 0, 0] => Job::Mouse(3),
        [0x89, 0, 0, 0] => Job::Mouse(4),
        [0x88, 0, 0, 0] => Job::Mouse(5),
        [0x94, 0, 0, 0] => Job::Mouse(8),
        [0x95, 0, 0, 0] => Job::Mouse(9),
        [0x8D, 0, 0, 0] => Job::Mouse(10),
        [0x90, held, key, 0] => Job::Key { held, key },
        [0x8E, 1, usage, 0] => Job::Media(usage.into()),
        [0, 0, 0, 0] => Job::Nothing,
        other => Job::Other(other),
    }
}

/// The mouse's bytes for a job. `None` for one this mouse can't do.
pub fn bytes_of(job: Job) -> Option<[u8; 4]> {
    Some(match job {
        Job::Click(mask) => [match mask {
            1 => 0x81,
            2 => 0x82,
            4 => 0x83,
            8 => 0x84,
            16 => 0x85,
            _ => return None,
        }, 0, 0, 0],
        Job::Mouse(what) => [match what {
            3 => 0x8A,
            4 => 0x89,
            5 => 0x88,
            8 => 0x94,
            9 => 0x95,
            10 => 0x8D,
            _ => return None,
        }, 0, 0, 0],
        Job::Key { held, key } => [0x90, held, key, 0],
        Job::Media(usage) => [0x8E, 1, u8::try_from(usage).ok()?, 0],
        Job::Nothing => [0; 4],
        Job::Other(bytes) => bytes,
    })
}

pub const WHEEL_UP: Job = Job::Other([0x8B, 0, 0, 0]);
pub const WHEEL_DOWN: Job = Job::Other([0x8C, 0, 0, 0]);

/// The job in words, with the ones only this mouse has.
pub fn says(job: Job) -> String {
    let Job::Other(bytes) = job else { return job.says() };
    match bytes {
        [0x8B, ..] => "Scroll up",
        [0x8C, ..] => "Scroll down",
        [0x91, ..] => "Macro saved in the mouse",
        [0x92 | 0x99, ..] => "Rapid fire",
        [0x97, ..] => "Report rate up",
        [0x98, ..] => "Report rate down",
        [0x9A, ..] => "Slower while held",
        [0x9B, 1, ..] => "DPI light on or off",
        [0x9B, 4, ..] => "Next light effect",
        _ => return job.says(),
    }
    .to_string()
}

/// What can be picked for a button.
pub fn choices() -> Vec<Job> {
    breakerbox_mouse::buttons::choices().into_iter().filter(|job| bytes_of(*job).is_some()).chain([Job::Mouse(8), Job::Mouse(9), WHEEL_UP, WHEEL_DOWN]).collect()
}

/// One profile's settings, and which profile they are of.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub profile: u8,
    pub buttons: [Job; BUTTONS],
    /// Each speed, and whether the mouse steps through it.
    pub speeds: [(bool, u16); 5],
    /// Thousandths of a second between two reports.
    pub rate: u8,
}

/// Why this can't be what the mouse is set to, if it can't: then nothing is written.
fn nonsense(settings: &Settings) -> Option<&'static str> {
    if !settings.buttons.contains(&Job::Click(1)) {
        return Some("no button is the left click");
    }
    if !matches!(settings.rate, 1 | 2 | 4 | 8) {
        return Some("its report rate makes no sense");
    }
    // (With none left on, the mouse stops answering to being moved.)
    (!settings.speeds.iter().any(|(on, _)| *on)).then_some("no pointer speed is on")
}

pub struct Mouse {
    wire: Box<dyn Wire>,
}

impl Mouse {
    pub fn new(wire: Box<dyn Wire>) -> Mouse {
        Mouse { wire }
    }

    fn told(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut report = [0u8; 16];
        report[0] = 2;
        report[1..1 + bytes.len()].copy_from_slice(bytes);
        self.wire.set_feature(&report)
    }

    fn read<const N: usize>(&mut self, at: u16) -> Result<[u8; N], String> {
        let [low, high] = at.to_le_bytes();
        self.told(&[0xF2, low, high, N as u8])?;
        let said = self.wire.get_feature(2, 16)?;
        said.get(8..8 + N).and_then(|part| part.try_into().ok()).ok_or_else(|| "its answer was too short".to_string())
    }

    fn write(&mut self, at: u16, data: &[u8]) -> Result<(), String> {
        let [low, high] = at.to_le_bytes();
        let mut bytes = vec![0xF3, low, high, data.len() as u8, 0, 0, 0];
        bytes.extend_from_slice(data);
        self.told(&bytes)
    }

    /// Everything kept in the profile in use. Reads only.
    pub fn settings(&mut self) -> Result<Settings, String> {
        let _turn = turn();
        self.told(&[0xF5, 0])?;
        let read = self.read_all();
        let closed = self.told(&[0xF5, 1]);
        let settings = read?;
        closed?;
        match nonsense(&settings) {
            Some(why) => Err(format!("what it said makes no sense: {why}")),
            None => Ok(settings),
        }
    }

    fn read_all(&mut self) -> Result<Settings, String> {
        let [profile] = self.read::<1>(PROFILE_AT)?;
        if profile >= PROFILES {
            return Err(format!("it says it is on profile {}", u16::from(profile) + 1));
        }
        let [rate] = self.read::<1>(RATES_AT + u16::from(profile) * 2)?;
        let mut buttons = [Job::Nothing; BUTTONS];
        for (button, job) in buttons.iter_mut().enumerate() {
            *job = job_from(self.read(button_at(profile, button))?);
        }
        let mut speeds = [(false, 0); 5];
        for (place, speed) in speeds.iter_mut().enumerate() {
            let [on, code, doubled] = self.read::<3>(SPEEDS_AT[usize::from(profile)] + place as u16 * 6)?;
            *speed = (on == 1, speed_from([code, doubled]).ok_or("one of its speeds makes no sense")?);
        }
        Ok(Settings { profile, buttons, speeds, rate })
    }

    /// Has the mouse use `wanted`: writes what is different from `now`
    /// and reads it all back. Where it didn't hold, what was there
    /// before is put back.
    pub fn change(&mut self, wanted: &Settings) -> Result<Settings, String> {
        if let Some(why) = nonsense(wanted) {
            return Err(format!("Not saved: {why}."));
        }
        let now = self.settings().map_err(|why| format!("The mouse couldn't be read, so nothing was changed: {why}."))?;
        if now.profile != wanted.profile {
            return Err("The mouse is on another profile now. Nothing was changed.".to_string());
        }
        let went = self.write_changes(&now, wanted).and_then(|()| self.settings());
        match went {
            Ok(after) if after == *wanted => Ok(after),
            other => {
                let back = self.write_changes(wanted, &now).and_then(|()| self.settings());
                let why = other.err().unwrap_or_else(|| "the mouse didn't keep it".to_string());
                Err(if back.is_ok_and(|back| back == now) { format!("Not saved: {why}. The mouse is as it was.") } else { format!("Not saved: {why}. Unplug the mouse and plug it back in, then look here again.") })
            }
        }
    }

    fn write_changes(&mut self, from: &Settings, to: &Settings) -> Result<(), String> {
        let _turn = turn();
        self.told(&[0xF5, 0])?;
        let went = self.write_each(from, to);
        // Taken up, in the order the maker's own program has it, whatever came of it.
        for part in [0x10, 0x04, 0x01, 0x02, 0x08] {
            self.told(&[0xF1, 0x02, part])?;
        }
        self.told(&[0xF5, 1])?;
        went
    }

    fn write_each(&mut self, from: &Settings, to: &Settings) -> Result<(), String> {
        let profile = usize::from(to.profile);
        for button in (0..BUTTONS).filter(|button| from.buttons[*button] != to.buttons[*button]) {
            let bytes = bytes_of(to.buttons[button]).ok_or("this mouse can't do that")?;
            self.write(button_at(to.profile, button), &bytes)?;
        }
        for place in (0..5).filter(|place| from.speeds[*place] != to.speeds[*place]) {
            let (on, dpi) = to.speeds[place];
            let [code, doubled] = speed_bytes(dpi);
            self.write(SPEEDS_AT[profile] + place as u16 * 6, &[u8::from(on), code, doubled, 0])?;
        }
        if from.rate != to.rate {
            self.write(RATES_AT + u16::from(to.profile) * 2, &[to.rate, 0])?;
        }
        Ok(())
    }

    /// Goes over to another of its profiles.
    pub fn use_profile(&mut self, profile: u8) -> Result<Settings, String> {
        if profile >= PROFILES {
            return Err("The mouse has no such profile.".to_string());
        }
        {
            let _turn = turn();
            self.write(PROFILE_AT, &[profile, 0])?;
            for part in [0x01, 0x08, 0x04, 0x02, 0x08] {
                self.told(&[0xF1, 0x02, part])?;
            }
        }
        self.settings().and_then(|now| if now.profile == profile { Ok(now) } else { Err("The mouse stayed on its profile.".to_string()) })
    }
}

/// Where the color of the profile in use lies, for the mouse's lights. Profile 1's where that can't be told.
pub fn light_at(wire: &mut dyn Wire) -> u16 {
    let mut ask = [0u8; 16];
    ask[..5].copy_from_slice(&[2, 0xF2, PROFILE_AT as u8, 0, 1]);
    let profile = wire.set_feature(&ask).and_then(|()| wire.get_feature(2, 16)).ok().and_then(|said| said.get(8).copied()).filter(|profile| *profile < PROFILES);
    0x0449 + u16::from(profile.unwrap_or(0)) * 8
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// A made-up mouse: a memory written and read by address. `keeps`: whether it holds what it is told.
    struct Memory {
        bytes: Arc<Mutex<Vec<u8>>>,
        asked: [u8; 16],
        keeps: bool,
    }

    impl Wire for Memory {
        fn write(&mut self, _: &[u8]) -> Result<(), String> {
            Ok(())
        }
        fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
            Ok(None)
        }
        fn set_feature(&mut self, report: &[u8]) -> Result<(), String> {
            let at = usize::from(u16::from_le_bytes([report[2], report[3]]));
            let long = usize::from(report[4]);
            match report[1] {
                0xF3 if self.keeps => self.bytes.lock().unwrap()[at..at + long].copy_from_slice(&report[8..8 + long]),
                0xF2 => {
                    self.asked = [0; 16];
                    self.asked[8..8 + long].copy_from_slice(&self.bytes.lock().unwrap()[at..at + long]);
                }
                _ => {}
            }
            Ok(())
        }
        fn get_feature(&mut self, _: u8, _: usize) -> Result<Vec<u8>, String> {
            Ok(self.asked.to_vec())
        }
    }

    fn made(profile: u8, keeps: bool) -> (Mouse, Arc<Mutex<Vec<u8>>>) {
        let mut bytes = vec![0u8; 0x1000];
        bytes[usize::from(PROFILE_AT)] = profile;
        for profile in 0..5u8 {
            bytes[usize::from(RATES_AT) + usize::from(profile) * 2] = 2;
            for button in 0..BUTTONS {
                let job: [u8; 4] = match button {
                    0..=2 => [0x81 + button as u8, 0, 0, 0],
                    3 => [0x99, 0x81, 3, 0],
                    4 => [0x8A, 0, 0, 0],
                    5 => [0x89, 0, 0, 0],
                    18 => [0x8B, 0, 0, 0],
                    19 => [0x8C, 0, 0, 0],
                    _ => [0x90, 0, 0x1E + button as u8 - 6, 0],
                };
                let at = usize::from(button_at(profile, button));
                bytes[at..at + 4].copy_from_slice(&job);
            }
            for (place, dpi) in [500u16, 1000, 2000, 3000, 12_400].into_iter().enumerate() {
                let at = usize::from(SPEEDS_AT[usize::from(profile)]) + place * 6;
                let [code, doubled] = speed_bytes(dpi);
                bytes[at..at + 3].copy_from_slice(&[1, code, doubled]);
            }
        }
        let bytes = Arc::new(Mutex::new(bytes));
        (Mouse::new(Box::new(Memory { bytes: bytes.clone(), asked: [0; 16], keeps })), bytes)
    }

    #[test]
    fn the_profile_in_use_is_read_and_one_button_changed_alone() {
        let (mut mouse, bytes) = made(2, true);
        let now = mouse.settings().unwrap();
        assert_eq!((now.profile, now.rate, now.speeds[4], now.buttons[0], now.buttons[6]), (2, 2, (true, 12_400), Job::Click(1), Job::Key { held: 0, key: 0x1E }));
        assert_eq!((says(now.buttons[3]), says(now.buttons[18])), ("Rapid fire".to_string(), "Scroll up".to_string()));
        let before = bytes.lock().unwrap().clone();
        let mut wanted = now.clone();
        wanted.buttons[17] = Job::Key { held: 1, key: 6 };
        wanted.speeds[1] = (false, 6400);
        assert_eq!(mouse.change(&wanted).unwrap(), wanted);
        let after = bytes.lock().unwrap().clone();
        let changed: Vec<usize> = (0..before.len()).filter(|at| before[*at] != after[*at]).collect();
        assert!(changed.iter().all(|at| (0x236..0x23A).contains(at) || (0x1BA..0x1BE).contains(at)), "{changed:x?}");
        assert_eq!(after[0x236..0x23A], [0x90, 1, 6, 0]);
        assert_eq!(mouse.use_profile(4).unwrap().profile, 4);
    }

    #[test]
    fn what_makes_no_sense_or_doesnt_hold_changes_nothing() {
        let (mut mouse, _) = made(0, true);
        let now = mouse.settings().unwrap();
        let mut none = now.clone();
        none.buttons[0] = Job::Nothing;
        assert!(mouse.change(&none).unwrap_err().contains("left click"));
        let mut still = now.clone();
        still.speeds.iter_mut().for_each(|speed| speed.0 = false);
        assert!(mouse.change(&still).unwrap_err().contains("speed"));
        let (mut mouse, _) = made(0, false);
        let mut wanted = now.clone();
        wanted.rate = 1;
        assert!(mouse.change(&wanted).unwrap_err().contains("as it was"));
        // A mouse that answers with nothing is never written to.
        let mut silent = Mouse::new(Box::new(Memory { bytes: Arc::new(Mutex::new(vec![0; 0x1000])), asked: [0; 16], keeps: true }));
        assert!(silent.settings().is_err() && silent.change(&now).is_err());
    }

    #[test]
    fn every_speed_and_job_offered_reads_back_as_it_was_written() {
        for dpi in (200..=6200).step_by(100).chain((6400..=12_400).step_by(200)) {
            assert_eq!((nearest(dpi), speed_from(speed_bytes(dpi))), (dpi, Some(dpi)));
        }
        assert_eq!((nearest(0), nearest(6290), nearest(60_000)), (200, 6400, 12_400));
        for job in choices() {
            assert_eq!(job_from(bytes_of(job).unwrap()), job, "{}", says(job));
        }
    }
}
