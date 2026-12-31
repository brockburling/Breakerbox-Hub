//! Headsets with settings of their own: how loud you hear yourself, the
//! battery, switching off by itself, and an equalizer.
//!
//! What each family is told is known from the open project
//! HeadsetControl (read 2026-12-27, GPL-3.0); the code is Breakerbox's own.

use crate::Wire;

/// How the messages of a family go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    /// SteelSeries' older Arctis: what asks for the battery, where the answer has it, where it says how the headset is, and what sets the time to switch off.
    Arctis { battery: u8, level: usize, state: Option<usize>, off: u8 },
    /// The Nova wireless ones. `whole`: the battery comes in percent, not in four steps. `steps`: how many of the sidetone.
    Nova { whole: bool, steps: u8 },
    /// The Nova 5 and the wireless Nova 3: the battery in percent, one place further along, and what is set has to be kept.
    Nova5 { steps: u8 },
    /// The Arctis 7+: as the Nova 7, with a battery in four steps one place sooner.
    Seven,
    /// The Nova Pro Wireless, through its base.
    NovaPro,
    /// Earbuds, each with a battery of its own.
    Buds,
    /// The Arctis 9. Only its battery is asked for.
    Nine,
    /// The Nova 3, by feature reports.
    Nova3,
    /// Logitech: where each feature sits, and its battery's voltages.
    Logitech { side: Option<[u8; 2]>, battery: Option<([u8; 2], Curve)>, off: Option<[u8; 2]> },
    /// Corsair's Void and HS70.
    Void,
    /// Corsair's newer wireless ones. Only the battery is asked for: setting anything takes the headset over from itself, with a pop in the ears.
    CorsairNew,
    /// The Cloud III S.
    HyperCloud3S,
    HyperAlpha,
    HyperCloud2,
    /// On or off only.
    HyperCloud3,
    HyperFlight,
}

type Curve = &'static [(u16, u8)];
const G_PRO: Curve = &[(3320, 0), (3670, 5), (3740, 20), (3780, 30), (3830, 50), (4150, 100)];
const G_933: Curve = &[(3150, 0), (3300, 5), (3500, 10), (3650, 20), (3750, 40), (3850, 60), (3950, 80), (4100, 100)];
const G_533: Curve = &[(3330, 0), (3680, 5), (3750, 20), (3790, 30), (3850, 50), (4200, 100)];
const G_535: Curve = &[(3310, 0), (3664, 5), (3730, 20), (3766, 30), (3817, 50), (4175, 100)];
const FLIGHT: Curve = &[(3400, 0), (3648, 5), (3700, 20), (3760, 40), (3830, 60), (3900, 80), (3975, 100)];

pub struct Model {
    pub name: &'static str,
    pub vendor: u16,
    products: &'static [u16],
    /// The parts of the device it is spoken to through, by usage page and usage: the main one first. 0 is any of the maker's own.
    pub ways: &'static [(u16, u16)],
    family: Family,
}

const STEELSERIES: u16 = 0x1038;
const LOGITECH: u16 = 0x046D;

