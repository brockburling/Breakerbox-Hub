//! The messages the engine and the panel exchange: one JSON value per line.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Raised whenever a message changes shape. The engine refuses a panel that
/// speaks another one.
pub const PROTOCOL: u32 = 17;

/// The longest line either side accepts.
pub const MAX_LINE: usize = 1 << 20;

/// What the panel asks.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Request {
    /// Always first.
    Hello { protocol: u32, panel: String },
    Devices,
    Sensors,
    /// Temperatures are only read while someone is watching.
    Watch { on: bool },
    /// How cooling stands right now.
    Cooling,
    /// Only how fast each fan and the pump are turning, by serial. While
    /// this keeps being asked, the hub is read for it several times a
    /// second; nothing on the hub is changed by it.
    Speeds,
    /// Puts Breakerbox in charge of fans and pump, or hands them back.
    CoolingOn { on: bool },
    /// Gives a fan (or the pump) a name of the user's own. An empty
    /// name takes it away.
    CoolingName { serial: String, name: String },
    /// Shows which fan is which: only this one is lit. `None` lights
    /// them all again.
    CoolingShow { serial: Option<String> },
    /// Finds a fan by ear: it runs at full and the other fans at their
    /// lowest for a few seconds. `None` stops that.
    CoolingSpin { serial: Option<String> },
    /// Makes a preset (id 0) or changes the one with this id. Every fan
    /// that has it follows the change.
    CoolingPreset { preset: Preset },
    /// Removes a preset. Its fans go back to the steady speed.
    CoolingPresetRemove { id: u32 },
    /// Gives a fan (or the pump) a preset, or none: the steady speed.
    CoolingAssign { serial: String, preset: Option<u32> },
    /// Sets the lights of the fans and the cooler.
    CoolingLights { lighting: Lighting },
    /// Takes everything that is kept about cooling and lights at once, as its file has it: for undoing a change and for profiles.
    Settings { text: String },
    /// Sets the temperature warnings, all of them at once.
    CoolingWarnings { warnings: Vec<Warning> },
}

/// What the engine answers.
// A reply is made, sent and read once: the room the largest kind takes
// is not worth a box around it at every use.
#[allow(clippy::large_enum_variant)]
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Reply {
    Hello { protocol: u32, engine: String },
    Devices(Vec<DeviceInfo>),
    Sensors(Vec<Reading>),
    Cooling(Cooling),
    Speeds(Vec<(String, u16)>),
    Error { message: String },
}

/// Where Breakerbox stands with the hub the fans and pump are on.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum CoolingState {
    /// Switched off in Breakerbox: the hub works by itself.
    Off,
    /// Another program has the hub, so Breakerbox leaves it alone.
    HeldBy(String),
    NoHub,
    /// The hub is there but isn't answering properly.
    NotAnswering,
    InCharge,
}

/// What a fan's speed goes by.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Follows {
    /// The graphics card's temperature.
    Gpu,
    /// The processor's temperature.
    Cpu,
    /// The cooler's liquid.
    Coolant,
    /// The fan's own probe: the air passing it.
    OwnProbe,
    /// How busy the processor is, in percent.
    Load,
    /// One speed, in percent.
    Fixed(u8),
}

/// One thing a fan goes by, and its curve: points of (reading, percent),
/// with straight lines between and flat beyond the ends.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FanRule {
    pub follows: Follows,
    pub points: Vec<(f32, u8)>,
    /// Steps in place of lines: each point's speed holds until the next
    /// point is reached.
    #[serde(default)]
    pub steps: bool,
}

