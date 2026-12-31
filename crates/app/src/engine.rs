//! The working part of Breakerbox: it owns the device list and the
//! temperature sources, on a thread of its own, and answers the window.

use breakerbox_cooling::{Curve, FanSetting, Keeper, Lights, Reads, Rule, Smoothed, Standing};
use breakerbox_core::{CardLights, LightEffect, MemoryLights, StripLights, Cooling, CoolingState, FanInfo, FanRule, Follows, Kind, Lighting, Maker, PROTOCOL, Preset, Reading, Reply, Request, VERSION};
use breakerbox_devices::{Lister, discover, holder};
use breakerbox_link::Transport;
use breakerbox_sensors::Source;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often temperatures are read while someone is watching.
pub const SENSOR_INTERVAL: Duration = Duration::from_secs(1);

/// How often fans and pump are given their speeds while Breakerbox is in
/// charge of them.
pub const COOLING_INTERVAL: Duration = Duration::from_secs(1);

/// How often the speeds alone are read between rounds, while a window
/// keeps asking for them.
pub const SPEEDS_EVERY: Duration = Duration::from_secs(1);
/// How long after the last ask the speeds go on being read.
/// (Longer than `SPEEDS_EVERY`, or they would stop between two asks.)
const SPEEDS_ASKED_FOR: Duration = Duration::from_millis(2500);

/// How many seconds the processor's temperature is smoothed over before
/// fans follow it.
const CPU_SMOOTHING: f32 = 4.0;

/// Whatever keeps the fans and the pump. Dropping it hands them back.
pub trait Cooler: Send {
    /// One round: `wanted` is whether cooling is switched on, `holder`
    /// the other program that has the hub, if one is running.
    fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Cooling;

    /// From the next round on, lights only the thing with this serial;
    /// `None` lights everything again.
    fn show(&mut self, serial: Option<&str>);

    /// The colours and the brightness from the next round on.
    fn lights(&mut self, lights: &Lights);
    /// Sends moving lights again between rounds. True while there is
    /// something moving to send.
    fn paint(&mut self) -> bool {
        false
    }
    /// How fast each fan and the pump are turning right now, by serial,
    /// read by itself between rounds. Changes nothing.
    fn speeds(&mut self) -> Vec<(String, u16)> {
        Vec::new()
    }
    /// How often lights that stand still were sent to it.
    fn colors_sent(&self) -> u32 {
        0
    }
    /// How often it said no and was asked again, and how often it had to
    /// be taken charge of again.
    fn troubles(&self) -> (u32, u32) {
        (0, 0)
    }
}

/// What is remembered about cooling between runs, in `cooling.json`.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(default)]
struct Saved {
    /// Whether Breakerbox is to be in charge of the fans and the pump.
    on: bool,
    /// The user's own names, by each fan's serial.
    names: BTreeMap<String, String>,
    /// The presets. `None` until the first start, which begins with a
    /// few to change or remove.
    presets: Option<Vec<Preset>>,
    /// Which preset each fan has, by the fan's serial.
    assigned: BTreeMap<String, u32>,
    /// The fans the user has set to a steady speed: a fan seen for the
    /// first time starts on Balanced, these are left as chosen. `None`
    /// in a file from before fans started on Balanced.
    steady: Option<std::collections::BTreeSet<String>>,
    /// The lights of the fans and the cooler.
    lighting: Lighting,
    /// The temperature warnings.
    #[serde(default)]
    warnings: Vec<breakerbox_core::Warning>,
    /// The fans and the pump as the hub last listed them, so they can be
    /// shown, named and given presets while the hub isn't Breakerbox's.
    seen: Vec<Seen>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Seen {
    serial: String,
    pump: bool,
    channel: u8,
}

/// The presets a first start begins with.
fn starters() -> Vec<Preset> {
    let preset = |id: u32, name: &str, follows: Follows, points: &[(f32, u8)]| Preset { id, name: name.to_string(), rules: vec![FanRule { follows, points: points.to_vec(), steps: false }], tuning: Default::default() };
    vec![
        preset(1, "Quiet", Follows::Coolant, &[(28.0, 25), (34.0, 35), (40.0, 60), (45.0, 100)]),
        preset(2, "Balanced", Follows::Coolant, &[(26.0, 30), (32.0, 45), (38.0, 70), (43.0, 100)]),
        preset(3, "GPU", Follows::Gpu, &[(40.0, 30), (60.0, 50), (75.0, 75), (85.0, 100)]),
        preset(4, "CPU", Follows::Cpu, &[(50.0, 30), (65.0, 45), (78.0, 70), (88.0, 100)]),
    ]
}

impl Saved {
    /// The rules as the cooler takes them.
    fn settings(&self) -> Vec<FanSetting> {
        let rule = |rule: &FanRule| Rule {
            follows: match rule.follows {
                Follows::Gpu => breakerbox_cooling::Follows::Gpu,
                Follows::Cpu => breakerbox_cooling::Follows::Cpu,
                Follows::Coolant => breakerbox_cooling::Follows::Coolant,
                Follows::OwnProbe => breakerbox_cooling::Follows::OwnProbe,
                Follows::Load => breakerbox_cooling::Follows::Load,
                Follows::Fixed(percent) => breakerbox_cooling::Follows::Fixed(percent),
            },
            curve: Curve::new(rule.points.clone()).stepped(rule.steps),
        };
        self.assigned
            .iter()
            .filter_map(|(serial, id)| {
                let preset = self.preset(*id)?;
                let tuning = breakerbox_cooling::Tuning {
                    mix: match preset.tuning.mix {
                        breakerbox_core::Mix::Highest => breakerbox_cooling::Mix::Highest,
                        breakerbox_core::Mix::Lowest => breakerbox_cooling::Mix::Lowest,
                        breakerbox_core::Mix::Average => breakerbox_cooling::Mix::Average,
                    },
                    ignore_under: preset.tuning.ignore_under,
                    step_up: preset.tuning.step_up,
                    step_down: preset.tuning.step_down,
                    may_stop: false,
                };
                Some(FanSetting { serial: serial.clone(), rules: preset.rules.iter().map(rule).collect(), tuning })
            })
            .collect()
    }

    /// Starts each fan seen for the first time on Balanced, where that
    /// preset still exists: not the pump, not a fan seen before, and not
    /// one the user set to a steady speed. One on the motherboard stays
    /// the board's until the user gives it a preset. Says whether any was.
    fn start_new(&mut self, now: &[Seen]) -> bool {
        let Some(balanced) = self.presets().iter().find(|preset| preset.name == "Balanced").map(|preset| preset.id) else { return false };
        let mut any = false;
        for fan in now.iter().filter(|fan| !fan.pump && !fan.serial.starts_with(crate::boardfans::BOARD)) {
            let known = self.seen.iter().any(|seen| seen.serial == fan.serial);
            let steady = self.steady.as_ref().is_some_and(|steady| steady.contains(&fan.serial));
            if !known && !steady && !self.assigned.contains_key(&fan.serial) {
                self.assigned.insert(fan.serial.clone(), balanced);
                any = true;
            }
        }
        any
    }

    fn presets(&self) -> &[Preset] {
        self.presets.as_deref().unwrap_or_default()
    }

    fn preset(&self, id: u32) -> Option<&Preset> {
        self.presets().iter().find(|preset| preset.id == id)
    }

    /// A file that isn't there or can't be read is the same as nothing
    /// saved: cooling off, no names.
    fn load(dir: Option<&Path>) -> Saved {
        let mut saved: Saved = dir.and_then(|dir| std::fs::read_to_string(dir.join(COOLING_FILE)).ok()).and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        // With nothing kept yet (a first start), Breakerbox lights
        // everything it can: the graphics card, the memory, the strips,
        // the keyboard and the mat, each until the user hands it back
        // on the Lighting page. One held by another program's service
        // is taken as soon as that lets go.
        if dir.is_some_and(|dir| !dir.join(COOLING_FILE).exists()) {
            let lights = &mut saved.lighting;
            (lights.card, lights.memory, lights.strips, lights.keyboard, lights.mat) = (true, true, true, true, true);
        }
        if saved.presets.is_none() {
            saved.presets = Some(starters());
        }
        // A file from before fans started on Balanced: a fan already seen
        // and on no preset was left steady by its user, and stays so.
        if saved.steady.is_none() {
            let left: std::collections::BTreeSet<String> = saved.seen.iter().filter(|fan| !fan.pump && !saved.assigned.contains_key(&fan.serial)).map(|fan| fan.serial.clone()).collect();
            saved.steady = Some(left);
        }
        saved
    }

    /// Written beside the old file and then swapped in, so a half-written
    /// file is never the one that is read.
    fn save(&self, dir: Option<&Path>) {
        let Some(dir) = dir else { return };
        let (new, file) = (dir.join(format!("{COOLING_FILE}.new")), dir.join(COOLING_FILE));
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&new, text)).and_then(|()| std::fs::rename(&new, &file));
        if written.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        crate::changes::ring();
    }
}

const COOLING_FILE: &str = "cooling.json";

impl<T: Transport + Send> Cooler for Keeper<T> {
    fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Cooling {
        let status = Keeper::round(self, wanted, holder, settings, reads);
        let lights: usize = status.fans.iter().map(|fan| fan.lights).sum();
        Cooling {
            lighting: Lighting::default(),
            card: None,
            memory: None,
            strips: None,
            keyboard: None,
            mat: None,
            warnings: Vec::new(),
            over: Vec::new(),
            spinning: None,
            brightest: (breakerbox_cooling::brightness_cap(lights) * 100.0) as u8,
            state: match status.standing {
                Standing::Off => CoolingState::Off,
                Standing::HeldBy(holder) => CoolingState::HeldBy(holder),
                Standing::NoHub => CoolingState::NoHub,
                Standing::NotAnswering => CoolingState::NotAnswering,
                Standing::InCharge => CoolingState::InCharge,
            },
            fans: status
                .fans
                .into_iter()
                .map(|fan| FanInfo { channel: fan.channel, pump: fan.kind != breakerbox_link::Kind::Fan, serial: fan.serial, name: None, rules: Vec::new(), preset: None, rpm: fan.rpm, celsius: fan.celsius, percent: fan.percent, note: None })
                .collect(),
            coolant: status.coolant,
            showing: None,
            presets: Vec::new(),
        }
    }

    fn show(&mut self, serial: Option<&str>) {
        Keeper::show(self, serial.map(str::to_string));
    }

    fn lights(&mut self, lights: &Lights) {
        Keeper::set_lights(self, lights.clone());
    }
    fn paint(&mut self) -> bool {
        Keeper::paint(self)
    }
    fn speeds(&mut self) -> Vec<(String, u16)> {
        Keeper::speeds_now(self)
    }
    fn troubles(&self) -> (u32, u32) {
        Keeper::troubles(self)
    }
    fn colors_sent(&self) -> u32 {
        Keeper::colors_sent(self)
    }
}

// A command is made, sent and read once: not worth a box around it.
#[allow(clippy::large_enum_variant)]
enum Command {
    Ask(Request, Sender<Reply>),
    Stop,
}

