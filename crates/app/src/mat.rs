//! The mouse mat's light, for the engine: Logitech's POWERPLAY, reached
//! through its own receiver.

use crate::engine::Keys;
use breakerbox_core::{MemoryState, StripLights};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_link::TransportError;
use breakerbox_mouse::hidpp::{Channel, Device};
use std::time::{Duration, Instant};

const LOGITECH: u16 = 0x046D;
const POWERPLAY: u16 = 0xC53A;
/// The number the mat itself answers under on its receiver.
pub(crate) const MAT: u8 = 7;
/// The color is sent again this often though it hasn't changed: a mat
/// that was unplugged and put back shows its own lighting until then.
const AGAIN_EVERY: Duration = Duration::from_secs(10);

/// The receiver's two HID++ parts: requests go to the one with
/// twenty-byte reports; a refusal can come back on the seven-byte one.
pub(crate) struct Parts(HidDevice, Option<HidDevice>);

impl Channel for Parts {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
        self.0.write_report(report).map_err(|err| format!("{err:?}"))
    }
    fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
        for part in std::iter::once(&mut self.0).chain(self.1.as_mut()) {
            match part.read_report() {
                Ok(report) => return Ok(Some(report)),
                Err(TransportError::NoAnswer) => {}
                Err(err) => return Err(format!("{err:?}")),
            }
        }
        Ok(None)
    }
    fn clear(&mut self) {
        self.0.flush();
        if let Some(short) = &mut self.1 {
            short.flush();
        }
    }
}

/// The HID++ parts of a Logitech receiver or mouse, where one of that
/// product number is plugged in.
pub(crate) fn parts_of(product: u16) -> Option<Parts> {
    let mut parts: Vec<HidDevice> = find_all(LOGITECH, product).iter().filter_map(|path| HidDevice::open(path).ok()).collect();
    let long = parts.iter().position(|part| part.write_size == 20 && part.read_size == 20)?;
    let long = parts.swap_remove(long);
    let short = parts.iter().position(|part| part.write_size == 7 && part.read_size == 7).map(|short| parts.swap_remove(short));
    Some(Parts(long, short))
}

/// The part that carries twenty-byte reports, by itself: for listening to a mouse's buttons.
pub(crate) fn long_of(product: u16) -> Option<HidDevice> {
    find_all(LOGITECH, product).iter().filter_map(|path| HidDevice::open(path).ok()).find(|part| part.write_size == 20 && part.read_size == 20)
}

fn find() -> Option<Device<Parts>> {
    Some(Device::new(parts_of(POWERPLAY)?, MAT))
}

#[derive(Default)]
struct Real {
    mat: Option<Device<Parts>>,
    shown: Option<([u8; 3], Instant)>,
}

impl Real {
    fn round(&mut self, wanted: Option<[u8; 3]>, held: Option<&str>) -> StripLights {
        let state = match (held, wanted) {
            (Some(app), _) => {
                (self.mat, self.shown) = (None, None);
                MemoryState::HeldBy(app.to_string())
            }
            // The mat can't be told to go back to its own lighting: it
            // is left showing the last color.
            (None, None) => {
                (self.mat, self.shown) = (None, None);
                MemoryState::Off
            }
            (None, Some(color)) => self.show(color),
        };
        StripLights { state }
    }

    fn show(&mut self, color: [u8; 3]) -> MemoryState {
        if self.shown.is_some_and(|(shown, at)| shown == color && at.elapsed() < AGAIN_EVERY) {
            return MemoryState::InCharge;
        }
        if self.mat.is_none() {
            self.mat = find();
        }
        let Some(mat) = self.mat.as_mut() else { return MemoryState::NotFound };
        match mat.light(0, color) {
            Ok(true) => {
                self.shown = Some((color, Instant::now()));
                MemoryState::InCharge
            }
            Ok(false) => MemoryState::NotFound,
            Err(why) => {
                // Unplugged, most likely: looked for again next round.
                (self.mat, self.shown) = (None, None);
                MemoryState::Problem(format!("{why:?}"))
            }
        }
    }
}

/// The mat's light, where there is a mat. Nothing is sent to it until
/// its switch is on.
pub fn open() -> Option<Box<dyn Keys>> {
    find_all(LOGITECH, POWERPLAY).first()?;
    let mut real = Real::default();
    Some(Box::new(crate::behind::Behind::new(breakerbox_core::StripLights { state: breakerbox_core::MemoryState::Off }, move |wanted, held| real.round(wanted, held))))
}
