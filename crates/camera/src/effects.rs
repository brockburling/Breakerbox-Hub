//! What is done to a camera's picture on the PC: mirror, flip, and a
//! color look (a table that turns each color into another, built in or
//! read from a `.cube` file), blended in by a strength.

use crate::Frame;

/// A color look: a cube of colors, `size` steps along red, green and
/// blue, each from 0 to 1. Red changes fastest, as `.cube` files have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Lut {
    size: usize,
    colors: Vec<[f32; 3]>,
}

/// The looks that come with Breakerbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltIn {
    Warm,
    Cool,
    Vivid,
    Faded,
    BlackAndWhite,
}

impl BuiltIn {
    pub const ALL: [BuiltIn; 5] = [BuiltIn::Warm, BuiltIn::Cool, BuiltIn::Vivid, BuiltIn::Faded, BuiltIn::BlackAndWhite];

    pub fn name(self) -> &'static str {
        match self {
            BuiltIn::Warm => "Warm",
            BuiltIn::Cool => "Cool",
            BuiltIn::Vivid => "Vivid",
            BuiltIn::Faded => "Faded",
            BuiltIn::BlackAndWhite => "Black and white",
        }
    }

    /// The word it is kept under in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            BuiltIn::Warm => "warm",
            BuiltIn::Cool => "cool",
            BuiltIn::Vivid => "vivid",
            BuiltIn::Faded => "faded",
            BuiltIn::BlackAndWhite => "black-and-white",
        }
    }

    pub fn from_key(key: &str) -> Option<BuiltIn> {
        BuiltIn::ALL.into_iter().find(|look| look.key() == key)
    }

    fn color(self, [red, green, blue]: [f32; 3]) -> [f32; 3] {
        let grey = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
        match self {
            BuiltIn::Warm => [red * 1.08 + 0.02, green * 1.01, blue * 0.88],
            BuiltIn::Cool => [red * 0.9, green * 1.0, blue * 1.1 + 0.02],
            // Further from grey, and a little more contrast.
            BuiltIn::Vivid => [red, green, blue].map(|part| ((grey + (part - grey) * 1.35) - 0.5) * 1.08 + 0.5),
            // Nearer grey, blacks lifted, whites held back.
            BuiltIn::Faded => [red, green, blue].map(|part| (grey + (part - grey) * 0.7) * 0.82 + 0.09),
            BuiltIn::BlackAndWhite => [grey; 3],
        }
    }

    pub fn lut(self) -> Lut {
        Lut::from_fn(17, |color| self.color(color))
    }
}

impl Lut {
    /// A look worked out from a rule, at `size` steps a side.
    pub fn from_fn(size: usize, rule: impl Fn([f32; 3]) -> [f32; 3]) -> Lut {
        let size = size.clamp(2, 65);
        let step = |at: usize| at as f32 / (size - 1) as f32;
        let mut colors = Vec::with_capacity(size * size * size);
        for blue in 0..size {
            for green in 0..size {
                for red in 0..size {
                    colors.push(rule([step(red), step(green), step(blue)]).map(|part| part.clamp(0.0, 1.0)));
                }
            }
        }
        Lut { size, colors }
    }

    /// A look read from the text of a `.cube` file (the common kind, a
    /// cube of colors; the rarer one-row kind is not taken).
    pub fn from_cube(text: &str) -> Result<Lut, String> {
        let mut size = None;
        let mut colors = Vec::new();
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut words = line.split_whitespace();
            let first = words.next().unwrap_or("");
            match first.to_ascii_uppercase().as_str() {
                "LUT_3D_SIZE" => size = words.next().and_then(|word| word.parse::<usize>().ok()),
                "LUT_1D_SIZE" => return Err("This is a one-row look. Breakerbox reads the cube kind.".to_string()),
                // Titles and ranges: nothing needed from them.
                word if word.chars().next().is_some_and(|letter| letter.is_ascii_alphabetic()) => {}
                _ => {
                    let mut parts = [0f32; 3];
                    for (place, word) in std::iter::once(first).chain(words).take(3).enumerate() {
                        parts[place] = word.parse::<f32>().map_err(|_| format!("\"{line}\" isn't three numbers."))?;
                    }
                    colors.push(parts.map(|part| part.clamp(0.0, 1.0)));
                }
            }
        }
        let size = size.ok_or("The file doesn't say how big its cube is.")?;
        if !(2..=65).contains(&size) {
            return Err(format!("A cube of {size} a side is more than Breakerbox takes (65)."));
        }
        if colors.len() != size * size * size {
            return Err(format!("The file says {size} a side, which is {} colors, and has {}.", size * size * size, colors.len()));
        }
        Ok(Lut { size, colors })
    }

    /// What a color becomes, found between the cube's nearest corners.
    pub fn color(&self, color: [u8; 3]) -> [u8; 3] {
        let top = (self.size - 1) as f32;
        let at = color.map(|part| f32::from(part) / 255.0 * top);
        let low = at.map(|part| (part as usize).min(self.size - 2));
        let part = [at[0] - low[0] as f32, at[1] - low[1] as f32, at[2] - low[2] as f32];
        let corner = |red: usize, green: usize, blue: usize| self.colors[(low[2] + blue) * self.size * self.size + (low[1] + green) * self.size + low[0] + red];
        let mut out = [0u8; 3];
        for (channel, slot) in out.iter_mut().enumerate() {
            let along = |green: usize, blue: usize| corner(0, green, blue)[channel] * (1.0 - part[0]) + corner(1, green, blue)[channel] * part[0];
            let near = along(0, 0) * (1.0 - part[1]) + along(1, 0) * part[1];
            let far = along(0, 1) * (1.0 - part[1]) + along(1, 1) * part[1];
            *slot = ((near * (1.0 - part[2]) + far * part[2]) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        out
    }
}

/// How the picture is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// Left and right swapped.
    pub mirror: bool,
    /// Upside down.
    pub flip: bool,
}

