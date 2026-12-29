//! Keeping a card's lights the colour that is wanted, with as little said
//! to the card as will do: it is found and spoken to when the colour
//! changes or the lights are handed back, and not otherwise.

use crate::ene::{Controller, Wire};

/// How things stand with the card's lights after a round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Left to the card's own effect.
    Off,
    InCharge,
    /// A program that drives the card's lights itself is running.
    HeldBy(String),
    /// No controller Breakerbox knows was found.
    NotFound,
    /// The wire's own number for what went wrong.
    Problem(i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// What the controller calls itself, once it has been seen.
    pub name: String,
    pub lights: usize,
    pub standing: Standing,
}

/// `open` gives the wire the card's controller would be on, or nothing
/// when there is no such card.
pub struct Keeper<W: Wire, F: FnMut() -> Option<W>> {
    open: F,
    taken: bool,
    shown: Option<[u8; 3]>,
    name: String,
    lights: usize,
}

impl<W: Wire, F: FnMut() -> Option<W>> Keeper<W, F> {
    pub fn new(open: F) -> Self {
        Keeper { open, taken: false, shown: None, name: String::new(), lights: 0 }
    }

    /// Finds the controller and does `job` with it. `Ok(false)` when it
    /// isn't there.
    fn with(&mut self, job: impl FnOnce(&mut Controller<W>) -> Result<(), i32>) -> Result<bool, i32> {
        let Some(wire) = (self.open)() else { return Ok(false) };
        let Some(mut controller) = Controller::find(wire)? else { return Ok(false) };
        self.name = controller.name.clone();
        self.lights = controller.lights;
        job(&mut controller).map(|()| true)
    }

    /// One round. `wanted` is the colour every light is to have, or
    /// nothing to leave the card to its own effect. `held` names a
    /// running program that drives the card's lights itself: nothing is
    /// said to the card while there is one.
    pub fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> Status {
        let standing = match (held, wanted) {
            (Some(app), _) => {
                // Whatever the card shows now is that program's doing.
                self.taken = false;
                self.shown = None;
                Standing::HeldBy(app.to_string())
            }
            (None, None) => {
                let back = if self.taken { self.with(|controller| controller.give_back()) } else { Ok(true) };
                self.taken = false;
                self.shown = None;
                match back {
                    Ok(_) => Standing::Off,
                    Err(problem) => Standing::Problem(problem),
                }
            }
            (None, Some(colour)) if self.taken && self.shown == Some(colour) => Standing::InCharge,
            (None, Some(colour)) => {
                let set = self.with(|controller| {
                    controller.take()?;
                    controller.colours(&vec![colour; controller.lights])
                });
                match set {
                    Ok(true) => {
                        self.taken = true;
                        self.shown = Some(colour);
                        Standing::InCharge
                    }
                    Ok(false) => Standing::NotFound,
                    Err(problem) => Standing::Problem(problem),
                }
            }
        };
        Status { name: self.name.clone(), lights: self.lights, standing }
    }
}

impl<W: Wire, F: FnMut() -> Option<W>> Drop for Keeper<W, F> {
    /// The card gets its own effect back when Breakerbox stops.
    fn drop(&mut self) {
        if self.taken {
            let _ = self.with(|controller| controller.give_back());
        }
    }
}

