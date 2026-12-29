//! Keyboards that can be set up with VIA: many custom keyboards, and
//! some from Keychron, Redragon and others. They run QMK, whose source
//! (read 2026-12-27, GPL-2.0-or-later) shows the messages; the code is
//! Breakerbox's own. A message is 32 bytes after a leading 0, and the
//! answer has the same shape.
//!
//! They take one color for the whole keyboard. It isn't stored: the
//! message that does (`0x09`) is never sent, and the keyboard's own
//! look is put back when Breakerbox lets go.

use crate::{Kind, Lit, Wire};

pub const USAGE_PAGE: u16 = 0xFF60;
pub const USAGE: u16 = 0x61;

const VERSION: u8 = 0x01;
const SET: u8 = 0x07;
const GET: u8 = 0x08;
/// The kinds of lights a keyboard can have: per key, and a glow under it.
const LIGHTS: [u8; 2] = [3, 2];
const BRIGHTNESS: u8 = 1;
const EFFECT: u8 = 2;
const COLOR: u8 = 4;
/// The effect that holds one color, the same number for both kinds.
const SOLID: u8 = 1;
/// The first version of the messages that has these.
const SINCE: u16 = 0x000B;

pub struct Via {
    wire: Box<dyn Wire>,
    name: String,
    /// Each kind it has, with its brightness, effect and color as they were.
    lights: Vec<(u8, [u8; 4])>,
    ours: bool,
}

/// QMK's way of saying a color: around the wheel, how strong, how bright.
pub fn hsv([red, green, blue]: [u8; 3]) -> [u8; 3] {
    let (r, g, b) = (f32::from(red), f32::from(green), f32::from(blue));
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let span = most - least;
    if span <= 0.0 {
        return [0, 0, most as u8];
    }
    let sixth = if most == r { ((g - b) / span).rem_euclid(6.0) } else if most == g { (b - r) / span + 2.0 } else { (r - g) / span + 4.0 };
    [(sixth / 6.0 * 256.0) as u8, (span / most * 255.0) as u8, most as u8]
}

impl Via {
    fn ask(&mut self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        ask(self.wire.as_mut(), bytes)
    }

    /// Asks what lights it has. Only questions are sent.
    pub fn new(name: String, mut wire: Box<dyn Wire>) -> Result<Via, String> {
        let said = ask(wire.as_mut(), &[VERSION])?;
        if u16::from_be_bytes([said[1], said[2]]) < SINCE {
            return Err("its firmware is from before VIA could set lights this way".into());
        }
        let mut lights = Vec::new();
        for kind in LIGHTS {
            let mut was = [0u8; 4];
            let mut has = true;
            for (value, at) in [(BRIGHTNESS, 0), (EFFECT, 1), (COLOR, 2)] {
                let said = ask(wire.as_mut(), &[GET, kind, value])?;
                // A kind it hasn't got comes back marked 0xFF.
                has &= said[0] == GET;
                was[at] = said[3];
                if value == COLOR {
                    was[3] = said[4];
                }
            }
            if has {
                lights.push((kind, was));
            }
        }
        if lights.is_empty() {
            return Err("it has no color lights".into());
        }
        Ok(Via { wire, name, lights, ours: false })
    }
}

fn ask(wire: &mut dyn Wire, bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut report = vec![0u8; 33];
    report[1..1 + bytes.len()].copy_from_slice(bytes);
    wire.write(&report)?;
    for _ in 0..4 {
        let Some(answer) = wire.read()? else { break };
        // Past the leading byte. An answer repeats the question, or is marked as not understood.
        if answer.len() >= 33 && (answer[1] == bytes[0] || answer[1] == 0xFF) {
            return Ok(answer[1..].to_vec());
        }
    }
    Err("it didn't answer".into())
}

impl Lit for Via {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        Kind::Keyboard
    }

    fn spots(&self) -> &[(f32, f32)] {
        &[(0.5, 0.5)]
    }

    fn pace(&self) -> u64 {
        100
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let [hue, strength, bright] = hsv(colors.first().copied().unwrap_or_default());
        let kinds: Vec<u8> = self.lights.iter().map(|(kind, _)| *kind).collect();
        for kind in kinds {
            if !self.ours {
                self.ask(&[SET, kind, EFFECT, SOLID])?;
            }
            self.ask(&[SET, kind, COLOR, hue, strength])?;
            self.ask(&[SET, kind, BRIGHTNESS, bright])?;
        }
        self.ours = true;
        Ok(())
    }

    fn let_go(&mut self) {
        if std::mem::take(&mut self.ours) {
            for (kind, [bright, effect, hue, strength]) in self.lights.clone() {
                let _ = self.ask(&[SET, kind, COLOR, hue, strength]);
                let _ = self.ask(&[SET, kind, BRIGHTNESS, bright]);
                let _ = self.ask(&[SET, kind, EFFECT, effect]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pretend::via_keyboard;

    #[test]
    fn colors_are_said_qmks_way() {
        assert_eq!((hsv([255, 0, 0]), hsv([0, 255, 0]), hsv([0, 0, 255]), hsv([80, 80, 80])), ([0, 255, 255], [85, 255, 255], [170, 255, 255], [0, 0, 80]));
    }

    #[test]
    fn a_keyboard_is_lit_in_one_color_and_gets_its_own_look_back() {
        let (wire, bench) = via_keyboard(0x000C);
        let before = bench.via();
        let mut keyboard = Via::new("Pretend VIA board".into(), wire).unwrap();
        assert_eq!(bench.via(), before, "nothing is changed by looking");
        keyboard.show(&[[0, 255, 0]]).unwrap();
        assert_eq!(bench.via(), [255, SOLID, 85, 255]);
        keyboard.let_go();
        assert_eq!(bench.via(), before);
        assert!(!bench.stored());
        assert!(Via::new("Old".into(), via_keyboard(0x0009).0).is_err());
    }
}
