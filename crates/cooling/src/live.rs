//! What lights can go by besides the clock: the colors on the screen, and
//! keys as they are pressed. Whoever watches those tells them here; the
//! effects read them. Nothing here is kept: a key press is gone a second
//! or two after it happened, and which key it was is never known, only
//! where on a keyboard it sits.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::Instant;

/// The screen, as a few colors across and down.
pub const ACROSS: usize = 16;
pub const DOWN: usize = 9;
/// No color known there.
const NONE: u32 = u32::MAX;

static SCREEN: [AtomicU32; ACROSS * DOWN] = [const { AtomicU32::new(NONE) }; ACROSS * DOWN];

/// What the screen shows right now: `ACROSS` colors in each of `DOWN` rows. `None` when nobody is looking any more.
pub fn set_screen(colors: Option<&[[u8; 3]]>) {
    for (at, place) in SCREEN.iter().enumerate() {
        let color = colors.and_then(|colors| colors.get(at)).map_or(NONE, |[red, green, blue]| u32::from_be_bytes([0, *red, *green, *blue]));
        place.store(color, Relaxed);
    }
}

/// The screen's color at a place, each way from 0 to 1. `None` while the screen isn't being looked at.
pub fn screen_at(across: f32, down: f32) -> Option<[u8; 3]> {
    let read = |column: usize, row: usize| {
        let packed = SCREEN[row.min(DOWN - 1) * ACROSS + column.min(ACROSS - 1)].load(Relaxed);
        (packed != NONE).then(|| {
            let [_, red, green, blue] = packed.to_be_bytes();
            [f32::from(red), f32::from(green), f32::from(blue)]
        })
    };
    // Between the middles of the four nearest.
    let (x, y) = ((across.clamp(0.0, 1.0) * ACROSS as f32 - 0.5).max(0.0), (down.clamp(0.0, 1.0) * DOWN as f32 - 0.5).max(0.0));
    let (column, row) = (x as usize, y as usize);
    let (right, below) = (x.fract(), y.fract());
    let corners = [read(column, row)?, read(column + 1, row)?, read(column, row + 1)?, read(column + 1, row + 1)?];
    Some(std::array::from_fn(|part| {
        let top = corners[0][part] + (corners[1][part] - corners[0][part]) * right;
        let bottom = corners[2][part] + (corners[3][part] - corners[2][part]) * right;
        (top + (bottom - top) * below).round() as u8
    }))
}

/// How wide a whole keyboard is, in keys, and how many rows it has.
pub const KEYS_WIDE: f32 = 22.5;
pub const KEYS_DOWN: f32 = 5.0;
/// The letters and numbers alone.
const MAIN_WIDE: f32 = 15.0;
const PRESSES: usize = 24;
/// The latest presses: when (thousandths of a second since the first), and where in keys (in hundredths), packed.
static PRESSED: [AtomicU64; PRESSES] = [const { AtomicU64::new(0) }; PRESSES];
static NEXT: AtomicU32 = AtomicU32::new(0);