/// The lights of the fans and the cooler: one colour for everything, a
/// colour of its own for any of them (by serial), and how bright, in
/// percent.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Lighting {
    /// Every light Breakerbox has is dark, whatever else is set here.
    #[serde(default)]
    pub off: bool,
    pub all: [u8; 3],
    #[serde(default)]
    pub each: std::collections::BTreeMap<String, [u8; 3]>,
    pub brightness: u8,
    /// Whether Breakerbox drives the graphics card's lights too. Off
    /// until the user switches it on: the card keeps its own effect.
    #[serde(default)]
    pub card: bool,
    /// Whether Breakerbox drives the memory's lights too. Off until the
    /// user switches it on.
    #[serde(default)]
    pub memory: bool,
    /// Whether Breakerbox drives the light strips too. Off until the
    /// user switches it on: the strips keep their own effect.
    #[serde(default)]
    pub strips: bool,
    /// Whether Breakerbox drives the keyboard's lights too. Off until
    /// the user switches it on: the keyboard keeps its own lighting.
    #[serde(default)]
    pub keyboard: bool,
    /// Whether Breakerbox sets the mouse mat's light too.
    #[serde(default)]
    pub mat: bool,
    /// What the hub's lights do.
    #[serde(default)]
    pub effect: LightEffect,
    /// How fast, 1 to 5. 0 (an older file) is taken as 3.
    #[serde(default)]
    pub speed: u8,
    /// How far across the case each fan sits, in percent, by serial.
    #[serde(default)]
    pub place: std::collections::BTreeMap<String, u8>,
    /// A second color for each fan's other ring: the lights past its
    /// first `first_ring`. `None` for one color on both.
    #[serde(default)]
    pub second: Option<[u8; 3]>,
    #[serde(default)]
    pub first_ring: u8,
    /// Lighting in layers, the top one first. Empty: the one effect above.
    #[serde(default)]
    pub layers: Vec<LightLayer>,
    /// An effect the user made, in place of `effect`: under the layers,
    /// on every light without a color of its own.
    #[serde(default)]
    pub own: Option<LightLayer>,
    /// How far down the case each fan sits, in percent, by serial.
    #[serde(default)]
    pub place_down: std::collections::BTreeMap<String, u8>,
}

/// How a layer's colors move.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LayerMotion {
    #[default]
    Steady,
    Gradient,
    Wave,
    Shift,
    Rainbow,
    Breathing,
    Rain,
    Screen,
    Keys,
}

/// One layer of lighting: an effect with its own colors and pace, over
/// the lights it covers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct LightLayer {
    pub name: String,
    pub on: bool,
    /// What it covers: fans by serial, the rest by their `LIGHT_` names, single keys as `key:<light>`. Empty: everything.
    #[serde(default)]
    pub covers: Vec<String>,
    pub motion: LayerMotion,
    /// A place from 0 to 1000, and red, green, blue and how solid.
    pub colors: Vec<(u16, [u8; 4])>,
    /// One turn, in thousandths of a second.
    pub millis: u32,
    pub brightness: u8,
    #[serde(default)]
    pub reverse: bool,
    /// For a wave: how much of the way across its colors take up, in
    /// percent. Under 100 the rest shows what is under the layer.
    #[serde(default = "whole_width")]
    pub width: u8,
    /// Travels from the top to the bottom instead of across, on lights
    /// that have a place up and down (a keyboard's keys).
    #[serde(default)]
    pub down: bool,
    /// An effect the user made: this stands in for `motion`.
    #[serde(default)]
    pub own: Option<OwnEffect>,
}

/// Which way a made effect's colors travel over the lights.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OwnPath {
    #[default]
    Together,
    Across,
    Down,
    Outward,
    Around,
    Scattered,
}

/// What its brightness does.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OwnBeat {
    #[default]
    Steady,
    Fade,
    Heartbeat,
    Trail,
    Twinkle,
}

/// What it goes by besides the clock.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OwnFollow {
    #[default]
    Nothing,
    Gpu,
    Cpu,
    Coolant,
    Sound,
}

/// What changes with the thing it goes by.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum OwnDoes {
    #[default]
    Color,
    Brightness,
    Fill,
}

/// The recipe of an effect the user made, beside its layer's colors and pace.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct OwnEffect {
    pub path: OwnPath,
    pub beat: OwnBeat,
    pub follow: OwnFollow,
    pub does: OwnDoes,
    /// The temperatures at the two ends of the color bar, in Celsius.
    pub from: u8,
    pub to: u8,
    /// Out and back, in place of round and round.
    pub back: bool,
    /// The colors meet at an edge.
    pub edges: bool,
    /// How many times the colors fit along the way.
    pub times: u8,
}

impl Default for OwnEffect {
    fn default() -> OwnEffect {
        OwnEffect { path: OwnPath::Together, beat: OwnBeat::Steady, follow: OwnFollow::Nothing, does: OwnDoes::Color, from: 35, to: 80, back: false, edges: false, times: 1 }
    }
}

