//! The keyboard's lights, for the engine: the K70 PRO behind the
//! engine's own words for it.

use crate::engine::Keys;
use breakerbox_core::{MemoryState, StripLights};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_keyboard::keeper::{Keeper, Standing};
use breakerbox_keyboard::Port;
use breakerbox_link::Transport;
use std::time::Instant;

const CORSAIR: u16 = 0x1B1C;
const K70_PRO: u16 = 0x1BD4;

struct Usb(HidDevice);

impl Port for Usb {
    fn exchange(&mut self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.0.exchange(message).map_err(|err| format!("{err:?}"))
    }
    fn send(&mut self, message: &[u8]) -> Result<(), String> {
        self.0.write_report(message).map_err(|err| format!("{err:?}"))
    }
    fn size(&self) -> usize {
        self.0.write_size
    }
}

/// The keyboard's way in for lighting: its second interface, the one
/// with long messages. The keys themselves are Windows' alone.
fn find() -> Option<Usb> {
    find_all(CORSAIR, K70_PRO).into_iter().filter(|path| path.to_lowercase().contains("mi_01")).filter_map(|path| HidDevice::open(&path).ok()).find(|device| device.write_size > 64).map(Usb)
}

/// The keys with a color of their own, shared with the thread that
/// talks to the keyboard.
type Own = std::sync::Arc<std::sync::Mutex<Vec<(u8, [u8; 3])>>>;

struct Real<F: FnMut() -> Option<Usb> + Send>(Keeper<Usb, F>, Own);

impl<F: FnMut() -> Option<Usb> + Send> Keys for Real<F> {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        let own = self.1.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        let colors = wanted.map(|color| breakerbox_keyboard::layout::colors(color, &own));
        StripLights {
            state: match self.0.round(colors.as_deref(), held, Instant::now()) {
                Standing::Off => MemoryState::Off,
                Standing::InCharge => MemoryState::InCharge,
                Standing::HeldBy(app) => MemoryState::HeldBy(app),
                Standing::NotFound => MemoryState::NotFound,
                Standing::Problem(why) => MemoryState::Problem(why),
            },
        }
    }
}

/// The keyboard's lights, where there is a keyboard Breakerbox can
/// light. Nothing is sent to it until its switch is on.
pub fn open() -> Option<Box<dyn Keys>> {
    find_all(CORSAIR, K70_PRO).first()?;
    // A send takes the keyboard about 16 ms: done on a thread of its own.
    let own = Own::default();
    let mut real = Real(Keeper::new(find), own.clone());
    Some(Box::new(Lit(crate::behind::Behind::new(breakerbox_core::StripLights { state: breakerbox_core::MemoryState::Off }, move |wanted, held| real.round(wanted, held)), own)))
}

/// The keyboard behind its own thread, and the keys' own colors beside
/// it: those are read by that thread at each round.
struct Lit(crate::behind::Behind<StripLights>, Own);

impl Keys for Lit {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        Keys::round(&mut self.0, wanted, held)
    }
    fn own(&mut self, own: Vec<(u8, [u8; 3])>) {
        *self.1.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = own;
    }
}
