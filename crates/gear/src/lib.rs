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
pub mod gigabyte;
pub mod headset;
pub mod jpeg;
mod keys;
mod keys_more;
pub mod lamps;
pub mod logitech;
pub mod makers;
pub mod nzxt;
pub mod pad_names;
pub mod pads;
pub mod pretend;
pub mod razer;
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
}

/// What a device is, for its name on the page and its card on Home.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Keyboard,
    Mouse,
    Mat,
    Headset,
    Controller,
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
}

/// Lights in rows, evenly spread.
fn grid(rows: usize, across: usize) -> Vec<(f32, f32)> {
    let place = |at: usize, of: usize| if of < 2 { 0.5 } else { at as f32 / (of - 1) as f32 };
    (0..rows).flat_map(|row| (0..across).map(move |column| (place(column, across), place(row, rows)))).collect()
}

#[cfg(windows)]
mod real;
#[cfg(windows)]
pub use real::{Found, FoundPad, PadSort, headsets, look, nzxt_here, open, open_headset, open_nzxt, open_wire, pads_here};

/// Elsewhere there is no list to look through.
#[cfg(not(windows))]
pub fn nzxt_here() -> bool {
    false
}
