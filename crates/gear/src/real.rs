//! The plugged-in ones: finding them in Windows' list and opening them.

use crate::{Lit, Wire, gigabyte, hubs, lamps, deck, logitech, makers, nzxt, pad_names, pads, razer, rongyuan, via};
use breakerbox_hid::{HidDevice, Listed};
use breakerbox_link::TransportError;

struct Cable(HidDevice);

fn said(err: TransportError) -> String {
    format!("{err:?}")
}

impl Wire for Cable {
    fn write(&mut self, report: &[u8]) -> Result<(), String> {
        self.0.write_report(report).map_err(said)
    }

    fn read(&mut self) -> Result<Option<Vec<u8>>, String> {
        match self.0.read_report() {
            Ok(report) => Ok(Some(report)),
            Err(TransportError::NoAnswer) => Ok(None),
            Err(err) => Err(said(err)),
        }
    }

    fn set_feature(&mut self, report: &[u8]) -> Result<(), String> {
        self.0.set_feature(report).map_err(said)
    }

    fn get_feature(&mut self, number: u8, size: usize) -> Result<Vec<u8>, String> {
        self.0.get_feature(number, size).map_err(said)
    }

    fn get_input(&mut self, number: u8, size: usize) -> Result<Vec<u8>, String> {
        self.0.get_input(number, size).map_err(said)
    }

    fn flush(&mut self) {
        self.0.flush();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
    Lamps(lamps::Reports),
    Razer,
    /// How long its messages are: written ones and feature reports.
    Maker(usize, usize),
    Nzxt,
    Hub,
    Fifine,
    Gigabyte,
    /// A Sony controller's light bar, and how long the controller's reports are.
    Bar(usize),
    Via,
    /// Whether by the part Windows itself reads the keys from.
    RongYuan(bool),
    Logitech,
}

/// A plugged-in device of a family Breakerbox can light.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    name: String,
    maker: String,
    family: Family,
    /// The second way in, for a device that needs two.
    second: Option<String>,
    /// Windows' way to a device that is spoken to directly first: what is left if that fails.
    windows: Option<(String, lamps::Reports)>,
}

/// Looks through Windows' list. Nothing is sent to any device. `skip`
/// says which are looked after elsewhere. A device that can be reached
/// more than one way is listed once: by its maker's way first, since
/// that one is sure to know every light it has.
pub fn look(skip: impl Fn(u16, u16) -> bool) -> Vec<Found> {
    look_all(skip).0
}

/// The same, and every device in Windows' list beside them, by its numbers and name.
pub fn look_all(skip: impl Fn(u16, u16) -> bool) -> (Vec<Found>, Vec<(u16, u16, String)>) {
    let mut found: Vec<Found> = Vec::new();
    let all = breakerbox_hid::list();
    let names: Vec<(u16, u16, String)> = all.iter().map(|listed| (listed.vid, listed.pid, listed.name.clone())).collect();
    let seconds: Vec<(u16, u16, String)> =
        all.iter().filter(|listed| makers::second(listed.vid, listed.pid, listed.usage_page, part_of(&listed.path), listed.feature)).map(|listed| (listed.vid, listed.pid, listed.path.clone())).collect();
    // A Logitech device's part with short reports, where refusals come back.
    let shorts: Vec<(u16, u16, String)> = all.iter().filter(|listed| listed.vid == logitech::VENDOR && listed.usage_page >= 0xFF00 && (listed.input, listed.output) == (7, 7)).map(|listed| (listed.vid, listed.pid, listed.path.clone())).collect();
    for listed in all {
        let Some(family) = family_of(&listed).filter(|_| !skip(listed.vid, listed.pid)) else { continue };
        let rank = |family: Family| match family {
            Family::Razer | Family::Maker(..) | Family::Nzxt | Family::Hub | Family::Fifine | Family::Gigabyte | Family::Bar(_) => 0,
            Family::Lamps(_) => 1,
            Family::Via => 2,
            Family::RongYuan(own_part) => 3 + u8::from(own_part),
            // (What Logitech's own service puts up for Windows' lighting comes
            // after the device itself: with Windows' lighting off it takes
            // colors and shows none.)
            Family::Logitech => 0,
        };
        let short = (family == Family::Logitech).then(|| shorts.iter().find(|has| (has.0, has.1) == (listed.vid, listed.pid)).map(|has| has.2.clone())).flatten();
        let second = short.or_else(|| seconds.iter().find(|has| (has.0, has.1) == (listed.vid, listed.pid)).map(|has| has.2.clone()));
        let one = Found { path: listed.path, vid: listed.vid, pid: listed.pid, name: own_name(&names, listed.vid, listed.pid, listed.name), maker: listed.maker, family, second, windows: None };
        match found.iter_mut().find(|has| (has.vid, has.pid) == (one.vid, one.pid)) {
            Some(has) => {
                let windows = [&*has, &one].into_iter().find_map(|way| match way.family {
                    Family::Lamps(reports) => Some((way.path.clone(), reports)),
                    _ => None,
                });
                if rank(one.family) < rank(has.family) {
                    *has = one;
                }
                has.windows = windows.or(has.windows.take()).filter(|_| has.family == Family::Logitech);
            }
            None => found.push(one),
        }
    }
    (found, names)
}

