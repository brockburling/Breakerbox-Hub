//! Where the K70 PRO's keys are and which light is under each: for the
//! picture of the keyboard and for giving a key a color of its own.
//!
//! A light's number is its place in the block of colors sent to the
//! keyboard. The keys from A to the menu key go by the numbers
//! keyboards use for those keys among themselves (A is 4, Escape 41 and
//! so on); the rest are the maker's own.

use crate::K70_PRO_LIGHTS;

/// One key: its legend, its light, and its place in key widths from
/// the keyboard's top left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub name: &'static str,
    pub light: u8,
    pub x: f32,
    pub y: f32,
    pub wide: f32,
    pub high: f32,
    /// Any further lights under the same key (the space bar has a row
    /// of them): they take the key's color with it.
    pub more: &'static [u8],
}

const fn key(name: &'static str, light: u8, x: f32, y: f32, wide: f32) -> Key {
    Key { name, light, x, y, wide, high: 1.0, more: &[] }
}

const fn tall(name: &'static str, light: u8, x: f32, y: f32) -> Key {
    Key { name, light, x, y, wide: 1.0, high: 2.0, more: &[] }
}

/// How wide and high the whole keyboard is, in key widths.
pub const SIZE: (f32, f32) = (22.5, 7.75);

/// The K70 PRO with American keys.
pub const K70_PRO: &[Key] = &[
    // Along the top edge: three small buttons, the sails, and the mute
    // button beside the volume wheel. Seen on the user's own keyboard
    // (2026-12-23), each light told by the two colors it was given.
    key("Profile", 128, 0.5, 0.0, 0.75),
    key("Brightness", 113, 1.25, 0.0, 0.75),
    key("Win lock", 114, 2.0, 0.0, 0.75),
    key("Logo", 144, 10.75, 0.0, 1.0),
    key("Mute", 102, 19.25, 0.0, 0.75),
    // The top row, with the media keys over the number pad.
    key("Stop", 123, 18.5, 1.25, 1.0),
    key("Previous", 126, 19.5, 1.25, 1.0),
    key("Play", 124, 20.5, 1.25, 1.0),
    key("Next", 125, 21.5, 1.25, 1.0),
    key("Esc", 41, 0.0, 1.25, 1.0),
    key("F1", 58, 2.0, 1.25, 1.0),
    key("F2", 59, 3.0, 1.25, 1.0),
    key("F3", 60, 4.0, 1.25, 1.0),
    key("F4", 61, 5.0, 1.25, 1.0),
    key("F5", 62, 6.5, 1.25, 1.0),
    key("F6", 63, 7.5, 1.25, 1.0),
    key("F7", 64, 8.5, 1.25, 1.0),
    key("F8", 65, 9.5, 1.25, 1.0),
    key("F9", 66, 11.0, 1.25, 1.0),
    key("F10", 67, 12.0, 1.25, 1.0),
    key("F11", 68, 13.0, 1.25, 1.0),
    key("F12", 69, 14.0, 1.25, 1.0),
    key("PrtSc", 70, 15.25, 1.25, 1.0),
    key("ScrLk", 71, 16.25, 1.25, 1.0),
    key("Pause", 72, 17.25, 1.25, 1.0),
    // The numbers.
    key("`", 53, 0.0, 2.75, 1.0),
    key("1", 30, 1.0, 2.75, 1.0),
    key("2", 31, 2.0, 2.75, 1.0),
    key("3", 32, 3.0, 2.75, 1.0),
    key("4", 33, 4.0, 2.75, 1.0),
    key("5", 34, 5.0, 2.75, 1.0),
    key("6", 35, 6.0, 2.75, 1.0),
    key("7", 36, 7.0, 2.75, 1.0),
    key("8", 37, 8.0, 2.75, 1.0),
    key("9", 38, 9.0, 2.75, 1.0),
    key("0", 39, 10.0, 2.75, 1.0),
    key("-", 45, 11.0, 2.75, 1.0),
    key("=", 46, 12.0, 2.75, 1.0),
    key("Backspace", 42, 13.0, 2.75, 2.0),
    key("Ins", 73, 15.25, 2.75, 1.0),
    key("Home", 74, 16.25, 2.75, 1.0),
    key("PgUp", 75, 17.25, 2.75, 1.0),
    key("Num", 83, 18.5, 2.75, 1.0),
    key("/", 84, 19.5, 2.75, 1.0),
    key("*", 85, 20.5, 2.75, 1.0),
    key("-", 86, 21.5, 2.75, 1.0),
    // Q to P.
    key("Tab", 43, 0.0, 3.75, 1.5),
    key("Q", 20, 1.5, 3.75, 1.0),
    key("W", 26, 2.5, 3.75, 1.0),
    key("E", 8, 3.5, 3.75, 1.0),
    key("R", 21, 4.5, 3.75, 1.0),
    key("T", 23, 5.5, 3.75, 1.0),
    key("Y", 28, 6.5, 3.75, 1.0),
    key("U", 24, 7.5, 3.75, 1.0),
    key("I", 12, 8.5, 3.75, 1.0),
    key("O", 18, 9.5, 3.75, 1.0),
    key("P", 19, 10.5, 3.75, 1.0),
    key("[", 47, 11.5, 3.75, 1.0),
    key("]", 48, 12.5, 3.75, 1.0),
    key("\\", 49, 13.5, 3.75, 1.5),
    key("Del", 76, 15.25, 3.75, 1.0),
    key("End", 77, 16.25, 3.75, 1.0),
    key("PgDn", 78, 17.25, 3.75, 1.0),
    key("7", 95, 18.5, 3.75, 1.0),
    key("8", 96, 19.5, 3.75, 1.0),
    key("9", 97, 20.5, 3.75, 1.0),
    tall("+", 87, 21.5, 3.75),
    // A to L.
    key("Caps", 57, 0.0, 4.75, 1.75),
    key("A", 4, 1.75, 4.75, 1.0),
    key("S", 22, 2.75, 4.75, 1.0),
    key("D", 7, 3.75, 4.75, 1.0),
    key("F", 9, 4.75, 4.75, 1.0),
    key("G", 10, 5.75, 4.75, 1.0),
    key("H", 11, 6.75, 4.75, 1.0),
    key("J", 13, 7.75, 4.75, 1.0),
    key("K", 14, 8.75, 4.75, 1.0),
    key("L", 15, 9.75, 4.75, 1.0),
    key(";", 51, 10.75, 4.75, 1.0),
    key("'", 52, 11.75, 4.75, 1.0),
    key("Enter", 40, 12.75, 4.75, 2.25),
    key("4", 92, 18.5, 4.75, 1.0),
    key("5", 93, 19.5, 4.75, 1.0),
    key("6", 94, 20.5, 4.75, 1.0),
    // Z to M.
    key("Shift", 106, 0.0, 5.75, 2.25),
    key("Z", 29, 2.25, 5.75, 1.0),
    key("X", 27, 3.25, 5.75, 1.0),
    key("C", 6, 4.25, 5.75, 1.0),
    key("V", 25, 5.25, 5.75, 1.0),
    key("B", 5, 6.25, 5.75, 1.0),
    key("N", 17, 7.25, 5.75, 1.0),
    key("M", 16, 8.25, 5.75, 1.0),
    key(",", 54, 9.25, 5.75, 1.0),
    key(".", 55, 10.25, 5.75, 1.0),
    key("/", 56, 11.25, 5.75, 1.0),
    key("Shift", 110, 12.25, 5.75, 2.75),
    key("↑", 82, 16.25, 5.75, 1.0),
    key("1", 89, 18.5, 5.75, 1.0),
    key("2", 90, 19.5, 5.75, 1.0),
    key("3", 91, 20.5, 5.75, 1.0),
    tall("Enter", 88, 21.5, 5.75),
    // The bottom row.
    key("Ctrl", 105, 0.0, 6.75, 1.25),
    key("Win", 108, 1.25, 6.75, 1.25),
    key("Alt", 107, 2.5, 6.75, 1.25),
    // The space bar has four lights along it.
    Key { name: "Space", light: 44, x: 3.75, y: 6.75, wide: 6.25, high: 1.0, more: &[141, 142, 143] },
    key("Alt", 111, 10.0, 6.75, 1.25),
    key("Fn", 122, 11.25, 6.75, 1.25),
    key("Menu", 101, 12.5, 6.75, 1.25),
    key("Ctrl", 109, 13.75, 6.75, 1.25),
    key("←", 80, 15.25, 6.75, 1.0),
    key("↓", 81, 16.25, 6.75, 1.0),
    key("→", 79, 17.25, 6.75, 1.0),
    key("0", 98, 18.5, 6.75, 2.0),
    key(".", 99, 20.5, 6.75, 1.0),
];

