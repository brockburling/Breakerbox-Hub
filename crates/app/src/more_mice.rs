//! The settings of a mouse that keeps them itself and isn't Logitech's
//! or Razer's: so far Redragon's M908 Impact. A thread of its own, which
//! sleeps until the page asks: reading the mouse takes a good part of a
//! second.

use breakerbox_gear::redragon::Settings;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// What the lights call it.
pub const M908: &str = "gear:04d9:fc4d";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub here: bool,
    /// As last read from the mouse.
    pub now: Option<Settings>,
    pub busy: bool,
    /// How the last change or look went, where there is something to say.
    pub note: String,
    /// Goes up with each change that is done, so the page lets go of what it held.
    pub done: u32,
}

enum Ask {
    Look,
    Change(Settings),
    Profile(u8),
}

struct More {
    asks: Mutex<Sender<Ask>>,
    view: Arc<Mutex<View>>,
    looked: Mutex<Option<Instant>>,
}

static MORE: OnceLock<More> = OnceLock::new();

pub const SAVED: &str = "Saved to the mouse.";

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn start() {
    let (asks, asked) = std::sync::mpsc::channel();
    let view = Arc::new(Mutex::new(View::default()));
    let shared = view.clone();
    let _ = std::thread::Builder::new().name("other mice".into()).spawn(move || run(&shared, &asked));
    let _ = MORE.set(More { asks: Mutex::new(asks), view, looked: Mutex::new(None) });
}

/// What the page shows. The mouse is looked at again every few seconds
/// while this is asked: a button on it can change its profile.
pub fn look() -> View {
    let Some(more) = MORE.get() else { return View::default() };
    let mut looked = held(&more.looked);
    if looked.is_none_or(|at| at.elapsed() > Duration::from_secs(5)) {
        *looked = Some(Instant::now());
        let _ = held(&more.asks).send(Ask::Look);
    }
    held(&more.view).clone()
}

fn ask(what: Ask) {
    if let Some(more) = MORE.get() {
        let mut view = held(&more.view);
        (view.busy, view.note) = (true, String::new());
        drop(view);
        let _ = held(&more.asks).send(what);
    }
}

pub fn change(wanted: Settings) {
    ask(Ask::Change(wanted));
}

pub fn use_profile(profile: u8) {
    ask(Ask::Profile(profile));
}

fn run(view: &Mutex<View>, asked: &Receiver<Ask>) {
    while let Ok(what) = asked.recv() {
        let Some(mut mouse) = open() else {
            *held(view) = View::default();
            continue;
        };
        held(view).here = true;
        let (went, wrote) = match what {
            Ask::Look => (mouse.settings().map_err(|why| format!("This mouse's settings couldn't be read: {why}.")), None),
            Ask::Change(wanted) => (mouse.change(&wanted), Some("settings changed")),
            Ask::Profile(profile) => (mouse.use_profile(profile), Some("profile switched")),
        };
        match (&went, wrote) {
            (Ok(now), None) => crate::log::stands("mouse M908", &format!("read: profile {}, report every {} ms", u16::from(now.profile) + 1, now.rate)),
            (Ok(_), Some(what)) => crate::log::say("mouse M908", what),
            (Err(why), _) => crate::log::stands("mouse M908", why),
        }
        let mut view = held(view);
        match went {
            Ok(now) => {
                view.now = Some(now);
                if wrote.is_some() {
                    view.note = SAVED.to_string();
                } else if view.note != SAVED {
                    view.note.clear();
                }
            }
            Err(why) => view.note = why,
        }
        if wrote.is_some() {
            (view.busy, view.done) = (false, view.done + 1);
        }
    }
}

#[cfg(windows)]
fn open() -> Option<breakerbox_gear::redragon::Mouse> {
    breakerbox_gear::redragon_here().and_then(|path| breakerbox_gear::open_wire(&path).ok()).map(breakerbox_gear::redragon::Mouse::new)
}
#[cfg(not(windows))]
fn open() -> Option<breakerbox_gear::redragon::Mouse> {
    None
}