static MODELS: [Model; 25] = [
    Model { name: "SteelSeries Arctis 1, 7X or 7P Wireless", vendor: STEELSERIES, products: &[0x12B3, 0x12B6, 0x12D7, 0x12D5], ways: &[(0xFF43, 0x202)], family: Family::Arctis { battery: 0x12, level: 3, state: Some(2), off: 0x53 } },
    Model { name: "SteelSeries Arctis 7 or Pro", vendor: STEELSERIES, products: &[0x1260, 0x12AD, 0x1252, 0x1280], ways: &[(0xFF43, 0x202)], family: Family::Arctis { battery: 0x18, level: 2, state: None, off: 0x51 } },
    Model { name: "SteelSeries Arctis Nova 3", vendor: STEELSERIES, products: &[0x12EC], ways: &[(0xFFC0, 1)], family: Family::Nova3 },
    Model { name: "SteelSeries Arctis Nova 7", vendor: STEELSERIES, products: &[0x2202, 0x2206, 0x223A, 0x227A, 0x22A4], ways: &[(0xFFC0, 1)], family: Family::Nova { whole: false, steps: 3 } },
    Model { name: "SteelSeries Arctis Nova 7 (2nd generation)", vendor: STEELSERIES, products: &[0x22A1, 0x227E, 0x2258, 0x229E, 0x22AD, 0x22A9, 0x22A5], ways: &[(0xFFC0, 1)], family: Family::Nova { whole: true, steps: 3 } },
    Model { name: "SteelSeries Arctis Nova 5 or 5X", vendor: STEELSERIES, products: &[0x2232, 0x2253], ways: &[(0xFFC0, 1)], family: Family::Nova5 { steps: 10 } },
    Model { name: "SteelSeries Arctis Nova 3P or 3X Wireless", vendor: STEELSERIES, products: &[0x2269, 0x226D], ways: &[(0xFFC0, 1)], family: Family::Nova5 { steps: 10 } },
    Model { name: "SteelSeries Arctis 7+", vendor: STEELSERIES, products: &[0x220E, 0x2212, 0x2216, 0x2236], ways: &[(0xFFC0, 1)], family: Family::Seven },
    Model { name: "SteelSeries Arctis Nova 7P", vendor: STEELSERIES, products: &[0x220A], ways: &[(0xFFC0, 1)], family: Family::Nova { whole: false, steps: 0 } },
    Model { name: "SteelSeries Arctis Nova 7P (2nd generation)", vendor: STEELSERIES, products: &[0x22A7, 0x2298], ways: &[(0xFFC0, 1)], family: Family::Nova { whole: true, steps: 0 } },
    Model { name: "SteelSeries Arctis Nova Pro Wireless", vendor: STEELSERIES, products: &[0x12E0, 0x12E5], ways: &[(0, 0)], family: Family::NovaPro },
    Model { name: "SteelSeries Arctis GameBuds", vendor: STEELSERIES, products: &[0x230A], ways: &[(0xFFC0, 1)], family: Family::Buds },
    Model { name: "SteelSeries Arctis 9", vendor: STEELSERIES, products: &[0x12C2, 0x12C4], ways: &[(0, 0)], family: Family::Nine },
    Model { name: "Logitech G533", vendor: LOGITECH, products: &[0x0A66], ways: &[(0xFF43, 0x202)], family: Family::Logitech { side: None, battery: Some(([0x07, 0x01], G_533)), off: Some([0x07, 0x21]) } },
    Model { name: "Logitech G535", vendor: LOGITECH, products: &[0x0AC4], ways: &[(0x0C, 1)], family: Family::Logitech { side: Some([0x04, 0x1D]), battery: Some(([0x05, 0x0D], G_535)), off: Some([0x05, 0x2D]) } },
    Model { name: "Corsair Void v2, HS80 Max or Virtuoso Max", vendor: 0x1B1C, products: &[0x2A08, 0x2A02, 0x0A97], ways: &[(0, 0)], family: Family::CorsairNew },
    Model { name: "HyperX Cloud III S Wireless", vendor: 0x03F0, products: &[0x02CC], ways: &[(0x01C0, 1)], family: Family::HyperCloud3S },
    Model { name: "Logitech G PRO", vendor: LOGITECH, products: &[0x0AA7, 0x0AAA, 0x0ABA, 0x0AFB, 0x0AFC], ways: &[(0xFF43, 0x202)], family: Family::Logitech { side: Some([0x05, 0x1A]), battery: Some(([0x06, 0x0D], G_PRO)), off: Some([0x07, 0x21]) } },
    Model { name: "Logitech G633, G635, G733, G933 or G935", vendor: LOGITECH, products: &[0x0A5C, 0x0A89, 0x0A5B, 0x0A87, 0x0AB5, 0x0AFE, 0x0B1F], ways: &[(0xFF43, 0x202)], family: Family::Logitech { side: Some([0x07, 0x1A]), battery: Some(([0x08, 0x0A], G_933)), off: None } },
    Model { name: "Logitech G431, G432 or G433", vendor: LOGITECH, products: &[0x0A9B, 0x0A9C, 0x0A6D], ways: &[(0, 0)], family: Family::Logitech { side: Some([0x05, 0x1E]), battery: None, off: None } },
    Model {
        name: "Corsair Void or HS70",
        vendor: 0x1B1C,
        products: &[0x1B1C, 0x1B27, 0x0A14, 0x0A16, 0x0A17, 0x0A1D, 0x0A1A, 0x1B2A, 0x1B23, 0x1B29, 0x0A55, 0x0A51, 0x0A52, 0x0A38, 0x0A4F, 0x0A2B, 0x0A75, 0x0A56],
        ways: &[(0xFFC5, 1), (0xFF00, 1)],
        family: Family::Void,
    },
    Model { name: "HyperX Cloud Alpha Wireless", vendor: 0x03F0, products: &[0x098D], ways: &[(0, 0)], family: Family::HyperAlpha },
    Model { name: "HyperX Cloud II Wireless", vendor: 0x03F0, products: &[0x0696, 0x018B], ways: &[(0xFF90, 0x303)], family: Family::HyperCloud2 },
    Model { name: "HyperX Cloud III", vendor: 0x03F0, products: &[0x089D, 0x03CC], ways: &[(0, 0)], family: Family::HyperCloud3 },
    Model { name: "HyperX Cloud Flight", vendor: 0x0951, products: &[0x16C4, 0x1723], ways: &[(0, 0)], family: Family::HyperFlight },
];

