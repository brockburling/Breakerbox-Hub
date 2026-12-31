//! Lights that move: the color of one light at one moment.

use crate::own::Spot;

/// What the lights do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Effect {
    /// One color, still.
    #[default]
    Steady,
    /// The color fades down and back up.
    Breathing,
    /// Every light together runs through the colors.
    Cycle,
    /// The colors run across the case, by where each fan sits.
    Rainbow,
    /// A bright band of the chosen color travels across the case over a
    /// dim glow of it.
    Wave,
    /// Two quick beats of the chosen color and a rest, like a heartbeat.
    Pulse,
    /// Soft, pale colors drifting slowly across the case.
    Watercolor,
    /// The colors on the screen, each light by where it sits.
    Screen,
    /// A dim glow of the chosen color that lights up where a key is pressed.
    Keys,
}

/// How long one full turn of an effect takes at each speed, 1 (slow) to
/// 5 (fast), in seconds.
fn period(speed: u8) -> f32 {
    [12.0, 8.0, 5.0, 3.0, 1.8][(speed.clamp(1, 5) - 1) as usize]
}

/// A fully bright color from around the color wheel: 0 and 1 are red.
pub fn wheel(turn: f32) -> [u8; 3] {
    let at = turn.rem_euclid(1.0) * 6.0;
    let rise = (at.fract() * 255.0).round() as u8;
    match at as u8 {
        0 => [255, rise, 0],
        1 => [255 - rise, 255, 0],
        2 => [0, 255, rise],
        3 => [0, 255 - rise, 255],
        4 => [rise, 0, 255],
        _ => [255, 0, 255 - rise],
    }
}

/// The color of a light `seconds` in. `base` is the color chosen for it,
/// `across` how far across the case it sits (0 at one side, 1 at the
/// other), `speed` 1 to 5.
pub fn color_at(effect: Effect, base: [u8; 3], seconds: f32, across: f32, speed: u8) -> [u8; 3] {
    let turn = seconds / period(speed);
    match effect {
        Effect::Steady => base,
        Effect::Breathing => {
            // Never fully dark: a light that goes out reads as broken.
            let level = 0.12 + 0.88 * (0.5 - 0.5 * (turn * std::f32::consts::TAU).cos());
            base.map(|part| (part as f32 * level).round() as u8)
        }
        Effect::Cycle => wheel(turn),
        Effect::Rainbow => wheel(turn - across),
        Effect::Wave => {
            // How far this light is from the band's middle, the short way round.
            let away = ((turn - across).rem_euclid(1.0) - 0.5).abs() * 2.0;
            let level = 0.15 + 0.85 * (1.0 - away).clamp(0.0, 1.0).powi(3);
            base.map(|part| (part as f32 * level).round() as u8)
        }
        Effect::Pulse => {
            // Two beats in the first half of each turn, each a quick rise and a slower fall.
            let beat = |from: f32| {
                let into = (turn.rem_euclid(1.0) - from) / 0.22;
                if (0.0..1.0).contains(&into) { if into < 0.2 { into / 0.2 } else { 1.0 - (into - 0.2) / 0.8 } } else { 0.0 }
            };
            let level = 0.12 + 0.88 * beat(0.0).max(beat(0.26));
            base.map(|part| (part as f32 * level).round() as u8)
        }
        Effect::Watercolor => {
            // A third as fast, spread over part of the wheel, and washed out with white.
            wheel(turn / 3.0 - across * 0.35).map(|part| (f32::from(part) * 0.55 + 255.0 * 0.45).round() as u8)
        }
        // By where the light sits across only: `color_on` knows how far down it is too.
        Effect::Screen | Effect::Keys => color_on(effect, base, seconds, Spot::from((across, 0.5)), speed),
    }
}

