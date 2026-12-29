//! The motherboard's own lights (`breakerbox_board`), kept the color the
//! engine says by a small thread of their own. The board goes with
//! everything else in the case: the same effects, unless it has a color
//! of its own.
//!
//! What is sent lives in the board's working memory (the one message
//! that stores is never sent), so a moving effect can be followed. It is
//! told a new color ten times a second at most, and nothing while the
//! color stands still.

use std::sync::{Mutex, OnceLock};

/// How things stand with the board's lights.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not told anything yet.
    #[default]
    Starting,
    InCharge,
    HeldBy(String),
    Problem(String),
}

#[derive(Default)]
struct Now {
    color: Option<[u8; 3]>,
    state: State,
}

struct Board {
    now: Mutex<Now>,
    /// Rung when the color changes: the thread that keeps the board sleeps until then.
    changed: std::sync::Condvar,
}

static BOARD: OnceLock<Board> = OnceLock::new();

fn held(board: &Board) -> std::sync::MutexGuard<'_, Now> {
    board.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Another program that lights motherboards, if one is running.
pub fn holder(running: &[String]) -> Option<&'static str> {
    let runs = |word: &str| running.iter().any(|name| name.to_lowercase().contains(word));
    [("openrgb", "OpenRGB"), ("signalrgb", "SignalRGB"), ("polychrome", "ASRock Polychrome"), ("asrrgb", "ASRock Polychrome")].into_iter().find(|(word, _)| runs(word)).map(|(_, name)| name)
}

/// What to say about it, when there is something to say.
pub fn says(state: &State) -> Option<String> {
    match state {
        State::HeldBy(app) => Some(format!("Paused while {app} is running.")),
        State::Problem(why) => Some(why.clone()),
        State::InCharge | State::Starting => None,
    }
}

/// Whether this PC has a board Breakerbox can light.
pub fn here() -> bool {
    BOARD.get().is_some()
}

/// How the board stands, where this PC has one Breakerbox can light.
pub fn look() -> Option<State> {
    Some(held(BOARD.get()?).state.clone())
}

/// The color the board is to show now. Told by the engine whenever it
/// goes over the lights.
pub fn follow(color: [u8; 3]) {
    let Some(board) = BOARD.get() else { return };
    let mut now = held(board);
    if now.color != Some(color) {
        now.color = Some(color);
        board.changed.notify_all();
    }
}

/// Looks for the board and, if it is there, starts keeping its lights.
#[cfg(windows)]
pub fn start() {
    use breakerbox_board::{About, PRODUCT, STEADY, VENDOR, ask_header, header_from, places, set_zone};
    use breakerbox_devices::{Lister, WindowsLister};
    use breakerbox_hid::{HidDevice, find_all};
    use breakerbox_link::Transport;
    use std::time::{Duration, Instant};
    /// The least time between two colors.
    const APART: Duration = Duration::from_millis(100);
    /// How often other lighting programs are looked for, and a board that didn't answer is tried again.
    const LOOK: Duration = Duration::from_secs(3);
    if find_all(VENDOR, PRODUCT).is_empty() || BOARD.set(Board { now: Mutex::default(), changed: std::sync::Condvar::new() }).is_err() {
        return;
    }
    let _ = std::thread::Builder::new().name("board lights".into()).spawn(|| {
        let Some(board) = BOARD.get() else { return };
        // The way in, kept open between colors, with what the board said it has: its places, and which take red first.
        let mut link: Option<(HidDevice, Vec<u8>, u8)> = None;
        let mut send = |color: [u8; 3]| -> Result<(), String> {
            let done = (|| {
                if link.is_none() {
                    let path = find_all(VENDOR, PRODUCT).into_iter().next().ok_or("The board's lights weren't found.")?;
                    let mut wire = HidDevice::open(&path).map_err(|err| format!("The board's lights couldn't be reached: {err:?}."))?;
                    let mut ask = |message: Vec<u8>| wire.exchange(&message).map_err(|err| format!("The board's lights didn't answer: {err:?}."));
                    let present = header_from(&ask(ask_header(About::Present))?).first().copied().unwrap_or(0);
                    let counts = header_from(&ask(ask_header(About::Counts))?).to_vec();
                    let swapped = header_from(&ask(ask_header(About::Swapped))?).first().copied().unwrap_or(0);
                    let zones = places(present, &counts).into_iter().map(|(zone, _, _)| zone).collect();
                    link = Some((wire, zones, swapped));
                }
                let Some((wire, zones, swapped)) = link.as_mut() else { return Ok(()) };
                for zone in zones.iter() {
                    wire.exchange(&set_zone(*zone, STEADY, color, 0, *swapped & (1 << zone) != 0, false)).map_err(|err| format!("The board's lights didn't answer: {err:?}."))?;
                }
                Ok(())
            })();
            // After trouble the way in is found afresh next time.
            if done.is_err() {
                link = None;
            }
            done
        };
        let mut sent: Option<[u8; 3]> = None;
        let mut looked: Option<Instant> = None;
        let mut other: Option<&'static str> = None;
        // A board that didn't answer is left be for a moment.
        let mut rest = Duration::ZERO;
        loop {
            let color = {
                let mut now = held(board);
                if now.color.is_none() || now.color == sent || other.is_some() || !rest.is_zero() {
                    // With another program at the board, or trouble with it, looked at again in a while; otherwise asleep until told.
                    let wait = if other.is_some() || !rest.is_zero() { LOOK } else { Duration::from_secs(3600) };
                    now = board.changed.wait_timeout(now, wait).unwrap_or_else(|poisoned| poisoned.into_inner()).0;
                }
                now.color
            };
            let Some(color) = color else { continue };
            if looked.is_none_or(|at| at.elapsed() >= LOOK) {
                looked = Some(Instant::now());
                other = holder(&WindowsLister.running());
                rest = Duration::ZERO;
            }
            if let Some(app) = other {
                // Whatever it does to the board, Breakerbox says its color again afterwards.
                sent = None;
                held(board).state = State::HeldBy(app.to_string());
                std::thread::sleep(APART);
                continue;
            }
            if sent == Some(color) || !rest.is_zero() {
                std::thread::sleep(APART);
                continue;
            }
            let state = match send(color) {
                Ok(()) => {
                    sent = Some(color);
                    State::InCharge
                }
                Err(why) => {
                    rest = LOOK;
                    State::Problem(why)
                }
            };
            held(board).state = state;
            std::thread::sleep(APART);
        }
    });
}

#[cfg(not(windows))]
pub fn start() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_lighting_programs_are_known_and_a_pc_without_such_a_board_says_nothing() {
        let running = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(holder(&running(&["explorer.exe", "OpenRGB.exe"])), Some("OpenRGB"));
        assert_eq!(holder(&running(&["AsrPolychromeRGB.exe"])), Some("ASRock Polychrome"));
        assert_eq!(holder(&running(&["explorer.exe", "Breakerbox-Hub.exe"])), None);
        follow([9, 9, 9]);
        assert!(!here() && look().is_none());
    }

    #[test]
    fn it_only_speaks_up_when_something_is_in_the_way() {
        assert_eq!((says(&State::InCharge), says(&State::Starting)), (None, None));
        assert_eq!(says(&State::HeldBy("OpenRGB".into())).as_deref(), Some("Paused while OpenRGB is running."));
        assert_eq!(says(&State::Problem("No answer.".into())).as_deref(), Some("No answer."));
    }
}