impl Key {
    /// What is written on the key in the picture: its name, or a
    /// shorter word where the name wouldn't fit.
    pub fn legend(&self) -> &'static str {
        match self.name {
            "Previous" => "Prev",
            "Profile" => "Prof",
            "Brightness" => "Light",
            "Win lock" => "Lock",
            "Backspace" => "Back",
            name => name,
        }
    }

    fn touches(&self, (left, top): (f32, f32), (right, bottom): (f32, f32)) -> bool {
        self.x < right && self.x + self.wide > left && self.y < bottom && self.y + self.high > top
    }
}

/// The key at a place on the keyboard (in key widths), if one is there.
pub fn key_at(x: f32, y: f32) -> Option<&'static Key> {
    K70_PRO.iter().find(|key| x >= key.x && x < key.x + key.wide && y >= key.y && y < key.y + key.high)
}

/// The keys a box dragged from one corner to another touches, each by
/// its light. The corners may be given either way round.
pub fn keys_touched(from: (f32, f32), to: (f32, f32)) -> Vec<u8> {
    let (least, most) = ((from.0.min(to.0), from.1.min(to.1)), (from.0.max(to.0), from.1.max(to.1)));
    K70_PRO.iter().filter(|key| key.touches(least, most)).map(|key| key.light).collect()
}

