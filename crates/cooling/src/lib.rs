//! What each fan should be doing right now. Nothing here touches a
//! device: readings come in, a speed in percent comes out.
//!
//! The safety rules are applied last, whatever was asked: every fan has
//! a floor, the pump a higher one, hot coolant sends everything to full,
//! and a fan whose reading is missing runs at a safe steady speed.

pub mod effects;
pub mod keeper;
pub mod layers;
pub mod live;
pub mod own;
pub mod warn;

pub use effects::Effect;
pub use keeper::{FanNow, Keeper, Lights, Reads, Standing, Status, brightness_cap};

use breakerbox_link::Kind;
use std::time::Duration;

/// No fan is asked to run slower than this, in percent.
pub const FAN_FLOOR: u8 = 20;
/// The pump, and anything that might be one, never runs slower than this.
pub const PUMP_FLOOR: u8 = 50;
/// At this coolant temperature or above, everything runs flat out.
pub const COOLANT_CEILING: f32 = 50.0;
/// The speed for a fan whose reading can't be had: loud enough to be safe
/// and to be noticed.
pub const NO_READING: u8 = 70;
/// A drop smaller than this many points is let pass, so a fan doesn't
/// hunt up and down around one temperature.
pub const SMALL_DIP: u8 = 3;

/// A speed for each reading: points of (reading, percent) with straight
/// lines between them, and flat beyond the first and the last. Stepped,
/// each point's speed holds until the next point is reached.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    points: Vec<(f32, u8)>,
    stepped: bool,
}

impl Curve {
    /// The points may come in any order.
    pub fn new(mut points: Vec<(f32, u8)>) -> Curve {
        points.retain(|point| point.0.is_finite());
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Curve { points, stepped: false }
    }

    /// The same points as steps, or as lines again.
    pub fn stepped(mut self, stepped: bool) -> Curve {
        self.stepped = stepped;
        self
    }

    pub fn points(&self) -> &[(f32, u8)] {
        &self.points
    }

    /// The speed for a reading. A curve with no points asks for the safe
    /// steady speed.
    pub fn at(&self, reading: f32) -> u8 {
        let (Some(first), Some(last)) = (self.points.first(), self.points.last()) else { return NO_READING };
        if !reading.is_finite() {
            return NO_READING;
        }
        if reading <= first.0 {
            return first.1;
        }
        if reading >= last.0 {
            return last.1;
        }
        for pair in self.points.windows(2) {
            let (low, high) = (pair[0], pair[1]);
            if self.stepped && reading < high.0 {
                return low.1;
            }
            if !self.stepped && reading <= high.0 {
                let along = (reading - low.0) / (high.0 - low.0);
                return (low.1 as f32 + along * (high.1 as f32 - low.1 as f32)).round() as u8;
            }
        }
        last.1
    }
}

/// What a fan's speed goes by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follows {
    /// The graphics card's temperature.
    Gpu,
    /// The processor's temperature.
    Cpu,
    /// The cooler's liquid.
    Coolant,
    /// The fan's own temperature probe: the air passing it.
    OwnProbe,
    /// How busy the processor is, in percent, smoothed.
    Load,
    /// One speed, in percent, whatever the readings.
    Fixed(u8),
}

/// One thing a fan goes by, and the curve it is read off.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub follows: Follows,
    pub curve: Curve,
}

/// How one fan (or the pump) is set. It belongs to the fan with this
/// serial, wherever on the hub that fan is plugged in. With several
/// rules it takes the highest speed any of them asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct FanSetting {
    pub serial: String,
    pub rules: Vec<Rule>,
    pub tuning: Tuning,
}

/// Which answer wins when a fan goes by several things.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mix {
    #[default]
    Highest,
    Lowest,
    Average,
}