/// A device's own name. A maker's program can stand a made-up device in
/// front of the real one (Logitech's does for Windows' lighting), which
/// has only its driver's name: the real one's is taken then.
fn own_name(all: &[(u16, u16, String)], vid: u16, pid: u16, name: String) -> String {
    let made_up = |name: &str| name.trim().is_empty() || name.contains("VHF");
    if !made_up(&name) {
        return name;
    }
    let real = all.iter().find(|has| (has.0, has.1) == (vid, pid) && !made_up(&has.2)).map(|has| has.2.clone());
    real.unwrap_or_else(|| if vid == logitech::VENDOR { "Logitech device".to_string() } else { name })
}

fn family_of(listed: &Listed) -> Option<Family> {
    if listed.vid == razer::VENDOR && razer::known(listed.pid) && listed.feature == razer::REPORT {
        return Some(Family::Razer);
    }
    if makers::known(listed.vid, listed.pid, listed.usage_page, part_of(&listed.path), (listed.output, listed.feature)) {
        return Some(Family::Maker(listed.output, listed.feature));
    }
    if gigabyte::known(listed.vid, listed.pid, (listed.usage_page, listed.usage), listed.feature) {
        return Some(Family::Gigabyte);
    }
    if hubs::known(listed.vid, listed.pid, (listed.usage_page, listed.usage), listed.output) {
        return Some(Family::Hub);
    }
    if crate::fifine::known(listed.vid, listed.pid, (listed.usage_page, listed.usage), listed.output) {
        return Some(Family::Fifine);
    }
    if is_pad(listed) && pads::sony(listed.vid, listed.pid).is_some() {
        return Some(Family::Bar(listed.input));
    }
    if nzxt::lit(listed.vid, listed.pid) && listed.output > 1 {
        return Some(Family::Nzxt);
    }
    if listed.usage_page == lamps::USAGE_PAGE {
        return lamps::Reports::from_parts(&listed.parts).map(Family::Lamps);
    }
    if (listed.usage_page, listed.usage) == (via::USAGE_PAGE, via::USAGE) && listed.output == 33 {
        return Some(Family::Via);
    }
    if let Some(own_part) = rongyuan::known(rongyuan::Way { vid: listed.vid, pid: listed.pid, usage_page: listed.usage_page, usage: listed.usage, feature: listed.feature, maker: &listed.maker }) {
        return Some(Family::RongYuan(own_part));
    }
    (listed.vid == logitech::VENDOR && listed.usage_page >= 0xFF00 && listed.output == logitech::REPORT && listed.input == logitech::REPORT).then_some(Family::Logitech)
}

/// The device's own number for the part of it a path leads to, which
/// Windows writes into the path ("mi_03").
fn part_of(path: &str) -> Option<u8> {
    let path = path.to_lowercase();
    let at = path.find("&mi_")? + 4;
    u8::from_str_radix(path.get(at..at + 2)?, 16).ok()
}

/// A plugged-in headset with settings: its model, and the path of each of its ways in.
#[derive(Clone)]
pub struct FoundHeadset {
    pub vid: u16,
    pub pid: u16,
    pub model: &'static crate::headset::Model,
    paths: Vec<String>,
}

