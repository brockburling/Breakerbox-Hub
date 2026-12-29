//! Keeping a keyboard's lights the color that is wanted.

use crate::{Keyboard, Port};
use std::time::{Duration, Instant};

/// The colors are sent again at least this often: left without them
/// for about a minute the keyboard goes back to its own lighting.
const AGAIN_EVERY: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    Off,
    InCharge,
    /// A program that drives the lights itself is running.
    HeldBy(String),
    /// No keyboard was found.
    NotFound,
    Problem(String),
}

/// `open` finds the keyboard, or says there is none.
pub struct Keeper<P: Port, F: FnMut() -> Option<P>> {
    open: F,
    keyboard: Option<Keyboard<P>>,
    shown: Option<(Vec<[u8; 3]>, Instant)>,
}

impl<P: Port, F: FnMut() -> Option<P>> Keeper<P, F> {
    pub fn new(open: F) -> Self {
        Keeper { open, keyboard: None, shown: None }
    }

    fn let_go(&mut self, hand_back: bool) {
        if let Some(mut keyboard) = self.keyboard.take()
            && hand_back
        {
            let _ = keyboard.give_back();
        }
        self.shown = None;
    }

    /// One round: call it every second or two. `wanted` is the color of
    /// each light, or nothing to leave the keyboard to its own lighting.
    /// `held` names a running program that drives the lights itself.
    pub fn round(&mut self, wanted: Option<&[[u8; 3]]>, held: Option<&str>, now: Instant) -> Standing {
        let Some(wanted) = wanted.filter(|_| held.is_none()) else {
            // Another program's lights are not Breakerbox's to hand back.
            self.let_go(held.is_none());
            return held.map_or(Standing::Off, |app| Standing::HeldBy(app.to_string()));
        };
        if self.keyboard.is_none() {
            let Some(port) = (self.open)() else { return Standing::NotFound };
            let mut keyboard = Keyboard::new(port);
            if let Err(why) = keyboard.take() {
                return Standing::Problem(why);
            }
            self.keyboard = Some(keyboard);
        }
        let Some(keyboard) = self.keyboard.as_mut() else { return Standing::NotFound };
        if let Some((shown, at)) = &self.shown
            && shown.as_slice() == wanted
            && now.duration_since(*at) < AGAIN_EVERY
        {
            return Standing::InCharge;
        }
        match keyboard.colors(wanted) {
            Ok(()) => {
                self.shown = Some((wanted.to_vec(), now));
                Standing::InCharge
            }
            Err(why) => {
                // Unplugged, most likely: looked for again next round.
                self.let_go(false);
                Standing::Problem(why)
            }
        }
    }
}

impl<P: Port, F: FnMut() -> Option<P>> Drop for Keeper<P, F> {
    fn drop(&mut self) {
        self.let_go(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::made_up::Seen;

    fn kinds(seen: &Seen) -> Vec<u8> {
        seen.sent.borrow().iter().map(|message| message[2]).collect()
    }

    #[test]
    fn wanted_lights_are_taken_colored_and_sent_again_now_and_then() {
        let seen = Seen::new(1025);
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        let start = Instant::now();
        let red = vec![[255, 0, 0]; 4];
        assert_eq!(keeper.round(Some(&red), None, start), Standing::InCharge);
        assert_eq!(kinds(&seen), [0x01, 0x02, 0x05, 0x0D, 0x06, 0x05]);
        keeper.round(Some(&red), None, start + Duration::from_secs(5));
        assert_eq!(kinds(&seen).len(), 6, "nothing needs saying five seconds later");
        keeper.round(Some(&red), None, start + Duration::from_secs(21));
        assert_eq!(kinds(&seen).len(), 10, "sent again before the keyboard would go back");
        keeper.round(Some(&[[0, 0, 255]; 4]), None, start + Duration::from_secs(22));
        assert_eq!(kinds(&seen).len(), 14, "a new color is sent at once");
    }

    #[test]
    fn switched_off_or_dropped_the_keyboard_gets_its_own_lighting_back() {
        let seen = Seen::new(1025);
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        keeper.round(Some(&[[1, 1, 1]]), None, Instant::now());
        assert_eq!(keeper.round(None, None, Instant::now()), Standing::Off);
        assert_eq!(seen.sent.borrow().last().map(|message| message[1..6].to_vec()), Some(vec![0x08, 0x01, 0x03, 0, 0x01]));
        let said = kinds(&seen).len();
        keeper.round(None, None, Instant::now());
        assert_eq!(kinds(&seen).len(), said, "handed back twice");
        keeper.round(Some(&[[1, 1, 1]]), None, Instant::now());
        drop(keeper);
        assert_eq!(seen.sent.borrow().last().map(|message| message[5]), Some(0x01));
    }

    #[test]
    fn it_is_left_alone_while_another_program_has_it_and_says_when_none_is_found() {
        let seen = Seen::new(1025);
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        assert_eq!(keeper.round(Some(&[[1, 1, 1]]), Some("iCUE"), Instant::now()), Standing::HeldBy("iCUE".into()));
        assert!(seen.sent.borrow().is_empty());
        let mut none: Keeper<Seen, _> = Keeper::new(|| None);
        assert_eq!(none.round(Some(&[[1, 1, 1]]), None, Instant::now()), Standing::NotFound);
    }
}
