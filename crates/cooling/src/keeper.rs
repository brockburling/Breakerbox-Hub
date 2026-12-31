//! Keeping the hub: taking charge of it, giving every fan and the pump
//! its speed each round, keeping the lights on, and letting go when
//! Breakerbox shouldn't be in charge.

use crate::{FanSetting, Follows, Now, Rule, target};
use breakerbox_link::{Attached, Hub, HubError, Kind, Transport};
use std::collections::BTreeMap;
use crate::effects::Effect;
use std::time::{Duration, Instant};

/// The lights on the hub: one colour for everything, a colour of its own
/// for any fan or the cooler (by serial), and how bright, in percent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lights {
    pub all: [u8; 3],
    pub each: BTreeMap<String, [u8; 3]>,
    pub brightness: u8,
    /// What the lights do, and how fast, 1 to 5.
    pub effect: Effect,
    pub speed: u8,
    /// How far across the case each fan sits, in percent, by serial: for
    /// effects that move across it.
    pub place: BTreeMap<String, u8>,
    /// The same, how far down.
    pub place_down: BTreeMap<String, u8>,
    /// A second color for the lights of each fan past its first
    /// `first_ring` of them: the fan's other ring. `None` for one color.
    pub second: Option<[u8; 3]>,
    pub first_ring: u8,
    /// Lighting in layers, the top one first. Where a layer that is on
    /// covers a light, the stack is what the light shows.
    pub layers: Vec<crate::layers::Layer>,
}

impl Default for Lights {
    /// Plain white at 40 %: what Breakerbox showed before colours could
    /// be chosen.
    fn default() -> Lights {
        Lights { all: [255, 255, 255], each: BTreeMap::new(), brightness: 40, effect: Effect::Steady, speed: 3, place: BTreeMap::new(), place_down: BTreeMap::new(), second: None, first_ring: 0, layers: Vec::new() }
    }
}

/// How bright the lights on one hub may be at most, by how many there
/// are: the hub's ports can only power so many at full. The steps are
/// the ones the open project for this hub keeps to (two thirds above
/// 238 lights, one third above 340, a tenth above 442). It counts them
/// for each port; Breakerbox doesn't yet know which port a thing is on,
/// so it counts the whole hub, which can only be more careful.
pub fn brightness_cap(lights: usize) -> f32 {
    match lights {
        0..=238 => 1.0,
        239..=340 => 0.66,
        341..=442 => 0.33,
        _ => 0.1,
    }
}
/// A fan nobody has set runs at this, and the pump at the other.
pub const STEADY_FAN: u8 = 40;
pub const STEADY_PUMP: u8 = 70;
/// This many rounds running without a proper answer, and the hub is let
/// go of and looked for afresh.
pub const MISSES: u8 = 3;

/// Speeds that haven't changed are told to the hub again only this often,
/// to be safe. Lights only when they change: the fans share one wire for
/// all of it, and the less is said on it, the less can disturb them.
const SPEEDS_AGAIN: Duration = Duration::from_secs(60);
/// A temperature that wavers changes a speed by a point or two every
/// second: those wait until this long after the last ones were told.
/// More air wanted in a hurry doesn't wait.
const SPEEDS_APART: Duration = Duration::from_secs(5);
const IN_A_HURRY: u8 = 8;

/// The readings that don't come from the hub.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reads {
    /// The graphics card's temperature.
    pub gpu: Option<f32>,
    /// The processor's temperature.
    pub cpu: Option<f32>,
    /// How busy the processor is, in percent, already smoothed.
    pub load: Option<f32>,
}

/// Where Breakerbox stands with the hub.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Cooling is switched off in Breakerbox: the hub works by itself.
    Off,
    /// Another program has the hub, so Breakerbox leaves it alone.
    HeldBy(String),
    /// No hub was found.
    NoHub,
    /// The hub is there but isn't answering properly.
    NotAnswering,
    InCharge,
}

/// One fan, or the pump, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct FanNow {
    pub channel: u8,
    pub kind: Kind,
    pub serial: String,
    /// Turns a minute.
    pub rpm: Option<u16>,
    /// Its own probe: for the cooler, the liquid.
    pub celsius: Option<f32>,
    /// What Breakerbox last told it, in percent.
    pub percent: Option<u8>,
    /// How many lights it has.
    pub lights: usize,
}

/// What a round came to.
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub standing: Standing,
    pub fans: Vec<FanNow>,
    pub coolant: Option<f32>,
}

impl Status {
    fn only(standing: Standing) -> Status {
        Status { standing, fans: Vec::new(), coolant: None }
    }
}