/// The headsets in Windows' list that Breakerbox can set. Nothing is sent to any.
pub fn headsets() -> Vec<FoundHeadset> {
    let listed = breakerbox_hid::list();
    let mut found: Vec<FoundHeadset> = Vec::new();
    for one in &listed {
        let Some(model) = crate::headset::model(one.vid, one.pid) else { continue };
        if found.iter().any(|has| (has.vid, has.pid) == (one.vid, one.pid)) {
            continue;
        }
        let way = |(page, usage): (u16, u16)| {
            listed
                .iter()
                .filter(|has| (has.vid, has.pid) == (one.vid, one.pid))
                .find(|has| if page == 0 { has.usage_page >= 0xFF00 && (has.output > 1 || has.feature > 1) } else { (has.usage_page, has.usage) == (page, usage) })
                .map(|has| has.path.clone())
        };
        // Every way it needs has to be there.
        if let Some(paths) = model.ways.iter().map(|wanted| way(*wanted)).collect::<Option<Vec<String>>>() {
            found.push(FoundHeadset { vid: one.vid, pid: one.pid, model, paths });
        }
    }
    found
}

pub fn open_headset(found: &FoundHeadset) -> Result<crate::headset::Headset, String> {
    let wires = found.paths.iter().map(|path| Ok(Box::new(Cable(HidDevice::open_any(path).map_err(said)?)) as Box<dyn Wire>)).collect::<Result<Vec<_>, String>>()?;
    crate::headset::Headset::new(found.model, wires).ok_or_else(|| "part of it is missing".to_string())
}

/// Whether an entry of the list is a joystick or a gamepad.
fn is_pad(listed: &Listed) -> bool {
    listed.usage_page == 1 && matches!(listed.usage, 4 | 5)
}

/// How a controller is listened to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadSort {
    /// Sony's, and whether over the air.
    Sony(pads::Sony, bool),
    /// By the numbers Windows has for its buttons.
    Plain,
    Deck(deck::Model),
}

#[derive(Clone, Debug)]
pub struct FoundPad {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    pub sort: PadSort,
}

/// The game controllers and Stream Decks in Windows' list, and whether an
/// Xbox Adaptive Controller is among those Windows takes for Xbox
/// controllers. Those are left out: Windows has a way of its own for
/// them. Nothing is sent to any.
pub fn pads_here() -> (Vec<FoundPad>, bool) {
    let (mut all, mut adaptive) = (Vec::new(), false);
    for listed in breakerbox_hid::list() {
        let sort = if let Some(model) = deck::model(listed.vid, listed.pid) {
            // Newer ones list more than one part; the first is the one.
            if all.iter().any(|has: &FoundPad| (has.vid, has.pid) == (listed.vid, listed.pid)) || listed.input < 2 {
                continue;
            }
            PadSort::Deck(model)
        } else if is_pad(&listed) {
            if listed.path.to_lowercase().contains("ig_") {
                adaptive |= (listed.vid, listed.pid) == (0x045E, 0x0B0A);
                continue;
            }
            pads::sony(listed.vid, listed.pid).map_or(PadSort::Plain, |sony| PadSort::Sony(sony, pads::over_the_air(listed.input)))
        } else {
            continue;
        };
        let name = match (sort, listed.name.trim()) {
            (PadSort::Sony(sony, _), _) => sony.name().to_string(),
            (PadSort::Deck(model), _) => model.name.to_string(),
            // Sony's one for accessibility doesn't say what it is.
            _ if (listed.vid, listed.pid) == (pads::SONY, 0x0E5F) => "PlayStation Access controller".to_string(),
            // Windows' own name says little ("USB Gamepad").
            _ if let Some((name, _)) = pad_names::known(listed.vid, listed.pid) => name.to_string(),
            (_, "") => "Game controller".to_string(),
            (_, name) => name.to_string(),
        };
        all.push(FoundPad { path: listed.path, vid: listed.vid, pid: listed.pid, name, sort });
    }
    (all, adaptive)
}

/// Opens a way to speak to a device by its path. Windows keeps a mouse's
/// or a keyboard's own part to itself, and many take their colors by
/// just that part (all of Razer's do): it can still be asked and told
/// things by feature reports.
pub fn open_wire(path: &str) -> Result<Box<dyn Wire>, String> {
    let device = HidDevice::open_any(path).or_else(|why| HidDevice::open_beside_windows(path).map_err(|_| why));
    Ok(Box::new(Cable(device.map_err(said)?)))
}

fn nzxt_listed() -> Option<Listed> {
    breakerbox_hid::list().into_iter().find(|listed| nzxt::turns(listed.vid, listed.pid) && listed.output > 1)
}

