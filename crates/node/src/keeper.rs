//! Keeping a strip controller's lights the color that is wanted, and
//! telling it often enough that the PC is still there.

use crate::{Node, Port};
use std::time::{Duration, Instant};

/// The controller is told the PC is still there at least this often. It
/// goes back to its own effect after about five seconds of silence.
const STILL_HERE_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    Off,
    InCharge,
    /// A program that drives the lights itself is running.
    HeldBy(String),
    /// No controller was found.
    NotFound,
    Problem(String),
}

/// `open` finds the controller, or says there is none.
pub struct Keeper<P: Port, F: FnMut() -> Option<P>> {
    open: F,
    node: Option<Node<P>>,
    shown: Option<(Vec<[u8; 3]>, Instant)>,
}

impl<P: Port, F: FnMut() -> Option<P>> Keeper<P, F> {
    pub fn new(open: F) -> Self {
        Keeper { open, node: None, shown: None }
    }

    fn let_go(&mut self, hand_back: bool) {
        if let Some(mut node) = self.node.take()
            && hand_back
        {
            let _ = node.give_back_everywhere();
        }
        self.shown = None;
    }

    /// One round: call it every second or two while the lights are
    /// wanted. `wanted` is the color of each light, first to last, or
    /// nothing to leave the controller to its own effect. `held` names a
    /// running program that drives the lights itself.
    pub fn round(&mut self, wanted: Option<&[[u8; 3]]>, held: Option<&str>, now: Instant) -> Standing {
        let Some(wanted) = wanted.filter(|_| held.is_none()) else {
            // Another program's lights are not Breakerbox's to hand back.
            self.let_go(held.is_none());
            return held.map_or(Standing::Off, |app| Standing::HeldBy(app.to_string()));
        };
        if self.node.is_none() {
            let Some(port) = (self.open)() else { return Standing::NotFound };
            self.node = Some(Node::new(port));
        }
        let Some(node) = self.node.as_mut() else { return Standing::NotFound };
        let done = match &self.shown {
            Some((shown, _)) if shown.as_slice() != wanted => node.colors_everywhere(wanted),
            Some((_, at)) if now.duration_since(*at) < STILL_HERE_EVERY => return Standing::InCharge,
            Some(_) => node.still_here(),
            None => node.colors_everywhere(wanted),
        };
        match done {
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
        seen.0.borrow().iter().map(|message| message[1]).collect()
    }

    #[test]
    fn wanted_lights_are_taken_colored_and_kept_alive() {
        let seen = Seen::default();
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        let start = Instant::now();
        let red = vec![[255, 0, 0]; 3];
        assert_eq!(keeper.round(Some(&red), None, start), Standing::InCharge);
        assert_eq!(kinds(&seen), [0x38, 0x32, 0x32, 0x32, 0x38, 0x32, 0x32, 0x32, 0x33]);
        keeper.round(Some(&red), None, start + Duration::from_secs(1));
        assert_eq!(kinds(&seen).len(), 9, "nothing needs saying a second later");
        keeper.round(Some(&red), None, start + Duration::from_secs(3));
        assert_eq!(kinds(&seen).last(), Some(&0x33), "still here, after a few seconds");
        assert_eq!(kinds(&seen).len(), 10);
        keeper.round(Some(&[[0, 0, 255]; 3]), None, start + Duration::from_secs(4));
        assert_eq!(kinds(&seen).len(), 19, "a new color is sent at once");
    }

    #[test]
    fn switched_off_or_dropped_the_controller_gets_its_own_effect_back() {
        let seen = Seen::default();
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        keeper.round(Some(&[[1, 1, 1]]), None, Instant::now());
        assert_eq!(keeper.round(None, None, Instant::now()), Standing::Off);
        assert_eq!(seen.0.borrow().last().map(|message| [message[1], message[3]]), Some([0x38, 1]));
        let said = kinds(&seen).len();
        keeper.round(None, None, Instant::now());
        assert_eq!(kinds(&seen).len(), said, "handed back twice");
        keeper.round(Some(&[[1, 1, 1]]), None, Instant::now());
        drop(keeper);
        assert_eq!(seen.0.borrow().last().map(|message| [message[1], message[3]]), Some([0x38, 1]));
    }

    #[test]
    fn it_is_left_alone_while_another_program_has_it_and_says_when_none_is_found() {
        let seen = Seen::default();
        let port = seen.clone();
        let mut keeper = Keeper::new(move || Some(port.clone()));
        assert_eq!(keeper.round(Some(&[[1, 1, 1]]), Some("iCUE"), Instant::now()), Standing::HeldBy("iCUE".into()));
        assert!(seen.0.borrow().is_empty());
        let mut none: Keeper<Seen, _> = Keeper::new(|| None);
        assert_eq!(none.round(Some(&[[1, 1, 1]]), None, Instant::now()), Standing::NotFound);
    }
}