impl Lighting {
    /// The made effects in use: under the layers, and as layers.
    pub fn made(&self) -> impl Iterator<Item = &OwnEffect> {
        self.layers.iter().filter(|layer| layer.on).chain(&self.own).filter_map(|layer| layer.own.as_ref())
    }
}

fn whole_width() -> u8 {
    100
}

/// What the lights off the hub go by in `Lighting::each`, where a fan
/// goes by its serial: a color of its own for each.
pub const LIGHT_CARD: &str = "graphics-card";
pub const LIGHT_MEMORY: &str = "memory";
pub const LIGHT_STRIPS: &str = "strips";
pub const LIGHT_KEYBOARD: &str = "keyboard";
pub const LIGHT_MAT: &str = "mat";
pub const LIGHT_BOARD: &str = "motherboard";
/// In a layer's `covers` only: everything on the hub together. A single
/// key goes there as `key:` and its light's number.
pub const LIGHT_HUB: &str = "hub";
/// In a layer's `covers` only: every fan's first ring of lights, and every fan's other ring.
pub const LIGHT_RING_FIRST: &str = "ring-first";
pub const LIGHT_RING_OTHER: &str = "ring-other";

/// A temperature warning: a threshold for one thing the PC reads.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Warning {
    /// What is watched: a reading's id, or "coolant".
    pub sensor: String,
    /// In degrees Celsius.
    pub at: f32,
    /// Whether the fans run at full while it is over.
    pub fans_full: bool,
}

/// What the coolant goes by among the things a warning can watch.
pub const SENSOR_COOLANT: &str = "coolant";

/// What a watched thing is called on the pages: the graphics card and
/// the processor by their short names, anything else by its own label.
pub fn sensor_name(sensor: &str, label: &str) -> String {
    if sensor.starts_with("gpu") {
        "GPU".to_string()
    } else if sensor == "cpu" {
        "CPU".to_string()
    } else if sensor == SENSOR_COOLANT {
        "Coolant".to_string()
    } else {
        label.to_string()
    }
}

/// One thing over its warning right now.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Over {
    pub sensor: String,
    pub name: String,
    pub celsius: f32,
    /// The threshold it is over.
    pub at: f32,
    /// Whether it has the fans at full.
    pub fans_full: bool,
}

impl Over {
    /// The line shown while it is over.
    pub fn says(&self) -> String {
        let fans = if self.fans_full { " Fans are at full." } else { "" };
        format!("{} is at {:.0} °C. Warning set at {:.0} °C.{fans}", self.name, self.celsius, self.at)
    }
}

/// What lights can do.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LightEffect {
    #[default]
    Steady,
    Breathing,
    Cycle,
    Rainbow,
    Wave,
    Pulse,
    Watercolor,
    /// The colors on the main screen.
    Screen,
    /// Lights up where keys are pressed.
    Keys,
}

/// How things stand with the memory's lights.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum MemoryState {
    Off,
    InCharge,
    /// A program the driver is left alone for is running.
    HeldBy(String),
    NotFound,
    /// Why the memory couldn't be reached, in plain words.
    Problem(String),
}

/// The memory's lights, as the Lighting page shows them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct MemoryLights {
    /// How many sticks were lit, once any have been.
    pub sticks: u8,
    pub state: MemoryState,
}

/// The light strips on a strip controller, as the Lighting page shows
/// them. They stand the ways the memory's lights do.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct StripLights {
    pub state: MemoryState,
}

/// How things stand with the graphics card's lights.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum CardState {
    /// Left to the card's own effect.
    Off,
    InCharge,
    /// A program that drives the card's lights itself is running.
    HeldBy(String),
    /// No lights Breakerbox knows how to reach were found.
    NotFound,
    /// The card was found but wouldn't take what it was sent: the
    /// library's own number for why.
    Problem(i32),
}

/// The graphics card's lights, as the Lighting page shows them.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CardLights {
    /// What the lights' controller calls itself, once it has been seen.
    pub name: String,
    pub lights: u8,
    pub state: CardState,
}

impl Default for Lighting {
    /// Plain white at 40 %.
    fn default() -> Lighting {
        Lighting { off: false, all: [255, 255, 255], each: Default::default(), brightness: 40, card: false, memory: false, strips: false, keyboard: false, mat: false, effect: LightEffect::Steady, speed: 3, place: Default::default(), second: None, first_ring: 0, layers: Vec::new(), own: None, place_down: Default::default() }
    }
}