/// Whether an NZXT cooler or fan controller is plugged in. Nothing is sent.
pub fn nzxt_here() -> bool {
    nzxt_listed().is_some()
}

/// A Razer mouse whose settings Breakerbox knows, where one is plugged
/// in: its product, and the way to the part that takes its settings.
/// Nothing is sent.
pub fn razer_mouse_here() -> Option<(u16, String)> {
    breakerbox_hid::list().into_iter().find(|listed| listed.vid == razer::VENDOR && razer::mouse_known(listed.pid) && listed.feature == razer::REPORT).map(|listed| (listed.pid, listed.path))
}

/// The way to a Redragon M908's settings, where one is plugged in. Nothing is sent.
pub fn redragon_here() -> Option<String> {
    use crate::redragon::{M908, VENDOR};
    breakerbox_hid::list().into_iter().find(|listed| (listed.vid, listed.pid) == (VENDOR, M908) && makers::known(listed.vid, listed.pid, listed.usage_page, part_of(&listed.path), (listed.output, listed.feature))).map(|listed| listed.path)
}

/// Opens it. Nothing is sent yet.
pub fn open_razer_mouse(product: u16, path: &str) -> Option<razer::Mouse> {
    razer::Mouse::new(product, open_wire(path).ok()?)
}

/// Whether a Razer keypad whose keys Breakerbox can run is plugged in,
/// and whether Razer's driver offers its door for the keypad (the
/// driver comes with Razer Synapse). Nothing is opened.
pub fn razer_keypad_here() -> Option<(u16, bool)> {
    let product = breakerbox_hid::list().into_iter().find(|listed| listed.vid == razer::VENDOR && crate::razer_keys::known(listed.pid))?.pid;
    Some((product, keypad_doors(product).len() == 1))
}

fn keypad_doors(product: u16) -> Vec<String> {
    breakerbox_hid::doors(crate::razer_keys::DOOR, &format!("vid_{:04x}&pid_{product:04x}", razer::VENDOR))
}

struct DoorFilter(breakerbox_hid::Door);

impl crate::razer_keys::Filter for DoorFilter {
    fn ask(&self, code: u32, told: &[u8], answer: &mut [u8]) -> std::io::Result<usize> {
        self.0.ask(code, told, answer)
    }

    fn next(&mut self, code: u32, size: usize, wait_ms: u32) -> std::io::Result<Option<Vec<u8>>> {
        self.0.next(code, size, wait_ms)
    }
}

/// A Razer keypad with its keys taken: each press and release is told
/// to whoever holds this, and reaches nothing else. Dropping it hands
/// the keys back and puts the keypad in its own mode again.
pub struct RazerKeypad {
    // In this order: the keys are handed back before the keypad's mode is.
    taken: Option<crate::razer_keys::Taken<DoorFilter>>,
    wire: Box<dyn Wire>,
    product: u16,
}