/// Keeps one hub. `round` is called about once a second; whatever it
/// finds, the hub is never left in Breakerbox's charge without being
/// told its speeds.
pub struct Keeper<T: Transport> {
    open: Box<dyn FnMut() -> Option<T> + Send>,
    hub: Option<Hub<T>>,
    /// What each fan was last told, by its serial.
    last: BTreeMap<String, u8>,
    misses: u8,
    /// How often the hub said no once and was fine right after, and how
    /// often it had to be taken charge of again (its lights go dark for a moment).
    stumbles: u32,
    retaken: u32,
    waits: Option<(Duration, Duration)>,
    /// The one fan being shown, by serial: lit while the rest are dark.
    shown: Option<String>,
    lights: Lights,
    /// What is on the hub, as the last round found it: for painting the
    /// lights between rounds.
    attached: Vec<Attached>,
    /// Which places had a speed and a temperature when the list was last
    /// read: it is read again when one comes or goes. `None` has it read again too.
    listed: Option<Vec<(bool, bool)>>,
    /// Something gave no reading at the last round: gone only if it gives none again.
    fell_silent: bool,
    /// The speeds the hub was last given, and when; and the lights.
    sent_speeds: Option<(Vec<(u8, u8)>, Instant)>,
    sent_lights: Option<Vec<[u8; 3]>>,
    /// How often lights that stand still were sent.
    colors_sent: u32,
    /// When this keeper began: the clock effects run on.
    born: Instant,
}

impl<T: Transport> Keeper<T> {
    /// `open` finds the hub and opens it, or says there is none.
    pub fn new(open: impl FnMut() -> Option<T> + Send + 'static) -> Keeper<T> {
        Keeper { open: Box::new(open), hub: None, last: BTreeMap::new(), misses: 0, stumbles: 0, retaken: 0, waits: None, shown: None, lights: Lights::default(), attached: Vec::new(), listed: None, fell_silent: false, sent_speeds: None, sent_lights: None, colors_sent: 0, born: Instant::now() }
    }

    /// Other waits than the hub's usual ones (for tests).
    pub fn with_waits(mut self, between_tries: Duration, after_taking_charge: Duration) -> Keeper<T> {
        self.waits = Some((between_tries, after_taking_charge));
        self
    }

    /// Shows which fan is which: from the next round on, only the thing
    /// with this serial is lit and the rest are dark. `None` lights
    /// everything again.
    pub fn show(&mut self, serial: Option<String>) {
        self.shown = serial;
    }

    /// The colours and brightness from the next round on.
    pub fn set_lights(&mut self, lights: Lights) {
        self.lights = lights;
    }

    /// How often lights that stand still were sent to the hub.
    pub fn colors_sent(&self) -> u32 {
        self.colors_sent
    }

    /// How often the hub said no and was asked again, and how often it was taken charge of again.
    pub fn troubles(&self) -> (u32, u32) {
        (self.stumbles, self.retaken)
    }

    /// Tells the hub to work by itself again and forgets it.
    pub fn let_go(&mut self) {
        self.attached.clear();
        self.say_all_again();
        if let Some(mut hub) = self.hub.take() {
            let _ = hub.give_back();
        }
        self.last.clear();
        self.misses = 0;
    }

    /// Has the next round read and send everything, whatever was said before.
    fn say_all_again(&mut self) {
        (self.listed, self.sent_speeds, self.sent_lights) = (None, None, None);
    }

    /// One round. `wanted` is whether cooling is switched on in
    /// Breakerbox; `holder` is the other program that has the hub, if
    /// one is running.
    pub fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Status {
        if !wanted {
            self.let_go();
            return Status::only(Standing::Off);
        }
        if let Some(holder) = holder {
            self.let_go();
            return Status::only(Standing::HeldBy(holder.to_string()));
        }
        if self.hub.is_none() {
            let Some(transport) = (self.open)() else { return Status::only(Standing::NoHub) };
            let mut hub = Hub::new(transport);
            if let Some((between_tries, after_taking_charge)) = self.waits {
                hub = hub.with_waits(between_tries, after_taking_charge);
            }
            if hub.take_charge().is_err() {
                return Status::only(Standing::NotAnswering);
            }
            self.hub = Some(hub);
        }
        let mut done = self.work(settings, reads);
        if done == Err(HubError::Refused) {
            // One no can be a hiccup. Taking charge again makes every light
            // go dark for half a second, so it is asked once more first.
            self.stumbles += 1;
            done = self.work(settings, reads);
        }
        if done == Err(HubError::Refused) {
            self.retaken += 1;
            // The hub is working by itself again (the PC slept, or it
            // lost power): take charge again and do the round over.
            let taken = self.hub.as_mut().is_some_and(|hub| hub.take_charge().is_ok());
            if taken {
                done = self.work(settings, reads);
            }
        }
        match done {
            Ok(status) => {
                self.misses = 0;
                status
            }
            Err(_) => {
                self.misses += 1;
                if self.misses >= MISSES {
                    self.let_go();
                }
                Status::only(Standing::NotAnswering)
            }
        }
    }

    /// One go at the hub. After any trouble nothing is taken as said.
    fn work(&mut self, settings: &[FanSetting], reads: &Reads) -> Result<Status, HubError> {
        let done = self.work_once(settings, reads);
        if done.is_err() {
            self.say_all_again();
        }
        done
    }