/// A handle on the engine's thread. Dropping it stops the thread.
pub struct Engine {
    commands: Sender<Command>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// The graphics card's lights, as the engine sees them.
pub trait Card: Send {
    /// One round: `wanted` is the colour every light is to have, or
    /// nothing to leave the card to its own effect; `held` names a
    /// running program that drives the card's lights itself.
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> CardLights;
}

/// The rest between two sends of moving lights, as OpenLinkHub has it: about
/// thirty a second, as a send takes some 14 ms itself (the hub takes
/// about seventy a second, measured on the user's, 2026-12-22).
const PAINT_EVERY: Duration = Duration::from_millis(20);
/// And of lights that stand still.
const STILL_EVERY: Duration = Duration::from_millis(50);

/// How long a fan found by its speed runs at full before everything goes
/// back to its presets by itself.
// Long enough to see: the hub brings a fan up to speed slowly by
// itself (some tens of RPM a second on the user's own), whatever it is
// asked for. Stop ends it sooner.
const SPIN_FOR: Duration = Duration::from_secs(45);
/// A find by speed is called off once anything the PC reads is this hot,
/// in degrees Celsius.
const SPIN_UNTIL_HOTTER_THAN: f32 = 80.0;

/// The settings in force: the usual ones, or, while a warning that asks
/// for it is over, every fan at full. Pumps are as they were.
fn in_force(usual: &[FanSetting], full: bool, seen: &[Seen]) -> Vec<FanSetting> {
    if !full {
        return usual.to_vec();
    }
    let at_full = vec![Rule { follows: breakerbox_cooling::Follows::Fixed(100), curve: Curve::new(Vec::new()) }];
    seen.iter()
        .filter_map(|fan| {
            if fan.pump {
                usual.iter().find(|setting| setting.serial == fan.serial).cloned()
            } else {
                Some(FanSetting { serial: fan.serial.clone(), rules: at_full.clone(), tuning: Default::default() })
            }
        })
        .collect()
}

/// The settings while one fan is being found by its speed: that fan at
/// full, every other fan asked for nothing (the cooler holds them at the
/// lowest it allows), and pumps as they were.
fn spin_settings(usual: &[FanSetting], seen: &[Seen], chosen: &str) -> Vec<FanSetting> {
    let steady = |percent: u8| vec![Rule { follows: breakerbox_cooling::Follows::Fixed(percent), curve: Curve::new(Vec::new()) }];
    seen.iter()
        .filter_map(|fan| {
            // One on the motherboard may cool the processor: only ever sped up.
            if fan.pump || (fan.serial != chosen && fan.serial.starts_with(crate::boardfans::BOARD)) {
                usual.iter().find(|setting| setting.serial == fan.serial).cloned()
            } else {
                // The others may go all the way down, so the one is plain
                // to hear. (The hub may still keep them turning slowly.)
                let (percent, may_stop) = if fan.serial == chosen { (100, false) } else { (0, true) };
                Some(FanSetting { serial: fan.serial.clone(), rules: steady(percent), tuning: breakerbox_cooling::Tuning { may_stop, ..Default::default() } })
            }
        })
        .collect()
}

/// The lights that aren't on the hub: the graphics card's, the memory's,
/// the light strips', the keyboard's and (last) the mouse mat's, which is
/// lit the way the keyboard is.
pub type InsideLights = (Option<Box<dyn Card>>, Option<Box<dyn Memory>>, Option<Box<dyn Strips>>, Option<Box<dyn Keys>>, Option<Box<dyn Keys>>);

/// The keyboard's lights, as the engine sees them.
pub trait Keys: Send {
    /// One round, as for the strips.
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights;
    /// The keys that have a color of their own, each named by its light,
    /// said before the round they are for. The rest take `wanted`.
    fn own(&mut self, _: Vec<(u8, [u8; 3])>) {}
}

/// What a key's own color is filed under among the lights' colors.
pub fn key_light(light: u8) -> String {
    format!("key:{light}")
}

/// The light strips, as the engine sees them.
pub trait Strips: Send {
    /// One round, as for the card. `held` names a running program that
    /// drives the strips itself.
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights;
}

/// The memory's lights, as the engine sees them.
pub trait Memory: Send {
    /// One round, as for the card. `held` names a running program the
    /// driver is left alone for.
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> MemoryLights;
}

/// The layers as the lights' code has them.
pub(crate) fn layers_of(lighting: &Lighting) -> Vec<breakerbox_cooling::layers::Layer> {
    use breakerbox_cooling::layers::{Layer, Motion};
    use breakerbox_core::LayerMotion;
    // The effect of the user's own lies under every layer, on every light without a color of its own.
    let under = lighting.own.iter().map(|own| (own, true));
    lighting
        .layers
        .iter()
        .map(|layer| (layer, false))
        .chain(under)
        .map(|(layer, under)| Layer {
            on: layer.on || under,
            own: layer.own.as_ref().map(own_of),
            but: if under { lighting.each.keys().cloned().collect() } else { Vec::new() },
            covers: if under { Vec::new() } else { layer.covers.clone() },
            motion: match layer.motion {
                LayerMotion::Steady => Motion::Steady,
                LayerMotion::Gradient => Motion::Gradient,
                LayerMotion::Wave => Motion::Wave,
                LayerMotion::Shift => Motion::Shift,
                LayerMotion::Rainbow => Motion::Rainbow,
                LayerMotion::Breathing => Motion::Breathing,
                LayerMotion::Rain => Motion::Rain,
                LayerMotion::Screen => Motion::Screen,
                LayerMotion::Keys => Motion::Keys,
            },
            colors: layer.colors.clone(),
            millis: layer.millis,
            brightness: layer.brightness,
            reverse: layer.reverse,
            width: layer.width,
            down: layer.down,
        })
        .collect()
}

/// A made effect's recipe, as the lights' code has it.
pub(crate) fn own_of(own: &breakerbox_core::OwnEffect) -> breakerbox_cooling::own::Own {
    use breakerbox_cooling::own::{Beat, Does, Follow, Own, Path};
    use breakerbox_core::{OwnBeat, OwnDoes, OwnFollow, OwnPath};
    Own {
        path: match own.path {
            OwnPath::Together => Path::Together,
            OwnPath::Across => Path::Across,
            OwnPath::Down => Path::Down,
            OwnPath::Outward => Path::Outward,
            OwnPath::Around => Path::Around,
            OwnPath::Scattered => Path::Scattered,
        },
        beat: match own.beat {
            OwnBeat::Steady => Beat::Steady,
            OwnBeat::Fade => Beat::Fade,
            OwnBeat::Heartbeat => Beat::Heartbeat,
            OwnBeat::Trail => Beat::Trail,
            OwnBeat::Twinkle => Beat::Twinkle,
        },
        follow: match own.follow {
            OwnFollow::Nothing => Follow::Nothing,
            OwnFollow::Gpu => Follow::Gpu,
            OwnFollow::Cpu => Follow::Cpu,
            OwnFollow::Coolant => Follow::Coolant,
            OwnFollow::Sound => Follow::Sound,
        },
        does: match own.does {
            OwnDoes::Color => Does::Color,
            OwnDoes::Brightness => Does::Brightness,
            OwnDoes::Fill => Does::Fill,
        },
        from: own.from,
        to: own.to,
        back: own.back,
        edges: own.edges,
        times: own.times,
    }
}

/// Whether anything lit goes by a temperature: they are then read with nobody watching.
fn by_heat(lighting: &Lighting) -> bool {
    use breakerbox_core::OwnFollow;
    !lighting.off && lighting.made().any(|own| matches!(own.follow, OwnFollow::Gpu | OwnFollow::Cpu | OwnFollow::Coolant))
}

/// Whether anything lit goes by how loud the PC is.
pub(crate) fn by_sound(lighting: &Lighting) -> bool {
    !lighting.off && lighting.made().any(|own| own.follow == breakerbox_core::OwnFollow::Sound)
}

/// Whether anything lit goes by what the screen shows, or by the keys pressed.
pub(crate) fn by_screen(lighting: &Lighting) -> bool {
    use breakerbox_core::LayerMotion;
    !lighting.off && ((lighting.own.is_none() && lighting.effect == LightEffect::Screen) || lighting.layers.iter().any(|layer| layer.on && layer.own.is_none() && layer.motion == LayerMotion::Screen))
}

pub(crate) fn by_keys(lighting: &Lighting) -> bool {
    use breakerbox_core::LayerMotion;
    !lighting.off && ((lighting.own.is_none() && lighting.effect == LightEffect::Keys) || lighting.layers.iter().any(|layer| layer.on && layer.own.is_none() && layer.motion == LayerMotion::Keys))
}

/// Has the screen and the keys watched for as long as a light goes by them.
pub(crate) fn heed(lighting: &Lighting) {
    if by_sound(lighting) {
        crate::soundlight::heed();
    }
    if by_screen(lighting) {
        crate::screenlight::heed();
    }
    if by_keys(lighting) {
        crate::keylight::heed();
    }
}

/// Where the lights that aren't fans or keys sit in the picture of the case, across and down.
pub(crate) fn light_place(key: &str) -> (f32, f32) {
    match key {
        breakerbox_core::LIGHT_CARD => (0.5, 0.62),
        breakerbox_core::LIGHT_MEMORY => (0.63, 0.44),
        breakerbox_core::LIGHT_STRIPS => (0.5, 0.98),
        _ => (0.5, 0.5),
    }
}

/// The engine's word for an effect, as the lights' code has it.
pub(crate) fn effect_of(effect: LightEffect) -> breakerbox_cooling::Effect {
    match effect {
        LightEffect::Steady => breakerbox_cooling::Effect::Steady,
        LightEffect::Breathing => breakerbox_cooling::Effect::Breathing,
        LightEffect::Cycle => breakerbox_cooling::Effect::Cycle,
        LightEffect::Rainbow => breakerbox_cooling::Effect::Rainbow,
        LightEffect::Wave => breakerbox_cooling::Effect::Wave,
        LightEffect::Pulse => breakerbox_cooling::Effect::Pulse,
        LightEffect::Watercolor => breakerbox_cooling::Effect::Watercolor,
        LightEffect::Screen => breakerbox_cooling::Effect::Screen,
        LightEffect::Keys => breakerbox_cooling::Effect::Keys,
    }
}

/// How often the lights that aren't on the hub are looked after while
/// any is switched on: whether another program has them now, and, for
/// the strips, word that the PC is still there.
const LIGHTS_ROUND: Duration = Duration::from_secs(1);
/// How often a moving effect is sent to the strips and the keyboard.
const LIGHTS_PAINT: Duration = Duration::from_millis(100);

/// How long until the lights off the hub next need a turn, if at all.
fn lights_every(lighting: &Lighting) -> Option<Duration> {
    let moving = lighting.effect != LightEffect::Steady || lighting.made().next().is_some() || lighting.layers.iter().any(|layer| layer.on && layer.motion != breakerbox_core::LayerMotion::Steady);
    let board = crate::boardlights::here();
    if moving && (lighting.card || lighting.memory || lighting.strips || lighting.keyboard || board) {
        // A key lights up the moment it is pressed, not a tenth of a second later.
        Some(if by_keys(lighting) { LIGHTS_PAINT / 2 } else { LIGHTS_PAINT })
    } else {
        (lighting.card || lighting.memory || lighting.strips || lighting.keyboard || lighting.mat || board).then_some(LIGHTS_ROUND)
    }
}

/// Who has the lights off the hub, where another program does.
#[derive(Default)]
struct Held {
    card: Option<String>,
    memory: Option<String>,
    desk: Option<&'static str>,
    mat: Option<&'static str>,
}

/// The color a light off the hub is to have: its own, where it has
/// one, or else everything's.
fn own_or_all(lighting: &Lighting, key: &str) -> [u8; 3] {
    lighting.each.get(key).copied().unwrap_or(lighting.all)
}

/// A colour at a brightness given in percent.
fn dimmed(colour: [u8; 3], percent: u8) -> [u8; 3] {
    colour.map(|part| (part as u16 * percent.min(100) as u16 / 100) as u8)
}

/// `dir` is the settings folder, where what is to be remembered about
/// cooling is kept; without one nothing is remembered.
#[cfg(test)]
pub fn spawn(lister: Arc<dyn Lister>, sources: Vec<Box<dyn Source>>, cooler: Option<Box<dyn Cooler>>, dir: Option<PathBuf>) -> Engine {
    spawn_with(lister, sources, cooler, dir, SENSOR_INTERVAL, COOLING_INTERVAL)
}

/// As `spawn`, with the graphics card's lights to look after too.
pub fn spawn_with_card(
    lister: Arc<dyn Lister>,
    sources: Vec<Box<dyn Source>>,
    cooler: Option<Box<dyn Cooler>>,
    lights: InsideLights,
    dir: Option<PathBuf>,
) -> Engine {
    spawn_all(lister, sources, cooler, lights, dir, SENSOR_INTERVAL, COOLING_INTERVAL)
}

#[cfg(test)]
pub fn spawn_with(
    lister: Arc<dyn Lister>,
    sources: Vec<Box<dyn Source>>,
    cooler: Option<Box<dyn Cooler>>,
    dir: Option<PathBuf>,
    interval: Duration,
    cooling_interval: Duration,
) -> Engine {
    spawn_all(lister, sources, cooler, (None, None, None, None, None), dir, interval, cooling_interval)
}

pub fn spawn_all(
    lister: Arc<dyn Lister>,
    mut sources: Vec<Box<dyn Source>>,
    mut cooler: Option<Box<dyn Cooler>>,
    lights: InsideLights,
    dir: Option<PathBuf>,
    interval: Duration,
    cooling_interval: Duration,
) -> Engine {
    let (commands, inbox) = mpsc::channel::<Command>();
    let (mut card, mut memory, mut strips, mut keys, mut mat) = lights;
    let work = move || {
        let read_all = |sources: &mut Vec<Box<dyn Source>>| -> Vec<Reading> {
            sources.iter_mut().flat_map(|source| source.read()).collect()
        };
        let mut latest: Vec<Reading> = Vec::new();
        // The next time to read, while someone is watching.
        let mut next_read: Option<Instant> = None;
        // What is remembered about cooling, and the next round of it
        // while it is switched on: at once, if it was left on.
        let mut saved = Saved::load(dir.as_deref());
        let mut settings = saved.settings();
        let mut next_round: Option<Instant> = saved.on.then(Instant::now);
        let mut showing: Option<String> = None;
        // One round of cooling: who has the hub, the temperatures, and
        // the cooler's turn.
        // The processor's temperature jumps about: fans follow it with
        // the jumps taken out.
        let mut cpu_smoothed = (Smoothed::new(CPU_SMOOTHING), Instant::now());
        let mut round = |wanted: bool, cooler: &mut Option<Box<dyn Cooler>>, settings: &[FanSetting], sources: &mut Vec<Box<dyn Source>>, latest: &mut Vec<Reading>| -> Cooling {
            let Some(cooler) = cooler.as_mut() else { return Cooling::only(if wanted { CoolingState::NoHub } else { CoolingState::Off }) };
            if !wanted {
                return cooler.round(false, None, settings, &Reads::default());
            }
            *latest = read_all(sources);
            let gpu = latest.iter().find(|reading| reading.id == "gpu0").map(|reading| reading.celsius);
            let cpu = latest.iter().find(|reading| reading.id == "cpu").map(|reading| {
                let since = cpu_smoothed.1.elapsed();
                cpu_smoothed.1 = Instant::now();
                cpu_smoothed.0.push(reading.celsius, since)
            });
            let _round = crate::log::doing("a round of the fans", Duration::from_secs(2));
            let cooling = cooler.round(true, holder(Maker::Corsair, Kind::Hub, &lister.running()), settings, &Reads { gpu, cpu, load: None });
            crate::log::stands("cooling", &format!("{:?}, {} fans and pumps", cooling.state, cooling.fans.len()));
            cooling
        };
        // How the lights off the hub last stood, and who had them when
        // that was last looked into (not worth doing many times a second).
        let memory_now: std::cell::RefCell<Option<MemoryLights>> = std::cell::RefCell::new(None);
        let strips_now: std::cell::RefCell<Option<StripLights>> = std::cell::RefCell::new(None);
        let keys_now: std::cell::RefCell<Option<StripLights>> = std::cell::RefCell::new(None);
        let mat_now: std::cell::RefCell<Option<StripLights>> = std::cell::RefCell::new(None);
        let held: std::cell::RefCell<Held> = std::cell::RefCell::new(Held::default());
        // What is over its temperature warning right now.
        let over_now: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
        // The same, as it is told to a page.
        let over_told: std::cell::RefCell<Vec<breakerbox_core::Over>> = std::cell::RefCell::new(Vec::new());
        let began = Instant::now();
        // The fan being found by its speed, and when that ends.
        let spinning: std::cell::RefCell<Option<(String, Instant)>> = std::cell::RefCell::new(None);
        // The graphics card's lights: how they stand, and a round for
        // them. The card is only spoken to when something changes.
        let card_now: std::cell::RefCell<Option<CardLights>> = std::cell::RefCell::new(None);
        // One turn for every light off the hub. `look` says whether to
        // see afresh what is running; `dark` that one fan is being shown,
        // so everything else Breakerbox has goes dark.
        type Off<'a> = (&'a mut Option<Box<dyn Card>>, &'a mut Option<Box<dyn Memory>>, &'a mut Option<Box<dyn Strips>>, &'a mut Option<Box<dyn Keys>>, &'a mut Option<Box<dyn Keys>>);
        let lights_round = |(card, memory, strips, keys, mat): Off, lighting: &Lighting, look: bool, dark: bool| {
            // Other makers' gear has a thread of its own that paints it.
            crate::desk::follow(lighting, began, dark);
            if card.is_none() && memory.is_none() && strips.is_none() && keys.is_none() && mat.is_none() && !crate::boardlights::here() {
                return;
            }
            if look {
                let running = lister.running();
                let icue = holder(Maker::Corsair, Kind::Hub, &running);
                *held.borrow_mut() = Held {
                    card: icue.map(str::to_string).or_else(|| breakerbox_nvidia::keeper::held_by(&running)),
                    memory: icue.map(str::to_string).or_else(|| breakerbox_memory::keeper::anti_cheat(&running)),
                    desk: holder(Maker::Corsair, Kind::Lights, &running),
                    mat: holder(Maker::Logitech, Kind::Mat, &running),
                };
            }
            let held = held.borrow();
            let speed = if lighting.speed == 0 { 3 } else { lighting.speed };
            let layers = layers_of(lighting);
            // Switched off, everything Breakerbox lights is dark.
            let dark = dark || lighting.off;
            // A light's color now: its own where it has one, moving
            // with the effect; `across` is where it sits in the picture.
            let color_of = |key: &str| {
                let at = light_place(key);
                if dark {
                    return [0, 0, 0];
                }
                // In layers where one covers this light; the one effect otherwise.
                if let Some(layered) = breakerbox_cooling::layers::stack(&layers, key, began.elapsed().as_secs_f32(), at) {
                    return dimmed(layered, lighting.brightness);
                }
                dimmed(breakerbox_cooling::effects::color_on(effect_of(lighting.effect), own_or_all(lighting, key), began.elapsed().as_secs_f32(), at.into(), speed), lighting.brightness)
            };
            if let Some(card) = card.as_mut() {
                *card_now.borrow_mut() = Some(card.round(lighting.card.then(|| color_of(breakerbox_core::LIGHT_CARD)), held.card.as_deref()));
            }
            if let Some(memory) = memory.as_mut() {
                *memory_now.borrow_mut() = Some(memory.round(lighting.memory.then(|| color_of(breakerbox_core::LIGHT_MEMORY)), held.memory.as_deref()));
            }
            if let Some(strips) = strips.as_mut() {
                *strips_now.borrow_mut() = Some(strips.round(lighting.strips.then(|| color_of(breakerbox_core::LIGHT_STRIPS)), held.desk));
            }
            if let Some(keys) = keys.as_mut() {
                // A key's own color moves and dims with the rest.
                let mut own: Vec<(u8, [u8; 3])> = lighting.each.keys().filter_map(|key| Some((key.strip_prefix("key:")?.parse::<u8>().ok()?, color_of(key)))).collect();
                // In layers, each key is a light of its own, at its own
                // place across the keyboard: covered by itself or with
                // the whole keyboard, so a wave runs across the keys.
                // The screen's colors and the keys pressed differ from key to key as well.
                let each_key = lighting.own.is_none() && matches!(lighting.effect, LightEffect::Screen | LightEffect::Keys);
                if !dark && (each_key || layers.iter().any(|layer| layer.on)) {
                    use breakerbox_keyboard::layout::{K70_PRO, SIZE};
                    for key in K70_PRO {
                        let name = key_light(key.light);
                        let at = breakerbox_cooling::own::Spot::on_keyboard(((key.x + key.wide / 2.0) / SIZE.0, (key.y + key.high / 2.0) / SIZE.1), K70_PRO.len());
                        let seconds = began.elapsed().as_secs_f32();
                        let shown = breakerbox_cooling::layers::stack_any(&layers, &[breakerbox_core::LIGHT_KEYBOARD, &name], seconds, at).or_else(|| {
                            let base = lighting.each.get(&name).copied().unwrap_or_else(|| own_or_all(lighting, breakerbox_core::LIGHT_KEYBOARD));
                            each_key.then(|| breakerbox_cooling::effects::color_on(effect_of(lighting.effect), base, seconds, at, speed))
                        });
                        if let Some(shown) = shown {
                            own.retain(|(light, _)| *light != key.light);
                            own.push((key.light, dimmed(shown, lighting.brightness)));
                        }
                    }
                }
                keys.own(own);
                *keys_now.borrow_mut() = Some(keys.round(lighting.keyboard.then(|| color_of(breakerbox_core::LIGHT_KEYBOARD)), held.desk));
            }
            // The mat gets the steady color whatever the effect: whether
            // a color sent to it is kept in its memory hasn't been seen
            // for sure, and ten of those a second could wear it out.
            if let Some(mat) = mat.as_mut() {
                let steady = if dark { [0, 0, 0] } else { dimmed(own_or_all(lighting, breakerbox_core::LIGHT_MAT), lighting.brightness) };
                *mat_now.borrow_mut() = Some(mat.round(lighting.mat.then_some(steady), held.mat));
            }
            // The motherboard follows like the rest (its own thread sends it, and only when it has changed).
            if crate::boardlights::here() {
                crate::boardlights::follow(color_of(breakerbox_core::LIGHT_BOARD));
            }
        };
        // What the cooler doesn't know: the user's names, and which fan
        // is being shown.
        // Set when a fan seen for the first time was given Balanced: the settings in force are worked out again.
        let fresh = std::cell::Cell::new(false);
        let dressed = |mut cooling: Cooling, saved: &mut Saved, showing: &Option<String>| -> Cooling {
            if cooling.state == CoolingState::InCharge && !cooling.fans.is_empty() {
                // Remembered as the hub lists them now.
                let seen: Vec<Seen> = cooling.fans.iter().map(|fan| Seen { serial: fan.serial.clone(), pump: fan.pump, channel: fan.channel }).collect();
                if seen != saved.seen {
                    if saved.start_new(&seen) {
                        fresh.set(true);
                    }
                    saved.seen = seen;
                    saved.save(dir.as_deref());
                }
            } else if cooling.state != CoolingState::InCharge && cooling.fans.is_empty() {
                // Not Breakerbox's hub right now: listed as last seen,
                // with nothing said about what they are doing.
                cooling.fans = saved
                    .seen
                    .iter()
                    .map(|seen| FanInfo { channel: seen.channel, pump: seen.pump, serial: seen.serial.clone(), name: None, rpm: None, celsius: None, percent: None, rules: Vec::new(), preset: None, note: None })
                    .collect();
            }
            for fan in &mut cooling.fans {
                fan.name = saved.names.get(&fan.serial).cloned();
                let preset = saved.assigned.get(&fan.serial).and_then(|id| saved.preset(*id));
                fan.preset = preset.map(|preset| preset.id);
                fan.rules = preset.map(|preset| preset.rules.clone()).unwrap_or_default();
            }
            cooling.showing = showing.clone();
            cooling.spinning = spinning.borrow().as_ref().map(|(serial, _)| serial.clone());
            cooling.presets = saved.presets().to_vec();
            cooling.lighting = saved.lighting.clone();
            cooling.warnings = saved.warnings.clone();
            cooling.over = over_told.borrow().clone();
            cooling.card = card_now.borrow().clone();
            cooling.memory = memory_now.borrow().clone();
            cooling.strips = strips_now.borrow().clone();
            cooling.keyboard = keys_now.borrow().clone();
            cooling.mat = mat_now.borrow().clone();
            cooling
        };
        // The cooler knows the lights before its first round.
        let as_lights = |lighting: &Lighting| Lights {
            all: lighting.all,
            each: lighting.each.clone(),
            brightness: if lighting.off { 0 } else { lighting.brightness },
            effect: effect_of(lighting.effect),
            speed: if lighting.speed == 0 { 3 } else { lighting.speed },
            place: lighting.place.clone(),
            place_down: lighting.place_down.clone(),
            second: lighting.second,
            first_ring: lighting.first_ring,
            layers: layers_of(lighting),
        };
        if let Some(cooler) = cooler.as_mut() {
            cooler.lights(&as_lights(&saved.lighting));
        }
        // A card left switched on shows its colour from the start.
        lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, true, showing.is_some());
        let mut cooling = dressed(Cooling::only(CoolingState::Off), &mut saved, &None);
        // The next time moving lights are sent, while cooling is on.
        let mut next_paint: Option<Instant> = None;
        // The speeds alone, between rounds, while a window asks for them.
        let mut next_speeds: Option<Instant> = None;
        let mut speeds_until = Instant::now();
        // The next turn of the lights off the hub, while any is on, and
        // when they last had a full one.
        let mut next_lights: Option<Instant> = lights_every(&saved.lighting).map(|every| Instant::now() + every);
        // Whether a window is watching the temperatures, and whether a
        // warning has the fans at full. With warnings set, temperatures
        // are read whether or not anyone is watching.
        let mut watching = false;
        let mut full_fans = false;
        if !saved.warnings.is_empty() || by_heat(&saved.lighting) {
            next_read = Some(Instant::now());
        }
        // What made effects go by, told to the lights whenever it is read.
        let feel = |latest: &[Reading], coolant: Option<f32>| {
            let of = |id: &str| latest.iter().find(|reading| reading.id == id).map(|reading| reading.celsius);
            breakerbox_cooling::own::set_heat(of("gpu0"), of("cpu"), coolant);
        };
        // Sees which warnings are over, from what was last read.
        let weigh = |saved: &Saved, latest: &[Reading], coolant: Option<f32>| -> bool {
            let warnings: Vec<breakerbox_cooling::warn::Warning> =
                saved.warnings.iter().map(|warning| breakerbox_cooling::warn::Warning { sensor: warning.sensor.clone(), at: warning.at, fans_full: warning.fans_full }).collect();
            let mut readings: Vec<(String, f32)> = latest.iter().map(|reading| (reading.id.clone(), reading.celsius)).collect();
            readings.extend(coolant.map(|coolant| (breakerbox_core::SENSOR_COOLANT.to_string(), coolant)));
            let over = breakerbox_cooling::warn::over(&warnings, &readings, &over_now.borrow());
            let full = breakerbox_cooling::warn::fans_full(&warnings, &over);
            *over_told.borrow_mut() = over
                .iter()
                .filter_map(|sensor| {
                    let warning = warnings.iter().find(|warning| &warning.sensor == sensor)?;
                    let celsius = readings.iter().find(|(read, _)| read == sensor)?.1;
                    let label = latest.iter().find(|reading| &reading.id == sensor).map(|reading| reading.label.as_str()).unwrap_or_default();
                    Some(breakerbox_core::Over { sensor: sensor.clone(), name: breakerbox_core::sensor_name(sensor, label), celsius, at: warning.at, fans_full: warning.fans_full })
                })
                .collect();
            *over_now.borrow_mut() = over;
            full
        };
        let mut full_round = Instant::now();
        let mut log = crate::lightlog::LightLog::new(dir.clone());
        loop {
            // Whichever is due first.
            let due = [next_read, next_round, next_paint, next_lights, next_speeds].into_iter().flatten().min();
            let command = match due {
                None => match inbox.recv() {
                    Ok(command) => command,
                    Err(_) => break,
                },
                Some(when) => match inbox.recv_timeout(when.saturating_duration_since(Instant::now())) {
                    Ok(command) => command,
                    Err(RecvTimeoutError::Timeout) => {
                        let now = Instant::now();
                        // Someone listens to how loud the PC is, or looks at the screen or the keys, only while a light goes by it.
                        heed(&saved.lighting);
                        // A find by speed ends by itself, and at once if
                        // the processor or the graphics card gets hot
                        // with the other fans held down.
                        let hot = latest.iter().any(|reading| reading.celsius >= SPIN_UNTIL_HOTTER_THAN);
                        if spinning.borrow().as_ref().is_some_and(|(_, until)| *until <= now || hot) {
                            *spinning.borrow_mut() = None;
                            settings = saved.settings();
                        }
                        if next_round.is_some_and(|when| when <= now) {
                            cooling = dressed(round(true, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest), &mut saved, &showing);
                            next_round = Some(Instant::now() + cooling_interval);
                            log.stands("hub", format!("{:?}, said no and was asked again, taken charge of again: {:?}", cooling.state, cooler.as_ref().map_or((0, 0), |cooler| cooler.troubles())));
                            log.stands("steady colors changed on the hub, times", cooler.as_ref().map_or(0, |cooler| cooler.colors_sent()).to_string());
                            log.stands("fans and pump", {
                                let silent: Vec<String> = cooling.fans.iter().filter(|fan| fan.rpm.is_none()).map(|fan| fan.channel.to_string()).collect();
                                format!("{} of {} answer{}", cooling.fans.len() - silent.len(), cooling.fans.len(), if silent.is_empty() { String::new() } else { format!(", silent: {}", silent.join(" ")) })
                            });
                            if fresh.take() && spinning.borrow().is_none() {
                                settings = saved.settings();
                            }
                            feel(&latest, cooling.coolant);
                            full_fans = weigh(&saved, &latest, cooling.coolant);
                            cooling.over = over_told.borrow().clone();
                        }
                        if next_speeds.is_some_and(|when| when <= now) {
                            // Only while Breakerbox runs the fans and someone is looking.
                            if next_round.is_some() && speeds_until > now {
                                for (serial, rpm) in cooler.as_mut().map(|cooler| cooler.speeds()).unwrap_or_default() {
                                    if let Some(fan) = cooling.fans.iter_mut().find(|fan| fan.serial == serial) {
                                        fan.rpm = Some(rpm);
                                    }
                                }
                                next_speeds = Some(Instant::now() + SPEEDS_EVERY);
                            } else {
                                next_speeds = None;
                            }
                        }
                        // The lights are sent again many times a second, also
                        // when they stand still (see `Keeper::paint`).
                        if next_round.is_none() {
                            next_paint = None;
                        } else if next_paint.is_none_or(|when| when <= now) {
                            let painted = cooler.as_mut().is_some_and(|cooler| cooler.paint());
                            log.painted(painted);
                            next_paint = Some(Instant::now() + if !painted {
                                cooling_interval
                            } else if saved.lighting.effect != LightEffect::Steady || saved.lighting.made().next().is_some() || saved.lighting.layers.iter().any(|layer| layer.on && layer.motion != breakerbox_core::LayerMotion::Steady) {
                                PAINT_EVERY
                            } else {
                                STILL_EVERY
                            });
                        }
                        if next_read.is_some_and(|when| when <= now) {
                            // A round has just read them, where cooling is on.
                            if next_round.is_none() {
                                latest = read_all(&mut sources);
                                feel(&latest, cooling.coolant);
                                full_fans = weigh(&saved, &latest, cooling.coolant);
                                cooling.over = over_told.borrow().clone();
                            }
                            next_read = Some(Instant::now() + interval);
                        }
                        if next_lights.is_some_and(|when| when <= now) {
                            let full = full_round.elapsed() >= LIGHTS_ROUND;
                            if full {
                                full_round = now;
                            }
                            lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, full, showing.is_some());
                            next_lights = lights_every(&saved.lighting).map(|every| Instant::now() + every);
                            log.turn(next_lights.is_some());
                            log.stands("graphics card", format!("{:?}", card_now.borrow().as_ref().map(|now| now.state.clone())));
                            log.stands("memory", format!("{:?}", memory_now.borrow().as_ref().map(|now| now.state.clone())));
                            log.stands("strips", format!("{:?}", strips_now.borrow().as_ref().map(|now| now.state.clone())));
                            log.stands("keyboard", format!("{:?}", keys_now.borrow().as_ref().map(|now| now.state.clone())));
                            log.stands("mat", format!("{:?}", mat_now.borrow().as_ref().map(|now| now.state.clone())));
                            log.stands("motherboard", format!("{:?}", crate::boardlights::look()));
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
            };
            let (request, answer) = match command {
                Command::Stop => break,
                Command::Ask(request, answer) => (request, answer),
            };
            let reply = match request {
                Request::Hello { protocol, .. } if protocol != PROTOCOL => {
                    Reply::Error { message: format!("this engine speaks protocol {PROTOCOL}, not {protocol}") }
                }
                Request::Hello { .. } => Reply::Hello { protocol: PROTOCOL, engine: VERSION.to_string() },
                Request::Devices => Reply::Devices(discover(lister.as_ref())),
                Request::Sensors => Reply::Sensors(latest.clone()),
                Request::Speeds => {
                    speeds_until = Instant::now() + SPEEDS_ASKED_FOR;
                    if next_speeds.is_none() && next_round.is_some() {
                        next_speeds = Some(Instant::now() + SPEEDS_EVERY);
                    }
                    Reply::Speeds(cooling.fans.iter().filter_map(|fan| Some((fan.serial.clone(), fan.rpm?))).collect())
                }
                Request::Watch { on } => {
                    watching = on;
                    if on && next_read.is_none() {
                        latest = read_all(&mut sources);
                        next_read = Some(Instant::now() + interval);
                    } else if !on && saved.warnings.is_empty() && !by_heat(&saved.lighting) {
                        next_read = None;
                    }
                    Reply::Sensors(latest.clone())
                }
                Request::Cooling => {
                    lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, true, showing.is_some());
                    cooling.card = card_now.borrow().clone();
                    cooling.memory = memory_now.borrow().clone();
                    cooling.strips = strips_now.borrow().clone();
                    cooling.keyboard = keys_now.borrow().clone();
                    cooling.mat = mat_now.borrow().clone();
                    Reply::Cooling(cooling.clone())
                }
                Request::CoolingOn { on } => {
                    if saved.on != on {
                        saved.on = on;
                        saved.save(dir.as_deref());
                    }
                    if !on {
                        // Nothing is shown once the hub is handed back.
                        showing = None;
                        if let Some(cooler) = cooler.as_mut() {
                            cooler.show(None);
                        }
                    }
                    cooling = dressed(round(on, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest), &mut saved, &showing);
                    if fresh.take() && spinning.borrow().is_none() {
                        settings = saved.settings();
                    }
                    next_round = on.then(|| Instant::now() + cooling_interval);
                    Reply::Cooling(cooling.clone())
                }
                Request::CoolingName { serial, name } => {
                    let name = name.trim();
                    if name.is_empty() {
                        saved.names.remove(&serial);
                    } else {
                        saved.names.insert(serial, name.to_string());
                    }
                    saved.save(dir.as_deref());
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
                request @ (Request::CoolingPreset { .. } | Request::CoolingPresetRemove { .. } | Request::CoolingAssign { .. }) => {
                    let presets = saved.presets.get_or_insert_with(Vec::new);
                    match request {
                        Request::CoolingPreset { mut preset } => {
                            preset.name = preset.name.trim().to_string();
                            match presets.iter_mut().find(|known| known.id == preset.id && preset.id != 0) {
                                Some(known) => *known = preset,
                                None => {
                                    preset.id = presets.iter().map(|known| known.id).max().unwrap_or(0) + 1;
                                    presets.push(preset);
                                }
                            }
                        }
                        Request::CoolingPresetRemove { id } => {
                            presets.retain(|preset| preset.id != id);
                            saved.assigned.retain(|_, assigned| *assigned != id);
                        }
                        Request::CoolingAssign { serial, preset } => match preset.filter(|id| presets.iter().any(|known| known.id == *id)) {
                            Some(id) => {
                                if let Some(steady) = saved.steady.as_mut() {
                                    steady.remove(&serial);
                                }
                                saved.assigned.insert(serial, id);
                            }
                            None => {
                                saved.assigned.remove(&serial);
                                // Chosen, so it isn't put back on Balanced.
                                saved.steady.get_or_insert_with(Default::default).insert(serial);
                            }
                        },
                        _ => {}
                    }
                    saved.save(dir.as_deref());
                    // A round at once when what a fan does has changed.
                    let changed = saved.settings();
                    if changed != settings {
                        settings = changed;
                        if next_round.is_some() {
                            cooling = round(true, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest);
                            next_round = Some(Instant::now() + cooling_interval);
                        }
                    }
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
                Request::CoolingLights { mut lighting } => {
                    lighting.brightness = lighting.brightness.min(100);
                    if lighting != saved.lighting {
                        saved.lighting = lighting;
                        saved.save(dir.as_deref());
                        // An effect that goes by a temperature has them read from now on.
                        if by_heat(&saved.lighting) && next_read.is_none() {
                            next_read = Some(Instant::now());
                        }
                        if let Some(cooler) = cooler.as_mut() {
                            cooler.lights(&as_lights(&saved.lighting));
                        }
                        lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, true, showing.is_some());
                        // A round at once, so the lights change now.
                        if next_round.is_some() {
                            cooling = round(true, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest);
                            next_round = Some(Instant::now() + cooling_interval);
                        }
                    }
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
                Request::Settings { text } => match serde_json::from_str::<Saved>(&text) {
                    Err(_) => Reply::Error { message: "Those settings can't be read.".to_string() },
                    Ok(wanted) => {
                        // What the hub lists is as it is, whatever was wanted.
                        saved = Saved { seen: saved.seen.clone(), ..wanted };
                        saved.lighting.brightness = saved.lighting.brightness.min(100);
                        saved.save(dir.as_deref());
                        settings = saved.settings();
                        *spinning.borrow_mut() = None;
                        if !saved.on {
                            showing = None;
                        }
                        if saved.warnings.is_empty() && !watching && !by_heat(&saved.lighting) {
                            next_read = None;
                        } else if next_read.is_none() {
                            next_read = Some(Instant::now());
                        }
                        full_fans = weigh(&saved, &latest, cooling.coolant);
                        if let Some(cooler) = cooler.as_mut() {
                            cooler.show(showing.as_deref());
                            cooler.lights(&as_lights(&saved.lighting));
                        }
                        lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, true, showing.is_some());
                        cooling = dressed(round(saved.on, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest), &mut saved, &showing);
                        next_round = saved.on.then(|| Instant::now() + cooling_interval);
                        Reply::Cooling(cooling.clone())
                    }
                },
                Request::CoolingWarnings { warnings } => {
                    // Kept within reason: a threshold a PC can reach.
                    let mut kept: Vec<breakerbox_core::Warning> = Vec::new();
                    for warning in warnings {
                        // One for each thing watched.
                        if !warning.sensor.is_empty() && warning.at.is_finite() && !kept.iter().any(|kept| kept.sensor == warning.sensor) {
                            kept.push(breakerbox_core::Warning { at: warning.at.clamp(20.0, 120.0), ..warning });
                        }
                    }
                    let warnings = kept;
                    if warnings != saved.warnings {
                        saved.warnings = warnings;
                        saved.save(dir.as_deref());
                        // Read while there are any, watched or not.
                        if saved.warnings.is_empty() && !watching && !by_heat(&saved.lighting) {
                            next_read = None;
                        } else if next_read.is_none() {
                            next_read = Some(Instant::now());
                        }
                        full_fans = weigh(&saved, &latest, cooling.coolant);
                    }
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
                Request::CoolingSpin { serial } => {
                    // Only a fan Breakerbox has seen, and only while it
                    // runs the fans.
                    let chosen = serial.filter(|serial| next_round.is_some() && saved.seen.iter().any(|fan| !fan.pump && &fan.serial == serial));
                    settings = match &chosen {
                        Some(chosen) => spin_settings(&saved.settings(), &saved.seen, chosen),
                        None => saved.settings(),
                    };
                    *spinning.borrow_mut() = chosen.map(|chosen| (chosen, Instant::now() + SPIN_FOR));
                    if next_round.is_some() {
                        cooling = round(true, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest);
                        next_round = Some(Instant::now() + cooling_interval);
                    }
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
                Request::CoolingShow { serial } => {
                    showing = serial;
                    if let Some(cooler) = cooler.as_mut() {
                        cooler.show(showing.as_deref());
                    }
                    // Everything else goes dark, or comes back, at once.
                    lights_round((&mut card, &mut memory, &mut strips, &mut keys, &mut mat), &saved.lighting, false, showing.is_some());
                    // A round at once, so the lights change now.
                    if next_round.is_some() {
                        cooling = round(true, &mut cooler, &in_force(&settings, full_fans, &saved.seen), &mut sources, &mut latest);
                        next_round = Some(Instant::now() + cooling_interval);
                    }
                    cooling = dressed(cooling, &mut saved, &showing);
                    Reply::Cooling(cooling.clone())
                }
            };
            let _ = answer.send(reply);
            // The lights may have been switched on, off, or set moving.
            next_lights = match (next_lights, lights_every(&saved.lighting)) {
                (_, None) => None,
                (Some(when), Some(every)) => Some(when.min(Instant::now() + every)),
                (None, Some(every)) => Some(Instant::now() + every),
            };
        }
    };
    let thread = std::thread::Builder::new().name("engine".into()).spawn(work).expect("the engine thread should start");
    Engine { commands, thread: Mutex::new(Some(thread)) }
}

impl Engine {
    /// Asks the engine something and waits for its answer.
    pub fn ask(&self, request: Request) -> Reply {
        let (answer, reply) = mpsc::channel();
        let gone = || Reply::Error { message: "the engine has stopped".to_string() };
        if self.commands.send(Command::Ask(request, answer)).is_err() {
            return gone();
        }
        reply.recv().unwrap_or_else(|_| gone())
    }

    /// Temperatures are only read while someone is watching.
    pub fn watch(&self, on: bool) {
        self.ask(Request::Watch { on });
    }
}

impl Engine {
    /// Stops the engine's thread and waits for it, which lets go of
    /// whatever it was in charge of. For a quit that can't wait for every
    /// holder of the engine to be dropped.
    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
        let thread = self.thread.lock().ok().and_then(|mut thread| thread.take());
        if let Some(thread) = thread {
            let _ = thread.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_cooling::{FanSetting, Lights, Reads};
    use breakerbox_core::{CardState, MemoryState, StripLights, Warning, Cooling, CoolingState, FanInfo, FanRule, Follows, Lighting, Preset, Reading, Reply, Request, VERSION};
    use std::path::PathBuf;
    use breakerbox_devices::{Lister, Present};
    use breakerbox_sensors::Source;
    use std::sync::{Arc, Mutex};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Needs the user's PC, with both AMD's kit and PawnIO: the
    /// processor's temperature read each way, side by side. Only reads,
    /// and not while a game's anti-cheat is running.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's processor through PawnIO"]
    fn the_processor_is_as_warm_by_pawnio_as_by_amds_kit_on_this_pc() {
        use breakerbox_sensors::pawnio::{Which, open, read};
        assert_eq!(breakerbox_memory::keeper::anti_cheat(&breakerbox_devices::WindowsLister.running()), None, "not while an anti-cheat is running");
        let which = Which::here();
        println!("PROCESSOR {which:?}");
        let mut kit = breakerbox_sensors::Cpu::new();
        let mut door = open(&which).expect("PawnIO");
        // The kit gives the temperature of the moment; PawnIO the one AMD's
        // own fan control goes by, which falls slowly after a burst of work
        // (seen here: some twenty degrees over ten seconds). So many
        // readings are taken, and their middles compared.
        let (mut kits, mut pawnios) = (Vec::new(), Vec::new());
        for _ in 0..12 {
            let few: Vec<f32> = (0..10)
                .filter_map(|_| {
                    std::thread::sleep(Duration::from_millis(100));
                    read(door.as_mut(), &which)
                })
                .collect();
            let by_kit = kit.read().first().map(|reading| reading.celsius);
            println!("PROCESSOR by the kit {by_kit:?}, by PawnIO {few:?}");
            assert_eq!(few.len(), 10, "PawnIO gave no temperature");
            kits.extend(by_kit);
            pawnios.extend(few);
        }
        let middle = |all: &mut Vec<f32>| {
            all.sort_by(f32::total_cmp);
            all.get(all.len() / 2).copied()
        };
        let (by_kit, by_pawnio) = (middle(&mut kits), middle(&mut pawnios).expect("readings"));
        println!("PROCESSOR in the middle: by the kit {by_kit:?}, by PawnIO {by_pawnio}");
        assert!(by_kit.is_none_or(|by_kit| (by_kit - by_pawnio).abs() < 15.0), "the two don't agree");
    }

    struct TwoDevices;

    impl Lister for TwoDevices {
        fn present(&self) -> Vec<Present> {
            [r"USB\VID_1B1C&PID_0C3F\A", r"USB\VID_0FD9&PID_0070\B"]
                .into_iter()
                .map(|id| Present { instance_id: id.to_string(), reported_name: None })
                .collect()
        }
        fn running(&self) -> Vec<String> {
            Vec::new()
        }
    }

    /// Counts how often it is read.
    struct Counting(Arc<AtomicUsize>);

    impl Source for Counting {
        fn read(&mut self) -> Vec<Reading> {
            let n = self.0.fetch_add(1, Ordering::SeqCst) + 1;
            vec![Reading { id: "t".into(), label: "Test".into(), celsius: n as f32 }]
        }
    }

    const FAST: Duration = Duration::from_millis(30);

    fn engine_with_counter() -> (Engine, Arc<AtomicUsize>) {
        let reads = Arc::new(AtomicUsize::new(0));
        let engine = spawn_with(Arc::new(TwoDevices), vec![Box::new(Counting(reads.clone()))], None, None, FAST, FAST);
        (engine, reads)
    }

    /// What a stand-in cooler was asked, round by round.
    #[derive(Default)]
    struct Asked {
        rounds: Vec<(bool, Option<String>, Option<f32>)>,
        /// The processor's temperature handed over with each round.
        cpu: Vec<Option<f32>>,
        /// The lights as they were last set.
        lights: Option<Lights>,
        /// The settings handed over with the last round.
        settings: Vec<FanSetting>,
        shown: Vec<Option<String>>,
        dropped: bool,
        /// How many times the speeds alone were read.
        speeds_read: u16,
    }

    struct StandIn(Arc<Mutex<Asked>>);

    impl Cooler for StandIn {
        fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Cooling {
            self.0.lock().unwrap().rounds.push((wanted, holder.map(str::to_string), reads.gpu));
            self.0.lock().unwrap().settings = settings.to_vec();
            self.0.lock().unwrap().cpu.push(reads.cpu);
            let state = match (wanted, holder) {
                (false, _) => CoolingState::Off,
                (true, Some(holder)) => CoolingState::HeldBy(holder.to_string()),
                (true, None) => CoolingState::InCharge,
            };
            let fans = if state == CoolingState::InCharge {
                vec![FanInfo { channel: 2, pump: false, serial: "FAN-A".into(), name: None, rpm: Some(800), celsius: Some(25.0), percent: Some(40), rules: Vec::new(), preset: None, note: None }]
            } else {
                Vec::new()
            };
            Cooling { fans, coolant: Some(30.0), ..Cooling::only(state) }
        }
        fn show(&mut self, serial: Option<&str>) {
            self.0.lock().unwrap().shown.push(serial.map(str::to_string));
        }
        fn lights(&mut self, lights: &Lights) {
            self.0.lock().unwrap().lights = Some(lights.clone());
        }
        fn speeds(&mut self) -> Vec<(String, u16)> {
            let mut asked = self.0.lock().unwrap();
            asked.speeds_read += 1;
            vec![("FAN-A".to_string(), 800 + asked.speeds_read)]
        }
    }

    impl Drop for StandIn {
        fn drop(&mut self) {
            self.0.lock().unwrap().dropped = true;
        }
    }

    /// iCUE's service is running beside the two devices.
    struct WithIcuesService;

    impl Lister for WithIcuesService {
        fn present(&self) -> Vec<Present> {
            TwoDevices.present()
        }
        fn running(&self) -> Vec<String> {
            vec!["Corsair.Service".to_string()]
        }
    }

    /// A graphics card at 55 degrees and a processor at 62.
    struct Graphics;

    impl Source for Graphics {
        fn read(&mut self) -> Vec<Reading> {
            vec![Reading { id: "gpu0".into(), label: "Graphics".into(), celsius: 55.0 }, Reading { id: "cpu".into(), label: "Processor".into(), celsius: 62.0 }]
        }
    }

    fn engine_with_cooler(lister: Arc<dyn Lister>) -> (Engine, Arc<Mutex<Asked>>) {
        engine_with_cooler_in(lister, None)
    }

    fn engine_with_cooler_in(lister: Arc<dyn Lister>, dir: Option<PathBuf>) -> (Engine, Arc<Mutex<Asked>>) {
        let asked = Arc::new(Mutex::new(Asked::default()));
        let engine = spawn_with(lister, vec![Box::new(Graphics)], Some(Box::new(StandIn(asked.clone()))), dir, FAST, FAST);
        (engine, asked)
    }

    /// A settings folder of the test's own, empty.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-engine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_name_given_to_a_fan_is_shown_and_is_still_there_after_a_restart() {
        let dir = folder("names");
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        engine.ask(Request::CoolingOn { on: true });
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingName { serial: "FAN-A".into(), name: "  Front top ".into() }) else { panic!("not cooling") };
        assert_eq!(cooling.fans[0].name.as_deref(), Some("Front top"), "the name, without the spaces around it");
        drop(engine);
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        std::thread::sleep(FAST * 4);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::InCharge, "cooling was on when Breakerbox stopped, so it is on again");
        assert_eq!(cooling.fans[0].name.as_deref(), Some("Front top"));
        // An empty name takes the name away.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingName { serial: "FAN-A".into(), name: " ".into() }) else { panic!("not cooling") };
        assert_eq!(cooling.fans[0].name, None);
        drop(engine);
        assert!(!dir.join("cooling.json.new").exists(), "the half-written file was left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_preset_given_to_a_fan_reaches_the_cooler_and_both_outlast_a_restart() {
        let dir = folder("presets");
        let rules = vec![FanRule { follows: Follows::Gpu, points: vec![(80.0, 100), (40.0, 30)], steps: false }, FanRule { follows: Follows::Fixed(35), points: Vec::new(), steps: false }];
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        engine.ask(Request::CoolingOn { on: true });
        assert!(asked.lock().unwrap().settings.is_empty(), "nothing given to any fan yet");
        // A new preset (id 0) is given an id of its own.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingPreset { preset: Preset { id: 0, name: " Bottom fans ".into(), rules: rules.clone(), tuning: Default::default() } }) else { panic!("not cooling") };
        let made = cooling.presets.iter().find(|preset| preset.name == "Bottom fans").expect("the new preset, its name without the spaces round it").clone();
        assert!(made.id != 0 && cooling.presets.iter().filter(|preset| preset.id == made.id).count() == 1);
        assert!(asked.lock().unwrap().settings.is_empty(), "a preset no fan has changes nothing");
        // Given to a fan.
        let rounds = asked.lock().unwrap().rounds.len();
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingAssign { serial: "FAN-A".into(), preset: Some(made.id) }) else { panic!("not cooling") };
        assert_eq!((cooling.fans[0].preset, &cooling.fans[0].rules), (Some(made.id), &rules));
        assert_eq!(asked.lock().unwrap().rounds.len(), rounds + 1, "a round at once, so the fan changes now");
        {
            let asked = asked.lock().unwrap();
            assert_eq!(asked.settings.len(), 1);
            assert_eq!(asked.settings[0].serial, "FAN-A");
            assert_eq!(asked.settings[0].rules[0].curve.at(60.0), 65);
            assert_eq!(asked.settings[0].rules[1].follows, breakerbox_cooling::Follows::Fixed(35));
        }
        drop(engine);
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        std::thread::sleep(FAST * 4);
        assert_eq!(asked.lock().unwrap().settings.len(), 1, "the fan had its preset again after a restart");
        // Changing the preset changes every fan that has it.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingPreset { preset: Preset { rules: vec![FanRule { follows: Follows::Fixed(55), points: Vec::new(), steps: false }], ..made.clone() } }) else { panic!("not cooling") };
        assert_eq!(cooling.presets.iter().filter(|preset| preset.id == made.id).count(), 1, "changed, not added again");
        assert_eq!(asked.lock().unwrap().settings[0].rules[0].follows, breakerbox_cooling::Follows::Fixed(55));
        // Removing it puts its fans back on the steady speed.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingPresetRemove { id: made.id }) else { panic!("not cooling") };
        assert!(!cooling.presets.iter().any(|preset| preset.id == made.id));
        assert_eq!(cooling.fans[0].preset, None);
        assert!(asked.lock().unwrap().settings.is_empty());
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_first_start_has_presets_to_begin_from_and_a_removed_one_stays_removed() {
        let dir = folder("starters");
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        let names: Vec<&str> = cooling.presets.iter().map(|preset| preset.name.as_str()).collect();
        assert_eq!(names, ["Quiet", "Balanced", "GPU", "CPU"]);
        let quiet = cooling.presets[0].id;
        engine.ask(Request::CoolingPresetRemove { id: quiet });
        drop(engine);
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        let names: Vec<&str> = cooling.presets.iter().map(|preset| preset.name.as_str()).collect();
        assert_eq!(names, ["Balanced", "GPU", "CPU"], "the removed one came back");
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fans_seen_while_in_charge_stay_listed_when_the_hub_is_handed_back_and_after_a_restart() {
        let dir = folder("seen");
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert!(cooling.fans.is_empty(), "nothing has been seen yet");
        engine.ask(Request::CoolingOn { on: true });
        engine.ask(Request::CoolingName { serial: "FAN-A".into(), name: "Front top".into() });
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: false }) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::Off);
        let fan = &cooling.fans[0];
        assert_eq!((fan.serial.as_str(), fan.channel, fan.pump, fan.name.as_deref()), ("FAN-A", 2, false, Some("Front top")));
        assert_eq!((fan.rpm, fan.celsius, fan.percent), (None, None, None), "it is listed, with nothing made up about what it is doing");
        // A preset can be given to it while the hub isn't Breakerbox's.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingAssign { serial: "FAN-A".into(), preset: Some(3) }) else { panic!("not cooling") };
        assert_eq!(cooling.fans[0].preset, Some(3));
        drop(engine);
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!((cooling.fans.len(), cooling.fans[0].serial.as_str(), cooling.fans[0].preset), (1, "FAN-A", Some(3)));
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_lights_chosen_reach_the_cooler_at_once_and_are_there_again_after_a_restart() {
        let dir = folder("lights");
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: true }) else { panic!("not cooling") };
        assert_eq!(cooling.lighting, Lighting { all: [255, 255, 255], each: Default::default(), brightness: 40, card: true, memory: true, strips: true, keyboard: true, mat: true, ..Lighting::default() }, "white at 40 % until something is chosen");
        assert_eq!(asked.lock().unwrap().lights, Some(Lights::default()), "the cooler was told the lights before its first round");
        let chosen = Lighting { all: [255, 0, 0], each: [("FAN-A".to_string(), [0, 0, 255])].into(), brightness: 250, card: false, memory: false, strips: false, keyboard: false, mat: false, ..Lighting::default() };
        let rounds = asked.lock().unwrap().rounds.len();
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        assert_eq!(cooling.lighting.brightness, 100, "brightness is a percentage");
        assert_eq!(asked.lock().unwrap().rounds.len(), rounds + 1, "a round at once, so the lights change now");
        let told = asked.lock().unwrap().lights.clone().unwrap();
        assert_eq!((told.all, told.each.get("FAN-A"), told.brightness), ([255, 0, 0], Some(&[0, 0, 255]), 100));
        drop(engine);
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        std::thread::sleep(FAST * 4);
        assert_eq!(asked.lock().unwrap().lights.as_ref().map(|lights| lights.all), Some([255, 0, 0]));
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.lighting.all, [255, 0, 0]);
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn giving_a_fan_a_preset_that_isnt_there_gives_it_none() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingAssign { serial: "FAN-A".into(), preset: Some(9999) }) else { panic!("not cooling") };
        assert_eq!(cooling.fans[0].preset, None);
        assert!(asked.lock().unwrap().settings.is_empty());
    }

    #[test]
    fn the_speeds_alone_are_read_between_rounds_only_while_in_charge_and_asked_for() {
        let dir = folder("speeds");
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        // Not in charge: asking reads nothing.
        engine.ask(Request::Speeds);
        std::thread::sleep(SPEEDS_EVERY * 2);
        assert_eq!(asked.lock().unwrap().speeds_read, 0);
        engine.ask(Request::CoolingOn { on: true });
        std::thread::sleep(FAST * 4);
        assert_eq!(asked.lock().unwrap().speeds_read, 0, "read with nobody asking");
        // Asked for: read, and told.
        engine.ask(Request::Speeds);
        std::thread::sleep(SPEEDS_EVERY * 2 + FAST);
        assert!(asked.lock().unwrap().speeds_read >= 1);
        assert!(matches!(engine.ask(Request::Speeds), Reply::Speeds(speeds) if speeds.len() == 1 && speeds[0].0 == "FAN-A"));
        // Left alone, the reading stops by itself.
        std::thread::sleep(SPEEDS_ASKED_FOR + SPEEDS_EVERY * 2);
        let then = asked.lock().unwrap().speeds_read;
        std::thread::sleep(SPEEDS_EVERY * 3);
        assert_eq!(asked.lock().unwrap().speeds_read, then, "still read after the asking stopped");
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn cooling_switched_off_stays_off_after_a_restart() {
        let dir = folder("off");
        let (engine, _) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        engine.ask(Request::CoolingOn { on: true });
        engine.ask(Request::CoolingOn { on: false });
        drop(engine);
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        std::thread::sleep(FAST * 4);
        assert!(asked.lock().unwrap().rounds.is_empty());
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_settings_file_that_cant_be_read_means_cooling_is_off() {
        let dir = folder("broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("cooling.json"), "{ not json").unwrap();
        let (engine, asked) = engine_with_cooler_in(Arc::new(TwoDevices), Some(dir.clone()));
        std::thread::sleep(FAST * 4);
        assert!(asked.lock().unwrap().rounds.is_empty());
        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn showing_a_fan_reaches_the_cooler_and_ends_when_cooling_is_switched_off() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        let rounds = asked.lock().unwrap().rounds.len();
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingShow { serial: Some("FAN-A".into()) }) else { panic!("not cooling") };
        assert_eq!(cooling.showing.as_deref(), Some("FAN-A"));
        assert_eq!(asked.lock().unwrap().shown, [Some("FAN-A".to_string())]);
        assert_eq!(asked.lock().unwrap().rounds.len(), rounds + 1, "a round at once, so the lights change now");
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: false }) else { panic!("not cooling") };
        assert_eq!(cooling.showing, None);
        assert_eq!(asked.lock().unwrap().shown.last().unwrap(), &None);
    }

    #[test]
    fn cooling_is_off_until_it_is_switched_on() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        std::thread::sleep(FAST * 6);
        assert!(asked.lock().unwrap().rounds.is_empty(), "the hub was touched without being asked to");
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::Off);
    }

    #[test]
    fn switched_on_there_is_a_round_at_once_and_then_one_each_interval() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: true }) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::InCharge);
        assert_eq!(asked.lock().unwrap().rounds.len(), 1);
        std::thread::sleep(FAST * 8);
        assert!(asked.lock().unwrap().rounds.len() >= 3);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!((cooling.state, cooling.coolant), (CoolingState::InCharge, Some(30.0)));
    }

    #[test]
    fn something_over_its_warning_is_told_and_sends_the_fans_to_full_until_it_is_back_under() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        // The graphics card reads 55.
        engine.ask(Request::CoolingWarnings { warnings: vec![Warning { sensor: "gpu0".into(), at: 50.0, fans_full: true }] });
        std::thread::sleep(FAST * 8);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.over.iter().map(|over| over.says()).collect::<Vec<_>>(), ["GPU is at 55 °C. Warning set at 50 °C. Fans are at full."]);
        let fans: Vec<String> = cooling.fans.iter().filter(|fan| !fan.pump).map(|fan| fan.serial.clone()).collect();
        assert!(!fans.is_empty());
        let full = |asked: &Asked| fans.iter().all(|serial| asked.settings.iter().any(|setting| &setting.serial == serial && matches!(setting.rules.as_slice(), [Rule { follows: breakerbox_cooling::Follows::Fixed(100), .. }])));
        assert!(full(&asked.lock().unwrap()), "{:?}", asked.lock().unwrap().settings);
        // The limit moved well above what it reads: over no more.
        engine.ask(Request::CoolingWarnings { warnings: vec![Warning { sensor: "gpu0".into(), at: 90.0, fans_full: true }] });
        std::thread::sleep(FAST * 8);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert!(cooling.over.is_empty());
        assert!(!full(&asked.lock().unwrap()), "still at full with nothing over");
    }

    #[test]
    fn with_a_warning_set_temperatures_are_read_with_nobody_watching() {
        let (engine, reads) = engine_with_counter();
        // What it reads climbs by one each time: over 3 by the fourth.
        engine.ask(Request::CoolingWarnings { warnings: vec![Warning { sensor: "t".into(), at: 20.0, fans_full: false }] });
        std::thread::sleep(FAST * 8);
        assert!(reads.load(Ordering::SeqCst) >= 2, "not read");
        engine.ask(Request::CoolingWarnings { warnings: Vec::new() });
        let then = reads.load(Ordering::SeqCst);
        std::thread::sleep(FAST * 6);
        assert!(reads.load(Ordering::SeqCst) <= then + 1, "still read with no warning and nobody watching");
    }

    #[test]
    fn switched_off_the_cooler_is_told_once_and_then_left_alone() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: false }) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::Off);
        let rounds = asked.lock().unwrap().rounds.len();
        assert!(!asked.lock().unwrap().rounds.last().unwrap().0, "the last thing it heard was to let go");
        std::thread::sleep(FAST * 6);
        assert_eq!(asked.lock().unwrap().rounds.len(), rounds);
    }

    #[test]
    fn the_cooler_is_told_who_has_the_hub() {
        let (engine, asked) = engine_with_cooler(Arc::new(WithIcuesService));
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: true }) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::HeldBy("iCUE's service".into()));
        assert_eq!(asked.lock().unwrap().rounds[0].1.as_deref(), Some("iCUE's service"));
    }

    #[test]
    fn the_graphics_temperature_reaches_the_cooler() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        assert_eq!(asked.lock().unwrap().rounds[0].2, Some(55.0));
    }

    #[test]
    fn the_processors_temperature_reaches_the_cooler() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        assert_eq!(asked.lock().unwrap().cpu[0], Some(62.0));
    }

    #[test]
    fn stopping_the_engine_lets_the_cooler_go() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        drop(engine);
        assert!(asked.lock().unwrap().dropped, "the cooler outlived the engine: the hub would stay taken");
    }

    #[test]
    fn without_a_cooler_cooling_says_there_is_no_hub() {
        let (engine, _) = engine_with_counter();
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingOn { on: true }) else { panic!("not cooling") };
        assert_eq!(cooling.state, CoolingState::NoHub);
    }

    #[test]
    fn hello_reports_the_version() {
        let (engine, _) = engine_with_counter();
        let reply = engine.ask(Request::Hello { protocol: breakerbox_core::PROTOCOL, panel: VERSION.into() });
        assert_eq!(reply, Reply::Hello { protocol: breakerbox_core::PROTOCOL, engine: VERSION.into() });
    }

    #[test]
    fn devices_come_from_the_lister() {
        let (engine, _) = engine_with_counter();
        let Reply::Devices(devices) = engine.ask(Request::Devices) else { panic!("not a device list") };
        let names: Vec<&str> = devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["iCUE LINK System Hub", "Wave:3"]);
    }

    #[test]
    fn sensors_idle_without_a_watcher() {
        let (engine, reads) = engine_with_counter();
        std::thread::sleep(FAST * 8);
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        assert_eq!(engine.ask(Request::Sensors), Reply::Sensors(Vec::new()));
    }

    #[test]
    fn watching_reads_and_keeps_the_latest() {
        let (engine, reads) = engine_with_counter();
        engine.watch(true);
        std::thread::sleep(FAST * 8);
        assert!(reads.load(Ordering::SeqCst) >= 2);
        let Reply::Sensors(now) = engine.ask(Request::Sensors) else { panic!("not readings") };
        assert_eq!(now.len(), 1);
        engine.watch(false);
        std::thread::sleep(FAST * 3);
        let settled = reads.load(Ordering::SeqCst);
        std::thread::sleep(FAST * 8);
        assert_eq!(reads.load(Ordering::SeqCst), settled, "still reading with nobody watching");
    }

    #[test]
    fn two_askers_at_once() {
        let (engine, _) = engine_with_counter();
        let engine = Arc::new(engine);
        let askers: Vec<_> = (0..2)
            .map(|_| {
                let engine = engine.clone();
                std::thread::spawn(move || matches!(engine.ask(Request::Devices), Reply::Devices(d) if d.len() == 2))
            })
            .collect();
        assert!(askers.into_iter().all(|asker| asker.join().unwrap()));
    }

    /// A made-up card: notes what it was asked each round.
    /// What a card was asked in a round: the colour, and who held it.
    type CardRound = (Option<[u8; 3]>, Option<String>);
    struct MadeUpCard(Arc<Mutex<Vec<CardRound>>>);

    impl Card for MadeUpCard {
        fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> CardLights {
            self.0.lock().unwrap().push((wanted, held.map(str::to_string)));
            let state = match (held, wanted) {
                (Some(app), _) => CardState::HeldBy(app.to_string()),
                (None, Some(_)) => CardState::InCharge,
                (None, None) => CardState::Off,
            };
            CardLights { name: "MADE-UP".into(), lights: 30, state }
        }
    }

    struct MadeUpMemory(Arc<Mutex<Vec<CardRound>>>);

    impl Memory for MadeUpMemory {
        fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> MemoryLights {
            self.0.lock().unwrap().push((wanted, held.map(str::to_string)));
            MemoryLights { sticks: 2, state: if wanted.is_some() { MemoryState::InCharge } else { MemoryState::Off } }
        }
    }

    struct MadeUpStrips(Arc<Mutex<Vec<CardRound>>>);

    impl Strips for MadeUpStrips {
        fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
            self.0.lock().unwrap().push((wanted, held.map(str::to_string)));
            StripLights { state: if wanted.is_some() { MemoryState::InCharge } else { MemoryState::Off } }
        }
    }

    #[test]
    fn the_light_strips_follow_their_switch_the_color_and_the_brightness() {
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, Some(Box::new(MadeUpStrips(rounds.clone()))), None, None), None, FAST, FAST);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.strips, Some(StripLights { state: MemoryState::Off }), "the strips keep their own effect until switched on");
        assert!(rounds.lock().unwrap().iter().all(|(wanted, _)| wanted.is_none()));

        let chosen = Lighting { all: [0, 200, 100], brightness: 50, strips: true, ..Lighting::default() };
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        assert_eq!(cooling.strips, Some(StripLights { state: MemoryState::InCharge }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(Some([0, 100, 50]), None)));

        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: Lighting { strips: false, ..chosen } }) else { panic!("not cooling") };
        assert_eq!(cooling.strips, Some(StripLights { state: MemoryState::Off }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(None, None)));
    }

    struct MadeUpKeys(Arc<Mutex<Vec<CardRound>>>);

    impl Keys for MadeUpKeys {
        fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
            self.0.lock().unwrap().push((wanted, held.map(str::to_string)));
            StripLights { state: if wanted.is_some() { MemoryState::InCharge } else { MemoryState::Off } }
        }
    }

    type Owns = Arc<Mutex<Vec<Vec<(u8, [u8; 3])>>>>;
    struct MadeUpKeysWithOwn(Owns);

    impl Keys for MadeUpKeysWithOwn {
        fn round(&mut self, wanted: Option<[u8; 3]>, _: Option<&str>) -> StripLights {
            StripLights { state: if wanted.is_some() { MemoryState::InCharge } else { MemoryState::Off } }
        }
        fn own(&mut self, own: Vec<(u8, [u8; 3])>) {
            self.0.lock().unwrap().push(own);
        }
    }

    #[test]
    fn a_key_with_a_color_of_its_own_is_told_to_the_keyboard_at_the_brightness_of_the_rest() {
        let owns = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, None, Some(Box::new(MadeUpKeysWithOwn(owns.clone()))), None), None, FAST, FAST);
        let each = [(key_light(41), [200, 0, 0]), (key_light(44), [0, 100, 0]), ("FAN-A".to_string(), [9, 9, 9])].into();
        let chosen = Lighting { all: [50, 50, 50], each, brightness: 50, keyboard: true, ..Lighting::default() };
        let Reply::Cooling(_) = engine.ask(Request::CoolingLights { lighting: chosen }) else { panic!("not cooling") };
        let mut last = owns.lock().unwrap().last().cloned().expect("the keys were told");
        last.sort_unstable();
        assert_eq!(last, [(41, [100, 0, 0]), (44, [0, 50, 0])], "only the keys' own colors, dimmed like everything else");
    }

    #[test]
    fn lights_switched_off_are_dark_everywhere_and_come_back_as_they_were() {
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, None, Some(Box::new(MadeUpKeys(rounds.clone()))), None), None, FAST, FAST);
        let chosen = Lighting { all: [200, 0, 100], brightness: 50, keyboard: true, ..Lighting::default() };
        let last = |_: ()| rounds.lock().unwrap().last().map(|(wanted, _): &(Option<[u8; 3]>, Option<String>)| *wanted).expect("a round");
        let Reply::Cooling(_) = engine.ask(Request::CoolingLights { lighting: Lighting { off: true, ..chosen.clone() } }) else { panic!("not cooling") };
        assert_eq!(last(()), Some([0, 0, 0]), "dark, and still Breakerbox's to light");
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        assert_eq!(last(()), Some([100, 0, 50]));
        assert_eq!(cooling.lighting, chosen, "nothing else was changed by switching off and on");
    }

    #[test]
    fn a_made_effect_lights_everything_but_what_has_a_color_of_its_own() {
        use breakerbox_core::{LightLayer, OwnEffect, OwnFollow};
        let red = LightLayer { name: "Red".into(), on: false, covers: vec!["memory".into()], colors: vec![(0, [200, 0, 0, 255])], millis: 1000, brightness: 100, own: Some(OwnEffect::default()), ..LightLayer::default() };
        let lighting = Lighting { own: Some(red.clone()), each: [("FAN-A".to_string(), [0, 0, 9])].into(), ..Lighting::default() };
        let shown = |lighting: &Lighting, name: &str| breakerbox_cooling::layers::stack(&layers_of(lighting), name, 1.0, light_place(name));
        assert_eq!((shown(&lighting, "FAN-B"), shown(&lighting, breakerbox_core::LIGHT_CARD), shown(&lighting, "FAN-A")), (Some([200, 0, 0]), Some([200, 0, 0]), None));
        // As a layer it covers what the layer covers, and can be switched off.
        let layered = |on| Lighting { layers: vec![LightLayer { on, ..red.clone() }], ..Lighting::default() };
        assert_eq!((shown(&layered(true), "memory"), shown(&layered(true), "FAN-B"), shown(&layered(false), "memory")), (Some([200, 0, 0]), None, None));
        // Only what is lit is listened for.
        let hears = LightLayer { own: Some(OwnEffect { follow: OwnFollow::Sound, ..OwnEffect::default() }), ..red };
        let hearing = Lighting { own: Some(hears), ..Lighting::default() };
        assert!(by_sound(&hearing) && !by_heat(&hearing) && !by_sound(&Lighting { off: true, ..hearing.clone() }));
        assert!(!by_sound(&lighting));
    }

    #[test]
    fn a_layer_reaches_single_keys_and_runs_across_the_whole_keyboard() {
        use breakerbox_core::{LayerMotion, LightLayer};
        let owns = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, None, Some(Box::new(MadeUpKeysWithOwn(owns.clone()))), None), None, FAST, FAST);
        let layer = |covers: &[String], motion, colors: &[(u16, [u8; 4])]| LightLayer { name: "L".into(), on: true, covers: covers.to_vec(), motion, colors: colors.to_vec(), millis: 4000, brightness: 100, reverse: false, width: 100, down: false, own: None };
        // Two keys alone, steady green, over a key that had a color of its own.
        let two = layer(&[key_light(41), key_light(4)], LayerMotion::Steady, &[(0, [0, 200, 0, 255])]);
        let chosen = Lighting { all: [50, 50, 50], each: [(key_light(41), [200, 0, 0]), (key_light(44), [0, 100, 0])].into(), brightness: 50, keyboard: true, layers: vec![two], ..Lighting::default() };
        let Reply::Cooling(_) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        let mut last = owns.lock().unwrap().last().cloned().expect("the keys were told");
        last.sort_unstable();
        assert_eq!(last, [(4, [0, 100, 0]), (41, [0, 100, 0]), (44, [0, 50, 0])], "the layer's keys in its color; a key it doesn't cover keeps its own");
        // The whole keyboard in a wave from red to blue: every key is told, and the two ends differ.
        let wave = layer(&[breakerbox_core::LIGHT_KEYBOARD.to_string()], LayerMotion::Wave, &[(0, [255, 0, 0, 255]), (1000, [0, 0, 255, 255])]);
        let Reply::Cooling(_) = engine.ask(Request::CoolingLights { lighting: Lighting { layers: vec![wave], ..chosen } }) else { panic!("not cooling") };
        let last = owns.lock().unwrap().last().cloned().expect("the keys were told");
        assert_eq!(last.len(), breakerbox_keyboard::layout::K70_PRO.len());
        let of = |light: u8| last.iter().find(|(has, _)| *has == light).map(|(_, color)| *color).expect("the key");
        assert_ne!(of(41), of(99), "Escape at one side and the number pad at the other are at different places in the wave");
        // Up and down: a row is all one color, and the top row isn't the bottom one's.
        let down = LightLayer { down: true, ..layer(&[breakerbox_core::LIGHT_KEYBOARD.to_string()], LayerMotion::Wave, &[(0, [255, 0, 0, 255]), (1000, [0, 0, 255, 255])]) };
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        let Reply::Cooling(_) = engine.ask(Request::CoolingLights { lighting: Lighting { layers: vec![down], ..cooling.lighting } }) else { panic!("not cooling") };
        let last = owns.lock().unwrap().last().cloned().expect("the keys were told");
        let of = |light: u8| last.iter().find(|(has, _)| *has == light).map(|(_, color)| *color).expect("the key");
        let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 12);
        assert!(near(of(20), of(19)), "Q and P are in one row: {:?} {:?}", of(20), of(19));
        assert!(!near(of(41), of(44)), "Escape is at the top and the space bar at the bottom: {:?} {:?}", of(41), of(44));
    }

    #[test]
    fn the_keyboards_lights_follow_their_switch_the_color_and_the_brightness() {
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, None, Some(Box::new(MadeUpKeys(rounds.clone()))), None), None, FAST, FAST);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.keyboard, Some(StripLights { state: MemoryState::Off }), "the keyboard keeps its own lighting until switched on");

        let chosen = Lighting { all: [200, 0, 100], brightness: 50, keyboard: true, ..Lighting::default() };
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        assert_eq!(cooling.keyboard, Some(StripLights { state: MemoryState::InCharge }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(Some([100, 0, 50]), None)));

        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: Lighting { keyboard: false, ..chosen } }) else { panic!("not cooling") };
        assert_eq!(cooling.keyboard, Some(StripLights { state: MemoryState::Off }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(None, None)));
    }

    #[test]
    fn the_mats_light_follows_its_switch_and_is_left_alone_while_g_hub_runs() {
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, None, None, Some(Box::new(MadeUpKeys(rounds.clone())))), None, FAST, FAST);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.mat, Some(StripLights { state: MemoryState::Off }));
        let chosen = Lighting { all: [200, 0, 100], brightness: 50, mat: true, ..Lighting::default() };
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen }) else { panic!("not cooling") };
        assert_eq!(cooling.mat, Some(StripLights { state: MemoryState::InCharge }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(Some([100, 0, 50]), None)));

        // A moving effect leaves the mat on its steady color.
        let moving = Lighting { all: [200, 0, 100], brightness: 50, mat: true, effect: LightEffect::Cycle, speed: 5, ..Lighting::default() };
        engine.ask(Request::CoolingLights { lighting: moving });
        std::thread::sleep(Duration::from_millis(1200));
        assert!(rounds.lock().unwrap().iter().filter_map(|(wanted, _)| *wanted).all(|color| color == [100, 0, 50]), "the mat was sent a moving color");
    }

    #[test]
    fn each_light_off_the_hub_can_have_a_color_of_its_own() {
        let (card, memory, strips, keys, mat) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let lights: InsideLights = (
            Some(Box::new(MadeUpCard(card.clone()))),
            Some(Box::new(MadeUpMemory(memory.clone()))),
            Some(Box::new(MadeUpStrips(strips.clone()))),
            Some(Box::new(MadeUpKeys(keys.clone()))),
            Some(Box::new(MadeUpKeys(mat.clone()))),
        );
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, lights, None, FAST, FAST);
        let each = [(breakerbox_core::LIGHT_CARD, [200, 0, 0]), (breakerbox_core::LIGHT_MEMORY, [0, 200, 0]), (breakerbox_core::LIGHT_STRIPS, [0, 0, 200]), (breakerbox_core::LIGHT_MAT, [200, 200, 0])];
        let chosen = Lighting { all: [100, 100, 100], brightness: 50, card: true, memory: true, strips: true, keyboard: true, mat: true, each: each.iter().map(|(key, color)| (key.to_string(), *color)).collect(), ..Lighting::default() };
        engine.ask(Request::CoolingLights { lighting: chosen });
        let last = |rounds: &Arc<Mutex<Vec<CardRound>>>| rounds.lock().unwrap().last().and_then(|(wanted, _)| *wanted);
        assert_eq!(last(&card), Some([100, 0, 0]));
        assert_eq!(last(&memory), Some([0, 100, 0]));
        assert_eq!(last(&strips), Some([0, 0, 100]));
        assert_eq!(last(&mat), Some([100, 100, 0]));
        assert_eq!(last(&keys), Some([50, 50, 50]), "the keyboard has no color of its own here: it takes everything's");
    }

    #[test]
    fn while_one_fan_is_shown_every_other_light_breakerbox_has_goes_dark() {
        let (card, memory, strips) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let lights: InsideLights = (Some(Box::new(MadeUpCard(card.clone()))), Some(Box::new(MadeUpMemory(memory.clone()))), Some(Box::new(MadeUpStrips(strips.clone()))), None, None);
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, lights, None, FAST, FAST);
        // The strips are left to their own effect: they aren't Breakerbox's to darken.
        engine.ask(Request::CoolingLights { lighting: Lighting { all: [200, 100, 0], brightness: 100, card: true, memory: true, ..Lighting::default() } });
        let last = |rounds: &Arc<Mutex<Vec<CardRound>>>| rounds.lock().unwrap().last().map(|(wanted, _)| *wanted);
        engine.ask(Request::CoolingShow { serial: Some("FAN-A".into()) });
        assert_eq!((last(&card), last(&memory), last(&strips)), (Some(Some([0, 0, 0])), Some(Some([0, 0, 0])), Some(None)));
        engine.ask(Request::CoolingShow { serial: None });
        assert_eq!((last(&card), last(&memory)), (Some(Some([200, 100, 0])), Some(Some([200, 100, 0]))));
    }

    #[test]
    fn a_moving_effect_reaches_the_graphics_card_and_the_memory_too() {
        let (card, memory) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(Vec::new())));
        let lights: InsideLights = (Some(Box::new(MadeUpCard(card.clone()))), Some(Box::new(MadeUpMemory(memory.clone()))), None, None, None);
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, lights, None, FAST, FAST);
        engine.ask(Request::CoolingLights { lighting: Lighting { card: true, memory: true, effect: LightEffect::Cycle, speed: 5, brightness: 100, ..Lighting::default() } });
        std::thread::sleep(Duration::from_millis(650));
        for rounds in [&card, &memory] {
            let mut colors: Vec<[u8; 3]> = rounds.lock().unwrap().iter().filter_map(|(wanted, _)| *wanted).collect();
            colors.dedup();
            assert!(colors.len() >= 4, "the color hardly moved: {colors:?}");
        }
    }

    #[test]
    fn warnings_are_kept_and_with_one_over_that_asks_for_it_every_fan_is_asked_for_full() {
        let seen = vec![Seen { serial: "COOLER".into(), pump: true, channel: 1 }, Seen { serial: "FAN-A".into(), pump: false, channel: 2 }];
        let fixed = |percent| vec![Rule { follows: breakerbox_cooling::Follows::Fixed(percent), curve: Curve::new(Vec::new()) }];
        let usual = vec![FanSetting { serial: "COOLER".into(), rules: fixed(80), tuning: Default::default() }, FanSetting { serial: "FAN-A".into(), rules: fixed(30), tuning: Default::default() }];
        assert_eq!(in_force(&usual, false, &seen), usual);
        assert_eq!(in_force(&usual, true, &seen), vec![
            FanSetting { serial: "COOLER".into(), rules: fixed(80), tuning: Default::default() },
            FanSetting { serial: "FAN-A".into(), rules: fixed(100), tuning: Default::default() },
        ]);

        let dir = std::env::temp_dir().join(format!("breakerbox-engine-warnings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let engine = spawn_with(Arc::new(TwoDevices), Vec::new(), None, Some(dir.clone()), FAST, FAST);
        let set = vec![Warning { sensor: "gpu0".into(), at: 85.0, fans_full: true }];
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingWarnings { warnings: set.clone() }) else { panic!("not cooling") };
        assert_eq!((cooling.warnings, cooling.over), (set.clone(), Vec::new()));
        drop(engine);
        // They are there again after a restart.
        let engine = spawn_with(Arc::new(TwoDevices), Vec::new(), None, Some(dir.clone()), FAST, FAST);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.warnings, set);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn switched_on_lights_are_looked_after_with_nobody_asking() {
        // The window can be closed for hours: the strips still have to
        // hear that the PC is there, or they go back to their own effect.
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, Some(Box::new(MadeUpStrips(rounds.clone()))), None, None), None, FAST, FAST);
        engine.ask(Request::CoolingLights { lighting: Lighting { strips: true, ..Lighting::default() } });
        let asked = rounds.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(2300));
        let since = rounds.lock().unwrap().len() - asked;
        assert!((2..=3).contains(&since), "{since} rounds in 2.3 s with nobody asking");

        // Switched off, nothing goes on being sent.
        engine.ask(Request::CoolingLights { lighting: Lighting::default() });
        let asked = rounds.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(1300));
        assert_eq!(rounds.lock().unwrap().len(), asked);
    }

    #[test]
    fn a_moving_effect_reaches_the_strips_and_the_keyboard_many_times_a_second() {
        let strips = Arc::new(Mutex::new(Vec::new()));
        let keys = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (None, None, Some(Box::new(MadeUpStrips(strips.clone()))), Some(Box::new(MadeUpKeys(keys.clone()))), None), None, FAST, FAST);
        let moving = Lighting { strips: true, keyboard: true, mat: true, effect: LightEffect::Cycle, speed: 5, brightness: 100, ..Lighting::default() };
        engine.ask(Request::CoolingLights { lighting: moving });
        std::thread::sleep(Duration::from_millis(650));
        for rounds in [&strips, &keys] {
            let colors: Vec<[u8; 3]> = rounds.lock().unwrap().iter().filter_map(|(wanted, _)| *wanted).collect();
            assert!((4..=9).contains(&colors.len()), "{} colors in 0.65 s", colors.len());
            let mut different = colors.clone();
            different.dedup();
            assert!(different.len() >= 4, "the color hardly moved: {colors:?}");
        }
    }

    #[test]
    fn the_cards_lights_follow_their_switch_the_colour_and_the_brightness() {
        let rounds = Arc::new(Mutex::new(Vec::new()));
        let memory = Arc::new(Mutex::new(Vec::new()));
        let engine = spawn_all(Arc::new(TwoDevices), Vec::new(), None, (Some(Box::new(MadeUpCard(rounds.clone()))), Some(Box::new(MadeUpMemory(memory.clone()))), None, None, None), None, FAST, FAST);
        let Reply::Cooling(cooling) = engine.ask(Request::Cooling) else { panic!("not cooling") };
        assert_eq!(cooling.card.map(|card| card.state), Some(CardState::Off), "the card is left alone until it is switched on");
        assert!(rounds.lock().unwrap().iter().all(|(wanted, _)| wanted.is_none()));

        let chosen = Lighting { all: [255, 100, 0], brightness: 50, card: true, ..Lighting::default() };
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: chosen.clone() }) else { panic!("not cooling") };
        assert_eq!(cooling.card, Some(CardLights { name: "MADE-UP".into(), lights: 30, state: CardState::InCharge }));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(Some([127, 50, 0]), None)));

        // The memory has a switch of its own.
        assert_eq!(cooling.memory, Some(MemoryLights { sticks: 2, state: MemoryState::Off }));
        assert_eq!(memory.lock().unwrap().last(), Some(&(None, None)));
        let both = Lighting { memory: true, ..chosen.clone() };
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: both }) else { panic!("not cooling") };
        assert_eq!(cooling.memory.map(|memory| memory.state), Some(MemoryState::InCharge));
        assert_eq!(memory.lock().unwrap().last(), Some(&(Some([127, 50, 0]), None)));

        let Reply::Cooling(cooling) = engine.ask(Request::CoolingLights { lighting: Lighting { card: false, ..chosen } }) else { panic!("not cooling") };
        assert_eq!(cooling.card.map(|card| card.state), Some(CardState::Off));
        assert_eq!(rounds.lock().unwrap().last(), Some(&(None, None)));
    }

    #[test]
    fn found_by_speed_one_fan_runs_at_full_the_rest_are_asked_for_nothing_and_the_pump_is_left_be() {
        let seen = vec![
            Seen { serial: "COOLER".into(), pump: true, channel: 1 },
            Seen { serial: "FAN-A".into(), pump: false, channel: 2 },
            Seen { serial: "FAN-B".into(), pump: false, channel: 3 },
        ];
        let fixed = |percent| vec![Rule { follows: breakerbox_cooling::Follows::Fixed(percent), curve: Curve::new(Vec::new()) }];
        let usual = vec![FanSetting { serial: "COOLER".into(), rules: fixed(80), tuning: Default::default() }, FanSetting { serial: "FAN-B".into(), rules: fixed(55), tuning: Default::default() }];
        let during = spin_settings(&usual, &seen, "FAN-A");
        assert_eq!(during, vec![
            FanSetting { serial: "COOLER".into(), rules: fixed(80), tuning: Default::default() },
            FanSetting { serial: "FAN-A".into(), rules: fixed(100), tuning: Default::default() },
            // The others may go all the way down; the one at full may not.
            FanSetting { serial: "FAN-B".into(), rules: fixed(0), tuning: breakerbox_cooling::Tuning { may_stop: true, ..Default::default() } },
        ]);
    }

    #[test]
    fn finding_a_fan_by_speed_reaches_the_cooler_and_stopping_puts_the_presets_back() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        engine.ask(Request::CoolingOn { on: true });
        std::thread::sleep(FAST * 3);
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingSpin { serial: Some("FAN-A".into()) }) else { panic!("not cooling") };
        assert_eq!(cooling.spinning.as_deref(), Some("FAN-A"));
        let fixed = |percent| vec![Rule { follows: breakerbox_cooling::Follows::Fixed(percent), curve: Curve::new(Vec::new()) }];
        assert_eq!(asked.lock().unwrap().settings, vec![FanSetting { serial: "FAN-A".into(), rules: fixed(100), tuning: Default::default() }]);
        // A fan Breakerbox has never seen can't be asked for.
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingSpin { serial: Some("NOT-A-FAN".into()) }) else { panic!("not cooling") };
        assert_eq!(cooling.spinning, None);
        let Reply::Cooling(cooling) = engine.ask(Request::CoolingSpin { serial: None }) else { panic!("not cooling") };
        assert_eq!(cooling.spinning, None);
        // Back on what it had: Balanced, which a fan seen for the first time starts on.
        let back = asked.lock().unwrap().settings.clone();
        assert_eq!(back.iter().map(|fan| fan.serial.as_str()).collect::<Vec<_>>(), ["FAN-A"]);
        assert_eq!(back[0].rules[0].follows, breakerbox_cooling::Follows::Coolant);
    }

    #[test]
    fn a_fan_seen_for_the_first_time_starts_on_balanced_and_one_set_steady_or_seen_before_is_left() {
        let mut saved = Saved::load(None);
        let fans = |serials: &[&str]| -> Vec<Seen> { serials.iter().enumerate().map(|(place, serial)| Seen { serial: serial.to_string(), pump: *serial == "COOLER", channel: place as u8 + 1 }).collect() };
        let now = fans(&["COOLER", "FAN-A", "FAN-B"]);
        saved.steady.get_or_insert_with(Default::default).insert("FAN-B".into());
        assert!(saved.start_new(&now));
        assert_eq!(saved.assigned, BTreeMap::from([("FAN-A".to_string(), 2)]), "not the pump, not the one set steady");
        // Seen before and on no preset: left as it is.
        saved.seen = now.clone();
        saved.assigned.clear();
        assert!(!saved.start_new(&now));
        assert!(saved.assigned.is_empty());
        // With Balanced removed there is nothing to start on.
        saved.seen.clear();
        saved.presets.as_mut().unwrap().retain(|preset| preset.name != "Balanced");
        assert!(!saved.start_new(&now));
    }

    #[test]
    fn stopping_lets_the_cooler_go_while_the_engine_is_still_held_elsewhere() {
        let (engine, asked) = engine_with_cooler(Arc::new(TwoDevices));
        let engine = Arc::new(engine);
        let held_elsewhere = engine.clone();
        engine.stop();
        assert!(asked.lock().unwrap().dropped, "the cooler is still held after stopping");
        // Stopping twice, and dropping afterwards, are both harmless.
        held_elsewhere.stop();
    }

    #[test]
    fn dropping_the_engine_stops_its_thread() {
        let (engine, reads) = engine_with_counter();
        engine.watch(true);
        std::thread::sleep(FAST * 4);
        drop(engine);
        let settled = reads.load(Ordering::SeqCst);
        std::thread::sleep(FAST * 8);
        assert_eq!(reads.load(Ordering::SeqCst), settled);
    }
}
