//! Breakerbox Camera: a camera other programs can pick, which shows the
//! picture Breakerbox Hub sends it (the real camera's, with effects).
//! On Windows 11 Windows' own camera service loads this library to be
//! that camera; on Windows 10 the program using the camera does.

pub mod shared;

#[cfg(windows)]
mod com;
#[cfg(windows)]
pub use com::{DllCanUnloadNow, DllGetClassObject};
#[cfg(windows)]
pub mod feed;
#[cfg(windows)]
pub mod probe;
#[cfg(windows)]
pub mod show;