    /// Reads the hub, and gives everything on it its speed and its lights
    /// where those have changed.
    fn work_once(&mut self, settings: &[FanSetting], reads: &Reads) -> Result<Status, HubError> {
        let Some(hub) = self.hub.as_mut() else { return Ok(Status::only(Standing::NoHub)) };
        let speeds = hub.speeds()?;
        // A moving effect goes on between the two questions, or it hitches once a second.
        if self.moving() {
            self.paint();
        }
        let Some(hub) = self.hub.as_mut() else { return Ok(Status::only(Standing::NoHub)) };
        let heats = hub.temperatures()?;
        let there: Vec<(bool, bool)> = (0..speeds.len().max(heats.len())).map(|place| (speeds.get(place).is_some_and(Option::is_some), heats.get(place).is_some_and(Option::is_some))).collect();
        // Everything on one of the hub's ports can go silent for a moment
        // and be back a second later (seen on the user's, 2026-12-30).
        let only_lost = self.listed.as_ref().is_some_and(|listed| *listed != there && listed.len() == there.len() && listed.iter().zip(&there).all(|(had, has)| (had.0 || !has.0) && (had.1 || !has.1)));
        let moment = only_lost && !self.fell_silent;
        self.fell_silent = only_lost;
        let known = moment || self.listed.as_ref() == Some(&there);
        let attached: Vec<Attached> = if known { self.attached.clone() } else { hub.attached()? };
        if !known {
            // Something new may be there, with neither speed nor color yet.
            (self.sent_speeds, self.sent_lights) = (None, None);
        }
        let heat_of = |thing: &Attached| heats.get(thing.channel as usize).copied().flatten();
        let coolant = attached.iter().find(|thing| thing.kind == Kind::Cooler).and_then(heat_of);

        let mut fans = Vec::with_capacity(attached.len());
        for thing in attached.iter().filter(|thing| thing.kind != Kind::Part) {
            // A setting belongs to the fan it was made for, by serial.
            let own = settings.iter().find(|setting| setting.serial == thing.serial);
            let steady;
            let setting = match own {
                Some(setting) => setting,
                None => {
                    let percent = if thing.kind == Kind::Fan { STEADY_FAN } else { STEADY_PUMP };
                    steady = FanSetting { serial: thing.serial.clone(), rules: vec![Rule { follows: Follows::Fixed(percent), curve: crate::Curve::new(Vec::new()) }], tuning: Default::default() };
                    &steady
                }
            };
            let now = Now { gpu: reads.gpu, cpu: reads.cpu, coolant, own_probe: heat_of(thing), load: reads.load };
            let percent = target(setting, thing.kind, &now, self.last.get(&thing.serial).copied());
            fans.push(FanNow {
                channel: thing.channel,
                kind: thing.kind,
                serial: thing.serial.clone(),
                rpm: speeds.get(thing.channel as usize).copied().flatten(),
                celsius: heat_of(thing),
                percent: Some(percent),
                lights: thing.lights(),
            });
        }
        if !fans.is_empty() {
            let targets: Vec<(u8, u8)> = fans.iter().map(|fan| (fan.channel, fan.percent.unwrap_or(crate::NO_READING))).collect();
            if self.sent_speeds.as_ref().is_none_or(|(sent, at)| worth_telling(sent, &targets, at.elapsed())) {
                hub.set_speeds(&targets)?;
                self.sent_speeds = Some((targets, Instant::now()));
            }
            let color = light_of(&self.lights, self.shown.as_deref(), &attached, self.born.elapsed().as_secs_f32());
            let look: Vec<[u8; 3]> = attached.iter().flat_map(|thing| (0..thing.lights()).map(|light| color(thing, light)).collect::<Vec<_>>()).collect();
            if self.sent_lights.as_ref() != Some(&look) {
                hub.set_lights(&attached, color)?;
                if self.lights.effect == Effect::Steady && !crate::layers::moving(&self.lights.layers) {
                    self.colors_sent += 1;
                }
                self.sent_lights = Some(look);
            }
        }
        if !known {
            self.listed = Some(there);
        }
        self.attached = attached;
        self.last = fans.iter().filter_map(|fan| Some((fan.serial.clone(), fan.percent?))).collect();
        Ok(Status { standing: Standing::InCharge, fans, coolant })
    }
}

/// Whether speeds are told to the hub now, `since` the last ones were.
fn worth_telling(sent: &[(u8, u8)], wanted: &[(u8, u8)], since: Duration) -> bool {
    if sent == wanted {
        return since >= SPEEDS_AGAIN;
    }
    // Another fan, a jump up, or full speed: at once.
    let hurried = sent.len() != wanted.len() || sent.iter().zip(wanted).any(|(had, wants)| had.0 != wants.0 || wants.1 >= had.1.saturating_add(IN_A_HURRY) || (wants.1 == 100 && had.1 != 100));
    // So is a big drop: that is the user choosing another preset.
    let chosen = sent.iter().zip(wanted).any(|(had, wants)| had.1.abs_diff(wants.1) >= IN_A_HURRY);
    hurried || chosen || since >= SPEEDS_APART
}