impl RazerKeypad {
    /// Takes the keys. Razer Synapse and its services must be closed: the driver's door opens for one program only.
    pub fn take() -> Result<RazerKeypad, String> {
        let listed = breakerbox_hid::list().into_iter().find(|listed| listed.vid == razer::VENDOR && crate::razer_keys::known(listed.pid) && listed.feature == razer::REPORT).ok_or("The keypad isn't plugged in.")?;
        let doors = keypad_doors(listed.pid);
        let [door] = doors.as_slice() else {
            return Err(if doors.is_empty() { "Razer's driver isn't there for this keypad. It comes with Razer Synapse.".to_string() } else { "More than one of these keypads is plugged in.".to_string() });
        };
        let door = breakerbox_hid::Door::open(door).map_err(|error| format!("Razer's driver is in use by another program. Close Razer Synapse and stop its services first. ({error})"))?;
        let mut wire = open_wire(&listed.path)?;
        // A keypad that is busy (its lights are being sent, or Synapse has just let go of it) is asked a few times.
        if !(0..5).any(|again| {
            if again > 0 {
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            razer::keys_mode(&mut *wire, listed.pid, true)
        }) {
            razer::keys_mode(&mut *wire, listed.pid, false);
            return Err("The keypad didn't answer.".into());
        }
        match crate::razer_keys::Taken::take(DoorFilter(door)) {
            Ok(taken) => Ok(RazerKeypad { taken: Some(taken), wire, product: listed.pid }),
            Err(why) => {
                razer::keys_mode(&mut *wire, listed.pid, false);
                Err(why)
            }
        }
    }

    /// Lines another program had left in the driver, cleared when the keys were taken: for the log.
    pub fn left_by_others(&self) -> Option<(usize, Vec<u8>)> {
        self.taken.as_ref().and_then(|taken| taken.left_by_others.clone())
    }

    /// The next key pressed or let go, if one was within `wait_ms`.
    pub fn next(&mut self, wait_ms: u32) -> Result<Option<(u8, bool)>, String> {
        self.taken.as_mut().map_or(Ok(None), |taken| taken.next(wait_ms))
    }
}

impl Drop for RazerKeypad {
    fn drop(&mut self) {
        drop(self.taken.take());
        razer::keys_mode(&mut *self.wire, self.product, false);
    }
}

fn fan_box_listed() -> Option<Listed> {
    breakerbox_hid::list().into_iter().find(|listed| (crate::commander::turns(listed.vid, listed.pid) || nzxt::turns(listed.vid, listed.pid)) && listed.output > 1)
}

/// Whose box of fans is plugged in, where it isn't Corsair's iCUE LINK hub: the maker's number. Nothing is sent.
pub fn fan_box_here() -> Option<u16> {
    fan_box_listed().map(|listed| listed.vid)
}

/// Opens it: what its fans go by ("corsair:0c10"), and itself.
pub fn open_fan_box() -> Option<(String, Box<dyn crate::Turns>)> {
    let listed = fan_box_listed()?;
    let wire = Box::new(Cable(HidDevice::open_any(&listed.path).ok()?));
    if listed.vid == nzxt::VENDOR {
        return Some((format!("nzxt:{:04x}", listed.pid), Box::new(nzxt::Nzxt::new(listed.pid, wire).ok()?)));
    }
    Some((format!("corsair:{:04x}", listed.pid), crate::commander::open(listed.pid, listed.output, wire).ok()?))
}

/// Opens one and asks what it is. Its look isn't changed yet.
pub fn open(found: &Found) -> Result<Box<dyn Lit>, String> {
    let wire = open_wire(&found.path)?;
    let name = if found.name.trim().is_empty() { "Unnamed device".to_string() } else { found.name.trim().to_string() };
    Ok(match found.family {
        Family::Razer => Box::new(razer::Razer::new(found.pid, wire).ok_or("not a device Breakerbox knows")?),
        Family::Maker(written, feature) => {
            let other = found.second.as_deref().map(open_wire).transpose()?;
            Box::new(makers::Made::new(found.vid, found.pid, (written, feature), wire, other)?)
        },
        Family::Bar(input) => Box::new(pads::Bar::new(found.vid, found.pid, input, wire)?),
        Family::Hub => hubs::open(found.vid, found.pid, wire)?,
        Family::Fifine => Box::new(crate::fifine::Ring::new(wire)),
        Family::Gigabyte => Box::new(gigabyte::Board::new(found.pid, wire)?),
        Family::Nzxt => Box::new(nzxt::Lights::new(found.pid, wire)?),
        Family::Lamps(reports) => Box::new(lamps::Lamps::new(name, reports, wire)?),
        Family::Via => Box::new(via::Via::new(name, wire)?),
        Family::RongYuan(_) => Box::new(rongyuan::Board::new(name, &found.maker, wire)?),
        Family::Logitech => match (logitech::Logitech::with(name.clone(), found.pid, wire, found.second.as_deref().and_then(|path| open_wire(path).ok())), &found.windows) {
            (Ok(lit), _) => Box::new(lit),
            (Err(_), Some((path, reports))) => Box::new(lamps::Lamps::new(name, *reports, open_wire(path)?)?),
            (Err(why), None) => return Err(why),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_made_up_device_goes_by_the_real_ones_name() {
        let all = [(0x046D, 0xC08B, "HID VHF Driver".to_string()), (0x046D, 0xC08B, "G502 HERO Gaming Mouse".to_string())];
        assert_eq!(own_name(&all, 0x046D, 0xC08B, all[0].2.clone()), "G502 HERO Gaming Mouse");
        assert_eq!(own_name(&all, 0x046D, 0xC099, "HID VHF Driver".into()), "Logitech device");
        assert_eq!(own_name(&all, 0x1B1C, 0x1B7D, "K100".into()), "K100");
    }
}
