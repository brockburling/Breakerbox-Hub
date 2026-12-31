//! Lighting in layers: a stack of effects, each with its own colors, its
//! own pace and the lights it covers, the top one over the ones under
//! it. A color can be see-through in part, so what is under it shows.

use crate::effects::wheel;
use crate::own::{self, Own, Spot};

/// How a layer's colors move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Motion {
    /// The first color, still.
    #[default]
    Steady,
    /// Every light together runs through the colors, start to end.
    Gradient,
    /// The colors travel across the setup.
    Wave,
    /// Back and forth between the first color and the last.
    Shift,
    /// The whole color wheel travelling across; the colors aren't used.
    Rainbow,
    /// The first color fading down and up.
    Breathing,
    /// Lights coming on here and there in the first color and fading.
    Rain,
    /// The colors on the screen, each light by where it sits; the colors aren't used.
    Screen,
    /// The first color where a key is pressed, fading within a turn.
    Keys,
}

/// One layer. Whole numbers throughout, so two can be told apart exactly.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Layer {
    pub on: bool,
    /// The lights it covers, by what each goes by (a fan's serial, or
    /// the name the card, the memory and the rest have). Empty: all.
    pub covers: Vec<String>,
    pub motion: Motion,
    /// The colors along it: a place from 0 to 1000, and red, green,
    /// blue and how solid (255 hides what is under it, 0 shows it all).
    pub colors: Vec<(u16, [u8; 4])>,
    /// How long one turn takes, in thousandths of a second.
    pub millis: u32,
    /// Percent.
    pub brightness: u8,
    /// Travels the other way.
    pub reverse: bool,
    /// For a wave: how much of the way across its colors take up, in
    /// percent (100, or 0: all of it). The rest shows what is under it.
    pub width: u8,
    /// Travels from the top to the bottom instead of across, on lights
    /// that have a place up and down.
    pub down: bool,
    /// An effect the user made: what it does stands in for `motion`.
    pub own: Option<Own>,
    /// Lights it leaves alone although it covers them: those with a
    /// color of their own.
    pub but: Vec<String>,
}

/// The color at one place (0 to 1) along a layer's colors.
pub(crate) fn along(colors: &[(u16, [u8; 4])], place: f32) -> [u8; 4] {
    let mut colors: Vec<(f32, [u8; 4])> = colors.iter().map(|(at, color)| (f32::from((*at).min(1000)) / 1000.0, *color)).collect();
    colors.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (Some(first), Some(last)) = (colors.first().copied(), colors.last().copied()) else { return [0, 0, 0, 0] };
    let place = place.clamp(0.0, 1.0);
    if place <= first.0 {
        return first.1;
    }
    if place >= last.0 {
        return last.1;
    }
    let Some(pair) = colors.windows(2).find(|pair| place <= pair[1].0) else { return last.1 };
    let share = (place - pair[0].0) / (pair[1].0 - pair[0].0).max(0.0001);
    std::array::from_fn(|part| (f32::from(pair[0].1[part]) + (f32::from(pair[1].1[part]) - f32::from(pair[0].1[part])) * share).round() as u8)
}

/// A number from 0 to 1 that is the same every time for the same light
/// and moment, and unlike its neighbors': for effects that scatter.
pub(crate) fn scattered(across: f32, moment: u32) -> f32 {
    let mut mixed = (across * 9973.0) as u32 ^ moment.wrapping_mul(0x9E37_79B9);
    mixed ^= mixed >> 15;
    mixed = mixed.wrapping_mul(0x2C1B_3C6D);
    mixed ^= mixed >> 12;
    (mixed % 1000) as f32 / 1000.0
}

/// One layer's color for a light `seconds` in; `across` is where the
/// light sits, 0 at one side of the setup and 1 at the other.
pub fn color(layer: &Layer, seconds: f32, across: f32) -> [u8; 4] {
    let turn = seconds * 1000.0 / layer.millis.max(100) as f32;
    let across = if layer.reverse { 1.0 - across } else { across };
    let first = layer.colors.first().map_or([255, 255, 255, 255], |(_, color)| *color);
    let faded = |color: [u8; 4], share: f32| [color[0], color[1], color[2], (f32::from(color[3]) * share.clamp(0.0, 1.0)).round() as u8];
    let lit = match layer.motion {
        Motion::Steady => first,
        Motion::Gradient => along(&layer.colors, turn.rem_euclid(1.0)),
        Motion::Wave => {
            let (place, wide) = ((turn - across).rem_euclid(1.0), f32::from(layer.width.clamp(5, 100)) / 100.0);
            match layer.width {
                0 | 100.. => along(&layer.colors, place),
                // A band of the colors travelling, and nothing of this layer outside it.
                _ if place < wide => along(&layer.colors, place / wide),
                _ => [0, 0, 0, 0],
            }
        }
        Motion::Shift => along(&layer.colors, 1.0 - (turn.rem_euclid(1.0) * 2.0 - 1.0).abs()),
        Motion::Rainbow => {
            let [red, green, blue] = wheel(turn - across);
            [red, green, blue, 255]
        }
        Motion::Breathing => faded(first, 0.12 + 0.88 * (0.5 - 0.5 * (turn * std::f32::consts::TAU).cos())),
        Motion::Rain => {
            // Each light has turns of its own: in about one in three it
            // comes on at once and fades through the turn.
            let own = turn + scattered(across, 0);
            let falls = scattered(across, own.floor() as u32) < 0.34;
            faded(first, if falls { 1.0 - own.rem_euclid(1.0) } else { 0.0 })
        }
        // Without a whole place: as a light in the middle that isn't on a keyboard (see `color_on`).
        Motion::Screen => crate::live::screen_at(across, 0.5).map_or([0, 0, 0, 0], |[red, green, blue]| [red, green, blue, 255]),
        Motion::Keys => faded(first, crate::live::glow(None, layer.millis as f32 / 1000.0)),
    };
    let bright = f32::from(layer.brightness.min(100)) / 100.0;
    [(f32::from(lit[0]) * bright) as u8, (f32::from(lit[1]) * bright) as u8, (f32::from(lit[2]) * bright) as u8, lit[3]]
}