/// The color each thing on the hub has `seconds` in: its chosen color
/// through the effect, at the brightness set (held back for a great many
/// lights). One fan being shown is lit alone, if it is there.
fn light_of<'a>(lights: &'a Lights, shown: Option<&'a str>, attached: &[Attached], seconds: f32) -> impl Fn(&Attached, usize) -> [u8; 3] + 'a {
    let shown = shown.filter(|serial| attached.iter().any(|thing| thing.serial == *serial));
    let count: usize = attached.iter().map(|thing| thing.lights()).sum();
    let bright = (lights.brightness.min(100) as f32 / 100.0).min(brightness_cap(count));
    // A cooler's screen has a ring of lights that goes with the cooler's own.
    let cooler = attached.iter().find(|thing| thing.kind == Kind::Cooler).cloned();
    move |thing, light| {
        let thing = cooler.as_ref().filter(|_| thing.number == 0x06).unwrap_or(thing);
        if shown.is_some_and(|serial| serial != thing.serial) {
            return [0, 0, 0];
        }
        // A fan's other ring has the second color, where there is one.
        let other_ring = thing.kind == Kind::Fan && light >= usize::from(lights.first_ring);
        let base = match lights.second.filter(|_| other_ring) {
            Some(second) => second,
            None => *lights.each.get(&thing.serial).unwrap_or(&lights.all),
        };
        let across = lights.place.get(&thing.serial).map_or(0.0, |percent| *percent as f32 / 100.0);
        // In layers: each light at its own place round the thing, so a wave runs through the thing itself.
        let down = lights.place_down.get(&thing.serial).map_or(0.5, |percent| *percent as f32 / 100.0);
        let first = if thing.kind == Kind::Fan { usize::from(lights.first_ring) } else { thing.lights() };
        let spot = crate::own::Spot::on_fan(across, down, crate::own::round_of(light, thing.lights(), first));
        // A fan's light also goes by the ring it is in, where the rings are told apart.
        let ring = match (thing.kind == Kind::Fan && lights.first_ring > 0, other_ring) {
            (false, _) => crate::layers::HUB,
            (true, false) => crate::layers::RING_FIRST,
            (true, true) => crate::layers::RING_OTHER,
        };
        if let Some(layered) = crate::layers::stack_any(&lights.layers, &[&thing.serial, crate::layers::HUB, ring], seconds, spot) {
            return layered.map(|part| (part as f32 * bright).round() as u8);
        }
        crate::effects::color_on(lights.effect, base, seconds, spot, lights.speed).map(|part| (part as f32 * bright).round() as u8)
    }
}

impl<T: Transport> Keeper<T> {
    /// How fast everything on the hub is turning right now, by serial:
    /// the same question a round asks, by itself, for a livelier
    /// picture between rounds. Only a read. Nothing while the hub isn't
    /// Breakerbox's; a read that fails is left to the next round.
    pub fn speeds_now(&mut self) -> Vec<(String, u16)> {
        let Some(hub) = self.hub.as_mut() else { return Vec::new() };
        if self.attached.is_empty() {
            return Vec::new();
        }
        let Ok(speeds) = hub.speeds() else { return Vec::new() };
        self.attached.iter().filter_map(|thing| Some((thing.serial.clone(), speeds.get(thing.channel as usize).copied().flatten()?))).collect()
    }

    /// Whether the lights are on the move, and not standing still.
    pub fn moving(&self) -> bool {
        self.lights.effect != Effect::Steady || crate::layers::moving(&self.lights.layers)
    }

    /// Sends the lights as they are this moment, between rounds, while the
    /// hub is in Breakerbox's charge. Lights that stand still, or are off,
    /// are sent over and over too, as the last round had them: left
    /// without word for a while, some fans flash lights of their own. True
    /// while there is something to send again. A send that fails is left to
    /// the next round to deal with.
    pub fn paint(&mut self) -> bool {
        let moving = self.moving();
        let Some(hub) = self.hub.as_mut().filter(|_| !self.attached.is_empty()) else { return false };
        if moving {
            // What the hub shows now isn't what the last round sent.
            self.sent_lights = None;
            return hub.set_lights(&self.attached, light_of(&self.lights, self.shown.as_deref(), &self.attached, self.born.elapsed().as_secs_f32())).is_ok();
        }
        let Some(look) = &self.sent_lights else { return false };
        // The look is in the order of `attached`: where each thing's lights start in it.
        let starts: BTreeMap<u8, usize> = self.attached.iter().scan(0, |from, thing| Some((thing.channel, std::mem::replace(from, *from + thing.lights())))).collect();
        let sent = hub.set_lights(&self.attached, |thing, light| look[starts[&thing.channel] + light]).is_ok();
        if !sent {
            self.sent_lights = None;
        }
        sent
    }
}

