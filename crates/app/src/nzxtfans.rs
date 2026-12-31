//! NZXT's coolers and fan controllers, for the engine: a `Cooler` like
//! the one for Corsair's hub, and the choice between the two by what is
//! plugged in. The device is listened to on a thread of its own, since
//! it says how it is doing only twice a second.

use crate::engine::Cooler;
use breakerbox_cooling::keeper::{Lights, Reads, STEADY_FAN, STEADY_PUMP};
use breakerbox_cooling::{Curve, FanSetting, Follows, Now, Rule, target};
use breakerbox_core::{Cooling, CoolingState, FanInfo};
use breakerbox_gear::nzxt::{Nzxt, Turning};
use breakerbox_link::Kind;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How the serial of everything on NZXT gear starts.
pub const NZXT: &str = "nzxt:";
/// This many times running without a word, and it is looked for afresh.
const MISSES: u8 = 6;

pub type Opener = Box<dyn FnMut() -> Option<(u16, Nzxt)> + Send>;

#[derive(Default)]
struct State {
    here: Option<u16>,
    all: Vec<Turning>,
    liquid: Option<f32>,
    /// The speed each place is to have.
    wanted: BTreeMap<u8, u8>,
}

struct Shared {
    state: Mutex<State>,
    stop: AtomicBool,
}

impl Shared {
    fn held(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// Listens to the device and gives it its speeds, until told to stop.
fn keep(mut nzxt: Nzxt, shared: &Shared) {
    let (mut given, mut misses) = (BTreeMap::<u8, u8>::new(), 0u8);
    while !shared.stop.load(Relaxed) {
        let heard = nzxt.listen().is_ok() && nzxt.turning().iter().any(|one| one.rpm.is_some());
        misses = if heard { 0 } else { misses + 1 };
        if misses >= MISSES {
            break;
        }
        let wanted = {
            let mut state = shared.held();
            (state.all, state.liquid) = (nzxt.turning().to_vec(), nzxt.liquid);
            state.wanted.clone()
        };
        // Only a change is sent.
        for (place, percent) in wanted {
            if given.get(&place) != Some(&percent) && nzxt.set(place, percent).is_ok() {
                given.insert(place, percent);
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    nzxt.leave_safe();
    *shared.held() = State::default();
}

/// NZXT gear in Breakerbox's charge.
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
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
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
        let Some((pid, nzxt)) = (self.open)() else { return false };
        let shared = Arc::new(Shared { state: Mutex::new(State { here: Some(pid), all: nzxt.turning().to_vec(), ..State::default() }), stop: AtomicBool::new(false) });
        self.shared = shared.clone();
        self.thread = std::thread::Builder::new().name("nzxt".into()).spawn(move || keep(nzxt, &shared)).ok();
        self.thread.is_some()
    }

    fn round(&mut self, settings: &[FanSetting], reads: &Reads) -> Cooling {
        let mut state = self.shared.held();
        let pid = state.here.unwrap_or_default();
        let mut fans = Vec::new();
        for (at, one) in state.all.clone().into_iter().enumerate() {
            // Nothing plugged in there.
            if one.rpm.is_none() && !one.pump {
                continue;
            }
            let serial = format!("{NZXT}{pid:04x}:{}", one.place);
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

/// Corsair's hub where there is one; NZXT's gear where there isn't.
pub struct Either {
    hub: Box<dyn Cooler>,
    nzxt: Keeper,
    /// Whether NZXT CAM is running.
    cam: Box<dyn FnMut() -> bool + Send>,
}

impl Either {
    pub fn new(hub: Box<dyn Cooler>, open: Opener, cam: impl FnMut() -> bool + Send + 'static) -> Either {
        let nzxt = Keeper { open, shared: Arc::new(Shared { state: Mutex::default(), stop: AtomicBool::new(false) }), thread: None, last: BTreeMap::new(), looked: None };
        Either { hub, nzxt, cam: Box::new(cam) }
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
        if (self.cam)() {
            // Its own app has it. Said only where there is one to have.
            let had = self.nzxt.thread.is_some();
            self.nzxt.let_go();
            self.nzxt.shared.held().here = None;
            return if had || breakerbox_gear::nzxt_here() { Cooling::only(CoolingState::HeldBy("NZXT CAM".into())) } else { hub };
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
        let mut cooler = Either::new(Box::new(NoHub), Box::new(move || Some((0x3008, Nzxt::new(0x3008, wire.take()?).ok()?))), move || cam.load(Relaxed));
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