/// The block of colors for the keyboard: `all` everywhere, and each
/// key in `own` (named by its light) its own color, on every light
/// under it. A light the keyboard hasn't got is passed over.
pub fn colors(all: [u8; 3], own: &[(u8, [u8; 3])]) -> Vec<[u8; 3]> {
    let mut colors = vec![all; K70_PRO_LIGHTS];
    for (light, color) in own {
        let more = K70_PRO.iter().find(|key| key.light == *light).map_or(&[][..], |key| key.more);
        for light in std::iter::once(light).chain(more) {
            if let Some(place) = colors.get_mut(usize::from(*light)) {
                *place = *color;
            }
        }
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_light_of_its_own_on_the_keyboard() {
        let mut lights: Vec<u8> = K70_PRO.iter().flat_map(|key| std::iter::once(key.light).chain(key.more.iter().copied())).collect();
        lights.sort_unstable();
        let before = lights.len();
        lights.dedup();
        assert_eq!(lights.len(), before, "two keys share a light");
        assert!(lights.iter().all(|light| usize::from(*light) < K70_PRO_LIGHTS));
        assert_eq!(K70_PRO.len(), 104 + 9, "104 keys, and nine more lights: three buttons, the logo, mute and four media keys");
    }

    #[test]
    fn no_two_keys_lie_on_top_of_each_other_and_all_are_on_the_keyboard() {
        for (place, key) in K70_PRO.iter().enumerate() {
            assert!(key.x >= 0.0 && key.y >= 0.0 && key.x + key.wide <= SIZE.0 && key.y + key.high <= SIZE.1, "{key:?} is off the keyboard");
            for other in &K70_PRO[place + 1..] {
                let apart = key.x + key.wide <= other.x || other.x + other.wide <= key.x || key.y + key.high <= other.y || other.y + other.high <= key.y;
                assert!(apart, "{key:?} and {other:?} overlap");
            }
        }
    }

    #[test]
    fn a_dragged_box_picks_every_key_it_touches_whichever_way_it_was_dragged() {
        // Over Esc alone, then from the middle of Q to the middle of S,
        // dragged down-right and up-left.
        assert_eq!(keys_touched((0.2, 1.4), (0.8, 1.9)), [41]);
        let lights = |mut lights: Vec<u8>| {
            lights.sort_unstable();
            lights
        };
        let (q, w, a, s) = (20, 26, 4, 22);
        assert_eq!(lights(keys_touched((2.0, 4.2), (3.0, 5.2))), lights(vec![q, w, a, s]));
        assert_eq!(lights(keys_touched((3.0, 5.2), (2.0, 4.2))), lights(vec![q, w, a, s]));
        // In the gap between the keys and the arrows: nothing.
        assert_eq!(keys_touched((15.05, 5.8), (15.2, 6.2)), [] as [u8; 0]);
        assert_eq!(key_at(0.5, 1.5).map(|key| key.name), Some("Esc"));
        assert_eq!(key_at(1.5, 1.5), None, "the gap beside Esc");
    }

    #[test]
    fn every_legend_is_short_enough_to_be_written_on_its_key() {
        for key in K70_PRO {
            assert!(key.legend().chars().count() <= 5, "{:?} is too long for a key", key.legend());
        }
    }

    #[test]
    fn a_key_with_its_own_color_gets_it_and_the_rest_get_everythings() {
        let block = colors([1, 2, 3], &[(41, [9, 9, 9]), (200, [7, 7, 7])]);
        assert_eq!(block.len(), K70_PRO_LIGHTS);
        assert_eq!(block[41], [9, 9, 9]);
        assert!(block.iter().enumerate().all(|(light, color)| light == 41 || *color == [1, 2, 3]));
        // The space bar's color goes to all four of its lights.
        let block = colors([0, 0, 0], &[(44, [5, 5, 5])]);
        assert_eq!(block.iter().enumerate().filter(|(_, color)| **color == [5, 5, 5]).map(|(light, _)| light).collect::<Vec<_>>(), [44, 141, 142, 143]);
    }
}
