//! Logitech's lit gear plugged in by its own cable: keyboards, mice and
//! headsets that speak HID++, as the user's mouse does. Mice behind a
//! receiver, and the mat, have pages of their own.
//!
//! Keyboards that light each key by itself show moving effects: what they
//! are told that way stays in working memory. How is known from OpenRGB
//! (read 2026-12-30, GPL-2.0-or-later); the code is Breakerbox's own.
//! The rest get the steady color: whether a color sent this way is kept in
//! the device's memory isn't known for each of them, and ten a second
//! could wear it out.

use crate::{Kind, Lit, Wire, keys};
use breakerbox_mouse::hidpp::{Channel, Device, Error};

pub const VENDOR: u16 = 0x046D;
/// The length of the reports it is spoken to with.
pub const REPORT: usize = 20;
/// The receivers that come with one keyboard, which is their device 1.
const KEYBOARD_RECEIVERS: [u16; 2] = [0xC541, 0xC545];
/// Lights by key, and the newer lights by zone.
const BY_KEY: u16 = 0x8081;
const EFFECTS: u16 = 0x8071;

struct Over(Box<dyn Wire>);

impl Channel for Over {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
        self.0.write(report)
    }

    fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.0.read()
    }
}

/// How one is lit.
enum Way {
    /// So many zones, the older way.
    Zones(u8),
    /// The newer way: where it is, and each zone with the number its steady color has there.
    Effects(u8, Vec<(u8, u8)>),
    /// Key by key: where it is, where the zones are, each light's number, and what is shown.
    Keys(u8, Option<u8>, Vec<(u8, Option<[u8; 3]>)>),
}

pub struct Logitech {
    device: Device<Over>,
    name: String,
    way: Way,
    spots: Vec<(f32, f32)>,
}

impl Logitech {
    /// Asks what it is. Only questions are sent.
    pub fn new(name: String, pid: u16, wire: Box<dyn Wire>) -> Result<Logitech, String> {
        let mut device = Device::new(Over(wire), if KEYBOARD_RECEIVERS.contains(&pid) { 1 } else { 0xFF });
        let (way, spots) = way_of(&mut device).map_err(|err| format!("{err:?}"))?.ok_or("it has no lights Breakerbox can set")?;
        Ok(Logitech { device, name, way, spots })
    }

    /// The PC has the lights, or the device has its own again.
    fn take(&mut self, place: u8, on: bool) -> Result<(), Error> {
        self.device.ask(place, 5, if on { &[1, 3, 5] } else { &[1, 0, 0] }).map(|_| ())
    }

