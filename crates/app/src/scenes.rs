//! Lighting scenes: the lights as they were set, kept under a name to
//! go back to. Kept in `scenes.json`.

use breakerbox_core::Lighting;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The most scenes kept: the list is a row of buttons, not a library.
pub const MOST: usize = 12;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Scene {
    pub name: String,
    pub lighting: Lighting,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Scenes {
    pub all: Vec<Scene>,
}

impl Scenes {
    /// A missing or unreadable file gives no scenes.
    pub fn load(dir: &Path) -> Scenes {
        std::fs::read_to_string(dir.join("scenes.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("scenes.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("scenes.json"));
        }
        crate::changes::ring();
    }

    /// Keeps the lights under a name; a scene already of that name
    /// (whatever its capitals) is replaced where it stands. `false` when
    /// the name is empty, or the list is full and the name is new.
    pub fn keep(&mut self, name: &str, lighting: &Lighting) -> bool {
        let name = name.trim();
        if name.is_empty() {
            return false;
        }
        // Where the fans sit belongs to the case, not to a scene.
        let lighting = Lighting { place: Default::default(), place_down: Default::default(), ..lighting.clone() };
        if let Some(scene) = self.all.iter_mut().find(|scene| scene.name.eq_ignore_ascii_case(name)) {
            *scene = Scene { name: name.to_string(), lighting };
            return true;
        }
        if self.all.len() >= MOST {
            return false;
        }
        self.all.push(Scene { name: name.to_string(), lighting });
        true
    }

    pub fn remove(&mut self, name: &str) {
        self.all.retain(|scene| scene.name != name);
    }
}

/// A scene's lights as they are to be applied now: everything the scene
/// holds, with the fans where they sit today.
pub fn applied(scene: &Lighting, now: &Lighting) -> Lighting {
    Lighting { place: now.place.clone(), place_down: now.place_down.clone(), ..scene.clone() }
}

/// Whether the lights are a scene's, where the fans sit aside.
pub fn is_on(scene: &Lighting, now: &Lighting) -> bool {
    applied(scene, now) == *now
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::LightEffect;

    fn red() -> Lighting {
        Lighting { all: [255, 0, 0], brightness: 80, effect: LightEffect::Breathing, place: [("FAN-A".to_string(), 30)].into(), ..Lighting::default() }
    }

    #[test]
    fn a_scene_is_kept_by_name_replaced_under_the_same_name_and_removed() {
        let mut scenes = Scenes::default();
        assert!(!scenes.keep("   ", &red()), "kept a scene with no name");
        assert!(scenes.keep(" Evening ", &red()));
        assert_eq!(scenes.all[0].name, "Evening");
        assert!(scenes.all[0].lighting.place.is_empty(), "where the fans sit went into the scene");
        assert!(scenes.keep("evening", &Lighting::default()));
        assert_eq!(scenes.all.len(), 1, "the same name made a second scene");
        assert_eq!(scenes.all[0].lighting.all, [255, 255, 255]);
        scenes.remove("evening");
        assert!(scenes.all.is_empty());
    }

    #[test]
    fn the_list_stops_at_its_most() {
        let mut scenes = Scenes::default();
        for number in 0..MOST {
            assert!(scenes.keep(&format!("Scene {number}"), &red()));
        }
        assert!(!scenes.keep("One more", &red()));
        assert!(scenes.keep("scene 3", &Lighting::default()), "a full list still takes a change to a scene it has");
    }

    #[test]
    fn applying_a_scene_leaves_the_fans_where_they_sit() {
        let mut scenes = Scenes::default();
        scenes.keep("Red", &red());
        let now = Lighting { place: [("FAN-A".to_string(), 70)].into(), ..Lighting::default() };
        let after = applied(&scenes.all[0].lighting, &now);
        assert_eq!((after.all, after.effect, after.place.get("FAN-A")), ([255, 0, 0], LightEffect::Breathing, Some(&70)));
        assert!(is_on(&scenes.all[0].lighting, &after));
        assert!(!is_on(&scenes.all[0].lighting, &now));
    }

    #[test]
    fn scenes_come_back_from_their_file_and_a_broken_file_gives_none() {
        let dir = std::env::temp_dir().join(format!("breakerbox-scenes-{}", std::process::id()));
        let mut scenes = Scenes::default();
        scenes.keep("Red", &red());
        scenes.save(&dir);
        assert_eq!(Scenes::load(&dir), scenes);
        std::fs::write(dir.join("scenes.json"), "not json").unwrap();
        assert_eq!(Scenes::load(&dir), Scenes::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