/// A named way of running a fan, made once and given to as many fans
/// as wanted: what the speed goes by, with the curves. With several
/// rules the highest answer wins.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Preset {
    /// 0 for one that hasn't been made yet.
    pub id: u32,
    pub name: String,
    pub rules: Vec<FanRule>,
    /// How the fan gets to the speed its rules ask for.
    #[serde(default)]
    pub tuning: Tuning,
}

/// Which answer wins when a preset goes by several things.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mix {
    #[default]
    Highest,
    Lowest,
    Average,
}

/// How a fan gets from where it is to where its preset wants it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Tuning {
    #[serde(default)]
    pub mix: Mix,
    /// A change smaller than this many points is let pass. 0: none.
    #[serde(default)]
    pub ignore_under: u8,
    /// The most it speeds up in a second, in points. 0: no limit.
    #[serde(default)]
    pub step_up: u8,
    /// The most it slows down in a second, in points. 0: no limit.
    #[serde(default)]
    pub step_down: u8,
}

/// One fan, or the pump, as it is now.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FanInfo {
    /// Where on the hub it is plugged in.
    pub channel: u8,
    pub pump: bool,
    pub serial: String,
    /// The name the user gave it.
    pub name: Option<String>,
    /// Turns a minute.
    pub rpm: Option<u16>,
    /// Its own probe; for the pump, the liquid.
    pub celsius: Option<f32>,
    /// What Breakerbox last told it, in percent.
    pub percent: Option<u8>,
    /// What its speed goes by (its preset's rules); empty for the
    /// steady speed.
    #[serde(default)]
    pub rules: Vec<FanRule>,
    /// The preset it has, if any.
    #[serde(default)]
    pub preset: Option<u32>,
    /// What is in the way of running it, if anything is.
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Cooling {
    pub state: CoolingState,
    pub fans: Vec<FanInfo>,
    pub coolant: Option<f32>,
    /// The serial of the one fan being shown (lit alone), if any.
    pub showing: Option<String>,
    /// The serial of the one fan being found by its speed, if any.
    #[serde(default)]
    pub spinning: Option<String>,
    /// Every preset there is.
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub lighting: Lighting,
    /// The most brightness the hub is given, in percent, for the number
    /// of lights on it.
    #[serde(default = "full")]
    pub brightest: u8,
    /// The graphics card's lights. `None` where there is nothing to say:
    /// a test run, or a PC without NVIDIA's library.
    #[serde(default)]
    pub card: Option<CardLights>,
    /// The memory's lights. `None` where there is nothing to say.
    #[serde(default)]
    pub memory: Option<MemoryLights>,
    /// The light strips. `None` where there is nothing to say.
    #[serde(default)]
    pub strips: Option<StripLights>,
    /// The keyboard's lights, which stand the same ways. `None` where
    /// there is no keyboard Breakerbox can light.
    #[serde(default)]
    pub keyboard: Option<StripLights>,
    /// The mouse mat's light, the same way.
    #[serde(default)]
    pub mat: Option<StripLights>,
    /// The temperature warnings that are set.
    #[serde(default)]
    pub warnings: Vec<Warning>,
    /// What is over its warning right now.
    #[serde(default)]
    pub over: Vec<Over>,
}

fn full() -> u8 {
    100
}

impl Cooling {
    pub fn only(state: CoolingState) -> Cooling {
        Cooling { state, fans: Vec::new(), coolant: None, showing: None, spinning: None, presets: Vec::new(), lighting: Lighting::default(), brightest: 100, card: None, memory: None, strips: None, keyboard: None, mat: None, warnings: Vec::new(), over: Vec::new() }
    }
}

/// One connected device, as the Devices page shows it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    /// Windows' own id for it.
    pub id: String,
    pub vid: u16,
    pub pid: u16,
    pub name: String,
    pub maker: Maker,
    pub kind: Kind,
    pub support: Support,
    /// The vendor app that has it right now, if one is running.
    pub held_by: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Maker {
    Corsair,
    Logitech,
    Elgato,
    Asus,
    Razer,
    Nzxt,
    Other,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Hub,
    Cooler,
    Fan,
    Lights,
    Keyboard,
    Mouse,
    Mat,
    Microphone,
    Camera,
    Memory,
    Graphics,
    Audio,
    Headset,
    Controller,
    /// Keys with pictures on them, such as a Stream Deck.
    Deck,
    Other,
}

