//! Effects the user makes: colors along a bar, how they travel, what
//! the brightness does meanwhile, and what the whole thing goes by: the
//! clock alone, a temperature, or how loud the PC is.

use crate::layers::{Layer, along, scattered};
use std::sync::atomic::{AtomicU32, Ordering};

/// Which way the colors travel over the lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Path {
    /// Every light does the same at once.
    #[default]
    Together,
    /// From one side to the other.
    Across,
    /// From the top to the bottom.
    Down,
    /// From the middle out.
    Outward,
    /// Round each fan, and round the middle of anything else.
    Around,
    /// Each light at a moment of its own.
    Scattered,
}

/// What the brightness does along the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Beat {
    #[default]
    Steady,
    /// Down and back up.
    Fade,
    /// Two quick beats and a rest.
    Heartbeat,
    /// Bright at the front, fading behind.
    Trail,
    /// Lights coming up here and there and going again.
    Twinkle,
}

/// What it goes by, besides the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Follow {
    #[default]
    Nothing,
    Gpu,
    Cpu,
    Coolant,
    /// How loud the PC is.
    Sound,
}

/// What changes with the thing it goes by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Does {
    /// The color: the bar's left end at the low end, its right at the high.
    #[default]
    Color,
    Brightness,
    /// How many of the lights are lit, along the way they travel.
    Fill,
}

/// An effect's recipe, beside the colors and the pace its layer has.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Own {
    pub path: Path,
    pub beat: Beat,
    pub follow: Follow,
    pub does: Does,
    /// The temperatures that count as the low end and the high one.
    pub from: u8,
    pub to: u8,
    /// Out and back again, in place of round and round.
    pub back: bool,
    /// The colors meet at an edge, in place of running into each other.
    pub edges: bool,
    /// How many times the colors fit along the way.
    pub times: u8,
}

/// Where a light is: across and down the whole picture, how far round
/// the thing it is on (0 at the top, clockwise), each from 0 to 1, and a
/// number of its own for the effects that scatter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub across: f32,
    pub down: f32,
    pub round: f32,
    pub grain: f32,
    /// On a keyboard: where it sits there, in keys across and rows down.
    pub keys: Option<(f32, f32)>,
}

impl From<(f32, f32)> for Spot {
    /// A light that isn't on a fan: round is round the middle of the picture.
    fn from((across, down): (f32, f32)) -> Spot {
        let round = (across - 0.5).atan2(0.5 - down) / std::f32::consts::TAU;
        Spot { across, down, round: round.rem_euclid(1.0), grain: scattered(across + down * 3.7, 0), keys: None }
    }
}

/// How far a fan reaches from its middle, as a share of the picture's width.
const FAN_REACH: f32 = 0.075;

impl Spot {
    /// A light of a keyboard that has `lights` of them.
    pub fn on_keyboard((across, down): (f32, f32), lights: usize) -> Spot {
        Spot { keys: Some(crate::live::on_keys(across, down, lights)), ..Spot::from((across, down)) }
    }

    /// A light on a fan (or the cooler) at `across` and `down`, `round` of the way round it.
    pub fn on_fan(across: f32, down: f32, round: f32) -> Spot {
        let (sine, cosine) = (round * std::f32::consts::TAU).sin_cos();
        Spot {
            across: (across + sine * FAN_REACH).clamp(0.0, 1.0),
            down: (down - cosine * FAN_REACH * 1.28).clamp(0.0, 1.0),
            round: round.rem_euclid(1.0),
            grain: scattered(across + down * 3.7 + round * 7.3, 0),
            keys: None,
        }
    }
}

/// Which light of a fan's is how far round it. A fan with two rings has
/// one ring's lights after the other's: `first` in the first, or, where
/// that isn't known, half of them.
pub fn round_of(light: usize, lights: usize, first: usize) -> f32 {
    let first = if first > 0 && first < lights { first } else if lights > 24 { lights / 2 } else { lights };
    let (place, ring) = if light < first { (light, first) } else { (light - first, lights - first) };
    place as f32 / ring.max(1) as f32
}