    fn put(&mut self, colors: &[[u8; 3]]) -> Result<(), Error> {
        let one = colors.first().copied().unwrap_or_default();
        match &mut self.way {
            Way::Zones(zones) => {
                for zone in 0..*zones {
                    self.device.light(zone, one)?;
                }
            }
            Way::Effects(place, zones) => {
                let (place, zones) = (*place, zones.clone());
                self.take(place, true)?;
                let [red, green, blue] = one;
                for (zone, steady) in zones {
                    self.device.ask(place, 1, &[zone, steady, red, green, blue, if one == [0; 3] { 0 } else { 2 }])?;
                }
            }
            Way::Keys(place, effects, lights) => {
                let (place, effects) = (*place, *effects);
                if let Some(effects) = effects.filter(|_| lights.iter().all(|light| light.1.is_none())) {
                    // Its own effects end, in both zones, so they don't cover the keys.
                    self.device.ask(effects, 5, &[1, 3, 5])?;
                    for zone in 0..2 {
                        // A keyboard without the second zone says so.
                        let _ = self.device.ask(effects, 1, &[zone, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
                    }
                }
                let changed: Vec<usize> = (0..lights.len()).filter(|at| lights[*at].1 != colors.get(*at).copied()).collect();
                for four in changed.chunks(4) {
                    let said: Vec<u8> = four.iter().flat_map(|at| std::iter::once(lights[*at].0).chain(colors.get(*at).copied().unwrap_or_default())).collect();
                    self.device.ask(place, 1, &said)?;
                    for at in four {
                        lights[*at].1 = colors.get(*at).copied();
                    }
                }
                if !changed.is_empty() {
                    self.device.ask(place, 7, &[])?;
                }
            }
        }
        Ok(())
    }
}

/// A way to light a device, and where its lights sit.
type Lights = (Way, Vec<(f32, f32)>);

/// Which way a device is lit. Only questions.
fn way_of(device: &mut Device<Over>) -> Result<Option<Lights>, Error> {
    let effects = device.place_of(EFFECTS)?;
    if let Some(place) = device.place_of(BY_KEY)? {
        let mut lights = Vec::new();
        for page in 0..3u8 {
            // Fourteen bytes say which of a page's lights there are.
            let said = device.ask(place, 0, &[0, page])?;
            lights.extend((0..112u16).filter(|light| said[2 + usize::from(light / 8)] & 1 << (light % 8) != 0).filter_map(|light| u8::try_from(u16::from(page) * 112 + light).ok()));
        }
        if !lights.is_empty() {
            let spots = lights.iter().map(|light| key_spot(*light)).collect();
            return Ok(Some((Way::Keys(place, effects, lights.into_iter().map(|light| (light, None)).collect()), spots)));
        }
    }
    let middle = vec![(0.5, 0.5)];
    if let Some(zones) = device.light_zones()?.filter(|zones| (1..=16).contains(zones)) {
        return Ok(Some((Way::Zones(zones), middle)));
    }
    let Some(place) = effects else { return Ok(None) };
    let zones = device.ask(place, 0, &[0xFF, 0xFF, 0])?[2].min(16);
    let mut steady = Vec::new();
    for zone in 0..zones {
        let count = device.ask(place, 0, &[zone, 0xFF])?[4].min(32);
        for effect in 0..count {
            let said = device.ask(place, 0, &[zone, effect, 0, 0])?;
            if said[2..4] == [0, 1] {
                steady.push((zone, effect));
                break;
            }
        }
    }
    Ok((!steady.is_empty()).then_some((Way::Effects(place, steady), middle)))
}

/// Logitech counts its lights as USB counts keys, three lower, with the
/// shifts and their like at 104. Logos and extra keys sit in the corner.
fn key_spot(light: u8) -> (f32, f32) {
    let usb = match light {
        104..=111 => light - 104 + 0xE0,
        _ => light.saturating_add(3),
    };
    keys::USB.iter().find(|key| key.0 == usb && light < 112).map_or((0.0, 0.0), |key| (f32::from(key.1) / 22.0, f32::from(key.2) / 5.0))
}

impl Lit for Logitech {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        let name = self.name.to_lowercase();
        if name.contains("keyboard") || matches!(self.way, Way::Keys(..)) { Kind::Keyboard } else if name.contains("headset") { Kind::Headset } else if name.contains("mouse") { Kind::Mouse } else { Kind::Other }
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        if self.moves() { 100 } else { 500 }
    }

    fn moves(&self) -> bool {
        matches!(self.way, Way::Keys(..))
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let done = self.put(colors);
        if let (Err(_), Way::Keys(_, _, lights)) = (&done, &mut self.way) {
            // Whatever it shows by now, everything is told again.
            lights.iter_mut().for_each(|light| light.1 = None);
        }
        done.map_err(|err| format!("{err:?}"))
    }

    fn let_go(&mut self) {
        if let Way::Effects(place, _) | Way::Keys(_, Some(place), _) = self.way {
            let _ = self.take(place, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{logitech, logitech_keyboard};

    #[test]
    fn each_zone_gets_the_color_and_gear_without_lights_is_left_alone() {
        let (wire, bench) = logitech(3);
        let mut headset = Logitech::new("G635 Gaming Headset".into(), 0x0A89, wire).unwrap();
        assert_eq!((headset.kind(), headset.moves()), (Kind::Headset, false));
        headset.show(&[[5, 6, 7]]).unwrap();
        assert_eq!(bench.shown(), [[5, 6, 7]; 3]);
        assert!(Logitech::new("Plain".into(), 0xC000, logitech(0).0).is_err());
    }

    #[test]
    fn a_keyboard_is_lit_key_by_key_and_only_told_what_changed() {
        let (wire, bench) = logitech_keyboard(true);
        let mut keyboard = Logitech::new("G815 RGB MECHANICAL GAMING KEYBOARD".into(), 0xC33F, wire).unwrap();
        // A, B, the left shift, and the logo.
        assert_eq!((keyboard.kind(), keyboard.moves(), keyboard.spots().len()), (Kind::Keyboard, true, 4));
        assert_eq!(keyboard.spots()[3], (0.0, 0.0));
        assert!(keyboard.spots()[0].0 < keyboard.spots()[1].0 && keyboard.spots()[2].1 > keyboard.spots()[0].1);
        let start = bench.written().len();
        keyboard.show(&[[1, 2, 3]; 4]).unwrap();
        let sent = bench.written();
        let sent: Vec<(u8, u8, &[u8])> = sent[start..].iter().map(|report| (report[2], report[3] >> 4, &report[4..])).collect();
        assert_eq!((sent.len(), sent[0].0, sent[0].1, &sent[0].2[..3]), (5, 7, 5, &[1, 3, 5][..]));
        assert_eq!((sent[3].0, sent[3].1, sent[3].2), (6, 1, &[1, 1, 2, 3, 2, 1, 2, 3, 105, 1, 2, 3, 210, 1, 2, 3][..]));
        assert_eq!((sent[4].0, sent[4].1), (6, 7), "then all are shown");
        let before = bench.written().len();
        keyboard.show(&[[1, 2, 3], [9, 9, 9], [1, 2, 3], [1, 2, 3]]).unwrap();
        assert_eq!((bench.written().len() - before, &bench.written()[before][4..9]), (2, &[2, 9, 9, 9, 0][..]));
        keyboard.let_go();
        assert_eq!(bench.written().last().unwrap()[2..7], [7, 0x50 | (bench.written().last().unwrap()[3] & 0x0F), 1, 0, 0]);
    }

    #[test]
    fn newer_zones_get_the_steady_color_by_its_own_number() {
        let (wire, bench) = logitech_keyboard(false);
        let mut one = Logitech::new("G560".into(), 0x0A78, wire).unwrap();
        assert!(!one.moves());
        one.show(&[[5, 6, 7]]).unwrap();
        let last = bench.written().pop().unwrap();
        assert_eq!((last[2], last[3] >> 4, &last[4..11]), (7, 1, &[1, 2, 5, 6, 7, 2, 0][..]));
    }
}
