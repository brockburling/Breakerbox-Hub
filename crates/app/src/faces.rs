//! The picture on a Stream Deck's key: a color with a few words on it.

use ab_glyph::{Font, FontArc, PxScale, ScaleFont};

/// What a key shows.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Face {
    /// The user's own words; `None` goes by what the key does.
    pub label: Option<String>,
    pub color: [u8; 3],
}

impl Default for Face {
    fn default() -> Face {
        Face { label: None, color: [38, 42, 56] }
    }
}

/// Whether dark letters read better on a color.
pub fn dark_ink([red, green, blue]: [u8; 3]) -> bool {
    u32::from(red) * 3 + u32::from(green) * 6 + u32::from(blue) > 1500
}

/// Words in at most three lines that fit `width`; too long ones are cut.
fn lines(words: &str, width: f32, long: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        match lines.last_mut() {
            Some(last) if long(&format!("{last} {word}")) <= width => *last = format!("{last} {word}"),
            _ => lines.push(word.to_string()),
        }
    }
    lines.truncate(3);
    for line in &mut lines {
        if long(line) > width {
            while line.chars().count() > 1 && long(&format!("{line}…")) > width {
                line.pop();
            }
            line.push('…');
        }
    }
    lines
}

/// Windows' own letters, or the window toolkit's where they aren't there.
fn letters() -> Option<&'static FontArc> {
    static FONT: std::sync::OnceLock<Option<FontArc>> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let windows = std::fs::read(r"C:\Windows\Fonts\seguisb.ttf").ok().and_then(|bytes| FontArc::try_from_vec(bytes).ok());
        windows.or_else(|| FontArc::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT).ok())
    })
    .as_ref()
}

/// Draws it, `size` by `size` dots. Switched off (a mute that is on), it is red.
pub fn draw(size: usize, words: &str, color: [u8; 3], off: bool) -> Vec<[u8; 3]> {
    let color = if off { [170, 30, 40] } else { color };
    let mut dots = vec![color; size * size];
    let Some(font) = letters() else { return dots };
    let ink = if dark_ink(color) { [16u8, 18, 24] } else { [245, 246, 250] };
    // As large as lets every word stand whole, within reason.
    let room = size as f32 * 0.88;
    let (mut tall, least) = (size as f32 * 0.3, size as f32 * 0.17);
    let long_at = |text: &str, tall: f32| {
        let font = font.as_scaled(PxScale::from(tall));
        text.chars().map(|letter| font.h_advance(font.glyph_id(letter))).sum::<f32>()
    };
    while tall > least && (words.split_whitespace().any(|word| long_at(word, tall) > room) || lines(words, room, &|text| long_at(text, tall)).len() as f32 * tall * 1.1 > room) {
        tall -= 1.0;
    }
    let lines = lines(words, room, &|text| long_at(text, tall));
    let scaled = font.as_scaled(PxScale::from(tall));
    let step = tall * 1.1;
    let top = (size as f32 - step * lines.len() as f32) / 2.0;
    for (at, line) in lines.iter().enumerate() {
        let mut x = (size as f32 - long_at(line, tall)) / 2.0;
        let y = top + step * at as f32 + scaled.ascent() + (step - tall) / 2.0;
        for letter in line.chars() {
            let glyph = scaled.glyph_id(letter).with_scale_and_position(PxScale::from(tall), ab_glyph::point(x, y));
            x += scaled.h_advance(glyph.id);
            let Some(shape) = font.outline_glyph(glyph) else { continue };
            let from = shape.px_bounds().min;
            shape.draw(|across, down, much| {
                let (x, y) = (from.x as i32 + across as i32, from.y as i32 + down as i32);
                if (0..size as i32).contains(&x) && (0..size as i32).contains(&y) {
                    let dot = &mut dots[y as usize * size + x as usize];
                    let much = much.min(1.0);
                    for (has, ink) in dot.iter_mut().zip(ink) {
                        *has = (f32::from(*has) + (f32::from(ink) - f32::from(*has)) * much) as u8;
                    }
                }
            });
        }
    }
    dots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_drawn_in_the_middle_and_a_long_one_is_cut() {
        let dots = draw(72, "Mute mic", [20, 20, 30], false);
        let inked: Vec<usize> = (0..72 * 72).filter(|at| dots[*at] != [20, 20, 30]).collect();
        assert!(inked.len() > 100);
        let (left, right) = (inked.iter().map(|at| at % 72).min().unwrap(), inked.iter().map(|at| at % 72).max().unwrap());
        assert!(left.abs_diff(71 - right) <= 3, "{left} from the left, {} from the right", 71 - right);
        assert_eq!(draw(72, "", [1, 2, 3], false), vec![[1, 2, 3]; 72 * 72]);
        assert_eq!(draw(72, "", [1, 2, 3], true)[0], [170, 30, 40]);
        let ten = |text: &str| text.chars().count() as f32 * 10.0;
        assert_eq!(lines("one two three", 70.0, &ten), ["one two", "three"]);
        assert_eq!(lines("a b c d e", 10.0, &ten).len(), 3);
        assert_eq!(lines("incredible", 50.0, &ten), ["incr…"]);
    }
}
