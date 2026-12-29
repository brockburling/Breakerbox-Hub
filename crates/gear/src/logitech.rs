//! Logitech's lit gear plugged in by its own cable: keyboards, mice and
//! headsets that speak HID++, as the user's mouse does. Mice behind a
//! receiver, and the mat, have pages of their own.
//!
//! They get the steady color: whether a color sent this way is kept in
//! the device's memory isn't known for each of them, and ten a second
//! could wear it out.

use crate::{Kind, Lit, Wire};
use breakerbox_mouse::hidpp::{Channel, Device};

pub const VENDOR: u16 = 0x046D;
/// The length of the reports it is spoken to with.
pub const REPORT: usize = 20;

struct Over(Box<dyn Wire>);

impl Channel for Over {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
        self.0.write(report)
    }

    fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
        self.0.read()
    }
}

pub struct Logitech {
    device: Device<Over>,
    name: String,
    zones: u8,
    spots: Vec<(f32, f32)>,
}

impl Logitech {
    /// Asks what it is. Only questions are sent.
    pub fn new(name: String, wire: Box<dyn Wire>) -> Result<Logitech, String> {
        let mut device = Device::new(Over(wire), 0xFF);
        let zones = device.light_zones().map_err(|err| format!("{err:?}"))?.filter(|zones| (1..=16).contains(zones)).ok_or("it has no lights Breakerbox can set")?;
        Ok(Logitech { device, name, zones, spots: vec![(0.5, 0.5)] })
    }
}

impl Lit for Logitech {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        let name = self.name.to_lowercase();
        if name.contains("keyboard") { Kind::Keyboard } else if name.contains("headset") { Kind::Headset } else if name.contains("mouse") { Kind::Mouse } else { Kind::Other }
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        500
    }

    fn moves(&self) -> bool {
        false
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        for zone in 0..self.zones {
            self.device.light(zone, colors.first().copied().unwrap_or_default()).map_err(|err| format!("{err:?}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::logitech;

    #[test]
    fn each_zone_gets_the_color_and_gear_without_lights_is_left_alone() {
        let (wire, bench) = logitech(3);
        let mut headset = Logitech::new("G635 Gaming Headset".into(), wire).unwrap();
        assert_eq!((headset.kind(), headset.moves()), (Kind::Headset, false));
        headset.show(&[[5, 6, 7]]).unwrap();
        assert_eq!(bench.shown(), [[5, 6, 7]; 3]);
        assert!(Logitech::new("Plain".into(), logitech(0).0).is_err());
    }
}
