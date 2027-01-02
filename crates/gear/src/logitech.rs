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
/// The older lights by zone.
const ZONES: u16 = 0x8070;

/// The single-color lights some of these have as well, which a program can hold.
const PLAIN_LIGHTS: u16 = 0x1300;

/// A way to have the older zones show a color. All five are ones other
/// programs are known to light a G502 HERO with (G HUB, OpenRGB, and the
/// open project logirgb's notes, MIT, read 2027-01-01);
/// one mouse took every color the first way and showed none, so the user
/// can try them one after another and keep the one that is seen.
pub struct ZoneWay {
    /// The color it is tried with, and what that is called.
    pub color: [u8; 3],
    pub named: &'static str,
    /// It fades in and out.
    pub fades: bool,
    /// The mouse has to run on its own on-board memory, or has to not.
    pub own_memory: bool,
    /// Who has the lights, and whether the mouse reports each round of an effect.
    claim: [u8; 2],
    /// How it goes over to the color: 2 at once, 0 as it likes.
    over: u8,
    /// Kept in the mouse: written only when the color changes.
    kept: bool,
}

pub const ZONE_WAYS: [ZoneWay; 5] = [
    ZoneWay { color: [255, 0, 0], named: "red", fades: false, own_memory: false, claim: [1, 1], over: 2, kept: false },
    ZoneWay { color: [0, 255, 0], named: "green", fades: false, own_memory: false, claim: [0, 0], over: 0, kept: false },
    ZoneWay { color: [180, 0, 255], named: "purple", fades: true, own_memory: false, claim: [1, 0], over: 2, kept: false },
    ZoneWay { color: [0, 0, 255], named: "blue", fades: false, own_memory: true, claim: [0, 0], over: 2, kept: false },
    ZoneWay { color: [255, 255, 255], named: "white", fades: false, own_memory: true, claim: [0, 0], over: 2, kept: true },
];

/// A device by its product number: the way it is lit, and the one being tried, asked for when.
type Choice = (u16, usize, Option<(usize, std::time::Instant)>);

static CHOSEN: std::sync::Mutex<Vec<Choice>> = std::sync::Mutex::new(Vec::new());

fn chosen<T>(pid: u16, with: impl FnOnce(&mut Choice) -> T) -> T {
    let mut all = CHOSEN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(one) = all.iter_mut().find(|one| one.0 == pid) {
        return with(one);
    }
    all.push((pid, 0, None));
    with(all.last_mut().expect("just put there"))
}

/// A try ends by itself when nobody has asked for it this long: the page it was on is gone.
const TRY_FOR: std::time::Duration = std::time::Duration::from_secs(15);

/// Tries a way, in its own color, until told otherwise. To be said again every few seconds.
pub fn try_way(pid: u16, way: Option<usize>) {
    chosen(pid, |one| one.2 = way.filter(|way| *way < ZONE_WAYS.len()).map(|way| (way, std::time::Instant::now())));
}

/// Lights it this way from now on.
pub fn use_way(pid: u16, way: usize) {
    chosen(pid, |one| one.1 = way.min(ZONE_WAYS.len() - 1));
}

/// The way in use now, and whether it is only being tried.
fn way_now(pid: u16) -> (usize, bool) {
    chosen(pid, |one| one.2.filter(|(_, at)| at.elapsed() < TRY_FOR).map_or((one.1, false), |(way, _)| (way, true)))
}

/// The part with twenty-byte reports, and the one with seven-byte ones:
/// a refusal can come back on that.
struct Over(Box<dyn Wire>, Option<Box<dyn Wire>>);

impl Channel for Over {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
        self.0.write(report)
    }

    fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
        if let Some(report) = self.0.read()? {
            return Ok(Some(report));
        }
        self.1.as_mut().map_or(Ok(None), |short| short.read())
    }

    fn clear(&mut self) {
        self.0.flush();
        if let Some(short) = &mut self.1 {
            short.flush();
        }
    }
}

/// What went wrong, with what the device said instead where it gave no answer.
fn said(err: Error) -> String {
    if err == Error::NoAnswer { format!("NoAnswer ({})", breakerbox_mouse::hidpp::missed()) } else { format!("{err:?}") }
}

/// How one is lit.
enum Way {
    /// The older way: where it is, and each zone with the number its steady color has there.
    Zones(u8, Vec<(u8, u8)>),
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
    /// For the older zones: the color last set, and what the device said
    /// it was showing right after. Something else changing it shows then.
    set: Option<([u8; 3], Option<[u8; 16]>)>,
    note: Option<String>,
    /// Times something else has changed the lights.
    changed: u32,
    /// It follows the settings stored in it: it takes colors then, says it shows them, and doesn't (a G502 HERO, 2027-01-01).
    own_memory: bool,
    /// When the PC last asked for the lights: going from its own memory to
    /// the PC and back can take them away again.
    claimed: Option<std::time::Instant>,
    pid: u16,
    /// Which of `ZONE_WAYS` it was last lit, and whether as a try.
    how: (usize, bool),
    /// The last color written to be kept, and what was kept before a try.
    kept: Option<[u8; 3]>,
    before: Vec<[u8; 12]>,
}