/// The running program, if any, that drives a graphics card's lights
/// itself: ASUS's own lighting service or Armoury Crate, or another
/// lighting program. `running` is the names of the programs running now.
pub fn held_by(running: &[String]) -> Option<String> {
    const DRIVERS: [&str; 6] = ["lightingservice", "armourycrate", "armoury", "aurasync", "openrgb", "signalrgb"];
    running.iter().find(|name| DRIVERS.iter().any(|driver| name.to_lowercase().contains(driver))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ene::made_up::MadeUp;
    use crate::ene::{TEST_COLOURS, TEST_DIRECT};
    use std::cell::RefCell;
    use std::rc::Rc;

    type Made = Rc<RefCell<MadeUp>>;

    fn card() -> (Made, Keeper<Made, impl FnMut() -> Option<Made>>) {
        let made = Rc::new(RefCell::new(MadeUp::named("AUMA0-E6K5-1110", 3)));
        let wire = made.clone();
        (made, Keeper::new(move || Some(wire.clone())))
    }

    #[test]
    fn a_wanted_colour_is_put_on_every_light() {
        let (made, mut keeper) = card();
        let status = keeper.round(Some([10, 20, 30]), None);
        assert_eq!(status, Status { name: "AUMA0-E6K5-1110".into(), lights: 3, standing: Standing::InCharge });
        let made = made.borrow();
        assert_eq!(made.registers[&TEST_DIRECT], 1);
        assert_eq!((0..9).map(|place| made.registers[&(TEST_COLOURS + place)]).collect::<Vec<_>>(), [10, 30, 20, 10, 30, 20, 10, 30, 20]);
    }

    #[test]
    fn nothing_more_is_said_to_the_card_while_the_colour_stays() {
        let (made, mut keeper) = card();
        keeper.round(Some([10, 20, 30]), None);
        let said = made.borrow().writes.len();
        assert_eq!(keeper.round(Some([10, 20, 30]), None).standing, Standing::InCharge);
        assert_eq!(made.borrow().writes.len(), said);
        keeper.round(Some([1, 2, 3]), None);
        assert!(made.borrow().writes.len() > said, "a new color wasn't sent");
    }

    #[test]
    fn the_card_is_left_alone_while_another_program_has_its_lights() {
        let (made, mut keeper) = card();
        assert_eq!(keeper.round(Some([10, 20, 30]), Some("LightingService")).standing, Standing::HeldBy("LightingService".into()));
        assert!(made.borrow().writes.is_empty());
        // Once that program is gone the colour goes on, though it was
        // "shown" before: what the card shows was the other program's.
        keeper.round(Some([10, 20, 30]), None);
        keeper.round(Some([10, 20, 30]), Some("LightingService"));
        let said = made.borrow().writes.len();
        keeper.round(Some([10, 20, 30]), None);
        assert!(made.borrow().writes.len() > said);
    }

    #[test]
    fn switched_off_the_card_gets_its_own_effect_back_once() {
        let (made, mut keeper) = card();
        keeper.round(Some([10, 20, 30]), None);
        assert_eq!(keeper.round(None, None).standing, Standing::Off);
        assert_eq!(made.borrow().registers[&TEST_DIRECT], 0);
        let said = made.borrow().writes.len();
        keeper.round(None, None);
        assert_eq!(made.borrow().writes.len(), said);
    }

    #[test]
    fn a_card_never_taken_is_never_written_to_when_left_off() {
        let (made, mut keeper) = card();
        assert_eq!(keeper.round(None, None).standing, Standing::Off);
        drop(keeper);
        assert!(made.borrow().writes.is_empty());
    }

    #[test]
    fn stopping_hands_the_lights_back() {
        let (made, mut keeper) = card();
        keeper.round(Some([10, 20, 30]), None);
        drop(keeper);
        assert_eq!(made.borrow().registers[&TEST_DIRECT], 0);
    }

    #[test]
    fn with_no_card_or_no_known_controller_it_says_not_found() {
        let mut none: Keeper<Made, _> = Keeper::new(|| None);
        assert_eq!(none.round(Some([1, 2, 3]), None).standing, Standing::NotFound);
        let strange = Rc::new(RefCell::new(MadeUp::named("LED-0116", 3)));
        let mut keeper = Keeper::new(move || Some(strange.clone()));
        assert_eq!(keeper.round(Some([1, 2, 3]), None).standing, Standing::NotFound);
    }

    #[test]
    fn only_programs_that_drive_card_lights_count_as_holding_them() {
        let running = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(held_by(&running(&["explorer.exe", "LightingService.exe"])), Some("LightingService.exe".into()));
        assert_eq!(held_by(&running(&["ArmouryCrate.Service.exe"])), Some("ArmouryCrate.Service.exe".into()));
        assert_eq!(held_by(&running(&["explorer.exe", "Breakerbox.exe", "laura.exe"])), None);
    }
}
