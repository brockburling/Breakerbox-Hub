//! The graphics card's own fans, for the Cooling page: looked after on a
//! thread of their own for as long as the program runs, window or no
//! window. While a preset is chosen for them their speed follows the
//! card's own temperature along it; otherwise, and whenever anything is
//! in doubt, the card decides for itself. They are handed back to the
//! card when Breakerbox stops.

use breakerbox_nvidia::fans::Fan;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// How the card's fans stand right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardFansNow {
    /// Empty when the PC has no card whose fans can be read.
    pub fans: Vec<Fan>,
    pub celsius: Option<f32>,
    /// The preset the user chose for them, if any, and its points as
    /// last given.
    pub preset: Option<u32>,
    pub points: Vec<(f32, u8)>,
    /// One speed chosen by hand, in percent, in place of a preset.
    pub steady: Option<u8>,
    /// The speed Breakerbox is holding them at; `None` while the card decides.
    pub held_at: Option<u8>,
    /// Why they couldn't be set, the last time that failed.
    pub problem: Option<String>,
}

/// Points (degrees, percent), and whether the fans may stop.
type Before = (Vec<(i32, i32)>, Option<bool>);

#[derive(serde::Serialize, serde::Deserialize, Default, Clone, PartialEq)]
struct Kept {
    #[serde(default)]
    preset: Option<u32>,
    #[serde(default)]
    points: Vec<(f32, u8)>,
    #[serde(default)]
    steady: Option<u8>,
    /// An AMD card's own curve (degrees, percent) and whether its fans
    /// may stop, from before Breakerbox changed it: put back afterwards,
    /// also when the program was cut short.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    before: Option<Before>,
}

