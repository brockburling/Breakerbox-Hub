//! Boxes of fans that aren't Corsair's iCUE LINK hub, for the engine:
//! NZXT's coolers and fan controllers, and Corsair's Commander Pro and
//! Commander Core family. A `Cooler` like the one for the hub, and the
//! choice between them by what is plugged in. The device is listened to
//! on a thread of its own, since some say how they are doing only twice
//! a second.

use crate::engine::Cooler;
use breakerbox_cooling::keeper::{Lights, Reads, STEADY_FAN, STEADY_PUMP};
use breakerbox_cooling::{Curve, FanSetting, Follows, Now, Rule, target};
use breakerbox_core::{Cooling, CoolingState, FanInfo};
use breakerbox_gear::Turns;
use breakerbox_gear::nzxt::Turning;
use breakerbox_link::Kind;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How the serial of everything on such a box starts, by its maker.
const STARTS: [&str; 2] = ["nzxt:", "corsair:"];
/// This many times running without a word, and it is looked for afresh.
const MISSES: u8 = 6;
/// What the lights of a box go by in the lighting.
pub const LIGHTS_KEY: &str = "box:lights";

/// Whether a fan or pump is on such a box, going by its serial.
pub fn on_box(serial: &str) -> bool {
    STARTS.iter().any(|start| serial.starts_with(start))
}

/// Opens the box that is plugged in: what its fans go by, and itself.
pub type Opener = Box<dyn FnMut() -> Option<(String, Box<dyn Turns>)> + Send>;

#[derive(Default)]
struct State {
    /// What its fans go by ("nzxt:3008"), while there is one.
    here: Option<String>,
    all: Vec<Turning>,
    liquid: Option<f32>,
    /// The speed each place is to have.
    wanted: BTreeMap<u8, u8>,
}

struct Shared {
    state: Mutex<State>,
    stop: AtomicBool,
    /// Colors for the lights it has itself, waiting to be sent, and word that there are some.
    colors: Mutex<Option<Vec<[u8; 3]>>>,
    rung: Condvar,
    /// Its name, and how many lights each of its ports has.
    lights: (String, Vec<usize>),
}

impl Shared {
    fn new(state: State, lights: (String, Vec<usize>)) -> Shared {
        Shared { state: Mutex::new(state), stop: AtomicBool::new(false), colors: Mutex::new(None), rung: Condvar::new(), lights }
    }