/// A look at one strength, worked out ahead for every color (to the
/// nearest four of each of red, green and blue), so a big picture can
/// be given it sixty times a second.
pub struct Shaped {
    lut: Lut,
    strength: u8,
    /// 64 steps a side; red changes slowest here.
    quick: Vec<[u8; 3]>,
}

/// Pictures with more dots than this take the quick way.
const QUICK_FROM: usize = 400_000;
/// What is added to each color before it is cut to the nearest four,
/// by where the dot is: steps too fine to see, in place of bands.
const SPREAD: [[u8; 4]; 4] = [[0, 2, 0, 2], [3, 1, 3, 1], [0, 2, 0, 2], [3, 1, 3, 1]];

impl Shaped {
    pub fn new(lut: Lut, strength: u8) -> Shaped {
        let much = u32::from(strength.min(100));
        let mut quick = Vec::with_capacity(64 * 64 * 64);
        for red in 0..64u32 {
            for green in 0..64u32 {
                for blue in 0..64u32 {
                    // The middle of the four values each step stands for.
                    let own = [red, green, blue].map(|part| (part * 4 + 1) as u8);
                    let new = lut.color(own);
                    quick.push([0, 1, 2].map(|part| ((u32::from(own[part]) * (100 - much) + u32::from(new[part]) * much + 50) / 100) as u8));
                }
            }
        }
        Shaped { lut, strength: strength.min(100), quick }
    }
}