/// How a fan gets from where it is to where its rules want it. Nothing
/// set leaves it as it always was: straight there, small dips let pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Tuning {
    pub mix: Mix,
    /// A change smaller than this many points, up or down, is let pass.
    /// 0 keeps only the small-dip rule.
    pub ignore_under: u8,
    /// The most it speeds up in one round, in points. 0 is no limit.
    pub step_up: u8,
    /// The most it slows down in one round, in points. 0 is no limit.
    pub step_down: u8,
    /// Whether a fan may be asked for nothing at all, below the lowest
    /// speed fans are otherwise kept at. Never a pump.
    pub may_stop: bool,
}

/// The readings at this moment, for one fan. `None` is a reading that
/// can't be had right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub gpu: Option<f32>,
    pub cpu: Option<f32>,
    pub coolant: Option<f32>,
    /// This fan's own probe.
    pub own_probe: Option<f32>,
    pub load: Option<f32>,
}

/// The speed, in percent, a fan should be given now. `kind` is what the
/// hub says it is; `last` is what it was given the time before.
pub fn target(setting: &FanSetting, kind: Kind, now: &Now, last: Option<u8>) -> u8 {
    let answers: Vec<u8> = setting
        .rules
        .iter()
        .map(|rule| {
            let reading = match rule.follows {
                Follows::Fixed(percent) => return percent,
                Follows::Gpu => now.gpu,
                Follows::Cpu => now.cpu,
                Follows::Coolant => now.coolant,
                Follows::OwnProbe => now.own_probe,
                Follows::Load => now.load,
            };
            reading.map_or(NO_READING, |reading| rule.curve.at(reading))
        })
        .collect();
    let tuning = setting.tuning;
    let asked = match tuning.mix {
        _ if answers.is_empty() => NO_READING,
        Mix::Highest => answers.iter().copied().max().unwrap_or(NO_READING),
        Mix::Lowest => answers.iter().copied().min().unwrap_or(NO_READING),
        Mix::Average => (answers.iter().map(|answer| *answer as u32).sum::<u32>() as f32 / answers.len() as f32).round() as u8,
    };
    let steadied = match last {
        // A small dip from where it is isn't followed.
        Some(last) if asked < last && last - asked < SMALL_DIP => last,
        // Nor any change smaller than the fan was told to let pass.
        Some(last) if asked.abs_diff(last) < tuning.ignore_under => last,
        // And it gets there no faster than it was told to.
        Some(last) if tuning.step_up > 0 && asked > last.saturating_add(tuning.step_up) => last + tuning.step_up,
        Some(last) if tuning.step_down > 0 && asked < last.saturating_sub(tuning.step_down) => last - tuning.step_down,
        _ => asked,
    };
    // The safety rules, last: hot coolant, then the floors.
    let hot = now.coolant.is_some_and(|coolant| coolant >= COOLANT_CEILING);
    let floor = match kind {
        Kind::Fan if tuning.may_stop => 0,
        Kind::Fan => FAN_FLOOR,
        _ => PUMP_FLOOR,
    };
    if hot { 100 } else { steadied.clamp(floor, 100) }
}

/// A reading with its jitter taken out: each new value pulls it part of
/// the way, more the longer it has been since the last one. A burst of a
/// second hardly moves it; a change that stays gets through in a few
/// times `seconds`.
#[derive(Clone, Copy, Debug)]
pub struct Smoothed {
    seconds: f32,
    value: Option<f32>,
}

impl Smoothed {
    pub fn new(seconds: f32) -> Smoothed {
        Smoothed { seconds: seconds.max(0.001), value: None }
    }