impl<T: Transport> Drop for Keeper<T> {
    fn drop(&mut self) {
        self.let_go();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fans_other_ring_has_the_second_color_and_nothing_else_does() {
        let fan = Attached { channel: 2, kind: Kind::Fan, number: 0x01, model: 0, serial: "F".into() };
        let cooler = Attached { channel: 1, kind: Kind::Cooler, number: 0x07, model: 0, serial: "C".into() };
        let things = [fan.clone(), cooler.clone()];
        let lights = Lights { all: [100, 0, 0], second: Some([0, 0, 100]), first_ring: 12, brightness: 100, ..Lights::default() };
        let color = light_of(&lights, None, &things, 0.0);
        let (first, other, on_cooler) = (color(&fan, 11), color(&fan, 12), color(&cooler, 19));
        assert!(first[0] > 0 && first[2] == 0, "{first:?}");
        assert!(other[0] == 0 && other[2] > 0, "{other:?}");
        assert_eq!(on_cooler, first, "the cooler has one color");
        // With no second color every light of the fan is the same.
        let plain = Lights { second: None, ..lights.clone() };
        let color = light_of(&plain, None, &things, 0.0);
        assert_eq!(color(&fan, 0), color(&fan, 33));
        // A layer on the fans' other ring lights that ring alone; one on the first ring, the first alone.
        let layer = |covers: &str| crate::layers::Layer { on: true, covers: vec![covers.to_string()], motion: crate::layers::Motion::Steady, colors: vec![(0, [0, 100, 0, 255])], own: None, but: Vec::new(), millis: 4000, brightness: 100, reverse: false, width: 100, down: false };
        let ringed = Lights { layers: vec![layer(crate::layers::RING_OTHER)], ..lights.clone() };
        let color = light_of(&ringed, None, &things, 0.0);
        assert_eq!((color(&fan, 11), color(&fan, 12), color(&cooler, 19)), (first, [0, 100, 0], on_cooler));
        let ringed = Lights { layers: vec![layer(crate::layers::RING_FIRST)], ..lights.clone() };
        let color = light_of(&ringed, None, &things, 0.0);
        assert_eq!((color(&fan, 11), color(&fan, 12), color(&cooler, 19)), ([0, 100, 0], other, on_cooler), "the cooler has no rings");
    }
    use crate::{Curve, FanSetting, Follows, Rule};
    use breakerbox_link::fake::{Scripted, Thing};
    use breakerbox_link::{Transport, TransportError};
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// The stand-in hub, shared so a test can look at it and change it
    /// while the keeper holds it.
    #[derive(Clone)]
    struct Shared(Arc<Mutex<Scripted>>);

    impl Transport for Shared {
        fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>, TransportError> {
            self.0.lock().unwrap().exchange(packet)
        }
        fn lock(&mut self) -> Result<(), TransportError> {
            self.0.lock().unwrap().lock()
        }
        fn unlock(&mut self) {
            self.0.lock().unwrap().unlock()
        }
    }

    struct Bench {
        hub: Arc<Mutex<Scripted>>,
        opened: Arc<AtomicUsize>,
        keeper: Keeper<Shared>,
    }

    /// A cooler on channel 1 and fans A and B on 2 and 3, working by
    /// itself, and a keeper that can find it.
    fn bench() -> Bench {
        let mut scripted = Scripted::default();
        scripted.plug(1, Thing::new(0x07, "COOLER", 2400, 30.0));
        scripted.plug(2, Thing::new(0x01, "FAN-A", 600, 25.0));
        scripted.plug(3, Thing::new(0x01, "FAN-B", 610, 26.0));
        let hub = Arc::new(Mutex::new(scripted));
        let opened = Arc::new(AtomicUsize::new(0));
        let (handed, count) = (hub.clone(), opened.clone());
        let keeper = Keeper::new(move || {
            count.fetch_add(1, Ordering::SeqCst);
            if handed.lock().unwrap().gone { None } else { Some(Shared(handed.clone())) }
        })
        .with_waits(Duration::ZERO, Duration::ZERO);
        Bench { hub, opened, keeper }
    }

    const NOTHING: Reads = Reads { gpu: None, cpu: None, load: None };

    fn fixed(serial: &str, percent: u8) -> FanSetting {
        FanSetting { serial: serial.into(), rules: vec![Rule { follows: Follows::Fixed(percent), curve: Curve::new(vec![]) }], tuning: Default::default() }
    }

    #[test]
    fn in_charge_it_sets_steady_speeds_and_white_lights() {
        let mut bench = bench();
        let status = bench.keeper.round(true, None, &[], &NOTHING);
        assert_eq!(status.standing, Standing::InCharge);
        let hub = bench.hub.lock().unwrap();
        assert!(hub.in_charge);
        assert_eq!(hub.set.iter().map(|(channel, percent)| (*channel, *percent)).collect::<Vec<_>>(), [(1, 70), (2, 40), (3, 40)]);
        assert_eq!(hub.colours.len(), (20 + 34 + 34) * 3);
        assert!(hub.colours.iter().all(|&byte| byte == 102));
        assert!(!hub.spoken_to_unlocked);
    }

    #[test]
    fn the_status_says_what_each_thing_is_doing() {
        let mut bench = bench();
        let status = bench.keeper.round(true, None, &[], &NOTHING);
        assert_eq!(status.coolant, Some(30.0));
        assert_eq!(status.fans.len(), 3);
        let fan = &status.fans[1];
        assert_eq!((fan.channel, fan.serial.as_str(), fan.rpm, fan.celsius, fan.percent), (2, "FAN-A", Some(600), Some(25.0), Some(40)));
    }

    #[test]
    fn nothing_is_sent_while_icue_runs() {
        let mut bench = bench();
        let status = bench.keeper.round(true, Some("iCUE"), &[], &NOTHING);
        assert_eq!(status.standing, Standing::HeldBy("iCUE".into()));
        assert!(bench.hub.lock().unwrap().sent.is_empty());
        assert_eq!(bench.opened.load(Ordering::SeqCst), 0, "the hub wasn't even opened");
    }

    #[test]
    fn icue_starting_makes_it_let_go_within_one_round() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        let status = bench.keeper.round(true, Some("iCUE's service"), &[], &NOTHING);
        assert_eq!(status.standing, Standing::HeldBy("iCUE's service".into()));
        assert!(!bench.hub.lock().unwrap().in_charge, "the hub was told to work by itself");
        let sent = bench.hub.lock().unwrap().sent.len();
        bench.keeper.round(true, Some("iCUE's service"), &[], &NOTHING);
        assert_eq!(bench.hub.lock().unwrap().sent.len(), sent, "and nothing more was sent");
    }

