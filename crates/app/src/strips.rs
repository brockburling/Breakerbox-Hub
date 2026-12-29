//! The light strips, for the engine: the LS100 behind the engine's own
//! words for it.

use crate::engine::Strips;
use breakerbox_core::{MemoryState, StripLights};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_link::TransportError;
use breakerbox_node::keeper::{Keeper, Standing};
use breakerbox_node::{MOST_LIGHTS, Port};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

const CORSAIR: u16 = 0x1B1C;
const LS100: u16 = 0x0C1E;

/// Said while the controller takes messages and answers none.
const SILENT: &str = "The strip controller has stopped answering. Shut down your PC, switch it off at the back for 10 seconds, then start it again.";
/// Between messages to a controller that doesn't answer, so they don't run into each other.
const APART: Duration = Duration::from_millis(4);

/// The controller, and whether it has stopped answering. It is then
/// still sent everything: starting over each time an answer stays away
/// leaves it between two looks, and the strips flash.
struct Usb<W: Wire>(W, Arc<AtomicBool>);

/// The two halves of a message and its answer.
trait Wire: Send {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError>;
    fn answer(&mut self) -> Result<Vec<u8>, TransportError>;
}

impl Wire for HidDevice {
    fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
        // Anything it said before now isn't an answer to this.
        self.flush();
        self.write_report(message)
    }
    fn answer(&mut self) -> Result<Vec<u8>, TransportError> {
        self.read_report()
    }
}

impl<W: Wire> Port for Usb<W> {
    fn exchange(&mut self, message: &[u8; 65]) -> Result<Vec<u8>, String> {
        self.0.send(message).map_err(|err| format!("{err:?}"))?;
        // Once silent, only the message that ends a turn is waited on again.
        const SHOW: u8 = 0x33;
        if self.1.load(Relaxed) && message[1] != SHOW {
            std::thread::sleep(APART);
            return Ok(Vec::new());
        }
        match self.0.answer() {
            // Back again: what it was sent meanwhile may be lost, so it all starts afresh, once.
            Ok(_) if self.1.swap(false, Relaxed) => Err("The strip controller is answering again.".to_string()),
            Ok(answer) => Ok(answer),
            Err(TransportError::NoAnswer) => {
                self.1.store(true, Relaxed);
                Ok(Vec::new())
            }
            Err(err) => Err(format!("{err:?}")),
        }
    }
}

/// The controller's own way in: the one that takes 64-byte messages.
fn find(silent: &Arc<AtomicBool>) -> Option<Usb<HidDevice>> {
    find_all(CORSAIR, LS100).into_iter().filter_map(|path| HidDevice::open(&path).ok()).find(|device| device.write_size == 65).map(|device| Usb(device, silent.clone()))
}

struct Real<F: FnMut() -> Option<Usb<HidDevice>> + Send>(Keeper<Usb<HidDevice>, F>, Arc<AtomicBool>);

impl<F: FnMut() -> Option<Usb<HidDevice>> + Send> Strips for Real<F> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        // Every light the controller could have on it: how long the
        // strips are isn't something it tells.
        let colors = wanted.map(|color| vec![color; MOST_LIGHTS]);
        StripLights {
            state: match self.0.round(colors.as_deref(), held, Instant::now()) {
                Standing::Off => MemoryState::Off,
                Standing::InCharge if self.1.load(Relaxed) => MemoryState::Problem(SILENT.to_string()),
                Standing::InCharge => MemoryState::InCharge,
                Standing::HeldBy(app) => MemoryState::HeldBy(app),
                Standing::NotFound => MemoryState::NotFound,
                Standing::Problem(why) => MemoryState::Problem(why),
            },
        }
    }
}

/// The light strips, where there is a controller for them. Nothing is
/// sent to it until its switch is on.
pub fn open() -> Option<Box<dyn Strips>> {
    find_all(CORSAIR, LS100).first()?;
    // Sending 200 lights takes the controller about 33 ms: done on a
    // thread of its own.
    let silent = Arc::new(AtomicBool::new(false));
    let heard = silent.clone();
    let mut real = Real(Keeper::new(move || find(&heard)), silent);
    Some(Box::new(crate::behind::Behind::new(breakerbox_core::StripLights { state: breakerbox_core::MemoryState::Off }, move |wanted, held| real.round(wanted, held))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A controller that answers or doesn't, and notes what it is sent.
    #[derive(Clone, Default)]
    struct Made {
        sent: Arc<Mutex<Vec<u8>>>,
        mute: Arc<AtomicBool>,
    }

    impl Wire for Made {
        fn send(&mut self, message: &[u8]) -> Result<(), TransportError> {
            self.sent.lock().unwrap().push(message[1]);
            Ok(())
        }
        fn answer(&mut self) -> Result<Vec<u8>, TransportError> {
            if self.mute.load(Relaxed) { Err(TransportError::NoAnswer) } else { Ok(vec![0; 17]) }
        }
    }

    #[test]
    fn a_controller_that_stops_answering_still_gets_whole_looks_and_isnt_started_over() {
        let (made, silent) = (Made::default(), Arc::new(AtomicBool::new(false)));
        made.mute.store(true, Relaxed);
        let (wire, heard, opened) = (made.clone(), silent.clone(), Arc::new(Mutex::new(0)));
        let count = opened.clone();
        let mut keeper = Keeper::new(move || {
            *count.lock().unwrap() += 1;
            Some(Usb(wire.clone(), heard.clone()))
        });
        let (start, look) = (Instant::now(), [[9, 9, 9]; 2]);
        for second in 0..5 {
            assert_eq!(keeper.round(Some(&look), None, start + Duration::from_secs(second)), Standing::InCharge);
        }
        assert!(silent.load(Relaxed));
        assert_eq!(*opened.lock().unwrap(), 1, "started over");
        assert_eq!(made.sent.lock().unwrap().iter().filter(|kind| **kind == 0x38).count(), 2, "taken again and again: the strips flash");
        // It comes back to its senses.
        made.mute.store(false, Relaxed);
        keeper.round(Some(&look), None, start + Duration::from_secs(9));
        assert!(!silent.load(Relaxed));
        made.sent.lock().unwrap().clear();
        assert_eq!(keeper.round(Some(&look), None, start + Duration::from_secs(10)), Standing::InCharge);
        assert_eq!(made.sent.lock().unwrap().iter().filter(|kind| **kind == 0x32).count(), 6, "the color wasn't sent again");
    }
}