    fn held(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// The box being run right now, for its lights.
static RUNNING: Mutex<Option<Arc<Shared>>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<Arc<Shared>>> {
    RUNNING.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The lights of the box being run, where it has lights that can only
/// be lit through it (a Commander Core's): a device like any other to
/// the lighting, for as long as the box is run.
pub fn lights() -> Option<Box<dyn breakerbox_gear::Lit>> {
    let shared = running().clone().filter(|shared| !shared.lights.1.is_empty() && !shared.stop.load(Relaxed))?;
    // Each port's lights in a row of their own, the ports side by side.
    let ports = shared.lights.1.len();
    let spots = shared.lights.1.iter().enumerate().flat_map(|(port, count)| (0..*count).map(move |light| ((port as f32 + (light as f32 + 0.5) / *count as f32) / ports as f32, 0.5))).collect();
    Some(Box::new(BoxLights { name: shared.lights.0.clone(), spots, shared }))
}

/// Whether those lights are there to be lit right now.
pub fn lights_here() -> bool {
    running().as_ref().is_some_and(|shared| !shared.lights.1.is_empty() && !shared.stop.load(Relaxed))
}

struct BoxLights {
    name: String,
    spots: Vec<(f32, f32)>,
    shared: Arc<Shared>,
}

impl breakerbox_gear::Lit for BoxLights {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> breakerbox_gear::Kind {
        breakerbox_gear::Kind::Hub
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    /// Left for the thread that has the box, which sends them between its other work.
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        if self.shared.stop.load(Relaxed) {
            return Err("its fans aren't run by Breakerbox anymore".into());
        }
        *self.shared.colors.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(colors.to_vec());
        self.shared.rung.notify_all();
        Ok(())
    }
}

/// Listens to the device and gives it its speeds and colors, until told to stop.
fn keep(mut fans: Box<dyn Turns>, shared: &Shared) {
    let (mut given, mut misses) = (BTreeMap::<u8, u8>::new(), 0u8);
    let pace = Duration::from_millis(fans.pace());
    let mut listened: Option<Instant> = None;
    while !shared.stop.load(Relaxed) {
        if listened.is_none_or(|at| at.elapsed() >= pace) {
            listened = Some(Instant::now());
            let heard = {
                let _listening = crate::log::doing(&format!("listening to {}", fans.name()), Duration::from_secs(3));
                fans.listen()
            };
            if let Err(why) = &heard {
                crate::log::stands("cooling box", &format!("{} isn't answering: {why}", fans.name()));
            }
            let heard = heard.is_ok() && fans.turning().iter().any(|one| one.rpm.is_some());
            misses = if heard { 0 } else { misses + 1 };
            if misses >= MISSES {
                break;
            }
            let wanted = {
                let mut state = shared.held();
                (state.all, state.liquid) = (fans.turning().to_vec(), fans.liquid());
                state.wanted.clone()
            };
            // Only a change is sent.
            for (place, percent) in wanted {
                if given.get(&place) != Some(&percent) && fans.set(place, percent).is_ok() {
                    given.insert(place, percent);
                }
            }
        }
        // Its own lights, as soon as there are colors for them; else asleep until the next listen.
        let waiting = shared.colors.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let left = pace.saturating_sub(listened.map_or(pace, |at| at.elapsed())).max(Duration::from_millis(5));
        let mut waiting = if waiting.is_none() { shared.rung.wait_timeout(waiting, left).map_or_else(|poisoned| poisoned.into_inner().0, |woken| woken.0) } else { waiting };
        let colors = waiting.take();
        drop(waiting);
        if let Some(colors) = colors {
            let _ = fans.show(&colors);
        }
    }
    crate::log::say("cooling", &format!("{} is let go of", fans.name()));
    fans.leave_safe();
    shared.stop.store(true, Relaxed);
    *shared.held() = State::default();
}

/// Such a box in Breakerbox's charge.
struct Keeper {
    open: Opener,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
    last: BTreeMap<String, u8>,
    looked: Option<Instant>,
}

impl Keeper {
    fn let_go(&mut self) {
        self.shared.stop.store(true, Relaxed);
        self.shared.rung.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        let mut running = running();
        if running.as_ref().is_some_and(|has| Arc::ptr_eq(has, &self.shared)) {
            *running = None;
        }
        drop(running);
        self.last.clear();
        self.looked = None;
    }

    /// Whether there is one, opening it where it is new.
    fn here(&mut self) -> bool {
        if self.shared.held().here.is_some() {
            return true;
        }
        if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(4)) {
            return false;
        }
        self.let_go();
        self.looked = Some(Instant::now());
        let Some((start, fans)) = (self.open)() else { return false };
        crate::log::say("cooling", &format!("running the fans on {} ({start}): {} fans and pumps, {} lights", fans.name(), fans.turning().len(), fans.lights().iter().sum::<usize>()));
        let shared = Arc::new(Shared::new(State { here: Some(start), all: fans.turning().to_vec(), ..State::default() }, (fans.name().to_string(), fans.lights().to_vec())));
        self.shared = shared.clone();
        *running() = Some(shared.clone());
        self.thread = std::thread::Builder::new().name("fan box".into()).spawn(move || keep(fans, &shared)).ok();
        self.thread.is_some()
    }

    fn round(&mut self, settings: &[FanSetting], reads: &Reads) -> Cooling {
        let mut state = self.shared.held();
        let start = state.here.clone().unwrap_or_default();
        let mut fans = Vec::new();
        for (at, one) in state.all.clone().into_iter().enumerate() {
            // Nothing plugged in there.
            if one.rpm.is_none() && !one.pump {
                continue;
            }
            let serial = format!("{start}:{}", one.place);
            let kind = if one.pump { Kind::Cooler } else { Kind::Fan };
            let own = settings.iter().find(|setting| setting.serial == serial).cloned();
            let setting = own.unwrap_or_else(|| {
                let percent = if one.pump { STEADY_PUMP } else { STEADY_FAN };
                FanSetting { serial: serial.clone(), rules: vec![Rule { follows: Follows::Fixed(percent), curve: Curve::new(Vec::new()) }], tuning: Default::default() }
            });
            let now = Now { gpu: reads.gpu, cpu: reads.cpu, coolant: state.liquid, own_probe: state.liquid.filter(|_| one.pump), load: reads.load };
            let percent = target(&setting, kind, &now, self.last.get(&serial).copied());
            state.wanted.insert(one.place, percent);
            self.last.insert(serial.clone(), percent);
            fans.push(FanInfo { channel: at as u8 + 1, pump: one.pump, serial, name: None, rules: Vec::new(), preset: None, rpm: one.rpm, celsius: state.liquid.filter(|_| one.pump), percent: Some(percent), note: None });
        }
        let state_now = if fans.is_empty() { CoolingState::NotAnswering } else { CoolingState::InCharge };
        Cooling { fans, coolant: state.liquid, ..Cooling::only(state_now) }
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.let_go();
    }
}

/// Corsair's iCUE LINK hub where there is one; another box of fans where there isn't.
pub struct Either {
    hub: Box<dyn Cooler>,
    nzxt: Keeper,
    /// Whether NZXT CAM is running.
    cam: Box<dyn FnMut() -> bool + Send>,
    /// Whose box is plugged in, by the maker's number, if any: asked while another program may have it.
    whose: Box<dyn FnMut() -> Option<u16> + Send>,
}

impl Either {
    pub fn new(hub: Box<dyn Cooler>, open: Opener, cam: impl FnMut() -> bool + Send + 'static, whose: impl FnMut() -> Option<u16> + Send + 'static) -> Either {
        let nzxt = Keeper { open, shared: Arc::new(Shared::new(State::default(), Default::default())), thread: None, last: BTreeMap::new(), looked: None };
        Either { hub, nzxt, cam: Box::new(cam), whose: Box::new(whose) }
    }
}

impl Cooler for Either {
    fn round(&mut self, wanted: bool, holder: Option<&str>, settings: &[FanSetting], reads: &Reads) -> Cooling {
        let hub = self.hub.round(wanted, holder, settings, reads);
        if hub.state != CoolingState::NoHub {
            if self.nzxt.thread.is_some() {
                self.nzxt.let_go();
                self.nzxt.shared.held().here = None;
            }
            return hub;
        }
        // Its maker's own app has it: NZXT CAM, or iCUE for a Commander. Said only where there is one to have.
        let cam = (self.cam)();
        if cam || holder.is_some() {
            let whose = (self.whose)();
            let app = match whose {
                Some(breakerbox_gear::nzxt::VENDOR) if cam => Some("NZXT CAM".to_string()),
                Some(breakerbox_gear::commander::VENDOR) => holder.map(str::to_string),
                _ => None,
            };
            if let Some(app) = app {
                self.nzxt.let_go();
                self.nzxt.shared.held().here = None;
                return Cooling::only(CoolingState::HeldBy(app));
            }
            if whose.is_none() {
                return hub;
            }
        }
        if self.nzxt.here() { self.nzxt.round(settings, reads) } else { hub }
    }

    fn show(&mut self, serial: Option<&str>) {
        self.hub.show(serial);
    }

    fn lights(&mut self, lights: &Lights) {
        self.hub.lights(lights);
    }

    fn paint(&mut self) -> bool {
        self.hub.paint()
    }

    fn speeds(&mut self) -> Vec<(String, u16)> {
        self.hub.speeds()
    }

    fn colors_sent(&self) -> u32 {
        self.hub.colors_sent()
    }

    fn troubles(&self) -> (u32, u32) {
        self.hub.troubles()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_gear::nzxt::Nzxt;
    use breakerbox_gear::pretend::repeating;

    struct NoHub;
    impl Cooler for NoHub {
        fn round(&mut self, wanted: bool, _: Option<&str>, _: &[FanSetting], _: &Reads) -> Cooling {
            Cooling::only(if wanted { CoolingState::NoHub } else { CoolingState::Off })
        }
        fn show(&mut self, _: Option<&str>) {}
        fn lights(&mut self, _: &Lights) {}
    }

    #[test]
    fn a_pretend_kraken_is_run_without_a_corsair_hub_and_left_safe() {
        let mut report = vec![0u8; 64];
        (report[0], report[1], report[15]) = (0x75, 0x01, 35);
        report[17..19].copy_from_slice(&2000u16.to_le_bytes());
        report[23..25].copy_from_slice(&700u16.to_le_bytes());
        let (wire, bench) = repeating(&report);
        let mut wire = Some(wire);
        let running = Arc::new(AtomicBool::new(false));
        let cam = running.clone();
        let mut cooler = Either::new(Box::new(NoHub), Box::new(move || Some(("nzxt:3008".to_string(), Box::new(Nzxt::new(0x3008, wire.take()?).ok()?) as Box<dyn Turns>))), move || cam.load(Relaxed), || Some(breakerbox_gear::nzxt::VENDOR));
        let fan = FanSetting { serial: "nzxt:3008:1".into(), rules: vec![Rule { follows: Follows::Gpu, curve: Curve::new(vec![(40.0, 30), (80.0, 90)]) }], tuning: Default::default() };
        let reads = Reads { gpu: Some(60.0), ..Reads::default() };
        let began = Instant::now();
        let cooling = loop {
            let cooling = cooler.round(true, None, std::slice::from_ref(&fan), &reads);
            let told = bench.written().iter().any(|sent| sent[..5] == [0x72, 2, 0, 0, 60]);
            if told || began.elapsed() > Duration::from_secs(5) {
                break cooling;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        assert_eq!((cooling.state, cooling.coolant), (CoolingState::InCharge, Some(35.0)));
        assert_eq!(cooling.fans.iter().map(|fan| (fan.pump, fan.rpm, fan.percent)).collect::<Vec<_>>(), [(true, Some(2000), Some(70)), (false, Some(700), Some(60))]);
        // Its own app comes up: let go of, at speeds that are safe alone.
        running.store(true, Relaxed);
        assert_eq!(cooler.round(true, None, &[], &reads).state, CoolingState::HeldBy("NZXT CAM".into()));
        let sent = bench.written();
        assert_eq!((&sent[sent.len() - 2][..5], &sent[sent.len() - 1][..5]), (&[0x72, 1, 0, 0, 80][..], &[0x72, 2, 0, 0, 60][..]));
    }
}
