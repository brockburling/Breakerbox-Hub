//! The mouse's buttons done by Breakerbox itself, while the mouse's
//! on-board memory is off.
//!
//! The mouse reports every button it feels (HID++ 0x8110). A thread
//! waits for those reports and sends Windows what the button is set to
//! do on the Mouse page. A button that would also act by itself (Back,
//! say) is told not to; one that is set to what it does anyway is left
//! alone, so ordinary clicks stay the mouse's own and never pass
//! through here.
//!
//! What is sent this way is marked by Windows as sent by a program: a
//! game can tell it from a real key press.

use breakerbox_mouse::buttons::Job;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::sync::{Arc, Mutex};

/// The buttons held down right now, one bit each: the Mouse page's
/// picture lights them.
static PRESSED: AtomicU16 = AtomicU16::new(0);

pub fn pressed() -> u16 {
    PRESSED.load(Ordering::Relaxed)
}

/// What a button does by itself once the mouse no longer follows its
/// own memory. Seen on the G502 X (2026-12-26): the first five click;
/// the wheel's two tilts are taken to scroll.
/// (Which buttons the tilts are goes by the `mouse`, by name.)
fn by_itself(mouse: &str, button: usize) -> Option<Job> {
    match button {
        0..=4 => Some(Job::Click(1 << button)),
        _ => breakerbox_mouse::buttons::tilts(mouse, button).map(|right| Job::Mouse(if right { 2 } else { 1 })),
    }
}

/// Whether Breakerbox does this button's job, rather than the mouse.
fn ours(mouse: &str, button: usize, job: Job) -> bool {
    by_itself(mouse, button) != Some(job)
}

/// Which button each is to act as: itself, or none where Breakerbox does its job in place of what it would do.
pub fn acts_as(mouse: &str, jobs: &[Job]) -> [u8; 16] {
    std::array::from_fn(|button| match jobs.get(button) {
        Some(job) if by_itself(mouse, button).is_some() && ours(mouse, button, *job) => 0,
        Some(_) => button as u8 + 1,
        None => 0,
    })
}

/// One thing to do for a button going down or up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A keyboard key by Windows' number for it, down or up.
    Key(u16, bool),
    /// A mouse click by its bit, down or up.
    Click(u16, bool),
    /// A media key by its usual number, down or up.
    Media(u16, bool),
    /// One notch of scrolling sideways: right, or left.
    Sideways(bool),
    /// Something about the mouse itself (its speed or profile), down or up.
    Mouse(u8, bool),
}

/// Windows' numbers for Ctrl, Shift, Alt and Win, left ones first.
const HELD: [u16; 8] = [0x1D, 0x2A, 0x38, 0xE05B, 0xE01D, 0x36, 0xE038, 0xE05C];

/// Pause has a number of its own shape, so Windows is given the key's name instead.
const PAUSE: u16 = 0xE11D;

fn key_code(key: u8) -> Option<u16> {
    if key == 72 {
        return Some(PAUSE);
    }
    if let 104..=115 = key {
        return Some(breakerbox_keyboard::remap::MORE_F[usize::from(key - 104)]);
    }
    breakerbox_keyboard::remap::code(key)
}

/// What a job comes to when its button goes down (or up, in the opposite order).
pub fn acts(job: Job, down: bool) -> Vec<Act> {
    match job {
        Job::Click(mask) => (0..5).map(|bit| 1 << bit).filter(|bit| mask & bit != 0).map(|bit| Act::Click(bit, down)).collect(),
        Job::Key { held, key } => {
            let mut keys: Vec<u16> = (0..8).filter(|bit| held & (1 << bit) != 0).map(|bit| HELD[bit]).collect();
            keys.extend(key_code(key).filter(|_| key != 0));
            if !down {
                keys.reverse();
            }
            keys.into_iter().map(|key| Act::Key(key, down)).collect()
        }
        Job::Media(usage) => vec![Act::Media(usage, down)],
        Job::Mouse(what @ (1 | 2)) => if down { vec![Act::Sideways(what == 2)] } else { Vec::new() },
        Job::Mouse(what) => vec![Act::Mouse(what, down)],
        Job::Nothing | Job::Other(_) => Vec::new(),
    }
}

/// Follows the buttons: which are down, and what each was doing when it went down.
#[derive(Default)]
pub struct Hands {
    down: [Option<Job>; 16],
    held: u16,
    mouse: String,
}

impl Hands {
    /// The mouse says these buttons are down now: what to do about it.
    /// A button let go ends what it began, whatever it is set to by then.
    pub fn now(&mut self, held: u16, jobs: &[Job]) -> Vec<Act> {
        let mut all = Vec::new();
        for button in 0..16 {
            let (was, is) = (self.held & (1 << button) != 0, held & (1 << button) != 0);
            if was && !is && let Some(job) = self.down[button].take() {
                all.extend(acts(job, false));
            }
            if is && !was && let Some(job) = jobs.get(button).copied().filter(|job| ours(&self.mouse, button, *job)) {
                self.down[button] = Some(job);
                all.extend(acts(job, true));
            }
        }
        self.held = held;
        all
    }
}

