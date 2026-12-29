//! Looking after a mouse's settings from the PC: what the user chose is
//! kept, and given to the mouse each time it turns up (plugged in,
//! switched on, or awake again), since a mouse forgets what it was told
//! this way when it loses power.

/// What the user chose here. `None` is "as the mouse has it".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    pub dpi: Option<u16>,
    /// Milliseconds between reports.
    pub rate: Option<u8>,
    /// Whether the PC does the buttons' jobs (on-board memory off).
    pub live: Option<bool>,
}

/// What a mouse says it is set to right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub dpi: Option<u16>,
    pub rate: Option<u8>,
}

/// A mouse, as far as its settings go.
pub trait Hand {
    /// What it is set to, or `None` when it doesn't answer (asleep, off).
    fn read(&mut self) -> Option<Read>;
    fn set_dpi(&mut self, dpi: u16) -> bool;
    fn set_rate(&mut self, milliseconds: u8) -> bool;
}

/// How many looks in a row a mouse must miss before it counts as gone.
/// A wireless mouse drops an answer now and then while in use.
pub const MISSES_BEFORE_GONE: u32 = 4;

/// Remembers whether the mouse was answering at the last looks.
#[derive(Default)]
pub struct Minder {
    awake: bool,
    misses: u32,
    last: Option<Read>,
}

impl Minder {
    /// One look at the mouse. The first time it answers after not
    /// answering, it is given what is kept. While it stays awake it is
    /// left alone, so a speed chosen with the mouse's own button stands.
    pub fn round(&mut self, hand: &mut impl Hand, kept: &Kept) -> Option<Read> {
        let Some(mut read) = hand.read() else {
            self.misses += 1;
            if self.misses >= MISSES_BEFORE_GONE {
                self.gone();
            }
            // Until then it stands as it last said.
            return self.last;
        };
        self.misses = 0;
        if !self.awake {
            self.awake = true;
            if let Some(dpi) = kept.dpi.filter(|dpi| read.dpi.is_some_and(|now| now != *dpi))
                && hand.set_dpi(dpi)
            {
                read.dpi = Some(dpi);
            }
            if let Some(rate) = kept.rate.filter(|rate| read.rate.is_some_and(|now| now != *rate))
                && hand.set_rate(rate)
            {
                read.rate = Some(rate);
            }
        }
        self.last = Some(read);
        Some(read)
    }

    /// The mouse isn't there to be asked (unplugged, or another program
    /// has it): the next time it answers counts as turning up.
    pub fn gone(&mut self) {
        (self.awake, self.misses, self.last) = (false, 0, None);
    }
}

/// A speed the sensor can really be set to: within (lowest, highest),
/// on a whole step from the lowest.
pub fn snap(dpi: u16, (lowest, highest, step): (u16, u16, u16)) -> u16 {
    let dpi = dpi.clamp(lowest, highest.max(lowest));
    if step == 0 {
        return dpi;
    }
    let steps = (u32::from(dpi - lowest) + u32::from(step) / 2) / u32::from(step);
    (u32::from(lowest) + steps * u32::from(step)).min(u32::from(highest)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up mouse that notes what it was told.
    #[derive(Default)]
    struct Made {
        now: Option<Read>,
        told: Vec<String>,
    }

    impl Hand for Made {
        fn read(&mut self) -> Option<Read> {
            self.now
        }
        fn set_dpi(&mut self, dpi: u16) -> bool {
            self.told.push(format!("dpi {dpi}"));
            self.now.as_mut().unwrap().dpi = Some(dpi);
            true
        }
        fn set_rate(&mut self, milliseconds: u8) -> bool {
            self.told.push(format!("rate {milliseconds}"));
            self.now.as_mut().unwrap().rate = Some(milliseconds);
            true
        }
    }

    const ITS_OWN: Read = Read { dpi: Some(1000), rate: Some(1) };

    #[test]
    fn what_is_kept_is_given_each_time_the_mouse_turns_up_and_not_while_it_stays_awake() {
        let kept = Kept { dpi: Some(1600), rate: Some(2), live: None };
        let (mut mouse, mut minder) = (Made { now: Some(ITS_OWN), ..Default::default() }, Minder::default());
        assert_eq!(minder.round(&mut mouse, &kept), Some(Read { dpi: Some(1600), rate: Some(2) }));
        assert_eq!(mouse.told, ["dpi 1600", "rate 2"]);
        // The speed button on the mouse is pressed: left as it is.
        mouse.now = Some(Read { dpi: Some(3200), rate: Some(2) });
        assert_eq!(minder.round(&mut mouse, &kept), Some(Read { dpi: Some(3200), rate: Some(2) }));
        assert_eq!(mouse.told.len(), 2);
        // It sleeps, and wakes as it was before it was ever told.
        mouse.now = None;
        for _ in 1..MISSES_BEFORE_GONE {
            minder.round(&mut mouse, &kept);
        }
        assert_eq!(minder.round(&mut mouse, &kept), None);
        mouse.now = Some(ITS_OWN);
        minder.round(&mut mouse, &kept);
        assert_eq!(mouse.told, ["dpi 1600", "rate 2", "dpi 1600", "rate 2"]);
    }

    #[test]
    fn a_missed_answer_or_two_isnt_the_mouse_going_away() {
        let kept = Kept { dpi: Some(1600), rate: None, live: None };
        let (mut mouse, mut minder) = (Made { now: Some(ITS_OWN), ..Default::default() }, Minder::default());
        minder.round(&mut mouse, &kept);
        // The speed button is pressed, then two answers go missing.
        let pressed = Read { dpi: Some(3200), rate: Some(1) };
        mouse.now = Some(pressed);
        minder.round(&mut mouse, &kept);
        mouse.now = None;
        for _ in 1..MISSES_BEFORE_GONE {
            assert_eq!(minder.round(&mut mouse, &kept), Some(pressed), "gone after a single missed answer");
        }
        mouse.now = Some(pressed);
        assert_eq!(minder.round(&mut mouse, &kept), Some(pressed));
        assert_eq!(mouse.told, ["dpi 1600"], "put back to what is kept though it never went away");
        // Missing for long enough, it has gone.
        mouse.now = None;
        let answers: Vec<_> = (0..MISSES_BEFORE_GONE).map(|_| minder.round(&mut mouse, &kept)).collect();
        assert_eq!(answers.last(), Some(&None));
    }

    #[test]
    fn with_nothing_kept_or_nothing_different_the_mouse_is_told_nothing() {
        let (mut mouse, mut minder) = (Made { now: Some(ITS_OWN), ..Default::default() }, Minder::default());
        assert_eq!(minder.round(&mut mouse, &Kept::default()), Some(ITS_OWN));
        minder.gone();
        minder.round(&mut mouse, &Kept { dpi: Some(1000), rate: None, live: None });
        assert!(mouse.told.is_empty(), "{:?}", mouse.told);
    }

    #[test]
    fn a_speed_is_brought_onto_a_step_the_sensor_has() {
        let g502 = (100, 25600, 50);
        assert_eq!((snap(1624, g502), snap(1625, g502), snap(1, g502), snap(60000, g502)), (1600, 1650, 100, 25600));
        assert_eq!(snap(1234, (400, 3200, 0)), 1234, "no step given: any speed in range");
    }
}
