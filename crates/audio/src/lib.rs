//! The PC's sound devices, as Windows has them: each thing that plays
//! or records, its name, whether it is switched on, and how loud it is
//! set. Nothing here is special to one maker's device.

pub mod effects;
pub mod mix;
pub mod voice;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub mod stream;
#[cfg(windows)]
pub use crate::windows::{Endpoint, Meter, Session, endpoints, program_levels, program_output, program_voice_output, programs_playing, programs_running, set_program_level, set_program_output, set_usual, sound_thread, usual};

/// Which way sound goes through a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Plays,
    Records,
}

/// How loud a device is set, in Windows' own terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// The range in decibels, and the step.
    pub lowest_db: f32,
    pub highest_db: f32,
    pub step_db: f32,
    pub now_db: f32,
    /// 0 to 1, as Windows' own slider shows it.
    pub now: f32,
    pub muted: bool,
}