/// One layer's color for a light whose whole place is known.
pub fn color_on(layer: &Layer, seconds: f32, at: Spot) -> [u8; 4] {
    let bright = f32::from(layer.brightness.min(100)) / 100.0;
    let dimmed = |[red, green, blue, solid]: [u8; 4]| [(f32::from(red) * bright) as u8, (f32::from(green) * bright) as u8, (f32::from(blue) * bright) as u8, solid];
    match layer.motion {
        // Nothing of this layer until the screen has been looked at.
        Motion::Screen => crate::live::screen_at(at.across, at.down).map_or([0, 0, 0, 0], |[red, green, blue]| dimmed([red, green, blue, 255])),
        Motion::Keys => {
            let [red, green, blue, solid] = layer.colors.first().map_or([255, 255, 255, 255], |(_, color)| *color);
            let lit = crate::live::glow(at.keys, layer.millis as f32 / 1000.0);
            dimmed([red, green, blue, (f32::from(solid) * lit).round() as u8])
        }
        _ => color(layer, seconds, if layer.down { at.down } else { at.across }),
    }
}

/// What a stack of layers comes to for one light: the first layer is the
/// top one. `None` when no layer that is on covers the light, so
/// whatever the light had before layers stands.
pub fn stack(layers: &[Layer], light: &str, seconds: f32, at: impl Into<Spot>) -> Option<[u8; 3]> {
    stack_any(layers, &[light], seconds, at)
}

/// What everything on the hub goes by together, where a layer covers
/// the hub's lights as one.
pub const HUB: &str = "hub";
/// Every fan's first ring of lights, and every fan's other ring: what a
/// layer covers to light one ring of the fans and not the other.
pub const RING_FIRST: &str = "ring-first";
pub const RING_OTHER: &str = "ring-other";

/// The same for a light that goes by more than one name: its own, and
/// that of the whole it is part of (a key and its keyboard, a fan and
/// the hub). A layer that covers any of the names covers the light.
/// `at` is where the light sits across and down, each from 0 to 1 (a
/// light with no place up and down is halfway).
pub fn stack_any(layers: &[Layer], names: &[&str], seconds: f32, at: impl Into<Spot>) -> Option<[u8; 3]> {
    let at = at.into();
    let mut seen: Option<[f32; 3]> = None;
    for layer in layers.iter().rev().filter(|layer| layer.on && (layer.covers.is_empty() || layer.covers.iter().any(|covered| names.contains(&covered.as_str()))) && !layer.but.iter().any(|not| names.contains(&not.as_str()))) {
        let over = match &layer.own {
            Some(own) => own::color(layer, own, seconds, at, own::share_now(own)),
            None => color_on(layer, seconds, at),
        };
        let share = f32::from(over[3]) / 255.0;
        let under = seen.unwrap_or([0.0; 3]);
        seen = Some(std::array::from_fn(|part| f32::from(over[part]) * share + under[part] * (1.0 - share)));
    }
    seen.map(|color| color.map(|part| part.round().clamp(0.0, 255.0) as u8))
}

