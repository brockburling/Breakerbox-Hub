//! Lighting effects the user made, kept under their names in
//! `effects.json`, and the ready ones to start from.

use breakerbox_core::{LightLayer, OwnBeat, OwnDoes, OwnEffect, OwnFollow, OwnPath};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The most kept.
pub const MOST: usize = 24;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Made {
    pub all: Vec<LightLayer>,
}

impl Made {
    /// A missing or unreadable file gives none.
    pub fn load(dir: &Path) -> Made {
        std::fs::read_to_string(dir.join("effects.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("effects.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("effects.json"));
        }
        crate::changes::ring();
    }

    /// Keeps an effect under its name. `was` is the name it had when it
    /// was opened: it is changed where it stands, name and all. One of
    /// the same name that isn't it keeps its own: the new one gets a number.
    /// Returns the name it is kept under; `None` when there is no room.
    pub fn keep(&mut self, mut effect: LightLayer, was: Option<&str>) -> Option<String> {
        let place = was.and_then(|was| self.all.iter().position(|has| has.name == was));
        if place.is_none() && self.all.len() >= MOST {
            return None;
        }
        let asked = match effect.name.trim() {
            "" => "My effect".to_string(),
            name => name.to_string(),
        };
        let taken = |name: &str| self.all.iter().enumerate().any(|(at, has)| Some(at) != place && has.name.eq_ignore_ascii_case(name));
        let name = std::iter::once(asked.clone()).chain((2..).map(|number| format!("{asked} {number}"))).find(|name| !taken(name))?;
        effect.name = name.clone();
        effect.on = true;
        effect.covers.clear();
        match place {
            Some(place) => self.all[place] = effect,
            None => self.all.push(effect),
        }
        Some(name)
    }

    pub fn remove(&mut self, name: &str) {
        self.all.retain(|has| has.name != name);
    }
}

/// The ready ones the maker offers to start from, each showing a
/// different part of what a made effect can do.
pub fn starters() -> Vec<LightLayer> {
    let made = |name: &str, seconds: f32, colors: &[(u16, [u8; 3])], own: OwnEffect| LightLayer {
        name: name.to_string(),
        on: true,
        colors: colors.iter().map(|(at, [r, g, b])| (*at, [*r, *g, *b, 255])).collect(),
        millis: (seconds * 1000.0) as u32,
        brightness: 100,
        width: 100,
        own: Some(own),
        ..LightLayer::default()
    };
    let own = OwnEffect::default();
    vec![
        made("Comet", 1.6, &[(0, [190, 240, 255]), (300, [0, 170, 255]), (1000, [60, 0, 255])], OwnEffect { path: OwnPath::Around, beat: OwnBeat::Trail, ..own }),
        made("Aurora", 14.0, &[(0, [0, 255, 140]), (350, [0, 190, 220]), (700, [130, 40, 255])], OwnEffect { path: OwnPath::Across, ..own }),
        made("Lava", 7.0, &[(0, [255, 40, 0]), (400, [255, 130, 0]), (750, [120, 0, 0])], OwnEffect { path: OwnPath::Outward, ..own }),
        made("Starlight", 2.4, &[(0, [255, 255, 255]), (500, [110, 150, 255])], OwnEffect { path: OwnPath::Scattered, beat: OwnBeat::Twinkle, ..own }),
        LightLayer { reverse: true, ..made("Sound meter", 4.0, &[(0, [0, 220, 110]), (550, [255, 210, 0]), (1000, [255, 30, 60])], OwnEffect { path: OwnPath::Down, follow: OwnFollow::Sound, does: OwnDoes::Fill, ..own }) },
        made("GPU heat", 4.0, &[(0, [0, 110, 255]), (500, [0, 230, 120]), (1000, [255, 30, 0])], OwnEffect { follow: OwnFollow::Gpu, does: OwnDoes::Color, ..own }),
    ]
}

/// Where a new one begins when it starts from nothing.
pub fn blank(color: [u8; 3]) -> LightLayer {
    LightLayer { name: "My effect".to_string(), on: true, colors: vec![(0, [color[0], color[1], color[2], 255]), (500, [0, 90, 255, 255])], millis: 4000, brightness: 100, width: 100, own: Some(OwnEffect { path: OwnPath::Across, ..OwnEffect::default() }), ..LightLayer::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_is_kept_changed_where_it_stands_and_never_over_another() {
        let mut made = Made::default();
        assert_eq!(made.keep(blank([255, 0, 0]), None).as_deref(), Some("My effect"));
        assert_eq!(made.keep(blank([0, 255, 0]), None).as_deref(), Some("My effect 2"), "a second of the same name is numbered");
        let renamed = LightLayer { name: " Night ".into(), millis: 900, covers: vec!["memory".into()], ..blank([1, 2, 3]) };
        assert_eq!(made.keep(renamed, Some("My effect")).as_deref(), Some("Night"));
        assert_eq!((made.all.len(), made.all[0].millis, made.all[0].covers.len()), (2, 900, 0));
        let empty = LightLayer { name: "  ".into(), ..blank([1, 2, 3]) };
        assert_eq!(made.keep(empty, None).as_deref(), Some("My effect"));
        made.remove("Night");
        assert_eq!(made.all.len(), 2);
        while made.all.len() < MOST {
            made.keep(blank([0; 3]), None);
        }
        assert_eq!(made.keep(blank([0; 3]), None), None);
        assert!(made.keep(blank([9; 3]), Some("My effect 2")).is_some(), "a full list still takes a change");
    }

    #[test]
    fn they_come_back_from_their_file() {
        let dir = std::env::temp_dir().join(format!("breakerbox-made-{}", std::process::id()));
        let mut made = Made::default();
        for starter in starters() {
            made.keep(starter, None);
        }
        made.save(&dir);
        assert_eq!(Made::load(&dir), made);
        std::fs::write(dir.join("effects.json"), "not json").unwrap();
        assert_eq!(Made::load(&dir), Made::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