fn load(dir: &Path) -> Kept {
    std::fs::read_to_string(dir.join("card-fans.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn save(dir: &Path, kept: &Kept) {
    if let Ok(text) = serde_json::to_string_pretty(kept) {
        let part = dir.join("card-fans.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("card-fans.json"));
        }
        crate::changes::ring();
    }
}

/// The window's hold on the card's fans.
pub struct CardFans {
    now: Arc<Mutex<CardFansNow>>,
    asks: Option<Sender<Kept>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl CardFans {
    /// None at all: a test run touches no card.
    pub fn none() -> CardFans {
        CardFans { now: Arc::default(), asks: None, thread: None }
    }

    /// Made-up fans that do as they are told, for pictures and tests.
    pub fn sample() -> CardFans {
        let now = CardFansNow { fans: vec![Fan { id: 1, rpm: 1450, percent: 45, lowest: 30, highest: 100, by_hand: false }, Fan { id: 2, rpm: 1449, percent: 45, lowest: 30, highest: 100, by_hand: false }], celsius: Some(52.0), ..Default::default() };
        CardFans { now: Arc::new(Mutex::new(now)), asks: None, thread: None }
    }

    pub fn look(&self) -> CardFansNow {
        self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// Holds the fans at one speed, in percent, whatever the temperature.
    pub fn set_steady(&self, percent: u8) {
        self.tell(Kept { preset: None, points: Vec::new(), steady: Some(percent.min(100)), before: None });
    }

    /// Gives the fans a preset (its number and its points), or with
    /// `None` leaves them to the card.
    pub fn set(&self, preset: Option<(u32, Vec<(f32, u8)>)>) {
        self.tell(preset.map_or_else(Kept::default, |(preset, points)| Kept { preset: Some(preset), points, steady: None, before: None }));
    }

    fn tell(&self, kept: Kept) {
        match &self.asks {
            Some(asks) => {
                let _ = asks.send(kept);
            }
            // The made-up ones take it at once.
            None => {
                let mut now = self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                (now.preset, now.points, now.steady) = (kept.preset, kept.points, kept.steady);
                now.held_at = kept.steady;
            }
        }
    }

    /// The real card, looked after from now on.
    #[cfg(windows)]
    pub fn open(dir: PathBuf) -> CardFans {
        let now: Arc<Mutex<CardFansNow>> = Arc::default();
        let (asks, asked) = std::sync::mpsc::channel::<Kept>();
        let told = now.clone();
        let thread = std::thread::Builder::new().name("card fans".into()).spawn(move || real::run(dir, told, asked)).expect("a thread for the graphics card's fans");
        CardFans { now, asks: Some(asks), thread: Some(thread) }
    }

    #[cfg(not(windows))]
    pub fn open(_: PathBuf) -> CardFans {
        CardFans::none()
    }
}

impl Drop for CardFans {
    fn drop(&mut self) {
        // The thread ends, handing the fans back, when nobody can ask it anything.
        self.asks = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(windows)]
mod real {
    use super::{CardFansNow, Kept, load, save};
    use breakerbox_nvidia::Nvapi;
    use breakerbox_nvidia::fans::{Fan, decide};
    use std::path::PathBuf;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    pub fn run(dir: PathBuf, now: Arc<Mutex<CardFansNow>>, asked: Receiver<Kept>) {
        let mut kept = load(&dir);
        let nvapi = Nvapi::load();
        let card = nvapi.as_ref().and_then(|nvapi| nvapi.cards().into_iter().next());
        if card.is_none() && breakerbox_amd::shared().is_some() {
            return amd(&dir, kept, &now, &asked);
        }
        // The speed the fans are held at by Breakerbox, if they are.
        let mut held: Option<u8> = None;
        let mut problem: Option<String> = None;
        loop {
            match asked.recv_timeout(Duration::from_secs(1)) {
                Ok(new) => {
                    if new != kept {
                        kept = new;
                        save(&dir, &kept);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let mut told = CardFansNow { preset: kept.preset, points: kept.points.clone(), steady: kept.steady, ..Default::default() };
            if let (Some(nvapi), Some(card)) = (nvapi.as_ref(), card.as_ref()) {
                told.celsius = nvapi.temperature(card);
                if let Ok(fans) = nvapi.fans(card) {
                    let lowest = fans.iter().map(|fan| fan.lowest).max().unwrap_or(30);
                    let wanted = match kept.steady {
                        _ if fans.is_empty() => None,
                        // One speed by hand: never under what the card allows.
                        Some(percent) => Some(percent.max(lowest)),
                        None if kept.preset.is_some() => decide(&kept.points, told.celsius, lowest, held),
                        None => None,
                    };
                    if wanted != held {
                        match nvapi.set_fans(card, wanted) {
                            Ok(()) => (held, problem) = (wanted, None),
                            Err(number) => {
                                problem = Some(format!("The card refused ({number})."));
                                // In doubt, the card decides.
                                if nvapi.set_fans(card, None).is_ok() {
                                    held = None;
                                }
                            }
                        }
                    }
                    told.fans = fans;
                }
            }
            (told.held_at, told.problem) = (held, problem.clone());
            *now.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = told;
        }
        // Stopping: the card has its fans back.
        if let (Some(nvapi), Some(card), true) = (nvapi.as_ref(), card.as_ref(), held.is_some()) {
            let _ = nvapi.set_fans(card, None);
        }
    }

    /// An AMD card: it is given a curve once and follows it by itself.
    fn amd(dir: &std::path::Path, mut kept: Kept, now: &Mutex<CardFansNow>, asked: &Receiver<Kept>) {
        let mut problem: Option<String> = None;
        // What it was last given: `None` until the first round.
        let mut given: Option<Option<Vec<(f32, u8)>>> = None;
        loop {
            match asked.recv_timeout(Duration::from_secs(1)) {
                Ok(new) => {
                    let new = Kept { before: kept.before.clone(), ..new };
                    if new != kept {
                        kept = new;
                        save(dir, &kept);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            let Some(card) = breakerbox_amd::shared() else { return };
            let wanted = match (kept.steady, kept.preset) {
                (Some(percent), _) => Some(vec![(0.0, percent), (100.0, percent)]),
                (None, Some(_)) => Some(kept.points.clone()),
                (None, None) => None,
            };
            if given.as_ref() != Some(&wanted) {
                let done = match &wanted {
                    Some(points) => {
                        // Noted before anything is changed.
                        if kept.before.is_none() {
                            kept.before = card.curve(0).ok().map(|curve| (curve.points, curve.may_stop));
                            save(dir, &kept);
                        }
                        card.shape(0, points).and_then(|curve| card.set_curve(0, &curve))
                    }
                    None => put_back(&card, dir, &mut kept),
                };
                problem = done.err().map(|number| format!("The card refused ({number})."));
                if problem.is_some() {
                    // In doubt, what the card had.
                    let _ = put_back(&card, dir, &mut kept);
                }
                given = Some(wanted.clone());
            }
            let state = card.now(0);
            let mut told = CardFansNow { preset: kept.preset, points: kept.points.clone(), steady: kept.steady, celsius: state.celsius, problem: problem.clone(), ..Default::default() };
            if let (Some(rpm), Ok((lowest, highest))) = (state.rpm, card.limits(0)) {
                // The card says how fast they turn, not what it asked of them: that is worked out from the curve it follows.
                let line: Vec<(f32, f32)> = card.curve(0).map(|curve| curve.points.iter().map(|(celsius, speed)| (*celsius as f32, *speed as f32)).collect()).unwrap_or_default();
                let percent = if rpm == 0 { 0 } else { state.celsius.and_then(|celsius| breakerbox_amd::speed_at(&line, celsius)).unwrap_or(0.0).round() as u8 };
                let ours = kept.before.is_some();
                told.fans = vec![Fan { id: 1, rpm, percent, lowest, highest, by_hand: ours }];
                told.held_at = (ours && rpm > 0).then_some(percent);
            }
            drop(card);
            *now.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = told;
        }
        if let Some(card) = breakerbox_amd::shared() {
            let _ = put_back(&card, dir, &mut kept);
        }
    }

    /// The card's own curve again, as it was before Breakerbox changed it.
    fn put_back(card: &breakerbox_amd::Amd, dir: &std::path::Path, kept: &mut Kept) -> Result<(), i32> {
        let Some((points, may_stop)) = kept.before.clone() else { return Ok(()) };
        card.set_curve(0, &breakerbox_amd::FanCurve { points, may_stop })?;
        kept.before = None;
        save(dir, kept);
        Ok(())
    }
}