/// Whether anything in the stack moves, so it has to be sent again and again.
pub fn moving(layers: &[Layer]) -> bool {
    layers.iter().any(|layer| layer.on && (layer.motion != Motion::Steady || layer.own.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(motion: Motion, colors: &[(u16, [u8; 4])]) -> Layer {
        Layer { on: true, covers: Vec::new(), motion, colors: colors.to_vec(), millis: 4000, brightness: 100, reverse: false, width: 100, down: false, own: None, but: Vec::new() }
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    #[test]
    fn colors_are_read_along_a_layer_in_any_order() {
        let colors = [(1000, BLUE), (0, RED)];
        assert_eq!((along(&colors, 0.0), along(&colors, 1.0), along(&colors, 0.5)), (RED, BLUE, [128, 0, 128, 255]));
        assert_eq!(along(&[], 0.5), [0, 0, 0, 0]);
        assert_eq!(along(&[(300, RED)], 0.9), RED);
    }

    #[test]
    fn each_motion_does_what_it_says() {
        let two = [(0, RED), (1000, BLUE)];
        assert_eq!(color(&layer(Motion::Steady, &two), 3.0, 0.7), RED);
        // Gradient: everything together, half way through at half its time.
        assert_eq!(color(&layer(Motion::Gradient, &two), 2.0, 0.1), color(&layer(Motion::Gradient, &two), 2.0, 0.9));
        assert_eq!(color(&layer(Motion::Gradient, &two), 2.0, 0.0), [128, 0, 128, 255]);
        // Wave: a light further across shows what a nearer one showed earlier; the other way when reversed.
        assert_eq!(color(&layer(Motion::Wave, &two), 2.0, 0.25), color(&layer(Motion::Wave, &two), 1.0, 0.0));
        // A narrow wave: its colors over a quarter of the way, see-through over the rest.
        let narrow = Layer { width: 25, ..layer(Motion::Wave, &two) };
        assert_eq!(color(&narrow, 0.0, 0.875), along(&two, 0.5), "an eighth in is halfway through a quarter");
        assert_eq!(color(&narrow, 0.0, 0.5)[3], 0, "outside the band it hides nothing");
        assert_eq!(color(&Layer { width: 0, ..layer(Motion::Wave, &two) }, 0.0, 0.5), color(&layer(Motion::Wave, &two), 0.0, 0.5));
        let back = Layer { reverse: true, ..layer(Motion::Wave, &two) };
        assert_eq!(color(&back, 2.0, 0.75), color(&layer(Motion::Wave, &two), 2.0, 0.25));
        // Shift: there and back.
        assert_eq!((color(&layer(Motion::Shift, &two), 0.0, 0.0), color(&layer(Motion::Shift, &two), 2.0, 0.0), color(&layer(Motion::Shift, &two), 4.0, 0.0)), (RED, BLUE, RED));
        // Breathing never goes out; rain is dark for most lights and never brighter than its color.
        assert!(color(&layer(Motion::Breathing, &two), 0.0, 0.0)[3] >= 30);
        let rain = layer(Motion::Rain, &two);
        let lit = (0..200).filter(|light| color(&rain, 1.3, *light as f32 / 200.0)[3] > 0).count();
        assert!((20..120).contains(&lit), "{lit} of 200 lit");
        // Brightness dims the color, not how solid it is.
        assert_eq!(color(&Layer { brightness: 50, ..layer(Motion::Steady, &two) }, 0.0, 0.0), [127, 0, 0, 255]);
    }

    #[test]
    fn the_top_layer_is_over_the_rest_and_shows_them_where_it_is_see_through() {
        let under = Layer { covers: vec!["A".into(), "B".into()], ..layer(Motion::Steady, &[(0, BLUE)]) };
        let half = Layer { covers: vec!["A".into()], ..layer(Motion::Steady, &[(0, [255, 0, 0, 128])]) };
        let off = Layer { on: false, ..layer(Motion::Steady, &[(0, RED)]) };
        let layers = [off, half, under];
        assert_eq!(stack(&layers, "B", 0.0, (0.0, 0.5)), Some([0, 0, 255]));
        assert_eq!(stack(&layers, "A", 0.0, (0.0, 0.5)), Some([128, 0, 127]));
        assert_eq!(stack(&layers, "C", 0.0, (0.0, 0.5)), None, "nothing covers it");
        // A light with a color of its own is left alone by a layer that says so.
        let but = [Layer { covers: Vec::new(), but: vec!["A".into()], ..layers[2].clone() }];
        assert_eq!((stack(&but, "A", 0.0, (0.0, 0.5)), stack(&but, "B", 0.0, (0.0, 0.5))), (None, Some([0, 0, 255])));
        // A light that is part of a whole is covered by a layer on either.
        assert_eq!(stack_any(&layers, &["C", "B"], 0.0, (0.0, 0.0)), Some([0, 0, 255]));
        assert_eq!(stack_any(&layers, &["C", "D"], 0.0, (0.0, 0.0)), None);
        // A layer that travels up and down goes by how far down a light is, not how far across.
        let two = [(0, RED), (1000, BLUE)];
        let falls = [Layer { down: true, ..layer(Motion::Wave, &two) }];
        assert_eq!(stack_any(&falls, &["A"], 0.0, (0.1, 0.75)), stack_any(&falls, &["A"], 0.0, (0.9, 0.75)));
        assert_ne!(stack_any(&falls, &["A"], 0.0, (0.5, 0.25)), stack_any(&falls, &["A"], 0.0, (0.5, 0.75)));
        assert!(!moving(&layers) && moving(&[layer(Motion::Wave, &[(0, RED)])]));
    }
}
