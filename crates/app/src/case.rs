//! Where each fan sits in the picture of the case, and how big it is.
//! Kept in `case.json`. The picture is 640 by 500 units, whatever size it
//! is drawn at.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The picture's size, in its own units.
pub const WIDE: f32 = 640.0;
pub const HIGH: f32 = 500.0;

/// Where a fan lands before the user has moved it: round the case, top
/// first.
const SPOTS: [(f32, f32); 10] =
    [(250.0, 70.0), (390.0, 70.0), (120.0, 200.0), (520.0, 170.0), (520.0, 300.0), (250.0, 420.0), (390.0, 420.0), (120.0, 330.0), (520.0, 420.0), (120.0, 70.0)];

/// Where the processor is, for a fan on an air cooler.
pub const PROCESSOR: (f32, f32) = (320.0, 217.0);
/// What the names of fans added by hand begin with.
const OWN: &str = "own-";

/// Whether this is a fan the user added by hand.
pub fn is_own(serial: &str) -> bool {
    serial.starts_with(OWN)
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    /// The fan's size in millimetres: 120 or 140.
    pub size: u16,
}

impl Place {
    /// How big the fan is drawn, in the picture's units.
    pub fn radius(&self) -> f32 {
        if self.size >= 140 { 56.0 } else { 48.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Layout {
    /// By the fan's serial.
    pub places: BTreeMap<String, Place>,
}

impl Layout {
    /// A missing or unreadable file gives an empty layout.
    pub fn load(dir: &Path) -> Layout {
        std::fs::read_to_string(dir.join("case.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("case.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("case.json"));
        }
        crate::changes::ring();
    }

    /// Gives every one of these fans a place: those that have one keep
    /// it, a new one takes the first spot nothing sits on. True when
    /// something was added.
    ///
    /// With no cooler on the processor (`on_processor` free), the first
    /// new fan goes there: an air cooler's fan.
    pub fn settle(&mut self, serials: &[String], processor_free: bool) -> bool {
        let mut added = false;
        let spots: Vec<(f32, f32)> = processor_free.then_some(PROCESSOR).into_iter().chain(SPOTS).collect();
        for serial in serials {
            if self.places.contains_key(serial) {
                continue;
            }
            let free = spots.iter().find(|spot| self.places.values().all(|place| (place.x - spot.0).hypot(place.y - spot.1) > 60.0));
            let (x, y) = free.copied().unwrap_or((WIDE / 2.0, 110.0));
            self.places.insert(serial.clone(), Place { x, y, size: 120 });
            added = true;
        }
        added
    }

    /// Adds a fan of the user's own (one Breakerbox doesn't reach) and
    /// gives back the name it is kept by.
    pub fn add_own(&mut self, size: u16, processor_free: bool) -> String {
        let number = (1..).find(|number| !self.places.contains_key(&format!("{OWN}{number}"))).unwrap_or(1);
        let serial = format!("{OWN}{number}");
        self.settle(std::slice::from_ref(&serial), processor_free);
        if let Some(place) = self.places.get_mut(&serial) {
            place.size = size;
        }
        serial
    }

    /// Takes a fan of the user's own out again. A fan Breakerbox found
    /// itself stays.
    pub fn remove_own(&mut self, serial: &str) {
        if is_own(serial) {
            self.places.remove(serial);
        }
    }

    /// The fans the user added by hand, with their places.
    pub fn own(&self) -> impl Iterator<Item = (&String, &Place)> {
        self.places.iter().filter(|(serial, _)| is_own(serial))
    }

    /// The fan drawn at this point, the topmost first.
    pub fn at(&self, x: f32, y: f32) -> Option<&str> {
        self.places.iter().find(|(_, place)| (place.x - x).hypot(place.y - y) <= place.radius()).map(|(serial, _)| serial.as_str())
    }

    /// Moves a fan, keeping all of it inside the case.
    pub fn move_to(&mut self, serial: &str, x: f32, y: f32) {
        if let Some(place) = self.places.get_mut(serial) {
            let r = place.radius();
            place.x = x.clamp(40.0 + r, WIDE - 40.0 - r);
            place.y = y.clamp(10.0 + r, HIGH - 20.0 - r);
        }
    }

    /// A fan let go of after a drag that began at `from`: dropped on
    /// another fan, the two swap places; anywhere else it stays, on a
    /// grid of ten.
    pub fn drop_from(&mut self, serial: &str, from: (f32, f32)) {
        let Some(me) = self.places.get(serial).copied() else { return };
        let under = self.places.iter().find(|(other, place)| other.as_str() != serial && (place.x - me.x).hypot(place.y - me.y) < 60.0).map(|(other, place)| (other.clone(), *place));
        match under {
            Some((other, theirs)) => {
                self.places.insert(serial.to_string(), Place { x: theirs.x, y: theirs.y, size: me.size });
                self.places.insert(other, Place { x: from.0, y: from.1, size: theirs.size });
            }
            None => self.move_to(serial, (me.x / 10.0).round() * 10.0, (me.y / 10.0).round() * 10.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fans(count: usize) -> Vec<String> {
        (0..count).map(|fan| format!("FAN-{fan}")).collect()
    }

    #[test]
    fn every_fan_gets_a_place_of_its_own_and_keeps_it() {
        let mut layout = Layout::default();
        assert!(layout.settle(&fans(7), false));
        let places: Vec<Place> = layout.places.values().copied().collect();
        for (one, a) in places.iter().enumerate() {
            for b in &places[one + 1..] {
                assert!((a.x - b.x).hypot(a.y - b.y) > 60.0, "two fans landed on one spot");
            }
        }
        layout.move_to("FAN-3", 300.0, 250.0);
        let moved = layout.places["FAN-3"];
        assert!(!layout.settle(&fans(7), false), "nothing was new");
        assert_eq!(layout.places["FAN-3"], moved);
        assert!(layout.settle(&fans(8), false), "an eighth fan is new");
    }

    #[test]
    fn a_fan_stays_inside_the_case_however_far_it_is_dragged() {
        let mut layout = Layout::default();
        layout.settle(&fans(1), false);
        layout.move_to("FAN-0", -500.0, 9000.0);
        let place = layout.places["FAN-0"];
        assert_eq!((place.x, place.y), (40.0 + 48.0, HIGH - 20.0 - 48.0));
    }

    #[test]
    fn dropped_on_another_fan_the_two_swap_and_keep_their_own_sizes() {
        let mut layout = Layout::default();
        layout.settle(&fans(2), false);
        layout.places.get_mut("FAN-1").unwrap().size = 140;
        let (a, b) = (layout.places["FAN-0"], layout.places["FAN-1"]);
        layout.move_to("FAN-0", b.x + 5.0, b.y - 5.0);
        layout.drop_from("FAN-0", (a.x, a.y));
        assert_eq!(layout.places["FAN-0"], Place { x: b.x, y: b.y, size: 120 });
        assert_eq!(layout.places["FAN-1"], Place { x: a.x, y: a.y, size: 140 });
    }

    #[test]
    fn dropped_on_nothing_it_stays_where_it_was_put() {
        let mut layout = Layout::default();
        layout.settle(&fans(1), false);
        layout.move_to("FAN-0", 303.0, 247.0);
        layout.drop_from("FAN-0", (250.0, 70.0));
        assert_eq!((layout.places["FAN-0"].x, layout.places["FAN-0"].y), (300.0, 250.0));
    }

    #[test]
    fn the_fan_under_the_pointer_is_found_by_its_size() {
        let mut layout = Layout::default();
        layout.settle(&fans(1), false);
        let place = layout.places["FAN-0"];
        assert_eq!(layout.at(place.x + 47.0, place.y), Some("FAN-0"));
        assert_eq!(layout.at(place.x + 50.0, place.y), None);
    }

    #[test]
    fn with_no_cooler_on_the_processor_the_first_fan_goes_there() {
        let mut layout = Layout::default();
        layout.settle(&fans(2), true);
        assert_eq!((layout.places["FAN-0"].x, layout.places["FAN-0"].y), PROCESSOR);
        assert_ne!((layout.places["FAN-1"].x, layout.places["FAN-1"].y), PROCESSOR);
    }

    #[test]
    fn a_fan_added_by_hand_can_be_taken_out_again_and_a_found_one_cannot() {
        let mut layout = Layout::default();
        layout.settle(&fans(1), false);
        let first = layout.add_own(140, false);
        let second = layout.add_own(120, false);
        assert_ne!(first, second);
        assert_eq!((layout.places[&first].size, layout.own().count()), (140, 2));
        layout.remove_own(&first);
        layout.remove_own("FAN-0");
        assert_eq!((layout.own().count(), layout.places.contains_key("FAN-0")), (1, true));
        // The freed name is used again.
        assert_eq!(layout.add_own(120, false), first);
    }

    #[test]
    fn the_layout_comes_back_from_its_file() {
        let dir = std::env::temp_dir().join(format!("breakerbox-case-{}", std::process::id()));
        let mut layout = Layout::default();
        layout.settle(&fans(3), false);
        layout.save(&dir);
        assert_eq!(Layout::load(&dir), layout);
        assert_eq!(Layout::load(&dir.join("nothing-here")), Layout::default());
    }
}