impl Logitech {
    /// Asks what it is. Only questions are sent.
    pub fn new(name: String, pid: u16, wire: Box<dyn Wire>) -> Result<Logitech, String> {
        Logitech::with(name, pid, wire, None)
    }

    /// The same, listening for refusals on the device's short part as well.
    pub fn with(name: String, pid: u16, wire: Box<dyn Wire>, short: Option<Box<dyn Wire>>) -> Result<Logitech, String> {
        let mut device = Device::new(Over(wire, short), if KEYBOARD_RECEIVERS.contains(&pid) { 1 } else { 0xFF });
        let (way, spots) = way_of(&mut device).or_else(|_| way_of(&mut device)).map_err(said)?.ok_or("it has no lights Breakerbox can set")?;
        Ok(Logitech { device, name, way, spots, set: None, note: None, changed: 0, own_memory: false, claimed: None, pid, how: (0, false), kept: None, before: Vec::new() })
    }

    /// The PC has the lights, or the device has its own again.
    fn take(&mut self, place: u8, on: bool) -> Result<(), Error> {
        self.device.ask(place, 5, if on { &[1, 3, 5] } else { &[1, 0, 0] }).map(|_| ())
    }

    /// Goes over to the way that is wanted now. What a try has written to be kept is put back.
    fn change_way(&mut self, place: u8, zones: &[(u8, u8)]) {
        let now = way_now(self.pid);
        if now == self.how {
            return;
        }
        for before in std::mem::take(&mut self.before) {
            if now != (self.how.0, false) {
                let mut back = before.to_vec();
                back.push(1);
                let _ = self.device.ask(place, 3, &back);
            }
        }
        if now.1 && ZONE_WAYS[now.0].kept {
            self.before = zones.iter().filter_map(|(zone, _)| self.device.ask(place, 14, &[*zone, 1]).ok()).filter_map(|said| said[..12].try_into().ok()).collect();
        }
        (self.how, self.set, self.claimed, self.kept) = (now, None, None, None);
    }

    /// What it says about its lights, for the log.
    fn tells(&mut self, place: u8, zones: &[(u8, u8)]) -> String {
        let mut all: Vec<String> = Vec::new();
        for (zone, _) in zones {
            let (set, seen) = (self.device.ask(place, 14, &[*zone]), self.device.ask(place, 12, &[*zone]));
            all.push(format!("zone {zone} set to {:02x?}, color now {:02x?}", set.map(|said| said[1..8].to_vec()), seen.map(|said| said[1..4].to_vec())));
        }
        if let Ok(Some(plain)) = self.device.place_of(PLAIN_LIGHTS) {
            let (count, held) = (self.device.ask(plain, 0, &[]).map(|said| said[0]), self.device.ask(plain, 2, &[]).map(|said| said[0]));
            let states: Vec<String> = (0..count.clone().unwrap_or(0).min(4)).map(|light| self.device.ask(plain, 4, &[light]).map_or_else(|err| format!("{err:?}"), |said| format!("{:02x?}", &said[..5]))).collect();
            all.push(format!("plain lights {count:?}, held by a program {held:?}, {}", states.join(" ")));
            if held.is_ok_and(|held| held != 0) {
                // Left held by a program that is gone: they would stay as that left them.
                all.push(format!("let go of: {:?}", self.device.ask(plain, 3, &[0]).map(|_| ())));
            }
        }
        all.join("; ")
    }