/// The color at `place` along the bar when it runs round and round: past
/// the last color it comes back to the first.
pub fn round_bar(colors: &[(u16, [u8; 4])], place: f32) -> [u8; 4] {
    let mut looped = colors.to_vec();
    looped.sort_by_key(|(at, _)| *at);
    let (Some(first), Some(last)) = (looped.first().copied(), looped.last().copied()) else { return [0; 4] };
    let place = place.rem_euclid(1.0) * 1000.0;
    if place >= f32::from(first.0) && place <= f32::from(last.0) {
        return along(colors, place / 1000.0);
    }
    // In the gap that goes over the end of the bar.
    let gap = (1000.0 - f32::from(last.0) + f32::from(first.0)).max(1.0);
    let into = if place > f32::from(last.0) { place - f32::from(last.0) } else { place + 1000.0 - f32::from(last.0) } / gap;
    std::array::from_fn(|part| (f32::from(last.1[part]) + (f32::from(first.1[part]) - f32::from(last.1[part])) * into).round() as u8)
}

/// The same with an edge between the colors: each holds from its own place to the next one's.
fn edged_bar(colors: &[(u16, [u8; 4])], place: f32) -> [u8; 4] {
    let mut sorted = colors.to_vec();
    sorted.sort_by_key(|(at, _)| *at);
    let place = (place.clamp(0.0, 1.0) * 1000.0) as u16;
    sorted.iter().rev().find(|(at, _)| *at <= place).or(sorted.last()).map_or([0; 4], |(_, color)| *color)
}

/// The bar as an effect runs along it, for showing it: with its edges,
/// and coming back to the first color only where it goes round and round.
pub fn bar(colors: &[(u16, [u8; 4])], own: &Own, place: f32) -> [u8; 4] {
    let measured = own.follow != Follow::Nothing && own.does != Does::Brightness;
    if own.edges {
        edged_bar(colors, place)
    } else if own.back || own.beat == Beat::Trail || measured {
        along(colors, place)
    } else {
        round_bar(colors, place)
    }
}

/// How far along its way a light is, 0 to 1.
fn way(path: Path, spot: Spot) -> f32 {
    match path {
        Path::Together => 0.0,
        Path::Across => spot.across,
        Path::Down => spot.down,
        Path::Outward => ((spot.across - 0.5).hypot((spot.down - 0.5) * 0.78) / 0.62).clamp(0.0, 1.0),
        Path::Around => spot.round,
        Path::Scattered => spot.grain,
    }
}

/// A made effect's color for one light `seconds` in. `share` is where the
/// thing it goes by stands, 0 to 1; `None` where that can't be read, and
/// it then goes by the clock.
pub fn color(layer: &Layer, own: &Own, seconds: f32, spot: Spot, share: Option<f32>) -> [u8; 4] {
    let turn = seconds * 1000.0 / layer.millis.max(100) as f32;
    let straight = way(own.path, spot);
    let way = if layer.reverse && !matches!(own.path, Path::Together | Path::Scattered) { 1.0 - straight } else { straight };
    let at = turn - way * f32::from(own.times.clamp(1, 6));
    let into = at.rem_euclid(1.0);
    let share = share.filter(|_| own.follow != Follow::Nothing).map(|share| share.clamp(0.0, 1.0));
    let fixed = |place: f32| if own.edges { edged_bar(&layer.colors, place) } else { along(&layer.colors, place) };
    let color = match (share, own.does) {
        (Some(share), Does::Color) => fixed(share),
        // The bar lies along the way, as on a meter.
        (Some(_), Does::Fill) if own.path != Path::Together => fixed(way),
        _ if own.back => fixed(1.0 - (into * 2.0 - 1.0).abs()),
        // A trail is the bar from its front to its end.
        _ if own.beat == Beat::Trail || own.edges => fixed(into),
        _ => round_bar(&layer.colors, into),
    };
    let level = match own.beat {
        Beat::Steady => 1.0,
        Beat::Fade => 0.04 + 0.96 * (0.5 - 0.5 * (at * std::f32::consts::TAU).cos()),
        Beat::Heartbeat => {
            let beat = |from: f32| {
                let into = (into - from) / 0.22;
                if (0.0..1.0).contains(&into) { if into < 0.2 { into / 0.2 } else { 1.0 - (into - 0.2) / 0.8 } } else { 0.0 }
            };
            0.06 + 0.94 * beat(0.0).max(beat(0.26))
        }
        Beat::Trail => (1.0 - into).powf(2.2),
        Beat::Twinkle => {
            let turns = turn + spot.grain * 7.0;
            if scattered(spot.grain, turns.floor() as u32) < 0.5 { (turns.rem_euclid(1.0) * std::f32::consts::PI).sin() } else { 0.0 }
        }
    };
    let level = level
        * match (share, own.does) {
            (Some(share), Does::Brightness) => 0.05 + 0.95 * share,
            (Some(share), Does::Fill) if own.path == Path::Together => share,
            // A soft edge, so it glides from light to light.
            (Some(share), Does::Fill) => ((share * 1.05 - way) / 0.05 + 1.0).clamp(0.0, 1.0) * f32::from(u8::from(share > 0.0)),
            _ => 1.0,
        };
    let bright = f32::from(layer.brightness.min(100)) / 100.0;
    [(f32::from(color[0]) * bright) as u8, (f32::from(color[1]) * bright) as u8, (f32::from(color[2]) * bright) as u8, (f32::from(color[3]) * level.clamp(0.0, 1.0)).round() as u8]
}