    #[test]
    fn quitting_gives_the_hub_back() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.keeper.let_go();
        assert!(!bench.hub.lock().unwrap().in_charge);
    }

    #[test]
    fn dropping_the_keeper_gives_the_hub_back() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        drop(bench.keeper);
        assert!(!bench.hub.lock().unwrap().in_charge);
    }

    #[test]
    fn switched_off_it_hands_the_hub_back() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        let status = bench.keeper.round(false, None, &[], &NOTHING);
        assert_eq!(status.standing, Standing::Off);
        assert!(!bench.hub.lock().unwrap().in_charge);
    }

    #[test]
    fn three_misses_and_it_lets_go_then_looks_for_the_hub_again() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().gone = true;
        for _ in 0..3 {
            assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::NotAnswering);
        }
        // Let go of: the next round looks for it afresh, and doesn't find it.
        let opened = bench.opened.load(Ordering::SeqCst);
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::NoHub);
        assert_eq!(bench.opened.load(Ordering::SeqCst), opened + 1);
        // Plugged back in, working by itself as a hub does after power.
        {
            let mut hub = bench.hub.lock().unwrap();
            hub.gone = false;
            hub.in_charge = false;
        }
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::InCharge);
        assert!(bench.hub.lock().unwrap().in_charge);
    }

    #[test]
    fn one_miss_is_not_the_end() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().gone = true;
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().gone = false;
        let opened = bench.opened.load(Ordering::SeqCst);
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::InCharge);
        assert_eq!(bench.opened.load(Ordering::SeqCst), opened, "the same hub, not looked for again");
    }

    #[test]
    fn a_temperature_that_goes_away_sends_its_fans_to_seventy() {
        let mut bench = bench();
        let follows_gpu = FanSetting { serial: "FAN-A".into(), rules: vec![Rule { follows: Follows::Gpu, curve: Curve::new(vec![(30.0, 30), (80.0, 80)]) }], tuning: Default::default() };
        bench.keeper.round(true, None, std::slice::from_ref(&follows_gpu), &Reads { gpu: Some(50.0), cpu: None, load: None });
        assert_eq!(bench.hub.lock().unwrap().set[&2], 50);
        bench.keeper.round(true, None, std::slice::from_ref(&follows_gpu), &NOTHING);
        assert_eq!(bench.hub.lock().unwrap().set[&2], 70);
    }

    #[test]
    fn a_setting_stays_with_its_fan_wherever_it_is_plugged() {
        let mut bench = bench();
        let settings = [fixed("FAN-A", 55), fixed("FAN-GONE", 90)];
        bench.keeper.round(true, None, &settings, &NOTHING);
        assert_eq!(bench.hub.lock().unwrap().set[&2], 55);
        // Fan A moves to channel 5; a new fan takes its old place.
        {
            let mut hub = bench.hub.lock().unwrap();
            hub.set.clear();
            hub.unplug(2);
            hub.plug(5, Thing::new(0x01, "FAN-A", 600, 25.0));
            hub.plug(2, Thing::new(0x01, "FAN-NEW", 600, 25.0));
        }
        bench.keeper.round(true, None, &settings, &NOTHING);
        let hub = bench.hub.lock().unwrap();
        assert_eq!((hub.set[&5], hub.set[&2]), (55, 40), "the setting went with the fan; the new fan got the steady speed");
        assert!(!hub.set.values().any(|&percent| percent == 90), "a setting for a fan that isn't there is given to nobody");
    }

    #[test]
    fn after_sleep_it_takes_charge_again_and_sends_the_colour_again() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        // The PC slept: the hub is working by itself again, lights as it
        // likes.
        {
            let mut hub = bench.hub.lock().unwrap();
            hub.in_charge = false;
            hub.colours.clear();
            hub.set.clear();
        }
        bench.keeper.round(true, None, &[], &NOTHING);
        let status = bench.keeper.round(true, None, &[], &NOTHING);
        assert_eq!(status.standing, Standing::InCharge);
        let hub = bench.hub.lock().unwrap();
        assert!(hub.in_charge);
        assert_eq!(hub.colours.len(), (20 + 34 + 34) * 3);
        assert_eq!(hub.set.len(), 3);
    }

    #[test]
    fn with_nothing_changed_the_hub_is_only_read() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().sent.clear();
        for _ in 0..5 {
            assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::InCharge);
        }
        {
            let hub = bench.hub.lock().unwrap();
            assert!(!hub.sent.iter().any(|packet| matches!(packet[3], 0x06 | 0x07)), "something was written though nothing had changed");
            assert!(!hub.sent.iter().any(|packet| packet[3..6] == [0x0D, 0x01, 0x36]), "the list was read again");
        }
        // A new speed is told at once, and the lights are left be.
        bench.keeper.round(true, None, &[fixed("FAN-A", 55)], &NOTHING);
        let hub = bench.hub.lock().unwrap();
        assert_eq!(hub.set[&2], 55);
        assert!(!hub.sent.iter().any(|packet| packet[3..5] == [0x06, 0x00]));
    }

    #[test]
    fn a_wavering_temperature_is_told_now_and_then_and_more_air_at_once() {
        let soon = Duration::from_secs(1);
        assert!(!worth_telling(&[(1, 70), (2, 40)], &[(1, 70), (2, 42)], soon), "a point or two waits");
        assert!(worth_telling(&[(1, 70), (2, 40)], &[(1, 70), (2, 42)], SPEEDS_APART));
        assert!(worth_telling(&[(1, 70), (2, 40)], &[(1, 70), (2, 48)], soon) && worth_telling(&[(2, 98)], &[(2, 100)], soon));
        assert!(worth_telling(&[(2, 60)], &[(2, 30)], soon), "another preset was chosen");
        assert!(worth_telling(&[(2, 60)], &[(3, 60)], soon) && worth_telling(&[(2, 60)], &[], soon));
        assert!(!worth_telling(&[(2, 60)], &[(2, 60)], SPEEDS_APART) && worth_telling(&[(2, 60)], &[(2, 60)], SPEEDS_AGAIN));
    }

    #[test]
    fn a_fan_that_comes_back_gets_its_speed_and_color_at_once() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().unplug(3);
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).fans.len(), 2);
        {
            let mut hub = bench.hub.lock().unwrap();
            hub.plug(3, Thing::new(0x01, "FAN-B", 610, 26.0));
            hub.set.clear();
            hub.colours.clear();
        }
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).fans.len(), 3);
        let hub = bench.hub.lock().unwrap();
        assert_eq!((hub.set.len(), hub.colours.len()), (3, (20 + 34 + 34) * 3));
    }

    #[test]
    fn one_no_from_the_hub_doesnt_put_its_lights_out() {
        let mut bench = bench();
        bench.keeper.round(true, None, &[], &NOTHING);
        bench.hub.lock().unwrap().sent.clear();
        bench.hub.lock().unwrap().refuse_reads = 1;
        assert_eq!(bench.keeper.round(true, None, &[], &NOTHING).standing, Standing::InCharge);
        let hub = bench.hub.lock().unwrap();
        assert!(!hub.sent.iter().any(|packet| packet[3..7] == [0x01, 0x03, 0x00, 0x02]), "taken charge of again: the lights went dark");
        assert_eq!(bench.keeper.troubles(), (1, 0));
    }

    #[test]
    fn a_coolers_screen_is_lit_with_the_cooler_and_never_given_a_speed() {
        let mut bench = bench();
        bench.hub.lock().unwrap().plug(4, Thing::new(0x06, "SCREEN", 0, 0.0));
        bench.keeper.set_lights(Lights { all: [200, 100, 0], each: [("COOLER".to_string(), [0, 0, 250])].into(), ..Lights::default() });
        let status = bench.keeper.round(true, None, &[], &NOTHING);
        assert_eq!(status.fans.iter().map(|fan| fan.serial.as_str()).collect::<Vec<_>>(), ["COOLER", "FAN-A", "FAN-B"]);
        let hub = bench.hub.lock().unwrap();
        assert!(!hub.set.contains_key(&4));
        assert_eq!(hub.colours.len(), (20 + 34 + 34 + 24) * 3, "every light on the hub gets a color");
        assert_eq!(hub.colours[88 * 3..], hub.colours[..24 * 3].iter().zip(0..).map(|(_, at)| hub.colours[at % 3]).collect::<Vec<u8>>()[..], "the screen's ring goes with the cooler");
    }

    #[test]
    fn a_small_dip_is_remembered_for_each_fan_by_itself() {
        let mut bench = bench();
        let curve = || Curve::new(vec![(30.0, 30), (80.0, 80)]);
        let settings = [FanSetting { serial: "FAN-A".into(), rules: vec![Rule { follows: Follows::Gpu, curve: curve() }], tuning: Default::default() }];
        bench.keeper.round(true, None, &settings, &Reads { gpu: Some(50.0), cpu: None, load: None });
        bench.keeper.round(true, None, &settings, &Reads { gpu: Some(48.0), cpu: None, load: None });
        assert_eq!(bench.hub.lock().unwrap().set[&2], 50, "two points down isn't followed");
        bench.keeper.round(true, None, &settings, &Reads { gpu: Some(40.0), cpu: None, load: None });
        assert_eq!(bench.hub.lock().unwrap().set[&2], 40);
    }

    #[test]
    fn showing_one_fan_lights_that_fan_and_no_other() {
        let mut bench = bench();
        bench.keeper.show(Some("FAN-A".into()));
        bench.keeper.round(true, None, &[], &NOTHING);
        {
            let hub = bench.hub.lock().unwrap();
            let (cooler, fan) = (20 * 3, 34 * 3);
            assert!(hub.colours[..cooler].iter().all(|&byte| byte == 0), "the cooler is dark");
            assert!(hub.colours[cooler..cooler + fan].iter().all(|&byte| byte == 102), "fan A is lit");
            assert!(hub.colours[cooler + fan..].iter().all(|&byte| byte == 0), "fan B is dark");
        }
        bench.keeper.show(None);
        bench.keeper.round(true, None, &[], &NOTHING);
        assert!(bench.hub.lock().unwrap().colours.iter().all(|&byte| byte == 102), "and all are lit again after");
    }

    #[test]
    fn showing_a_fan_that_isnt_there_leaves_every_light_on() {
        let mut bench = bench();
        bench.keeper.show(Some("FAN-GONE".into()));
        bench.keeper.round(true, None, &[], &NOTHING);
        assert!(bench.hub.lock().unwrap().colours.iter().all(|&byte| byte == 102));
    }

    #[test]
    fn the_processors_temperature_reaches_a_fan_that_follows_it() {
        let mut bench = bench();
        let settings = [FanSetting { serial: "FAN-B".into(), rules: vec![Rule { follows: Follows::Cpu, curve: Curve::new(vec![(50.0, 30), (90.0, 100)]) }], tuning: Default::default() }];
        bench.keeper.round(true, None, &settings, &Reads { gpu: None, cpu: Some(70.0), load: None });
        assert_eq!(bench.hub.lock().unwrap().set[&3], 65);
    }

    #[test]
    fn the_lights_are_the_colour_and_brightness_that_were_set() {
        let mut bench = bench();
        bench.keeper.set_lights(Lights { all: [255, 0, 128], each: BTreeMap::new(), brightness: 100, ..Lights::default() });
        bench.keeper.round(true, None, &[], &NOTHING);
        let hub = bench.hub.lock().unwrap();
        assert!(hub.colours.chunks(3).all(|light| light == [255, 0, 128]), "{:?}", &hub.colours[..6]);
    }

    #[test]
    fn lights_are_sent_again_between_rounds_the_same_when_steady_and_not_once_let_go() {
        let mut bench = bench();
        assert!(!bench.keeper.paint(), "painted before the first round");
        for lights in [Lights { all: [200, 100, 0], each: [("FAN-A".to_string(), [0, 0, 250])].into(), ..Lights::default() }, Lights { brightness: 0, ..Lights::default() }] {
            bench.keeper.set_lights(lights);
            bench.keeper.round(true, None, &[], &NOTHING);
            let had = std::mem::take(&mut bench.hub.lock().unwrap().colours);
            assert!(!had.is_empty());
            let changes = bench.keeper.colors_sent();
            assert!(bench.keeper.paint(), "steady lights weren't sent again");
            assert_eq!(bench.hub.lock().unwrap().colours, had, "sent again, but not the same");
            assert_eq!(bench.keeper.colors_sent(), changes, "counted as a change");
        }
        bench.keeper.set_lights(Lights { effect: Effect::Cycle, ..Lights::default() });
        bench.keeper.round(true, None, &[], &NOTHING);
        assert!(bench.keeper.paint(), "moving lights weren't painted");
        bench.keeper.let_go();
        assert!(!bench.keeper.paint(), "painted a hub that was let go of");
    }

    #[test]
    fn brightness_dims_every_colour_alike() {
        let mut bench = bench();
        bench.keeper.set_lights(Lights { all: [200, 100, 0], each: BTreeMap::new(), brightness: 50, ..Lights::default() });
        bench.keeper.round(true, None, &[], &NOTHING);
        assert!(bench.hub.lock().unwrap().colours.chunks(3).all(|light| light == [100, 50, 0]));
    }

    #[test]
    fn a_fan_can_have_a_colour_of_its_own() {
        let mut bench = bench();
        let each = BTreeMap::from([("FAN-B".to_string(), [0, 0, 255])]);
        bench.keeper.set_lights(Lights { all: [255, 255, 255], each, brightness: 100, ..Lights::default() });
        bench.keeper.round(true, None, &[], &NOTHING);
        let hub = bench.hub.lock().unwrap();
        let (cooler, fan) = (20 * 3, 34 * 3);
        assert!(hub.colours[..cooler + fan].iter().all(|&byte| byte == 255), "the cooler and fan A have the color for all");
        assert!(hub.colours[cooler + fan..].chunks(3).all(|light| light == [0, 0, 255]), "fan B has its own");
    }

    #[test]
    fn many_lights_on_one_hub_are_held_back_however_bright_they_are_asked_to_be() {
        assert_eq!(brightness_cap(238), 1.0);
        assert_eq!(brightness_cap(239), 0.66);
        assert_eq!(brightness_cap(341), 0.33);
        assert_eq!(brightness_cap(443), 0.1);
        // Eight fans and a cooler: 292 lights.
        let mut bench = bench();
        {
            let mut hub = bench.hub.lock().unwrap();
            for channel in 4..10 {
                hub.plug(channel, Thing::new(0x01, &format!("FAN-{channel}"), 600, 25.0));
            }
        }
        bench.keeper.set_lights(Lights { all: [255, 255, 255], each: BTreeMap::new(), brightness: 100, ..Lights::default() });
        bench.keeper.round(true, None, &[], &NOTHING);
        assert!(bench.hub.lock().unwrap().colours.iter().all(|&byte| byte == 168), "two thirds, whatever was asked");
    }

    #[test]
    fn the_fan_being_shown_keeps_its_colour_while_the_rest_go_dark() {
        let mut bench = bench();
        bench.keeper.set_lights(Lights { all: [0, 200, 0], each: BTreeMap::new(), brightness: 100, ..Lights::default() });
        bench.keeper.show(Some("FAN-A".into()));
        bench.keeper.round(true, None, &[], &NOTHING);
        let hub = bench.hub.lock().unwrap();
        let (cooler, fan) = (20 * 3, 34 * 3);
        assert!(hub.colours[cooler..cooler + fan].chunks(3).all(|light| light == [0, 200, 0]));
        assert!(hub.colours[..cooler].iter().all(|&byte| byte == 0));
    }
}
