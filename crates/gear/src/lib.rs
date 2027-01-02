//! Lights on the gear of many makers: keyboards, mice, mats, headsets.
//!
//! Each family of devices has a way of being spoken to: Windows' own
//! standard for lit devices ("Dynamic Lighting", which many makers
//! follow), the open one of VIA keyboards, and those of single makers. All
//! of them come out as the same thing here, a `Lit`: a name, where its
//! lights sit, and a way to show a color on each.
//!
//! What is sent lives in a device's working memory only: every family's
//! "store this" message is left out, so moving effects wear nothing. The
//! few that know no other way than into their memory get the steady color,
//! and only when it changes.

pub mod deck;
pub mod commander;
pub mod gigabyte;
pub mod headset;
pub mod fifine;
pub mod hubs;
pub mod jpeg;
mod keys;
mod keys_more;
pub mod lamps;
pub mod logitech;
pub mod makers;
pub mod net;
pub mod nzxt;
pub mod pad_names;
pub mod pads;
pub mod pretend;
pub mod razer;
pub mod redragon;
pub mod razer_keys;
pub mod rongyuan;
pub mod via;

/// What carries messages to one device: a plugged-in one, or a pretend
/// one in tests. Every report has its number as its first byte.
pub trait Wire: Send {
    fn write(&mut self, report: &[u8]) -> Result<(), String>;
    /// The next report the device sends by itself, or `None` when none comes in time.
    fn read(&mut self) -> Result<Option<Vec<u8>>, String>;
    fn set_feature(&mut self, report: &[u8]) -> Result<(), String>;
    /// Asks for feature report `number`, `size` bytes long with its number.
    fn get_feature(&mut self, number: u8, size: usize) -> Result<Vec<u8>, String>;
    /// Asks for what the device last said, as report `number`, instead of waiting for it.
    fn get_input(&mut self, _number: u8, _size: usize) -> Result<Vec<u8>, String> {
        Err("can't be asked".to_string())
    }
    /// Forgets what the device said and nobody read.
    fn flush(&mut self) {}
}

/// Something that turns fans, and maybe a pump: asked how they are doing, and told how fast each is to turn.
pub trait Turns: Send {
    fn name(&self) -> &str;
    /// The pump and the fans, as last heard.
    fn turning(&self) -> &[nzxt::Turning];
    /// How warm its liquid is, where it has any and says.
    fn liquid(&self) -> Option<f32> {
        None
    }
    /// Takes in what it says of itself.
    fn listen(&mut self) -> Result<(), String>;
    /// Gives one of them a speed, in percent.
    fn set(&mut self, place: u8, percent: u8) -> Result<(), String>;
    /// Before Breakerbox lets go: its own settings again, or speeds that are safe with nothing watching.
    fn leave_safe(&mut self);
    /// How long between two listens, in thousandths of a second.
    fn pace(&self) -> u64 {
        200
    }
    /// Lights it has that can only be lit through it: how many on each of its ports that has any.
    fn lights(&self) -> &[usize] {
        &[]
    }
    /// Shows a color on each of those lights, port after port.
    fn show(&mut self, _: &[[u8; 3]]) -> Result<(), String> {
        Ok(())
    }
}

/// What a device is, for its name on the page and its card on Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Mouse,
    Mat,
    Headset,
    Controller,
    /// A hub that fans and strips are on.
    Hub,
    /// Lights and nothing else: a strip, a lamp, a room's bulbs.
    Lights,
    Microphone,
    Other,
}

/// A device with lights Breakerbox can set.
pub trait Lit: Send {
    fn name(&self) -> &str;
    fn kind(&self) -> Kind;
    /// Where each light sits on the device: across and down, 0 to 1.
    fn spots(&self) -> &[(f32, f32)];
    /// Shows a color on each light, in the order of `spots`.
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String>;
    /// The least time between two looks, in thousandths of a second.
    fn pace(&self) -> u64 {
        50
    }
    /// Whether it can follow a moving effect; one that can't gets the steady color.
    fn moves(&self) -> bool {
        true
    }
    /// How soon an unchanged look has to be said again, in thousandths of a
    /// second, for a device that goes back to its own when it hears nothing.
    fn again(&self) -> Option<u64> {
        None
    }
    /// Its own lighting again, where the device has a way back to it.
    fn let_go(&mut self) {}
    /// Something that happened since this was last asked and is worth writing down.
    fn note(&mut self) -> Option<String> {
        None
    }
    /// What the user has to change for its colors to be seen, where that is known.
    fn needs(&self) -> Option<&'static str> {
        None
    }
    /// There are other ways to light it, to be tried where its colors aren't seen.
    fn can_try(&self) -> bool {
        false
    }
}

/// Lights in rows, evenly spread.
fn grid(rows: usize, across: usize) -> Vec<(f32, f32)> {
    let place = |at: usize, of: usize| if of < 2 { 0.5 } else { at as f32 / (of - 1) as f32 };
    (0..rows).flat_map(|row| (0..across).map(move |column| (place(column, across), place(row, rows)))).collect()
}

#[cfg(windows)]
mod real;
#[cfg(windows)]
pub use real::{Found, FoundPad, PadSort, fan_box_here, headsets, look, look_all, nzxt_here, open, open_fan_box, open_headset, open_razer_mouse, open_wire, pads_here, razer_mouse_here, razer_keypad_here, redragon_here, RazerKeypad};

/// Elsewhere there is no list to look through.
#[cfg(not(windows))]
pub fn nzxt_here() -> bool {
    false
}

#[cfg(not(windows))]
pub fn fan_box_here() -> Option<u16> {
    None
}
