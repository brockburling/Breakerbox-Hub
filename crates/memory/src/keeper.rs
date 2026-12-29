//! Keeping the memory's lights the color that is wanted. PawnIO is
//! opened only for the moment a color is sent, and closed again.

use crate::Smbus;
use crate::corsair::Stick;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Left to the sticks' own effect.
    Off,
    InCharge,
    /// A program that must not find the driver in use is running, or one
    /// that drives the lights itself.
    HeldBy(String),
    /// No stick Breakerbox knows was found.
    NotFound,
    /// The wire couldn't be reached: why, in plain words.
    Problem(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// How many sticks were lit, once any have been.
    pub sticks: usize,
    pub standing: Standing,
}

/// `open` reaches the wire, or says why it can't.
pub struct Keeper<B: Smbus, F: FnMut() -> Result<B, String>> {
    open: F,
    shown: Option<[u8; 3]>,
    sticks: usize,
}

impl<B: Smbus, F: FnMut() -> Result<B, String>> Keeper<B, F> {
    pub fn new(open: F) -> Self {
        Keeper { open, shown: None, sticks: 0 }
    }

    /// One round. `wanted` is the color every light is to have, or
    /// nothing to leave the sticks alone. `held` names a running program
    /// the wire is left alone for. The wire is only reached when the
    /// color changes.
    pub fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> Status {
        let standing = match (held, wanted) {
            (Some(app), _) => {
                self.shown = None;
                Standing::HeldBy(app.to_string())
            }
            (None, None) => {
                self.shown = None;
                Standing::Off
            }
            (None, Some(color)) if self.shown == Some(color) => Standing::InCharge,
            (None, Some(color)) => match (self.open)() {
                Err(why) => Standing::Problem(why),
                Ok(mut bus) => {
                    let sticks = Stick::find_all(&mut bus);
                    let sent = sticks.iter().try_for_each(|stick| stick.set(&mut bus, &vec![color; stick.lights]));
                    match (sticks.len(), sent) {
                        (0, _) => Standing::NotFound,
                        (count, Ok(())) => {
                            self.sticks = count;
                            self.shown = Some(color);
                            Standing::InCharge
                        }
                        (_, Err(number)) => Standing::Problem(format!("the board's SMBus answered {number}")),
                    }
                }
            },
        };
        Status { sticks: self.sticks, standing }
    }
}

/// The running anti-cheat program, if any: the driver is left alone
/// while one runs. `running` is the names of the programs running now.
/// Riot Vanguard (vgc, vgtray) is not among them: it runs from the
/// moment Windows starts, and the user said on 2026-12-25 that the
/// memory's lights may run beside it.
pub fn anti_cheat(running: &[String]) -> Option<String> {
    const WATCHERS: [&str; 5] = ["easyanticheat", "beservice", "faceit", "bedaisy", "eac_"];
    running.iter().find(|name| WATCHERS.iter().any(|watcher| name.to_lowercase().contains(watcher))).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corsair::made_up::{Wire, info};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The made-up wire, reached anew at each opening.
    struct Shared(Rc<RefCell<Wire>>);

    impl Smbus for Shared {
        fn read_byte(&mut self, address: u8, command: u8) -> Result<u8, i32> {
            self.0.borrow_mut().read_byte(address, command)
        }
        fn write_byte(&mut self, address: u8, command: u8, value: u8) -> Result<(), i32> {
            self.0.borrow_mut().write_byte(address, command, value)
        }
        fn write_block(&mut self, address: u8, command: u8, data: &[u8]) -> Result<(), i32> {
            self.0.borrow_mut().write_block(address, command, data)
        }
    }

    /// The wire, how often it was opened, and a keeper for it.
    type Bench<F> = (Rc<RefCell<Wire>>, Rc<RefCell<usize>>, Keeper<Shared, F>);

    fn two_sticks() -> Bench<impl FnMut() -> Result<Shared, String>> {
        let mut wire = Wire::default();
        wire.sticks.insert(0x19, info(0x0701, 4));
        wire.sticks.insert(0x1B, info(0x0701, 4));
        let wire = Rc::new(RefCell::new(wire));
        let opened = Rc::new(RefCell::new(0));
        let (shared, count) = (wire.clone(), opened.clone());
        let keeper = Keeper::new(move || {
            *count.borrow_mut() += 1;
            Ok(Shared(shared.clone()))
        });
        (wire, opened, keeper)
    }

    fn color_blocks(wire: &Rc<RefCell<Wire>>) -> usize {
        wire.borrow().writes.iter().filter(|(_, command, _)| *command == 0x31).count()
    }

    #[test]
    fn a_wanted_color_goes_to_every_stick_once_and_the_wire_is_left_alone_after() {
        let (wire, opened, mut keeper) = two_sticks();
        assert_eq!(keeper.round(Some([1, 2, 3]), None), Status { sticks: 2, standing: Standing::InCharge });
        assert_eq!((color_blocks(&wire), *opened.borrow()), (2, 1));
        keeper.round(Some([1, 2, 3]), None);
        assert_eq!((color_blocks(&wire), *opened.borrow()), (2, 1), "the same color was sent again");
        keeper.round(Some([9, 9, 9]), None);
        assert_eq!((color_blocks(&wire), *opened.borrow()), (4, 2));
    }

    #[test]
    fn the_wire_isnt_reached_at_all_while_switched_off_or_held() {
        let (wire, opened, mut keeper) = two_sticks();
        assert_eq!(keeper.round(None, None).standing, Standing::Off);
        assert_eq!(keeper.round(Some([1, 2, 3]), Some("vgc.exe")).standing, Standing::HeldBy("vgc.exe".into()));
        assert_eq!((*opened.borrow(), wire.borrow().writes.len()), (0, 0));
    }

    #[test]
    fn it_says_why_when_the_driver_isnt_there_and_when_no_stick_is() {
        let mut none: Keeper<Shared, _> = Keeper::new(|| Err("PawnIO isn't installed.".to_string()));
        assert_eq!(none.round(Some([1, 2, 3]), None).standing, Standing::Problem("PawnIO isn't installed.".into()));
        let empty = Rc::new(RefCell::new(Wire::default()));
        let mut keeper = Keeper::new(move || Ok(Shared(empty.clone())));
        assert_eq!(keeper.round(Some([1, 2, 3]), None).standing, Standing::NotFound);
    }

    #[test]
    fn anti_cheat_programs_are_known_by_name() {
        let running = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(anti_cheat(&running(&["explorer.exe", "vgc.exe", "vgtray.exe"])), None, "Vanguard is always there: the user allowed the lights beside it");
        assert_eq!(anti_cheat(&running(&["explorer.exe", "BEService.exe"])), Some("BEService.exe".into()));
        assert_eq!(anti_cheat(&running(&["EasyAntiCheat_EOS.exe"])), Some("EasyAntiCheat_EOS.exe".into()));
        assert_eq!(anti_cheat(&running(&["explorer.exe", "Breakerbox.exe"])), None);
    }
}