/// What the effects go by, as last read: one set for the whole program,
/// so the lights and their picture in the window agree.
struct Senses {
    gpu: AtomicU32,
    cpu: AtomicU32,
    coolant: AtomicU32,
    sound: AtomicU32,
}

const UNKNOWN: u32 = u32::MAX;
static SENSES: Senses = Senses { gpu: AtomicU32::new(UNKNOWN), cpu: AtomicU32::new(UNKNOWN), coolant: AtomicU32::new(UNKNOWN), sound: AtomicU32::new(UNKNOWN) };

/// The temperatures as just read, in degrees Celsius.
pub fn set_heat(gpu: Option<f32>, cpu: Option<f32>, coolant: Option<f32>) {
    for (place, heat) in [(&SENSES.gpu, gpu), (&SENSES.cpu, cpu), (&SENSES.coolant, coolant)] {
        place.store(heat.map_or(UNKNOWN, f32::to_bits), Ordering::Relaxed);
    }
}

/// How loud the PC is, 0 to 1; `None` when nobody is listening.
pub fn set_sound(loud: Option<f32>) {
    SENSES.sound.store(loud.map_or(UNKNOWN, f32::to_bits), Ordering::Relaxed);
}

/// Where the thing an effect goes by stands between its low end and its high one.
pub fn share_now(own: &Own) -> Option<f32> {
    let read = |place: &AtomicU32| Some(place.load(Ordering::Relaxed)).filter(|bits| *bits != UNKNOWN).map(f32::from_bits);
    let heat = |celsius: Option<f32>| celsius.map(|celsius| between(celsius, own.from, own.to));
    match own.follow {
        Follow::Nothing => None,
        Follow::Gpu => heat(read(&SENSES.gpu)),
        Follow::Cpu => heat(read(&SENSES.cpu)),
        Follow::Coolant => heat(read(&SENSES.coolant)),
        Follow::Sound => read(&SENSES.sound),
    }
}

fn between(celsius: f32, from: u8, to: u8) -> f32 {
    let (low, high) = (f32::from(from.min(to)), f32::from(from.max(to)));
    ((celsius - low) / (high - low).max(1.0)).clamp(0.0, 1.0)
}

/// Turns the bare loudness of the PC into something lights look good
/// with: measured against the loudest of the last while, so quiet music
/// fills the lights too, quick to rise and slower to fall.
#[derive(Default)]
pub struct Ear {
    loudest: f32,
    shown: f32,
}