fn now() -> u64 {
    static SINCE: OnceLock<Instant> = OnceLock::new();
    // Never 0: that stands for no press.
    SINCE.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

/// A key was pressed, at this place on a whole keyboard: so many keys across and rows down.
pub fn pressed(across: f32, down: f32) {
    let place = (u64::from((across.clamp(0.0, 40.0) * 100.0) as u16) << 16) | u64::from((down.clamp(0.0, 10.0) * 100.0) as u16);
    let at = NEXT.fetch_add(1, Relaxed) as usize % PRESSES;
    PRESSED[at].store((now() << 32) | place, Relaxed);
}

/// Where a key sits on a whole keyboard, by the number Windows has for the
/// key itself (its scan code) and whether it is one of the added ones
/// (arrows, the block above them, the right-hand Ctrl and Alt).
pub fn key_place(scan: u16, added: bool) -> Option<(f32, f32)> {
    // The four rows of letters and numbers: how wide each one's first key is, and its keys from the left.
    const ROWS: [(f32, &[u16]); 4] = [
        (1.0, &[0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E]),
        (1.5, &[0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x2B]),
        (1.75, &[0x3A, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x1C]),
        (2.25, &[0x2A, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36]),
    ];
    if added {
        return Some(match scan {
            0x5B => (1.9, 5.0),
            0x38 => (10.6, 5.0),
            0x5C | 0x5D => (12.3, 5.0),
            0x1D => (13.9, 5.0),
            0x37 => (15.75, 0.0),
            0x52 => (15.75, 1.0),
            0x47 => (16.75, 1.0),
            0x49 => (17.75, 1.0),
            0x53 => (15.75, 2.0),
            0x4F => (16.75, 2.0),
            0x51 => (17.75, 2.0),
            0x48 => (16.75, 4.0),
            0x4B => (15.75, 5.0),
            0x50 => (16.75, 5.0),
            0x4D => (17.75, 5.0),
            0x35 => (20.0, 1.0),
            0x1C => (22.0, 4.5),
            _ => return None,
        });
    }
    for (row, (first, keys)) in ROWS.iter().enumerate() {
        if let Some(at) = keys.iter().position(|has| *has == scan) {
            let across = match at {
                0 => first / 2.0,
                // The last key of a row reaches to the edge, fifteen keys along.
                at if at + 1 == keys.len() => (first + at as f32 - 1.0 + MAIN_WIDE) / 2.0,
                at => first + at as f32 - 0.5,
            };
            return Some((across, row as f32 + 1.0));
        }
    }
    Some(match scan {
        0x01 => (0.5, 0.0),
        // F1 to F10, in groups of four.
        0x3B..=0x44 => {
            let at = f32::from(scan - 0x3B);
            (2.5 + at + (at / 4.0).floor() * 0.5, 0.0)
        }
        0x57 => (13.5, 0.0),
        0x58 => (14.5, 0.0),
        0x1D => (0.6, 5.0),
        0x38 => (3.1, 5.0),
        0x39 => (6.9, 5.0),
        0x46 => (16.75, 0.0),
        0x45 => (19.0, 1.0),
        0x37 => (21.0, 1.0),
        0x4A => (22.0, 1.0),
        0x47..=0x49 => (19.0 + f32::from(scan - 0x47), 2.0),
        0x4E => (22.0, 2.5),
        0x4B..=0x4D => (19.0 + f32::from(scan - 0x4B), 3.0),
        0x4F..=0x51 => (19.0 + f32::from(scan - 0x4F), 4.0),
        0x52 => (19.5, 5.0),
        0x53 => (21.0, 5.0),
        _ => return None,
    })
}

/// Where a light of a keyboard sits in keys, from where it sits on the
/// device (each way 0 to 1) and how many lights the keyboard has: one
/// without a number block or without arrows is that much narrower.
pub fn on_keys(across: f32, down: f32, lights: usize) -> (f32, f32) {
    let wide = match lights {
        100.. => KEYS_WIDE,
        80..=99 => 18.5,
        66..=79 => 16.0,
        _ => MAIN_WIDE,
    };
    (0.5 + across.clamp(0.0, 1.0) * (wide - 1.0), down.clamp(0.0, 1.0) * KEYS_DOWN)
}

/// How lit a light is by the keys pressed lately, from 0 to 1. A press
/// fades within `fade` seconds. `at` is where the light sits on a
/// keyboard, in keys across and rows down: it is lit by presses near it.
/// A light that isn't on a keyboard (`None`) is lit by every press.
pub fn glow(at: Option<(f32, f32)>, fade: f32) -> f32 {
    glow_at(at, fade, now())
}

fn glow_at(at: Option<(f32, f32)>, fade: f32, now: u64) -> f32 {
    let fade = fade.clamp(0.1, 5.0);
    let mut most = 0.0f32;
    for press in &PRESSED {
        let packed = press.load(Relaxed);
        let when = packed >> 32;
        if when == 0 || when > now {
            continue;
        }
        let since = (now - when) as f32 / 1000.0;
        if since >= fade {
            continue;
        }
        let left = (1.0 - since / fade).powi(2);
        let near = match at {
            None => 1.0,
            Some((across, down)) => {
                let (key_across, key_down) = (f32::from((packed >> 16) as u16) / 100.0, f32::from(packed as u16) / 100.0);
                let away = (across - key_across).hypot(down - key_down);
                // The key itself and its neighbors, then a ring that runs outward as it fades.
                let glow = (1.0 - (away - 0.7).max(0.0) / 1.3).clamp(0.0, 1.0);
                let ring = (1.0 - (away - since * 14.0).abs() / 1.2).clamp(0.0, 1.0) * 0.45;
                glow.max(ring)
            }
        };
        most = most.max(left * near);
    }
    most
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test for everything here: what is told is shared by the whole program.
    #[test]
    fn lights_go_by_the_screen_and_by_the_keys_pressed() {
        assert_eq!(screen_at(0.5, 0.5), None, "nobody has looked at the screen yet");
        // Red on the left half, blue on the right.
        let colors: Vec<[u8; 3]> = (0..ACROSS * DOWN).map(|at| if at % ACROSS < ACROSS / 2 { [200, 0, 0] } else { [0, 0, 200] }).collect();
        set_screen(Some(&colors));
        assert_eq!((screen_at(0.0, 0.0), screen_at(0.2, 0.9), screen_at(1.0, 1.0)), (Some([200, 0, 0]), Some([200, 0, 0]), Some([0, 0, 200])));
        assert_eq!(screen_at(0.5, 0.5), Some([100, 0, 100]), "halfway between two colors");
        set_screen(None);
        assert_eq!(screen_at(0.5, 0.5), None);

        // Keys are where they are on a keyboard: Esc top left, A under Q, the arrows and the number block to the right.
        assert_eq!(key_place(0x01, false), Some((0.5, 0.0)));
        let (q, a, z) = (key_place(0x10, false).unwrap(), key_place(0x1E, false).unwrap(), key_place(0x2C, false).unwrap());
        assert!(q.1 == 2.0 && a.1 == 3.0 && z.1 == 4.0 && q.0 < a.0 && a.0 < z.0 && z.0 - q.0 < 1.5, "{q:?} {a:?} {z:?}");
        assert!(key_place(0x48, true).unwrap().0 > 15.0 && key_place(0x4C, false).unwrap().0 > 19.0);
        assert_eq!(key_place(0x7F, false), None);
        assert_eq!((key_place(0x0E, false), key_place(0x1C, false), key_place(0x39, false)), (Some((14.0, 1.0)), Some((13.875, 3.0)), Some((6.9, 5.0))));
        // A keyboard's own lights: a whole one is wider in keys than one without arrows.
        assert_eq!((on_keys(1.0, 1.0, 104), on_keys(1.0, 0.0, 61), on_keys(0.0, 0.5, 87)), ((22.0, 5.0), (14.5, 0.0), (0.5, 2.5)));

        // A press lights its own place at once, everything that isn't a keyboard too, and fades.
        let before = now();
        assert_eq!(glow_at(None, 1.0, before), 0.0);
        pressed(a.0, a.1);
        let then = now();
        assert!(glow_at(Some(a), 1.0, then) > 0.95 && glow_at(None, 1.0, then) > 0.95);
        assert_eq!(glow_at(Some((20.0, 0.0)), 1.0, then), 0.0, "far from the key");
        let half = glow_at(Some(a), 1.0, then + 500);
        assert!((0.2..0.3).contains(&half), "{half}");
        assert_eq!(glow_at(Some(a), 1.0, then + 1001), 0.0);
        // The ring has reached a key seven keys away half a second later.
        assert!(glow_at(Some((a.0 + 7.0, a.1)), 1.0, then + 500) > 0.05);
    }
}