    fn put(&mut self, colors: &[[u8; 3]]) -> Result<(), Error> {
        let mut one = colors.first().copied().unwrap_or_default();
        if let Way::Zones(place, zones) = &self.way {
            let (place, zones) = (*place, zones.clone());
            self.change_way(place, &zones);
            if self.how.1 {
                one = ZONE_WAYS[self.how.0].color;
            }
        }
        let how = &ZONE_WAYS[self.how.0];
        match &mut self.way {
            Way::Zones(place, zones) => {
                let (place, zones) = (*place, zones.clone());
                let first = zones.first().map_or(0, |zone| zone.0);
                if self.set.as_ref().is_none_or(|(color, _)| *color == one) {
                    let own = matches!(self.device.settings_from(), Ok(Some(breakerbox_mouse::hidpp::SettingsFrom::Mouse)));
                    if std::mem::replace(&mut self.own_memory, own) != own {
                        // Another way of running: told everything again.
                        self.set = None;
                    }
                }
                if let Some((color, Some(showed))) = self.set
                    && color == one
                {
                    match self.device.ask(place, 14, &[first]) {
                        Ok(now) if now == showed => return Ok(()),
                        Ok(now) => {
                            self.changed += 1;
                            // Enough to see that it happens, and how often.
                            if self.changed <= 5 || self.changed.is_multiple_of(100) {
                                self.note = Some(format!("{}: something else changed the lights ({} times so far; {:02x?}, was {:02x?}), set again", self.name, self.changed, &now[..8], &showed[..8]));
                            }
                        }
                        Err(_) => {}
                    }
                }
                // The PC has the lights from here: without it some (the G502 HERO)
                // take a color and go on showing their own. One that knows no such thing says so.
                let fresh = self.set.is_none();
                let stands = self.set.as_ref().is_some_and(|(color, _)| *color == one);
                let due = self.claimed.is_none_or(|at| at.elapsed() > std::time::Duration::from_secs(1));
                let given = if fresh || stands || due {
                    self.claimed = Some(std::time::Instant::now());
                    self.device.ask(place, 8, &how.claim)
                } else {
                    Ok([0; 16])
                };
                let [red, green, blue] = one;
                // The last byte: 0 is shown for now and kept nowhere. Kept is only what is new.
                let keep = u8::from(how.kept && self.kept != Some(one));
                for (zone, steady) in zones.iter().copied() {
                    let fade = if how.fades && one != [0; 3] { (0..8).find(|look| self.device.ask(place, 2, &[zone, *look]).is_ok_and(|said| said[2..4] == [0, 0x0A])) } else { None };
                    let said = match fade {
                        // Once every four seconds.
                        Some(look) => [zone, look, red, green, blue, 0x0F, 0xA0, 0, 0, 0, 0, 0, keep],
                        None => [zone, steady, red, green, blue, if one == [0; 3] { 0 } else { how.over }, 0, 0, 0, 0, 0, 0, keep],
                    };
                    self.device.ask(place, 3, &said)?;
                }
                if how.kept {
                    self.kept = Some(one);
                }
                // Asked what it shows at first, and once a color stands: not at every step of an effect.
                let showed = if fresh || stands { self.device.ask(place, 14, &[first]).ok() } else { None };
                if fresh {
                    let says = |said: &Result<[u8; 16], Error>| said.as_ref().map_or_else(|err| format!("{err:?}"), |said| format!("{:02x?}", &said[..3]));
                    let held = self.device.ask(place, 7, &[]);
                    let memory = self.device.settings_from();
                    let tells = self.tells(place, &zones);
                    self.note = Some(format!("{}: zones and steady looks {zones:?}, lights given to the PC: {}, now {}, settings from {memory:?}, {}", self.name, says(&given), says(&held), tells));
                    if let Some(note) = &mut self.note {
                        *note = format!("{note} [way {}{}]", self.how.0 + 1, if self.how.1 { ", a try" } else { "" });
                    }
                }
                self.set = Some((one, showed));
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
    if let Some(place) = device.place_of(ZONES)? {
        let zones = device.ask(place, 0, &[])?[0];
        if (1..=16).contains(&zones) {
            let mut steady = Vec::new();
            for zone in 0..zones {
                // Each zone counts its looks its own way. One that won't say has the steady color at 1, as most do.
                let count = device.ask(place, 1, &[zone]).map_or(0, |said| said[3].min(32));
                let found = (0..count).find(|look| device.ask(place, 2, &[zone, *look]).is_ok_and(|said| said[2..4] == [0, 1]));
                steady.push((zone, found.unwrap_or(1)));
            }
            return Ok(Some((Way::Zones(place, steady), middle)));
        }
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
        // (The older zones too: what they are told goes nowhere but working
        // memory, by the byte that says so, which both of OpenRGB's ways set.)
        let how = &ZONE_WAYS[way_now(self.pid).0];
        matches!(self.way, Way::Keys(..)) || (self.can_try() && !how.fades && !how.kept)
    }

    fn again(&self) -> Option<u64> {
        // Looked at every few seconds: another program (Windows' own lighting,
        // by way of Logitech's service) may have painted over the color.
        self.can_try().then_some(if way_now(self.pid) == self.how { 3000 } else { 0 })
    }

    fn note(&mut self) -> Option<String> {
        self.note.take()
    }

    fn needs(&self) -> Option<&'static str> {
        match (ZONE_WAYS[self.how.0].own_memory, self.own_memory) {
            _ if self.how.1 || !self.can_try() => None,
            (false, true) => Some("To light this mouse from Breakerbox, turn off On-board memory on the Mouse page."),
            (true, false) if self.set.is_some() => Some("To light this mouse from Breakerbox, turn on On-board memory on the Mouse page."),
            _ => None,
        }
    }

    fn can_try(&self) -> bool {
        matches!(self.way, Way::Zones(..))
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        // A question that got lost is no reason to go dark: once more before it counts.
        let done = self.put(colors).or_else(|_| {
            (self.set, self.claimed) = (None, None);
            self.put(colors)
        });
        if done.is_err() {
            // Asked for the lights again, and told everything again, next time.
            (self.set, self.claimed) = (None, None);
        }
        if let (Err(_), Way::Keys(_, _, lights)) = (&done, &mut self.way) {
            // Whatever it shows by now, everything is told again.
            lights.iter_mut().for_each(|light| light.1 = None);
        }
        done.map_err(said)
    }

    fn let_go(&mut self) {
        if let Way::Effects(place, _) | Way::Keys(_, Some(place), _) = self.way {
            let _ = self.take(place, false);
        }
        if let Way::Zones(place, _) = self.way {
            self.set = None;
            for before in std::mem::take(&mut self.before) {
                // (The program ends in the middle of a try.)
                let _ = self.device.ask(place, 3, &[&before[..], &[1]].concat());
            }
            let _ = self.device.ask(place, 8, &[0, 0]);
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
        assert_eq!((headset.kind(), headset.moves()), (Kind::Headset, true));
        headset.show(&[[5, 6, 7]]).unwrap();
        assert_eq!(bench.shown(), [[5, 6, 7]; 3]);
        assert!(!bench.own_look(), "the PC was given the lights first");
        assert!(headset.note().is_some_and(|note| note.contains("zones and steady looks [(0, 2)")));
        // Left alone while the color stands, and set again once something else has painted over it.
        let before = bench.written().len();
        headset.show(&[[5, 6, 7]]).unwrap();
        assert!(bench.written()[before..].iter().all(|report| report[2] != 5 || report[3] >> 4 == 14), "only asked");
        bench.paint([9, 9, 9]);
        headset.show(&[[5, 6, 7]]).unwrap();
        assert_eq!(bench.shown(), [[5, 6, 7]; 3]);
        assert!(headset.note().is_some_and(|note| note.contains("something else changed")));
        headset.let_go();
        assert!(bench.own_look());
        assert!(Logitech::new("Plain".into(), 0xC000, logitech(0).0).is_err());
    }

    #[test]
    fn each_way_can_be_tried_and_the_one_that_works_kept() {
        let (wire, bench) = logitech(2);
        // (A number of its own: what is chosen is kept for all of a kind.)
        let pid = 0xC0FE;
        let mut mouse = Logitech::new("A mouse".into(), pid, wire).unwrap();
        mouse.show(&[[5, 6, 7]]).unwrap();
        assert_eq!((mouse.can_try(), mouse.again()), (true, Some(3000)));
        for (way, how) in ZONE_WAYS.iter().enumerate() {
            try_way(pid, Some(way));
            assert_eq!(mouse.again(), Some(0), "asked for at once");
            let before = bench.written().len();
            mouse.show(&[[5, 6, 7]]).unwrap();
            let sent = bench.written();
            let sent: Vec<_> = sent[before..].iter().filter(|report| report[2] == 5 && matches!(report[3] >> 4, 3 | 8)).collect();
            assert_eq!((sent.len(), &sent[0][4..6]), (3, &how.claim[..]), "{}", how.named);
            assert_eq!((&sent[1][6..9], sent[1][16]), (&how.color[..], u8::from(how.kept)));
            assert_eq!(mouse.needs(), None);
        }
        // Given up: what was kept before comes back, and then the usual color.
        try_way(pid, None);
        let before = bench.written().len();
        mouse.show(&[[5, 6, 7]]).unwrap();
        assert_eq!(bench.written()[before..].iter().filter(|report| report[2] == 5 && report[3] >> 4 == 3 && report[16] == 1).count(), 2);
        assert_eq!(bench.shown(), [[5, 6, 7]; 2]);
        // Chosen: the user's own color that way, written to be kept only when it changes.
        use_way(pid, 4);
        assert!(!mouse.moves());
        let before = bench.written().len();
        for color in [[1, 2, 3], [1, 2, 3], [4, 5, 6]] {
            mouse.show(&[color]).unwrap();
            bench.paint([9, 9, 9]);
        }
        assert_eq!(bench.written()[before..].iter().filter(|report| report[2] == 5 && report[3] >> 4 == 3 && report[16] == 1).count(), 4);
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
