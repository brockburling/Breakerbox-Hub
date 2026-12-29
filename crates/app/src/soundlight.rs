//! How loud the PC is, for lighting that goes by it. Only the level
//! Windows' own mixer shows is read, a number for each speaker device:
//! no sound is taken in, and no microphone is touched. Nothing runs
//! unless a light goes by the sound.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How often the level is read, and how long after the last use it stops.
const EVERY: Duration = Duration::from_millis(33);
const UNTIL: u64 = 4000;

static RUNNING: AtomicBool = AtomicBool::new(false);
static HEEDED: AtomicU64 = AtomicU64::new(0);

fn now() -> u64 {
    static SINCE: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Said by whoever shows a light that goes by the sound, again and again
/// while they do: the listening begins with the first and ends a few
/// seconds after the last.
pub fn heed() {
    HEEDED.store(now(), Ordering::Relaxed);
    if cfg!(test) || RUNNING.swap(true, Ordering::Relaxed) {
        return;
    }
    if std::thread::Builder::new().name("sound for lights".into()).spawn(listen).is_err() {
        RUNNING.store(false, Ordering::Relaxed);
    }
}

fn listen() {
    let mut ear = breakerbox_cooling::own::Ear::default();
    let mut meters: Vec<breakerbox_audio::Meter> = Vec::new();
    let (mut looked, mut before): (Option<Instant>, Instant) = (None, Instant::now());
    while now().saturating_sub(HEEDED.load(Ordering::Relaxed)) < UNTIL {
        // Speakers come and go: looked over again every few seconds.
        if looked.is_none_or(|at| at.elapsed() > Duration::from_secs(5)) {
            meters = breakerbox_audio::endpoints().unwrap_or_default().iter().filter(|device| device.flow == breakerbox_audio::Flow::Plays).filter_map(breakerbox_audio::Endpoint::meter).collect();
            looked = Some(Instant::now());
        }
        let loud = meters.iter().map(breakerbox_audio::Meter::loud).fold(0.0f32, f32::max);
        let heard = ear.hear(loud, before.elapsed().as_secs_f32());
        before = Instant::now();
        breakerbox_cooling::own::set_sound(Some(heard));
        std::thread::sleep(EVERY);
    }
    breakerbox_cooling::own::set_sound(None);
    RUNNING.store(false, Ordering::Relaxed);
}
