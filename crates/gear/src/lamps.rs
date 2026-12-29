//! Lit devices that follow the USB standard for them ("LampArray", HID
//! usage page 0x59, chapter 26 of the HID Usage Tables): what Windows
//! calls Dynamic Lighting. One way of speaking for every maker that
//! follows it, and each device says where its lights sit.

use crate::{Kind, Lit, Wire};

pub const USAGE_PAGE: u16 = 0x59;
/// More lights than this isn't believed.
const MOST: usize = 1024;
/// Lights in one message, as the standard's own example has it.
const AT_ONCE: usize = 8;

/// The number each of the standard's reports has on a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reports {
    pub attributes: u8,
    pub request: u8,
    pub response: u8,
    pub update: u8,
    pub control: u8,
}

impl Reports {
    /// From the report number of each of the standard's parts, by the part's usage.
    pub fn from_parts(parts: &[(u16, u8)]) -> Option<Reports> {
        let of = |usage: u16| parts.iter().find(|(has, _)| *has == usage).map(|(_, number)| *number);
        Some(Reports { attributes: of(0x02)?, request: of(0x20)?, response: of(0x22)?, update: of(0x50)?, control: of(0x70)? })
    }
}

pub struct Lamps {
    wire: Box<dyn Wire>,
    reports: Reports,
    name: String,
    kind: Kind,
    spots: Vec<(f32, f32)>,
    pace: u64,
    ours: bool,
}

fn number(bytes: &[u8], at: usize) -> i32 {
    bytes.get(at..at + 4).map_or(0, |part| i32::from_le_bytes([part[0], part[1], part[2], part[3]]))
}

impl Lamps {
    /// Asks the device for its lights. Only questions are sent.
    pub fn new(name: String, reports: Reports, mut wire: Box<dyn Wire>) -> Result<Lamps, String> {
        let said = wire.get_feature(reports.attributes, 23)?;
        let count = usize::from(u16::from_le_bytes([*said.get(1).unwrap_or(&0), *said.get(2).unwrap_or(&0)]));
        if count == 0 || count > MOST {
            return Err(format!("it says it has {count} lights"));
        }
        let (wide, high) = (number(&said, 3).max(1) as f32, number(&said, 7).max(1) as f32);
        let kind = match number(&said, 15) {
            1 => Kind::Keyboard,
            2 => Kind::Mouse,
            _ => Kind::Other,
        };
        // Its own least time between updates, in millionths of a second.
        let pace = (number(&said, 19).max(0) as u64 / 1000).clamp(33, 1000);
        let mut spots = Vec::with_capacity(count);
        for lamp in 0..count as u16 {
            let [low, top] = lamp.to_le_bytes();
            wire.set_feature(&[reports.request, low, top])?;
            let said = wire.get_feature(reports.response, 29)?;
            spots.push(((number(&said, 3) as f32 / wide).clamp(0.0, 1.0), (number(&said, 7) as f32 / high).clamp(0.0, 1.0)));
        }
        Ok(Lamps { wire, reports, name, kind, spots, pace, ours: false })
    }
}

impl Lit for Lamps {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn pace(&self) -> u64 {
        self.pace
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        // Until it is told otherwise it runs a look of its own.
        if !self.ours {
            self.wire.set_feature(&[self.reports.control, 0])?;
            self.ours = true;
        }
        let groups = colors.len().div_ceil(AT_ONCE);
        for (group, part) in colors.chunks(AT_ONCE).enumerate() {
            let mut bytes = vec![0u8; 3 + AT_ONCE * 2 + AT_ONCE * 4];
            // The last message says the look is whole: the device then shows all of it at once.
            (bytes[0], bytes[1], bytes[2]) = (self.reports.update, part.len() as u8, u8::from(group + 1 == groups));
            for (place, [red, green, blue]) in part.iter().enumerate() {
                let lamp = ((group * AT_ONCE + place) as u16).to_le_bytes();
                bytes[3 + place * 2..5 + place * 2].copy_from_slice(&lamp);
                let at = 3 + AT_ONCE * 2 + place * 4;
                bytes[at..at + 4].copy_from_slice(&[*red, *green, *blue, 255]);
            }
            if let Err(why) = self.wire.set_feature(&bytes) {
                self.ours = false;
                return Err(why);
            }
        }
        Ok(())
    }

    fn let_go(&mut self) {
        if std::mem::take(&mut self.ours) {
            let _ = self.wire.set_feature(&[self.reports.control, 1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::{LAMP_REPORTS, lamp_array};

    #[test]
    fn a_device_says_where_its_lights_are_and_shows_what_it_is_told() {
        let (wire, bench) = lamp_array(1, 20);
        let mut lamps = Lamps::new("Pretend keyboard".into(), LAMP_REPORTS, wire).unwrap();
        assert_eq!((lamps.kind(), lamps.spots().len(), lamps.pace()), (Kind::Keyboard, 20, 33));
        assert!((lamps.spots()[0].0, lamps.spots()[0].1) == (0.0, 0.0) && (lamps.spots()[9].0 - 1.0).abs() < 0.01 && lamps.spots()[10].1 > 0.9);
        let colors: Vec<[u8; 3]> = (0..20).map(|lamp| [lamp, 100, 200 - lamp]).collect();
        assert!(bench.own_look(), "nothing is changed by looking");
        lamps.show(&colors).unwrap();
        assert_eq!((bench.shown(), bench.own_look()), (colors, false));
        lamps.let_go();
        assert!(bench.own_look());
    }

    #[test]
    fn the_reports_are_found_by_their_parts_and_nonsense_is_refused() {
        assert_eq!(Reports::from_parts(&[(0x02, 1), (0x20, 2), (0x22, 3), (0x50, 4), (0x60, 5), (0x70, 6)]), Some(Reports { attributes: 1, request: 2, response: 3, update: 4, control: 6 }));
        assert_eq!(Reports::from_parts(&[(0x02, 1)]), None);
        assert!(Lamps::new("Empty".into(), LAMP_REPORTS, lamp_array(1, 0).0).is_err());
    }
}