/// The buttons held, out of a report from the mouse: `place` is where it keeps the feature.
pub fn held_in(report: &[u8], index: u8, place: u8) -> Option<u16> {
    (report.len() >= 6 && report[0] == 0x11 && report[1] == index && report[2] == place && report[3] == 0).then(|| u16::from_be_bytes([report[4], report[5]]))
}

/// The speed after a DPI button, out of the ones stored (0 is an empty place), from the one in use.
pub fn next_speed(speeds: &[u16], now: u16, what: u8) -> Option<u16> {
    let has: Vec<u16> = speeds.iter().copied().filter(|dpi| *dpi != 0).collect();
    let at = has.iter().enumerate().min_by_key(|(_, dpi)| dpi.abs_diff(now)).map(|(at, _)| at)?;
    Some(match what {
        3 => has[(at + 1).min(has.len() - 1)],
        4 => has[at.saturating_sub(1)],
        _ => has[(at + 1) % has.len()],
    })
}

/// The thread that listens, while it is wanted. Dropped, it lets go of everything it holds down and ends.
pub struct Live {
    jobs: Arc<Mutex<Vec<Job>>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Live {
    /// `to_mouse` is told of jobs that are the mouse's own (speed, profile).
    pub fn start((product, index, place): (u16, u8, u8), mouse: &str, jobs: Vec<Job>, to_mouse: impl Fn(u8, bool) + Send + 'static) -> Option<Live> {
        let mut wire = crate::mat::long_of(product)?;
        let (jobs, stop) = (Arc::new(Mutex::new(jobs)), Arc::new(AtomicBool::new(false)));
        let (theirs, over) = (jobs.clone(), stop.clone());
        let mouse = mouse.to_string();
        let thread = std::thread::Builder::new()
            .name("mouse buttons".into())
            .spawn(move || {
                let mut hands = Hands { mouse, ..Hands::default() };
                let act = |acts: Vec<Act>| {
                    for one in acts {
                        match one {
                            Act::Mouse(what, down) => to_mouse(what, down),
                            other => send(other),
                        }
                    }
                };
                while !over.load(Ordering::Relaxed) {
                    match wire.read_report() {
                        Ok(report) => {
                            if let Some(held) = held_in(&report, index, place) {
                                PRESSED.store(held, Ordering::Relaxed);
                                let jobs = theirs.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                                act(hands.now(held, &jobs));
                            }
                        }
                        Err(breakerbox_link::TransportError::NoAnswer) => {}
                        // Unplugged: the mouse is looked for again by whoever started this.
                        Err(_) => break,
                    }
                }
                // Nothing may stay held down.
                act(hands.now(0, &[]));
                PRESSED.store(0, Ordering::Relaxed);
            })
            .ok()?;
        Some(Live { jobs, stop, thread: Some(thread) })
    }

    pub fn set(&self, jobs: Vec<Job>) {
        *self.jobs.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = jobs;
    }

    /// Whether it is still listening.
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Hands one key or click to Windows.
pub fn send(act: Act) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput,
    };
    let key = |vk: u16, scan: u16, flags: u32| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let mouse = |flags: u32, data: i32| INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    let input = match act {
        Act::Key(PAUSE, down) => key(0x13, 0x45, if down { 0 } else { KEYEVENTF_KEYUP }),
        Act::Key(code, down) => key(0, code & 0xFF, KEYEVENTF_SCANCODE | if code >= 0xE000 { KEYEVENTF_EXTENDEDKEY } else { 0 } | if down { 0 } else { KEYEVENTF_KEYUP }),
        Act::Media(usage, down) => {
            // Windows' own numbers for the media keys.
            let Some((_, vk)) = [(0xE9, 0xAF), (0xEA, 0xAE), (0xE2, 0xAD), (0xCD, 0xB3), (0xB5, 0xB0), (0xB6, 0xB1)].into_iter().find(|(has, _)| *has == usage) else { return };
            key(vk, 0, if down { KEYEVENTF_EXTENDEDKEY } else { KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP })
        }
        Act::Click(bit, down) => match (bit, down) {
            (1, true) => mouse(MOUSEEVENTF_LEFTDOWN, 0),
            (1, false) => mouse(MOUSEEVENTF_LEFTUP, 0),
            (2, true) => mouse(MOUSEEVENTF_RIGHTDOWN, 0),
            (2, false) => mouse(MOUSEEVENTF_RIGHTUP, 0),
            (4, true) => mouse(MOUSEEVENTF_MIDDLEDOWN, 0),
            (4, false) => mouse(MOUSEEVENTF_MIDDLEUP, 0),
            // Back is Windows' first extra button, Forward its second.
            (bit, down) => mouse(if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, if bit == 8 { 1 } else { 2 }),
        },
        Act::Sideways(right) => mouse(MOUSEEVENTF_HWHEEL, if right { 120 } else { -120 }),
        Act::Mouse(..) => return,
    };
    // SAFETY: one whole input, with its own size, as Windows asks.
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const F23: Job = Job::Key { held: 0, key: 114 };