    /// Takes a new reading, `after` this long since the last, and gives
    /// the smoothed value.
    pub fn push(&mut self, reading: f32, after: Duration) -> f32 {
        let smoothed = match self.value {
            None => reading,
            Some(value) => value + (reading - value) * (1.0 - (-after.as_secs_f32() / self.seconds).exp()),
        };
        self.value = Some(smoothed);
        smoothed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_rules(tuning: Tuning) -> FanSetting {
        let fixed = |percent| Rule { follows: Follows::Fixed(percent), curve: Curve::new(Vec::new()) };
        FanSetting { serial: "FAN".into(), rules: vec![fixed(30), fixed(61)], tuning }
    }

    #[test]
    fn several_rules_mix_by_the_highest_the_lowest_or_the_average() {
        let now = Now { gpu: None, cpu: None, coolant: Some(30.0), own_probe: None, load: None };
        let mixed = |mix| target(&two_rules(Tuning { mix, ..Tuning::default() }), Kind::Fan, &now, None);
        assert_eq!((mixed(Mix::Highest), mixed(Mix::Lowest), mixed(Mix::Average)), (61, 30, 46));
    }

    #[test]
    fn a_fan_can_be_told_to_let_small_changes_pass_and_to_change_slowly() {
        let now = Now { gpu: None, cpu: None, coolant: Some(30.0), own_probe: None, load: None };
        let wants_61 = |tuning, last| target(&two_rules(tuning), Kind::Fan, &now, Some(last));
        assert_eq!(wants_61(Tuning { ignore_under: 10, ..Tuning::default() }, 55), 55, "six points up is under ten");
        assert_eq!(wants_61(Tuning { ignore_under: 10, ..Tuning::default() }, 40), 61);
        assert_eq!(wants_61(Tuning { step_up: 5, ..Tuning::default() }, 40), 45, "five points a round on the way up");
        assert_eq!(wants_61(Tuning { step_down: 4, ..Tuning::default() }, 90), 86, "four points a round on the way down");
        assert_eq!(wants_61(Tuning { step_up: 5, step_down: 4, ..Tuning::default() }, 60), 61, "the last step is as small as is left");
    }

    #[test]
    fn hot_coolant_still_sends_everything_to_full_however_slowly_a_fan_was_told_to_change() {
        let now = Now { gpu: None, cpu: None, coolant: Some(55.0), own_probe: None, load: None };
        assert_eq!(target(&two_rules(Tuning { step_up: 1, ignore_under: 50, ..Tuning::default() }), Kind::Fan, &now, Some(30)), 100);
    }

    use breakerbox_link::Kind;
    use std::time::Duration;

    fn curve(points: &[(f32, u8)]) -> Curve {
        Curve::new(points.to_vec())
    }

    /// 30 % up to 30 degrees, rising to 100 % at 70.
    #[test]
    fn a_fan_may_be_asked_for_nothing_only_where_that_is_allowed_and_never_with_hot_coolant() {
        let nothing = |may_stop| FanSetting { serial: "A".into(), rules: vec![Rule { follows: Follows::Fixed(0), curve: Curve::new(Vec::new()) }], tuning: Tuning { may_stop, ..Tuning::default() } };
        let cool = Now { gpu: None, cpu: None, coolant: Some(30.0), own_probe: None, load: None };
        assert_eq!(target(&nothing(false), Kind::Fan, &cool, None), FAN_FLOOR);
        assert_eq!(target(&nothing(true), Kind::Fan, &cool, None), 0);
        assert_eq!(target(&nothing(true), Kind::Cooler, &cool, None), PUMP_FLOOR, "a pump is never stopped");
        assert_eq!(target(&nothing(true), Kind::Fan, &Now { coolant: Some(COOLANT_CEILING), ..cool }, None), 100);
    }

    #[test]
    fn a_stepped_curve_holds_each_points_speed_until_the_next_point() {
        let steps = curve(&[(40.0, 30), (60.0, 50), (80.0, 100)]).stepped(true);
        for (reading, percent) in [(20.0, 30), (40.0, 30), (59.9, 30), (60.0, 50), (79.0, 50), (80.0, 100), (95.0, 100)] {
            assert_eq!(steps.at(reading), percent, "at {reading}");
        }
        // The same points with lines between them, for comparison.
        assert_eq!(curve(&[(40.0, 30), (60.0, 50), (80.0, 100)]).at(50.0), 40);
    }

    fn usual() -> Curve {
        curve(&[(30.0, 30), (50.0, 60), (70.0, 100)])
    }

    fn follows(what: Follows) -> FanSetting {
        FanSetting { serial: "FAN".to_string(), rules: vec![Rule { follows: what, curve: usual() }], tuning: Tuning::default() }
    }

    fn cool() -> Now {
        Now { gpu: Some(40.0), cpu: Some(55.0), coolant: Some(33.0), own_probe: Some(25.0), load: Some(10.0) }
    }

    #[test]
    fn a_curve_runs_straight_between_its_points_and_flat_beyond() {
        let curve = usual();
        assert_eq!(curve.at(30.0), 30);
        assert_eq!(curve.at(40.0), 45, "half way between 30 and 60");
        assert_eq!(curve.at(50.0), 60);
        assert_eq!(curve.at(65.0), 90, "three quarters of the way from 60 to 100");
        assert_eq!(curve.at(10.0), 30, "flat below its first point");
        assert_eq!(curve.at(95.0), 100, "flat above its last");
    }

    #[test]
    fn a_curves_points_can_come_in_any_order() {
        let jumbled = curve(&[(70.0, 100), (30.0, 30), (50.0, 60)]);
        assert_eq!(jumbled.at(40.0), 45);
        assert_eq!(curve(&[(40.0, 55)]).at(90.0), 55, "one point is one speed");
    }

    #[test]
    fn a_fan_follows_what_it_is_set_to() {
        let now = Now { gpu: Some(50.0), cpu: Some(60.0), coolant: Some(30.0), own_probe: Some(40.0), load: Some(70.0) };
        assert_eq!(target(&follows(Follows::Gpu), Kind::Fan, &now, None), 60);
        assert_eq!(target(&follows(Follows::Coolant), Kind::Fan, &now, None), 30);
        assert_eq!(target(&follows(Follows::OwnProbe), Kind::Fan, &now, None), 45);
        assert_eq!(target(&follows(Follows::Load), Kind::Fan, &now, None), 100, "load is read off the same kind of curve");
    }

    #[test]
    fn a_fan_can_follow_the_processor() {
        let setting = FanSetting { serial: "A".into(), rules: vec![Rule { follows: Follows::Cpu, curve: Curve::new(vec![(50.0, 30), (90.0, 100)]) }], tuning: Tuning::default() };
        assert_eq!(target(&setting, Kind::Fan, &Now { cpu: Some(70.0), ..cool() }, None), 65);
        assert_eq!(target(&setting, Kind::Fan, &Now { cpu: None, ..cool() }, None), 70, "no reading: the safe speed");
    }

    #[test]
    fn a_fan_with_two_rules_takes_the_higher_answer() {
        let both = FanSetting {
            serial: "FAN".to_string(),
            rules: vec![Rule { follows: Follows::Coolant, curve: usual() }, Rule { follows: Follows::Load, curve: curve(&[(20.0, 25), (80.0, 85)]) }], tuning: Tuning::default()
        };
        // A busy processor before the liquid has warmed: load decides.
        let busy = Now { coolant: Some(31.0), load: Some(80.0), ..cool() };
        assert_eq!(target(&both, Kind::Fan, &busy, None), 85);
        // Idle again with warm liquid: the coolant decides.
        let warm = Now { coolant: Some(46.0), load: Some(5.0), ..cool() };
        assert_eq!(target(&both, Kind::Fan, &warm, None), 54);
    }

    #[test]
    fn a_fan_with_no_reading_runs_at_seventy() {
        let blind = Now { gpu: None, ..cool() };
        assert_eq!(target(&follows(Follows::Gpu), Kind::Fan, &blind, None), 70);
        // And never lower because another rule could still be read.
        let both = FanSetting {
            serial: "FAN".to_string(),
            rules: vec![Rule { follows: Follows::Gpu, curve: usual() }, Rule { follows: Follows::Coolant, curve: usual() }], tuning: Tuning::default()
        };
        assert_eq!(target(&both, Kind::Fan, &blind, None), 70);
    }

    #[test]
    fn a_fan_with_no_rules_at_all_runs_at_seventy() {
        let unset = FanSetting { serial: "NEW".to_string(), rules: Vec::new(), tuning: Tuning::default() };
        assert_eq!(target(&unset, Kind::Fan, &cool(), None), 70);
    }

    #[test]
    fn no_fan_goes_below_twenty() {
        let low = FanSetting { serial: "FAN".to_string(), rules: vec![Rule { follows: Follows::Gpu, curve: curve(&[(30.0, 0), (80.0, 100)]) }], tuning: Tuning::default() };
        assert_eq!(target(&low, Kind::Fan, &Now { gpu: Some(20.0), ..cool() }, None), 20);
        assert_eq!(target(&follows(Follows::Fixed(5)), Kind::Fan, &cool(), None), 20);
    }

    #[test]
    fn the_pump_never_goes_below_fifty_whatever_is_asked() {
        assert_eq!(target(&follows(Follows::Fixed(10)), Kind::Cooler, &cool(), None), 50);
        assert_eq!(target(&follows(Follows::Coolant), Kind::Cooler, &Now { coolant: Some(20.0), ..cool() }, None), 50);
        assert_eq!(target(&follows(Follows::Fixed(80)), Kind::Cooler, &cool(), None), 80);
    }

    #[test]
    fn something_unknown_is_kept_at_the_pumps_floor() {
        // It might be a pump: half speed only makes a fan louder.
        assert_eq!(target(&follows(Follows::Fixed(25)), Kind::Other(0x55), &cool(), None), 50);
    }

    #[test]
    fn hot_coolant_sends_everything_to_full() {
        let hot = Now { coolant: Some(50.0), ..cool() };
        assert_eq!(target(&follows(Follows::Fixed(30)), Kind::Fan, &hot, None), 100);
        assert_eq!(target(&follows(Follows::Gpu), Kind::Cooler, &hot, None), 100);
        let nearly = Now { coolant: Some(49.9), ..cool() };
        assert_eq!(target(&follows(Follows::Fixed(30)), Kind::Fan, &nearly, None), 30);
    }

    #[test]
    fn a_fixed_speed_is_what_it_says_and_never_over_all_of_it() {
        assert_eq!(target(&follows(Follows::Fixed(45)), Kind::Fan, &cool(), None), 45);
        assert_eq!(target(&follows(Follows::Fixed(250)), Kind::Fan, &cool(), None), 100);
    }

    #[test]
    fn a_small_dip_doesnt_change_the_speed() {
        let fan = follows(Follows::Gpu);
        // 50 degrees asks for 60 %. It was at 62 %: a dip of two points
        // is let pass, so the fan doesn't hunt up and down.
        let now = Now { gpu: Some(50.0), ..cool() };
        assert_eq!(target(&fan, Kind::Fan, &now, Some(62)), 62);
        // A real drop is followed, and any rise at once.
        assert_eq!(target(&fan, Kind::Fan, &now, Some(70)), 60);
        assert_eq!(target(&fan, Kind::Fan, &now, Some(59)), 60);
    }

    #[test]
    fn a_burst_of_load_is_smoothed_and_a_steady_one_gets_through() {
        let second = Duration::from_secs(1);
        let mut load = Smoothed::new(8.0);
        assert_eq!(load.push(10.0, second), 10.0, "the first reading is taken as it is");
        // One second flat out, then idle again: hardly a ripple.
        let after_burst = load.push(100.0, second);
        assert!(after_burst < 25.0, "a second's burst moved it to {after_burst}");
        // Flat out and staying there: most of the way within fifteen
        // seconds, nearly all of it within a minute.
        let mut steady = 0.0;
        for elapsed in 1..=60 {
            steady = load.push(100.0, second);
            if elapsed == 15 {
                assert!(steady > 80.0, "after fifteen seconds only {steady}");
            }
        }
        assert!(steady > 99.0, "after a minute only {steady}");
    }
}