impl Ear {
    pub fn hear(&mut self, loud: f32, seconds: f32) -> f32 {
        self.loudest = (self.loudest * 0.5f32.powf(seconds / 6.0)).max(loud).max(0.01);
        let now = if loud < 0.0015 { 0.0 } else { (loud / self.loudest).clamp(0.0, 1.0).powf(1.4) };
        self.shown = if now > self.shown { self.shown + (now - self.shown) * (1.0 - (-seconds / 0.02).exp()) } else { (self.shown - seconds * 2.2).max(now) };
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    fn layer(colors: &[(u16, [u8; 4])]) -> Layer {
        Layer { on: true, colors: colors.to_vec(), millis: 1000, brightness: 100, ..Layer::default() }
    }

    fn at(across: f32, down: f32) -> Spot {
        (across, down).into()
    }

    #[test]
    fn the_bar_runs_round_without_a_jump() {
        let two = [(0, RED), (500, BLUE)];
        assert_eq!((round_bar(&two, 0.0), round_bar(&two, 0.5), round_bar(&two, 1.0)), (RED, BLUE, RED));
        assert_eq!(round_bar(&two, 0.75), [128, 0, 128, 255], "back to the first over the rest of the bar");
        // Colors that begin and end inside the bar.
        let inside = [(250, RED), (750, BLUE)];
        assert_eq!(round_bar(&inside, 0.0), [128, 0, 128, 255]);
        assert_eq!(round_bar(&[(300, RED)], 0.9), RED);
        assert_eq!(round_bar(&[], 0.9), [0; 4]);
    }

    #[test]
    fn each_path_goes_its_own_way() {
        let two = layer(&[(0, RED), (500, BLUE)]);
        let shown = |path, seconds, spot| color(&two, &Own { path, times: 1, ..Own::default() }, seconds, spot, None);
        assert_eq!(shown(Path::Together, 0.3, at(0.1, 0.2)), shown(Path::Together, 0.3, at(0.9, 0.8)));
        assert_eq!(shown(Path::Across, 0.5, at(0.5, 0.1)), shown(Path::Across, 0.0, at(0.0, 0.9)), "half way across, half a turn later");
        assert_eq!(shown(Path::Down, 0.5, at(0.1, 0.5)), shown(Path::Down, 0.0, at(0.9, 0.0)));
        assert_ne!(shown(Path::Outward, 0.0, at(0.5, 0.5)), shown(Path::Outward, 0.0, at(0.75, 0.5)));
        // Round a fan: the light a quarter of the way round shows it a quarter of a turn later.
        assert_eq!(shown(Path::Around, 0.25, Spot::on_fan(0.2, 0.2, 0.25)), shown(Path::Around, 0.0, Spot::on_fan(0.8, 0.8, 0.0)));
        // The other way round.
        let other = Layer { reverse: true, ..two.clone() };
        let own = Own { path: Path::Across, times: 1, ..Own::default() };
        assert_eq!(color(&other, &own, 0.25, at(0.75, 0.0), None), color(&two, &own, 0.25, at(0.25, 0.0), None));
    }

    #[test]
    fn edges_and_back_and_forth() {
        let two = layer(&[(0, RED), (500, BLUE)]);
        let own = Own { edges: true, ..Own::default() };
        assert_eq!((color(&two, &own, 0.4, at(0.0, 0.0), None), color(&two, &own, 0.6, at(0.0, 0.0), None)), (RED, BLUE));
        let own = Own { back: true, ..Own::default() };
        let ends = layer(&[(0, RED), (1000, BLUE)]);
        assert_eq!((color(&ends, &own, 0.0, at(0.0, 0.0), None), color(&ends, &own, 0.5, at(0.0, 0.0), None), color(&ends, &own, 1.0, at(0.0, 0.0), None)), (RED, BLUE, RED));
    }

    #[test]
    fn the_brightness_does_what_its_name_says() {
        let one = layer(&[(0, RED)]);
        let level = |beat, path, seconds, spot| color(&one, &Own { beat, path, times: 1, ..Own::default() }, seconds, spot, None)[3];
        assert!(level(Beat::Fade, Path::Together, 0.0, at(0.0, 0.0)) < 15 && level(Beat::Fade, Path::Together, 0.5, at(0.0, 0.0)) == 255);
        // A trail: full at its front, less behind it, and the front moves on.
        let round = |place| Spot::on_fan(0.5, 0.5, place);
        let (front, behind, ahead) = (level(Beat::Trail, Path::Around, 0.5, round(0.5)), level(Beat::Trail, Path::Around, 0.5, round(0.3)), level(Beat::Trail, Path::Around, 0.5, round(0.6)));
        assert!(front == 255 && behind > 100 && behind < 200 && ahead < 10, "{front} {behind} {ahead}");
        let lit = (0..200).filter(|light| level(Beat::Twinkle, Path::Together, 1.3, at(*light as f32 / 200.0, 0.4)) > 60).count();
        assert!((30..150).contains(&lit), "{lit} of 200 lit");
        assert_eq!(level(Beat::Heartbeat, Path::Together, 0.8, at(0.0, 0.0)), 15, "resting");
    }

    #[test]
    fn it_goes_by_a_temperature_or_the_sound() {
        let ends = layer(&[(0, BLUE), (1000, RED)]);
        let own = Own { follow: Follow::Gpu, from: 40, to: 80, ..Own::default() };
        assert_eq!((between(40.0, 40, 80), between(60.0, 40, 80), between(95.0, 40, 80), between(60.0, 80, 40)), (0.0, 0.5, 1.0, 0.5));
        assert_eq!((color(&ends, &own, 7.7, at(0.3, 0.3), Some(0.0)), color(&ends, &own, 7.7, at(0.3, 0.3), Some(1.0))), (BLUE, RED), "whatever the clock says");
        // A meter: lit up to where it stands, with the bar's colors along it.
        let meter = Own { follow: Follow::Sound, does: Does::Fill, path: Path::Across, times: 1, ..Own::default() };
        assert_eq!(color(&ends, &meter, 0.0, at(0.1, 0.5), Some(0.5))[3], 255);
        assert_eq!(color(&ends, &meter, 0.0, at(0.9, 0.5), Some(0.5))[3], 0);
        assert_eq!(color(&ends, &meter, 0.0, at(0.0, 0.5), Some(0.0))[3], 0, "silence is dark");
        assert_eq!(color(&ends, &meter, 0.0, at(1.0, 0.5), Some(1.0)), RED);
        let glow = Own { follow: Follow::Sound, does: Does::Brightness, ..Own::default() };
        assert!(color(&ends, &glow, 0.0, at(0.0, 0.5), Some(0.0))[3] < 20 && color(&ends, &glow, 0.0, at(0.0, 0.5), Some(1.0))[3] == 255);
        // Nothing to go by: it runs by the clock.
        assert_eq!(color(&ends, &own, 0.0, at(0.0, 0.0), None), BLUE);
    }

    #[test]
    fn a_fans_lights_are_placed_round_each_of_its_rings() {
        assert_eq!((round_of(0, 34, 0), round_of(17, 34, 0), round_of(12, 34, 12), round_of(23, 34, 12)), (0.0, 0.0, 0.0, 0.5));
        assert_eq!(round_of(4, 8, 0), 0.5, "one ring");
        let top = Spot::on_fan(0.5, 0.5, 0.0);
        assert!(top.down < 0.45 && (top.across - 0.5).abs() < 0.001);
        assert!(Spot::on_fan(0.5, 0.5, 0.25).across > 0.55);
        assert!((at(0.5, 0.1).round < 0.001) && (at(0.9, 0.5).round - 0.25).abs() < 0.001);
    }

    #[test]
    fn quiet_music_fills_the_lights_too_and_silence_empties_them() {
        let mut ear = Ear::default();
        let mut most = 0.0f32;
        for step in 0..100 {
            most = most.max(ear.hear(if step % 12 < 3 { 0.05 } else { 0.01 }, 0.04));
        }
        assert!(most > 0.75, "{most}");
        for _ in 0..30 {
            ear.hear(0.0, 0.04);
        }
        assert_eq!(ear.hear(0.0, 0.04), 0.0);
    }
}