    /// The user's own buttons (2026-12-26), in the mouse's order.
    fn jobs() -> Vec<Job> {
        vec![Job::Click(1), Job::Click(2), Job::Click(4), F23, Job::Key { held: 64, key: 0 }, Job::Key { held: 0, key: 115 }, Job::Mouse(1), Job::Mouse(2), Job::Mouse(10), Job::Key { held: 0, key: 105 }, Job::Key { held: 0, key: 104 }]
    }

    #[test]
    fn only_buttons_with_another_job_lose_what_they_do_by_themselves() {
        assert_eq!(acts_as("G502 X LIGHTSPEED", &jobs()), [1, 2, 3, 0, 0, 6, 7, 8, 9, 10, 11, 0, 0, 0, 0, 0]);
        // Everything as it is by itself: nothing is silenced.
        assert_eq!(acts_as("G502 X LIGHTSPEED", &[1, 2, 4, 8, 16].map(Job::Click)), [1, 2, 3, 4, 5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn an_older_g502s_tilts_are_left_to_it_where_they_are_on_that_mouse() {
        let mut jobs = vec![Job::Nothing; 11];
        (jobs[9], jobs[10]) = (Job::Mouse(2), Job::Mouse(1));
        let mut hero = Hands { mouse: "G502 HERO Gaming Mouse".into(), ..Hands::default() };
        assert_eq!(hero.now(0x600, &jobs), [], "both tilts scroll by themselves");
        assert_eq!(acts_as("G502 HERO Gaming Mouse", &jobs)[5..11], [6, 7, 8, 9, 10, 11]);
        assert_eq!(acts_as("G502 HERO Gaming Mouse", &[Job::Nothing; 11])[8..11], [9, 0, 0], "a tilt given another job is kept quiet");
    }

    #[test]
    fn a_press_does_the_buttons_job_and_plain_clicks_are_left_to_the_mouse() {
        let mut hands = Hands::default();
        assert_eq!(hands.now(0b1, &jobs()), [], "the left button clicks by itself");
        assert_eq!(hands.now(0b1001, &jobs()), [Act::Key(0x6E, true)], "F23 goes down");
        assert_eq!(hands.now(0b1000, &jobs()), [], "left let go: still the mouse's own");
        assert_eq!(hands.now(0, &jobs()), [Act::Key(0x6E, false)]);
        assert_eq!(hands.now(0b1_0000, &jobs()), [Act::Key(0xE038, true)], "Right Alt");
        assert_eq!(hands.now(0, &jobs()), [Act::Key(0xE038, false)]);
        assert_eq!(hands.now(0x100, &jobs()), [Act::Mouse(10, true)]);
    }

    #[test]
    fn what_a_press_began_is_ended_though_the_button_was_given_another_job_meanwhile() {
        let mut hands = Hands::default();
        let copy = vec![Job::Nothing, Job::Nothing, Job::Nothing, Job::Key { held: 1, key: 6 }];
        assert_eq!(hands.now(8, &copy), [Act::Key(0x1D, true), Act::Key(0x2E, true)], "Ctrl, then C");
        assert_eq!(hands.now(0, &[]), [Act::Key(0x2E, false), Act::Key(0x1D, false)], "C, then Ctrl");
    }

    #[test]
    fn every_key_on_offer_can_be_sent() {
        for job in breakerbox_mouse::buttons::choices() {
            assert!(job == Job::Nothing || !acts(job, true).is_empty(), "{} comes to nothing", job.says());
        }
    }

    #[test]
    fn the_mouses_report_says_which_buttons_are_held() {
        // As the G502 X sent them, 2026-12-26.
        assert_eq!(held_in(&[0x11, 1, 0x0A, 0, 0, 1, 0, 0], 1, 0x0A), Some(1));
        assert_eq!(held_in(&[0x11, 1, 0x0A, 0, 4, 0, 0, 0], 1, 0x0A), Some(0x400));
        assert_eq!(held_in(&[0x11, 1, 0x0A, 0x3B, 1, 2, 3, 4], 1, 0x0A), None, "an answer to a question, not a press");
        assert_eq!(held_in(&[0x11, 1, 0x05, 0, 0, 1, 0, 0], 1, 0x0A), None);
    }

    #[test]
    fn dpi_buttons_step_through_the_stored_speeds() {
        let speeds = [800, 1000, 1400, 0, 25600];
        assert_eq!([3, 4, 5].map(|what| next_speed(&speeds, 1000, what)), [Some(1400), Some(800), Some(1400)]);
        assert_eq!([3, 5].map(|what| next_speed(&speeds, 25600, what)), [Some(25600), Some(800)]);
        assert_eq!(next_speed(&[0; 5], 1000, 3), None);
    }
}