/// Turns a picture and gives it a look.
pub fn apply(frame: &mut Frame, turn: Turn, look: Option<&Shaped>) {
    let (wide, high) = (frame.width as usize, frame.height as usize);
    if frame.rgba.len() < wide * high * 4 {
        return;
    }
    if turn.flip {
        for row in 0..high / 2 {
            let (above, below) = frame.rgba.split_at_mut((high - 1 - row) * wide * 4);
            above[row * wide * 4..(row + 1) * wide * 4].swap_with_slice(&mut below[..wide * 4]);
        }
    }
    if turn.mirror {
        for row in frame.rgba.chunks_exact_mut(wide * 4) {
            row.as_chunks_mut::<4>().0.reverse();
        }
    }
    let Some(look) = look.filter(|look| look.strength > 0) else { return };
    if wide * high > QUICK_FROM {
        for (row, dots) in frame.rgba.chunks_exact_mut(wide * 4).enumerate() {
            let spread = SPREAD[row & 3];
            for (column, dot) in dots.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let add = spread[column & 3];
                let step = |part: u8| usize::from(part.saturating_add(add) >> 2);
                let new = look.quick[(step(dot[0]) << 12) | (step(dot[1]) << 6) | step(dot[2])];
                (dot[0], dot[1], dot[2]) = (new[0], new[1], new[2]);
            }
        }
        return;
    }
    let much = u32::from(look.strength);
    for dot in frame.rgba.as_chunks_mut::<4>().0 {
        let own = [dot[0], dot[1], dot[2]];
        let new = look.lut.color(own);
        for part in 0..3 {
            dot[part] = ((u32::from(own[part]) * (100 - much) + u32::from(new[part]) * much + 50) / 100) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two dots by two: red, green / blue, white.
    fn four() -> Frame {
        Frame { width: 2, height: 2, rgba: vec![255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255] }
    }

    fn dots(frame: &Frame) -> Vec<[u8; 3]> {
        frame.rgba.chunks(4).map(|dot| [dot[0], dot[1], dot[2]]).collect()
    }

    const RED: [u8; 3] = [255, 0, 0];
    const GREEN: [u8; 3] = [0, 255, 0];
    const BLUE: [u8; 3] = [0, 0, 255];
    const WHITE: [u8; 3] = [255, 255, 255];

    #[test]
    fn mirror_swaps_left_and_right_and_flip_top_and_bottom() {
        let mut frame = four();
        apply(&mut frame, Turn { mirror: true, flip: false }, None);
        assert_eq!(dots(&frame), [GREEN, RED, WHITE, BLUE]);
        let mut frame = four();
        apply(&mut frame, Turn { mirror: false, flip: true }, None);
        assert_eq!(dots(&frame), [BLUE, WHITE, RED, GREEN]);
        let mut frame = four();
        apply(&mut frame, Turn { mirror: true, flip: true }, None);
        assert_eq!(dots(&frame), [WHITE, BLUE, GREEN, RED]);
        // Three wide: the middle dot stays where it is.
        let mut three = Frame { width: 3, height: 1, rgba: [RED, GREEN, BLUE].iter().flat_map(|dot| [dot[0], dot[1], dot[2], 255]).collect() };
        apply(&mut three, Turn { mirror: true, flip: true }, None);
        assert_eq!(dots(&three), [BLUE, GREEN, RED]);
    }

    #[test]
    fn a_look_changes_colors_by_as_much_as_its_strength() {
        let look = |strength| Shaped::new(BuiltIn::BlackAndWhite.lut(), strength);
        let mut frame = four();
        apply(&mut frame, Turn::default(), Some(&look(100)));
        for dot in dots(&frame) {
            assert!(dot[0] == dot[1] && dot[1] == dot[2], "{dot:?} isn't grey");
        }
        assert_eq!(dots(&frame)[3], WHITE);
        // Half strength: halfway there.
        let (mut half, grey) = (four(), dots(&frame)[0][0]);
        apply(&mut half, Turn::default(), Some(&look(50)));
        assert_eq!(dots(&half)[0], [(255 + u32::from(grey)).div_ceil(2) as u8, grey.div_ceil(2), grey.div_ceil(2)]);
        // None, or strength 0: untouched.
        let mut same = four();
        apply(&mut same, Turn::default(), Some(&look(0)));
        assert_eq!(same, four());
    }

    #[test]
    fn a_big_picture_gets_the_same_look_the_quick_way() {
        // Bigger than the quick way starts at: a slope of every grey,
        // with some color in it.
        let (wide, high) = (1000u32, 500u32);
        let made = || Frame { width: wide, height: high, rgba: (0..high).flat_map(|row| (0..wide).flat_map(move |dot| [(dot / 4) as u8, (row / 2) as u8, 90, 255])).collect() };
        // A look that changes nothing: every color back to within the
        // four it is cut to.
        let mut same = made();
        apply(&mut same, Turn::default(), Some(&Shaped::new(Lut::from_fn(17, |color| color), 100)));
        let furthest = same.rgba.iter().zip(made().rgba.iter()).map(|(now, was)| now.abs_diff(*was)).max().unwrap();
        assert!(furthest <= 4, "a color moved by {furthest}");
        // Black and white: every dot grey, and solid.
        let mut grey = made();
        apply(&mut grey, Turn::default(), Some(&Shaped::new(BuiltIn::BlackAndWhite.lut(), 100)));
        assert!(grey.rgba.chunks(4).all(|dot| dot[0] == dot[1] && dot[1] == dot[2] && dot[3] == 255));
        // Strength 0: untouched.
        let mut untouched = made();
        apply(&mut untouched, Turn::default(), Some(&Shaped::new(BuiltIn::Warm.lut(), 0)));
        assert_eq!(untouched, made());
    }

    #[test]
    fn a_look_that_changes_nothing_gives_every_color_back() {
        let same = Lut::from_fn(17, |color| color);
        for color in [[0, 0, 0], [255, 255, 255], [1, 2, 3], [200, 100, 50], [17, 128, 254]] {
            assert_eq!(same.color(color), color);
        }
    }

    #[test]
    fn a_cube_file_is_read_and_a_bad_one_says_why() {
        // Two a side, swapping red and blue. Red changes fastest.
        let text = "# made for a test\nTITLE \"swap\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n\n0 0 0\n0 0 1\n0 1 0\n0 1 1\n1 0 0\n1 0 1\n1 1 0\n1 1 1\n";
        let look = Lut::from_cube(text).unwrap();
        assert_eq!(look.color([255, 0, 0]), [0, 0, 255]);
        assert_eq!(look.color([10, 200, 90]), [90, 200, 10]);
        assert!(Lut::from_cube("LUT_3D_SIZE 2\n0 0 0\n").unwrap_err().contains("8 colors, and has 1"));
        assert!(Lut::from_cube("0 0 0\n").unwrap_err().contains("how big"));
        assert!(Lut::from_cube("LUT_1D_SIZE 4\n").unwrap_err().contains("one-row"));
        assert!(Lut::from_cube("LUT_3D_SIZE 2\n0 zero 0\n").unwrap_err().contains("three numbers"));
        assert!(Lut::from_cube("LUT_3D_SIZE 900\n").unwrap_err().contains("65"));
    }

    #[test]
    fn every_built_in_look_has_a_name_and_a_word_it_is_kept_under() {
        for look in BuiltIn::ALL {
            assert_eq!(BuiltIn::from_key(look.key()), Some(look));
            assert!(!look.name().is_empty());
            // Black stays dark and white stays light in every one.
            let lut = look.lut();
            assert!(lut.color([0, 0, 0]).iter().all(|part| *part < 40), "{look:?}");
            assert!(lut.color([255, 255, 255]).iter().all(|part| *part > 200), "{look:?}");
        }
        assert_eq!(BuiltIn::from_key("nothing"), None);
    }
}