pub fn model(vendor: u16, product: u16) -> Option<&'static Model> {
    MODELS.iter().find(|model| model.vendor == vendor && model.products.contains(&product))
}

/// What can be set on a headset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Can {
    /// How many steps there are from off to loudest; 0 for none.
    pub sidetone: u8,
    pub battery: bool,
    /// The times it can switch off after, in minutes. Empty: it can't.
    pub auto_off: &'static [u8],
    /// Bands of its equalizer, and how far each goes up and down in decibels. 0 for none.
    pub bands: (usize, u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Battery {
    Percent(u8),
    Charging,
    ChargingAt(u8),
    /// The receiver is there, the headset is off or away.
    Away,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Set {
    /// A step from 0 to `Can::sidetone`.
    Sidetone(u8),
    /// Minutes; 0 for never.
    AutoOff(u8),
    /// Each band, in halves of a decibel.
    Bands(Vec<i8>),
}

const EVERY: &[u8] = &[0, 5, 10, 15, 30, 60, 90];
const UP_TO_30: &[u8] = &[0, 1, 2, 5, 10, 15, 30];

pub struct Headset {
    model: &'static Model,
    /// One for each of the model's ways.
    wires: Vec<Box<dyn Wire>>,
}

impl Headset {
    pub fn new(model: &'static Model, wires: Vec<Box<dyn Wire>>) -> Option<Headset> {
        (wires.len() == model.ways.len()).then_some(Headset { model, wires })
    }

    pub fn name(&self) -> &'static str {
        self.model.name
    }

    pub fn can(&self) -> Can {
        match self.model.family {
            Family::Arctis { .. } => Can { sidetone: 18, battery: true, auto_off: EVERY, bands: (0, 0) },
            Family::Nova { steps, .. } => Can { sidetone: steps, battery: true, auto_off: EVERY, bands: (10, 10) },
            Family::Nova5 { steps } => Can { sidetone: steps, battery: true, auto_off: EVERY, bands: (0, 0) },
            Family::Seven => Can { sidetone: 3, battery: true, auto_off: EVERY, bands: (10, 12) },
            Family::NovaPro => Can { sidetone: 3, battery: true, auto_off: &[0, 1, 5, 10, 15, 30, 60], bands: (10, 10) },
            Family::Buds | Family::Nine | Family::CorsairNew => Can { battery: true, ..Can::default() },
            Family::HyperCloud3S => Can { sidetone: 1, battery: true, auto_off: EVERY, bands: (10, 12) },
            Family::Nova3 => Can { sidetone: 3, battery: false, auto_off: &[], bands: (6, 6) },
            Family::Logitech { side, battery, off } => Can { sidetone: if side.is_some() { 20 } else { 0 }, battery: battery.is_some(), auto_off: if off.is_some() { UP_TO_30 } else { &[] }, bands: (0, 0) },
            Family::Void => Can { sidetone: 20, battery: true, auto_off: &[], bands: (0, 0) },
            Family::HyperAlpha => Can { sidetone: 16, battery: true, auto_off: EVERY, bands: (0, 0) },
            Family::HyperCloud2 => Can { sidetone: 0, battery: true, auto_off: EVERY, bands: (0, 0) },
            Family::HyperCloud3 => Can { sidetone: 1, ..Can::default() },
            Family::HyperFlight => Can { battery: true, ..Can::default() },
        }
    }

    fn say(&mut self, bytes: &[u8], length: usize) -> Result<(), String> {
        let mut report = vec![0u8; length.max(bytes.len())];
        report[..bytes.len()].copy_from_slice(bytes);
        self.wires[0].write(&report)
    }

    /// The first answer `is` says yes to; what else the headset sends meanwhile is let pass.
    fn answer(&mut self, is: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
        for _ in 0..8 {
            match self.wires[0].read()? {
                Some(said) if is(&said) => return Ok(said),
                Some(_) => {}
                None => break,
            }
        }
        Err("the headset didn't answer".into())
    }

    /// Asks how the battery is. Only a question is sent.
    pub fn battery(&mut self) -> Result<Battery, String> {
        match self.model.family {
            Family::Arctis { battery, level, state, .. } => {
                self.say(&[0x06, battery], 31)?;
                let said = self.answer(|said| said.len() > 3 && said[0] == 0x06)?;
                match state.map(|at| said[at]) {
                    Some(0x01) => Ok(Battery::Away),
                    Some(0xFF) => Ok(Battery::ChargingAt(said[level].min(100))),
                    _ => Ok(Battery::Percent(said[level].min(100))),
                }
            }
            Family::Nova { whole, .. } => {
                self.say(&[0x00, 0xB0], 65)?;
                // Its reports have no number: a 0 stands in front.
                let said = self.answer(|said| said.len() > 6 && said[1] == 0xB0)?;
                let level = if whole { said[3].min(100) } else { said[3].min(4) * 25 };
                Ok(match said[4] {
                    0 => Battery::Away,
                    1 | 2 => Battery::ChargingAt(level),
                    _ => Battery::Percent(level),
                })
            }
            Family::Nova5 { .. } => {
                self.say(&[0x00, 0xB0], 65)?;
                let said = self.answer(|said| said.len() > 5 && said[1] == 0xB0)?;
                let level = said[4].min(100);
                Ok(match (said[2], said[5]) {
                    (2, _) => Battery::Away,
                    (_, 1) => Battery::ChargingAt(level),
                    _ => Battery::Percent(level),
                })
            }
            Family::Seven => {
                self.say(&[0x00, 0xB0], 65)?;
                let said = self.answer(|said| said.len() > 4 && said[1] == 0xB0)?;
                let level = said[3].min(4) * 25;
                Ok(match (said[2], said[4]) {
                    (1, _) => Battery::Away,
                    (_, 1) => Battery::ChargingAt(level),
                    _ => Battery::Percent(level),
                })
            }
            Family::NovaPro => {
                self.say(&[0x06, 0xB0], 31)?;
                let said = self.answer(|said| said.len() > 15 && said[..2] == [0x06, 0xB0])?;
                let level = (u16::from(said[6].min(8)) * 100 / 8) as u8;
                Ok(match said[15] {
                    1 => Battery::Away,
                    2 => Battery::ChargingAt(level),
                    _ => Battery::Percent(level),
                })
            }
            Family::Buds => {
                self.say(&[0x00, 0xB0], 65)?;
                let said = self.answer(|said| said.len() > 7 && said[1] == 0xB0)?;
                // Each bud that is out of the case (3), and the lower of the two.
                let out = [(said[4], said[6]), (said[5], said[7])].into_iter().filter(|(state, _)| *state == 3).map(|(_, level)| level.min(100)).min();
                Ok(out.map_or(Battery::Away, Battery::Percent))
            }
            Family::Nine => {
                self.say(&[0x00, 0x20], 0)?;
                let said = self.answer(|said| said.len() > 5)?;
                let level = (u16::from(said[4].clamp(0x64, 0x9A) - 0x64) * 100 / (0x9A - 0x64)) as u8;
                Ok(if said[5] == 1 { Battery::ChargingAt(level) } else { Battery::Percent(level) })
            }
            Family::CorsairNew => {
                // The receiver first (8), then the headset (9), which says nothing while it is off.
                for (who, what) in [(8, 0x13), (8, 0x12)] {
                    self.say(&[0, 2, who, 2, what], 65)?;
                    let _ = self.wires[0].read()?;
                }
                self.say(&[0, 2, 9, 2, 0x12], 65)?;
                if self.wires[0].read()?.is_none() {
                    return Ok(Battery::Away);
                }
                // In thousandths. Answers don't say what they answer: one out of range was another's.
                for _ in 0..3 {
                    self.say(&[0, 2, 9, 2, 0x0F], 65)?;
                    if let Some(said) = self.wires[0].read()?.filter(|said| said.len() > 6)
                        && let level @ 10..=1000 = u16::from_le_bytes([said[5], said[6]])
                    {
                        return Ok(Battery::Percent((level / 10) as u8));
                    }
                }
                Err("the headset didn't say".into())
            }
            Family::HyperCloud3S => {
                let mut ask = |what: u8| -> Result<u8, String> {
                    self.say(&[0x0C, 2, 3, 1, 0, what], 64)?;
                    Ok(self.answer(|said| said.len() > 6 && said[0] == 0x0C && said[3] == 1 && said[5] == what)?[6])
                };
                if ask(0x02)? != 2 {
                    return Ok(Battery::Away);
                }
                let level = ask(0x06)?.min(100);
                Ok(if ask(0x48)? == 1 { Battery::ChargingAt(level) } else { Battery::Percent(level) })
            }
            Family::Logitech { battery: Some(([place, function], curve)), .. } => {
                self.say(&[0x11, 0xFF, place, function], 20)?;
                let said = self.answer(|said| said.len() > 6 && ((said[2], said[3]) == (place, function) || matches!(said[2], 0x8F | 0xFF) && (said[3], said[4]) == (place, function)))?;
                if said[2] != place {
                    return Ok(Battery::Away);
                }
                let level = along(curve, u16::from_be_bytes([said[4], said[5]]));
                Ok(if said[6] == 3 { Battery::ChargingAt(level) } else { Battery::Percent(level) })
            }
            Family::Void => {
                self.say(&[0xC9, 0x64], 0)?;
                let said = self.answer(|said| said.len() > 4 && said[0] == 0x64)?;
                // Its top bit is the microphone's arm, up or down.
                let level = (said[2] & 0x7F).min(100);
                Ok(match said[4] {
                    0 => Battery::Away,
                    4 | 5 => Battery::ChargingAt(level),
                    _ => Battery::Percent(level),
                })
            }
            Family::HyperAlpha => {
                let mut ask = |what: u8| -> Result<u8, String> {
                    self.say(&[0x21, 0xBB, what], 31)?;
                    Ok(self.answer(|said| said.len() > 3 && said[..3] == [0x21, 0xBB, what])?[3])
                };
                if ask(0x03)? == 1 {
                    return Ok(Battery::Away);
                }
                if ask(0x0C)? == 1 {
                    return Ok(Battery::Charging);
                }
                Ok(Battery::Percent(ask(0x0B)?.min(100)))
            }
            Family::HyperCloud2 => {
                let mut ask = |what: u8| -> Result<Vec<u8>, String> {
                    self.say(&[0x06, 0xFF, 0xBB, what], 52)?;
                    self.answer(|said| said.len() > 7 && said[..4] == [0x06, 0xFF, 0xBB, what])
                };
                let (level, charging) = (ask(0x02)?[7].min(100), ask(0x03)?[4] == 1);
                Ok(if charging { Battery::ChargingAt(level) } else { Battery::Percent(level) })
            }
            Family::HyperFlight => {
                self.say(&[0x21, 0xFF, 0x05], 20)?;
                let said = self.answer(|said| said.len() > 4 && said[0] == 0x21)?;
                let voltage = u16::from_be_bytes([said[3], said[4]]);
                Ok(if voltage > 0x100B { Battery::Charging } else { Battery::Percent(along(FLIGHT, voltage)) })
            }
            _ => Err("it has no battery to ask about".into()),
        }
    }

    /// Sets one thing. Some headsets keep it themselves; Breakerbox says it again to the rest when they come back.
    pub fn set(&mut self, set: &Set) -> Result<(), String> {
        let can = self.can();
        let family = self.model.family;
        match (family, set) {
            (Family::Arctis { .. }, Set::Sidetone(step)) => {
                if *step == 0 { self.say(&[0x06, 0x35], 31)? } else { self.say(&[0x06, 0x35, 1, 0, (*step).min(18)], 31)? }
                self.say(&[0x06, 0x09], 31)
            }
            (Family::Arctis { off, .. }, Set::AutoOff(minutes)) => {
                self.say(&[0x06, off, (*minutes).min(90)], 31)?;
                self.say(&[0x06, 0x09], 31)
            }
            (Family::Nova { steps, .. }, Set::Sidetone(step)) => self.say(&[0, 0x39, (*step).min(steps)], 65),
            (Family::Nova { .. }, Set::AutoOff(minutes)) => self.say(&[0, 0xA3, *minutes], 65),
            (Family::Nova { .. }, Set::Bands(bands)) => {
                // 0x14 is level; a step is a decibel.
                let bytes: Vec<u8> = [0, 0x33].into_iter().chain((0..10).map(|band| (20 + i16::from(bands.get(band).copied().unwrap_or(0).clamp(-20, 20)) / 2) as u8)).collect();
                self.say(&bytes, 65)
            }
            (Family::Nova5 { steps }, Set::Sidetone(step)) => self.say(&[0, 0x39, (*step).min(steps)], 65).and_then(|()| self.keep()),
            (Family::Nova5 { .. } | Family::Seven, Set::AutoOff(minutes)) => self.say(&[0, 0xA3, (*minutes).min(90)], 65).and_then(|()| self.keep()),
            (Family::Seven, Set::Sidetone(step)) => self.say(&[0, 0x39, (*step).min(3)], 65).and_then(|()| self.keep()),
            (Family::Seven, Set::Bands(bands)) => {
                // Level is 0x18, a step half a decibel.
                let bytes: Vec<u8> = [0, 0x33].into_iter().chain((0..10).map(|band| (24 + i16::from(bands.get(band).copied().unwrap_or(0).clamp(-24, 24))) as u8)).collect();
                self.say(&bytes, 65).and_then(|()| self.keep())
            }
            (Family::NovaPro, Set::Sidetone(step)) => self.say(&[0x06, 0x39, (*step).min(3)], 31).and_then(|()| self.say(&[0x06, 0x09], 31)),
            (Family::NovaPro, Set::AutoOff(minutes)) => {
                let step = can.auto_off.iter().rposition(|has| has <= minutes).unwrap_or(0) as u8;
                self.say(&[0x06, 0xC1, step], 31).and_then(|()| self.say(&[0x06, 0x09], 31))
            }
            (Family::NovaPro, Set::Bands(bands)) => {
                // The user's own preset, then its bands: level is 0x14, a step half a decibel.
                self.say(&[0x06, 0x2E, 4], 31)?;
                let bytes: Vec<u8> = [0x06, 0x33].into_iter().chain((0..10).map(|band| (20 + i16::from(bands.get(band).copied().unwrap_or(0).clamp(-20, 20))) as u8)).collect();
                self.say(&bytes, 31)
            }
            (Family::HyperCloud3S, Set::Sidetone(step)) => self.say(&[0x0C, 2, 3, 0, 0, 0x0D, u8::from(*step > 0)], 64),
            (Family::HyperCloud3S, Set::AutoOff(minutes)) => {
                // In seconds; this number is its "never".
                let [high, low] = if *minutes == 0 { 0x7AC0 } else { u16::from(*minutes) * 60 }.to_be_bytes();
                self.say(&[0x0C, 2, 3, 0, 0, 0x4A, high, low], 64)
            }
            (Family::HyperCloud3S, Set::Bands(bands)) => (0..10u8).try_for_each(|band| {
                // In hundredths of a decibel, one band at a time; the last says to use them.
                let [high, low] = (i16::from(bands.get(usize::from(band)).copied().unwrap_or(0).clamp(-24, 24)) * 50).to_be_bytes();
                self.say(&[0x0C, 2, 3, 0, 0, 0x5F, band, high, low, u8::from(band == 9)], 64)
            }),
            (Family::Nova3, Set::Sidetone(step)) => self.feature(&[0x06, 0x39, (*step).min(3)]).and_then(|()| self.feature(&[0x06, 0x09])),
            (Family::Nova3, Set::Bands(bands)) => {
                // Here a step is half a decibel.
                let bytes: Vec<u8> = [0x06, 0x33].into_iter().chain((0..6).map(|band| (20 + i16::from(bands.get(band).copied().unwrap_or(0).clamp(-12, 12))) as u8)).collect();
                self.feature(&bytes)
            }
            (Family::Logitech { side: Some([place, function]), .. }, Set::Sidetone(step)) => self.say(&[0x11, 0xFF, place, function, percent(*step, can.sidetone)], 20),
            (Family::Logitech { off: Some([place, function]), .. }, Set::AutoOff(minutes)) => self.say(&[0x11, 0xFF, place, function, *minutes], 20),
            (Family::Void, Set::Sidetone(step)) => {
                let loud = 200 + (u16::from((*step).min(can.sidetone)) * 55 / u16::from(can.sidetone)) as u8;
                let mut report = vec![0u8; 64];
                report[..12].copy_from_slice(&[0xFF, 0x0B, 0, 0xFF, 0x04, 0x0E, 0xFF, 0x05, 0x01, 0x04, 0, loud]);
                self.wires[1].set_feature(&report)
            }
            (Family::HyperAlpha, Set::Sidetone(step)) => {
                self.say(&[0x21, 0xBB, 0x10, u8::from(*step > 0)], 31)?;
                if *step > 0 { self.say(&[0x21, 0xBB, 0x11, (*step).min(16) * 8], 31) } else { Ok(()) }
            }
            (Family::HyperAlpha, Set::AutoOff(minutes)) => self.say(&[0x21, 0xBB, 0x12, *minutes], 31),
            (Family::HyperCloud2, Set::AutoOff(minutes)) => self.say(&[0x06, 0xFF, 0xBB, 0x22, *minutes], 52),
            (Family::HyperCloud3, Set::Sidetone(step)) => self.wires[0].set_feature(&[&[0x20, 0x86, u8::from(*step > 0)][..], &[0; 59]].concat()),
            _ => Err("this headset can't do that".into()),
        }
    }

    /// Has a Nova keep what it was just told.
    fn keep(&mut self) -> Result<(), String> {
        self.say(&[0, 0x09], 65)
    }

    fn feature(&mut self, bytes: &[u8]) -> Result<(), String> {
        let mut report = vec![0u8; 64];
        report[..bytes.len()].copy_from_slice(bytes);
        self.wires[0].set_feature(&report)
    }
}

fn percent(step: u8, of: u8) -> u8 {
    (u16::from(step.min(of)) * 100 / u16::from(of.max(1))) as u8
}

/// A battery's charge from its voltage, by straight lines between what is known.
fn along(curve: Curve, voltage: u16) -> u8 {
    let (Some(first), Some(last)) = (curve.first(), curve.last()) else { return 0 };
    if voltage <= first.0 {
        return first.1;
    }
    curve.windows(2).find(|pair| voltage <= pair[1].0).map_or(last.1, |pair| {
        let share = f32::from(voltage - pair[0].0) / f32::from(pair[1].0 - pair[0].0);
        (f32::from(pair[0].1) + share * (f32::from(pair[1].1) - f32::from(pair[0].1))).round() as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{answering, bench};

    fn headset(vendor: u16, product: u16, answers: &[&[u8]]) -> (Headset, crate::pretend::Bench) {
        let model = model(vendor, product).unwrap();
        let (wire, bench) = answering(answers);
        let mut wires = vec![wire];
        wires.extend((1..model.ways.len()).map(|_| crate::pretend::another(&bench)));
        (Headset::new(model, wires).unwrap(), bench)
    }

    #[test]
    fn each_model_is_listed_once_and_needs_all_its_ways() {
        for (place, one) in MODELS.iter().enumerate() {
            for product in one.products {
                assert!(!MODELS[..place].iter().any(|has| has.vendor == one.vendor && has.products.contains(product)), "{product:04X}");
            }
        }
        assert!(model(0x046D, 0xC53A).is_none());
        assert!(Headset::new(model(0x1B1C, 0x0A14).unwrap(), vec![bench().0]).is_none());
    }

    #[test]
    fn the_battery_is_read_as_each_family_says_it() {
        let read = |vendor, product, answers: &[&[u8]]| headset(vendor, product, answers).0.battery();
        assert_eq!(read(0x1038, 0x12B3, &[&[6, 0x12, 3, 80]]), Ok(Battery::Percent(80)));
        assert_eq!(read(0x1038, 0x12B3, &[&[6, 0x12, 1, 0]]), Ok(Battery::Away));
        assert_eq!(read(0x1038, 0x2202, &[&[0, 0xB0, 0, 3, 3, 0, 0, 0]]), Ok(Battery::Percent(75)), "in four steps");
        assert_eq!(read(0x1038, 0x227E, &[&[0, 0xB0, 0, 62, 1, 0, 0, 0]]), Ok(Battery::ChargingAt(62)));
        // A stray report first, then the answer: 3830 mV is half.
        assert_eq!(read(0x046D, 0x0ABA, &[&[0x11, 0xFF, 9, 9, 0, 0, 0], &[0x11, 0xFF, 6, 0x0D, 0x0E, 0xF6, 1]]), Ok(Battery::Percent(50)));
        assert_eq!(read(0x046D, 0x0ABA, &[&[0x11, 0xFF, 0xFF, 6, 0x0D, 5, 0]]), Ok(Battery::Away));
        assert_eq!(read(0x1B1C, 0x0A14, &[&[0x64, 0, 0x80 | 40, 0, 1]]), Ok(Battery::Percent(40)));
        assert_eq!(read(0x03F0, 0x098D, &[&[0x21, 0xBB, 3, 2], &[0x21, 0xBB, 0x0C, 0], &[0x21, 0xBB, 0x0B, 91]]), Ok(Battery::Percent(91)));
        // The newer ones.
        assert_eq!(read(0x1038, 0x2232, &[&[0, 0xB0, 3, 0, 57, 0, 0]]), Ok(Battery::Percent(57)));
        assert_eq!(read(0x1038, 0x2269, &[&[0, 0xB0, 2, 0, 57, 0, 0]]), Ok(Battery::Away));
        assert_eq!(read(0x1038, 0x220E, &[&[0, 0xB0, 3, 3, 1, 0]]), Ok(Battery::ChargingAt(75)));
        assert_eq!(read(0x1038, 0x12E0, &[&[6, 0xB0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 8]]), Ok(Battery::Percent(50)));
        assert_eq!(read(0x1038, 0x230A, &[&[0, 0xB0, 0, 0, 3, 2, 80, 40]]), Ok(Battery::Percent(80)), "the one in the case doesn't count");
        assert_eq!(read(0x1038, 0x12C2, &[&[0, 0, 0, 0, 0x9A, 1]]), Ok(Battery::ChargingAt(100)));
        let heard: &[u8] = &[0, 1, 1, 2, 0, 0, 0];
        assert_eq!(read(0x1B1C, 0x2A08, &[heard, heard, heard, &[0, 1, 1, 2, 0, 1, 0], &[0, 1, 1, 2, 0, 0xEE, 2]]), Ok(Battery::Percent(75)));
        assert_eq!(read(0x1B1C, 0x2A08, &[heard, heard]), Ok(Battery::Away));
        let cloud = |what: u8, value: u8| [0x0C, 2, 3, 1, 0, what, value];
        assert_eq!(read(0x03F0, 0x02CC, &[&cloud(2, 2), &cloud(6, 64), &cloud(0x48, 0)]), Ok(Battery::Percent(64)));
        assert!(read(0x1038, 0x12B3, &[]).is_err());
        assert!((along(FLIGHT, 3300), along(FLIGHT, 4000)) == (0, 100));
    }

    #[test]
    fn settings_go_out_as_each_family_takes_them() {
        let sent = |vendor, product, set: Set| {
            let (mut headset, bench) = headset(vendor, product, &[]);
            headset.set(&set).unwrap();
            bench.written()
        };
        let arctis = sent(0x1038, 0x12AD, Set::Sidetone(9));
        assert_eq!((arctis.len(), &arctis[0][..5], &arctis[1][..2], arctis[0].len()), (2, &[6, 0x35, 1, 0, 9][..], &[6, 9][..], 31), "set, then kept");
        assert_eq!(sent(0x1038, 0x2202, Set::Bands(vec![-20, 0, 20]))[0][..6], [0, 0x33, 10, 20, 30, 20]);
        assert_eq!(sent(0x046D, 0x0ABA, Set::Sidetone(10))[0][..5], [0x11, 0xFF, 5, 0x1A, 50]);
        assert_eq!(sent(0x1038, 0x2232, Set::Sidetone(4)).iter().map(|report| report[..3].to_vec()).collect::<Vec<_>>(), [[0, 0x39, 4], [0, 9, 0]]);
        assert_eq!(sent(0x1038, 0x12E0, Set::AutoOff(15))[0][..3], [6, 0xC1, 4]);
        assert_eq!(sent(0x1038, 0x12E0, Set::Bands(vec![-20, 20]))[1][..5], [6, 0x33, 0, 40, 20]);
        assert_eq!(sent(0x03F0, 0x02CC, Set::AutoOff(0))[0][..8], [0x0C, 2, 3, 0, 0, 0x4A, 0x7A, 0xC0]);
        let bands = sent(0x03F0, 0x02CC, Set::Bands(vec![-24]));
        assert_eq!((bands.len(), &bands[0][5..10], bands[9][9]), (10, &[0x5F, 0, 0xFB, 0x50, 0][..], 1), "-12 dB is -1200");
        let (mut void, bench) = headset(0x1B1C, 0x0A14, &[]);
        void.set(&Set::Sidetone(20)).unwrap();
        assert_eq!((bench.features()[0].len(), bench.features()[0][11]), (64, 255));
        assert!(void.set(&Set::AutoOff(5)).is_err());
    }
}