/// How far Breakerbox's support for a device has got.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Support {
    /// Works, and has been seen working on real hardware.
    Ready,
    /// One of the user's devices whose stage hasn't been built yet.
    Planned,
    /// Written from open projects' notes, never tried on real hardware.
    Untested,
    /// A known maker's device Breakerbox has no entry for.
    Unknown,
}

/// One temperature.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Reading {
    pub id: String,
    pub label: String,
    pub celsius: f32,
}

#[derive(Debug)]
pub enum ProtoError {
    TooLong,
    Bad(String),
}

impl std::fmt::Display for ProtoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong => write!(f, "the message is too long"),
            Self::Bad(why) => write!(f, "the message isn't understood: {why}"),
        }
    }
}

impl std::error::Error for ProtoError {}

/// A message as one line, ending in a line feed.
pub fn encode<T: Serialize>(msg: &T) -> String {
    let mut line = serde_json::to_string(msg).expect("these messages always serialize");
    line.push('\n');
    line
}

/// Reads one line (with or without its line end) as a message.
pub fn decode<T: DeserializeOwned>(line: &str) -> Result<T, ProtoError> {
    if line.len() > MAX_LINE {
        return Err(ProtoError::TooLong);
    }
    serde_json::from_str(line.trim_end_matches(['\r', '\n'])).map_err(|err| ProtoError::Bad(err.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let r = Request::Hello { protocol: PROTOCOL, panel: "0.1.0".into() };
        let line = encode(&r);
        assert_eq!(decode::<Request>(&line).unwrap(), r);
        assert!(line.ends_with('\n'));
        assert_eq!(line.matches('\n').count(), 1);
    }

    #[test]
    fn crlf_is_accepted() {
        assert_eq!(decode::<Request>("\"Devices\"\r\n").unwrap(), Request::Devices);
    }

    #[test]
    fn unknown_message_is_an_error_not_a_panic() {
        assert!(decode::<Request>("{\"Reboot\":{}}").is_err());
    }

    #[test]
    fn oversized_line_is_refused() {
        let line = "x".repeat(MAX_LINE + 1);
        assert!(matches!(decode::<Request>(&line), Err(ProtoError::TooLong)));
    }

    #[test]
    fn cooling_survives_the_trip() {
        let reply = Reply::Cooling(Cooling {
            state: CoolingState::HeldBy("iCUE's service".into()),
            fans: vec![FanInfo { channel: 2, pump: false, serial: "FAN-A".into(), name: Some("Front top".into()), rpm: Some(860), celsius: Some(24.5), percent: Some(40), rules: vec![FanRule { follows: Follows::Coolant, points: vec![(25.0, 30), (40.0, 100)], steps: false }], preset: Some(3), note: None }],
            coolant: Some(31.5),
            showing: Some("FAN-A".into()),
            spinning: Some("FAN-B".into()),
            presets: vec![Preset { id: 3, name: "GPU".into(), rules: vec![FanRule { follows: Follows::Gpu, points: vec![(40.0, 30), (85.0, 100)], steps: false }], tuning: Tuning { mix: Mix::Average, ignore_under: 4, step_up: 10, step_down: 2 } }],
            lighting: Lighting { off: false, all: [0, 255, 0], each: Default::default(), brightness: 70, card: true, memory: true, strips: true, keyboard: true, mat: true, effect: LightEffect::Rainbow, speed: 4, place: [("FAN-A".to_string(), 80)].into(), second: Some([4, 5, 6]), first_ring: 12, layers: vec![LightLayer { name: "Wave".into(), on: true, covers: vec!["FAN-A".into()], motion: LayerMotion::Wave, colors: vec![(0, [1, 2, 3, 255]), (1000, [4, 5, 6, 0])], millis: 4000, brightness: 80, reverse: true, width: 100, down: false, own: None }], own: Some(LightLayer { name: "Mine".into(), own: Some(OwnEffect { path: OwnPath::Around, beat: OwnBeat::Trail, times: 2, ..OwnEffect::default() }), ..LightLayer::default() }), place_down: [("FAN-A".to_string(), 40)].into() },
            brightest: 66,
            card: Some(CardLights { name: "AUMA0-E6K5-1110".into(), lights: 30, state: CardState::Problem(-104) }),
            memory: Some(MemoryLights { sticks: 2, state: MemoryState::HeldBy("vgc.exe".into()) }),
            strips: Some(StripLights { state: MemoryState::InCharge }),
            keyboard: Some(StripLights { state: MemoryState::Off }),
            mat: Some(StripLights { state: MemoryState::NotFound }),
            warnings: vec![Warning { sensor: "gpu0".into(), at: 85.0, fans_full: true }],
            over: vec![Over { sensor: "gpu0".into(), name: "GPU".into(), celsius: 86.0, at: 85.0, fans_full: true }],
        });
        let rules = vec![FanRule { follows: Follows::Gpu, points: vec![(40.0, 30), (80.0, 100)], steps: false }, FanRule { follows: Follows::Fixed(35), points: Vec::new(), steps: false }];
        for ask in [
            Request::CoolingName { serial: "FAN-A".into(), name: "Front top".into() },
            Request::CoolingShow { serial: None },
            Request::CoolingSpin { serial: Some("FAN-A".into()) },
            Request::CoolingPreset { preset: Preset { id: 0, name: "Quiet 2".into(), rules, tuning: Tuning { mix: Mix::Average, ignore_under: 4, step_up: 10, step_down: 2 } } },
            Request::CoolingPresetRemove { id: 3 },
            Request::CoolingAssign { serial: "FAN-A".into(), preset: Some(3) },
            Request::CoolingLights { lighting: Lighting { off: true, all: [1, 2, 3], each: [("FAN-A".to_string(), [9, 9, 9])].into(), brightness: 60, card: false, memory: false, strips: false, keyboard: false, mat: false, effect: LightEffect::Rainbow, speed: 4, place: [("FAN-A".to_string(), 80)].into(), second: Some([4, 5, 6]), first_ring: 12, layers: vec![LightLayer { name: "Wave".into(), on: true, covers: vec!["FAN-A".into()], motion: LayerMotion::Wave, colors: vec![(0, [1, 2, 3, 255]), (1000, [4, 5, 6, 0])], millis: 4000, brightness: 80, reverse: true, width: 100, down: false, own: None }], own: Some(LightLayer { name: "Mine".into(), own: Some(OwnEffect { path: OwnPath::Around, beat: OwnBeat::Trail, times: 2, ..OwnEffect::default() }), ..LightLayer::default() }), place_down: [("FAN-A".to_string(), 40)].into() } },
        ] {
            assert_eq!(decode::<Request>(&encode(&ask)).unwrap(), ask);
        }
        assert_eq!(decode::<Reply>(&encode(&reply)).unwrap(), reply);
        let ask = Request::CoolingOn { on: true };
        assert_eq!(decode::<Request>(&encode(&ask)).unwrap(), ask);
        assert_eq!(decode::<Request>(&encode(&Request::Cooling)).unwrap(), Request::Cooling);
    }

    #[test]
    fn a_device_list_survives_the_trip() {
        let reply = Reply::Devices(vec![DeviceInfo {
            id: r"USB\VID_1B1C&PID_0C3F\BC5F".into(),
            vid: 0x1B1C,
            pid: 0x0C3F,
            name: "iCUE LINK System Hub".into(),
            maker: Maker::Corsair,
            kind: Kind::Hub,
            support: Support::Planned,
            held_by: Some("iCUE".into()),
        }]);
        assert_eq!(decode::<Reply>(&encode(&reply)).unwrap(), reply);
    }

    #[test]
    fn a_reading_survives_the_trip() {
        let reply = Reply::Sensors(vec![Reading { id: "gpu0".into(), label: "RTX 4080".into(), celsius: 30.5 }]);
        assert_eq!(decode::<Reply>(&encode(&reply)).unwrap(), reply);
    }

    #[test]
    fn something_over_its_warning_says_so_in_one_line() {
        let over = Over { sensor: "gpu0".into(), name: sensor_name("gpu0", "RTX 4080"), celsius: 86.4, at: 85.0, fans_full: false };
        assert_eq!(over.says(), "GPU is at 86 °C. Warning set at 85 °C.");
        assert_eq!(Over { fans_full: true, name: sensor_name(SENSOR_COOLANT, ""), ..over }.says(), "Coolant is at 86 °C. Warning set at 85 °C. Fans are at full.");
        assert_eq!(sensor_name("board1", "Motherboard"), "Motherboard");
    }
}