/// The same for a light whose whole place is known: across, down, and
/// whether it is on a keyboard.
pub fn color_on(effect: Effect, base: [u8; 3], seconds: f32, spot: Spot, speed: u8) -> [u8; 3] {
    match effect {
        // Until the screen has been looked at, the chosen color.
        Effect::Screen => crate::live::screen_at(spot.across, spot.down).unwrap_or(base),
        Effect::Keys => {
            // A faster speed fades sooner.
            let fade = [1.6, 1.1, 0.75, 0.5, 0.3][(speed.clamp(1, 5) - 1) as usize];
            let level = 0.1 + 0.9 * crate::live::glow(spot.keys, fade);
            base.map(|part| (part as f32 * level).round() as u8)
        }
        _ => color_at(effect, base, seconds, spot.across, speed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newer_effects_do_what_they_say() {
        let base = [200u8, 100, 0];
        // Wave: brightest where the band is, never dark, and the band moves across.
        let (on, off) = (color_at(Effect::Wave, base, 4.0, 0.0, 2), color_at(Effect::Wave, base, 0.0, 0.0, 2));
        assert_eq!(on, base);
        assert!(off[0] >= 25 && off[0] < 60, "{off:?}");
        assert_eq!(color_at(Effect::Wave, base, 6.0, 0.25, 2), base, "a quarter of the way across, a quarter of a turn later");
        // Pulse: full at a beat's top, resting low for the second half.
        assert_eq!(color_at(Effect::Pulse, base, 8.0 * 0.044, 0.0, 2), base);
        let rest = color_at(Effect::Pulse, base, 6.0, 0.0, 2);
        assert!(rest[0] > 0 && rest[0] < 30, "{rest:?}");
        // Watercolor: always pale, and different across the case.
        for step in 0..40 {
            assert!(color_at(Effect::Watercolor, base, step as f32, 0.3, 3).iter().all(|part| *part >= 114));
        }
        assert_ne!(color_at(Effect::Watercolor, base, 3.0, 0.0, 3), color_at(Effect::Watercolor, base, 3.0, 1.0, 3));
    }

    #[test]
    fn steady_is_the_color_itself_whenever_and_wherever() {
        assert_eq!(color_at(Effect::Steady, [10, 20, 30], 123.4, 0.7, 5), [10, 20, 30]);
    }

    #[test]
    fn breathing_goes_dim_and_comes_back_without_ever_going_out() {
        let base = [200, 100, 0];
        let low = color_at(Effect::Breathing, base, 0.0, 0.0, 2);
        let high = color_at(Effect::Breathing, base, 4.0, 0.0, 2);
        assert_eq!(high, base, "full color half way through its eight seconds");
        assert!(low[0] > 0 && low[0] < 40, "{low:?}");
        assert_eq!(color_at(Effect::Breathing, base, 8.0, 0.0, 2), low);
    }

    #[test]
    fn the_wheel_goes_red_green_blue_and_back_to_red() {
        assert_eq!((wheel(0.0), wheel(1.0 / 3.0), wheel(2.0 / 3.0), wheel(1.0)), ([255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 0, 0]));
        assert_eq!(wheel(-1.0 / 3.0), wheel(2.0 / 3.0));
    }

    #[test]
    fn cycle_is_the_same_everywhere_and_rainbow_differs_across_the_case() {
        assert_eq!(color_at(Effect::Cycle, [0; 3], 2.0, 0.0, 3), color_at(Effect::Cycle, [0; 3], 2.0, 0.9, 3));
        assert_ne!(color_at(Effect::Rainbow, [0; 3], 2.0, 0.0, 3), color_at(Effect::Rainbow, [0; 3], 2.0, 0.5, 3));
        // A fan further across shows what the nearer one showed earlier.
        assert_eq!(color_at(Effect::Rainbow, [0; 3], 5.0, 0.5, 3), color_at(Effect::Rainbow, [0; 3], 2.5, 0.0, 3));
    }

    #[test]
    fn a_faster_speed_gets_round_sooner() {
        assert_eq!(color_at(Effect::Cycle, [0; 3], 1.8, 0.0, 5), wheel(1.0));
        assert_eq!(color_at(Effect::Cycle, [0; 3], 12.0, 0.0, 1), wheel(1.0));
        assert_eq!(color_at(Effect::Cycle, [0; 3], 1.0, 0.0, 0), color_at(Effect::Cycle, [0; 3], 1.0, 0.0, 1), "a speed out of range is the nearest one");
    }
}
