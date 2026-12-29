//! Breakerbox Camera: a camera other programs can pick, which shows the
//! picture Breakerbox Hub sends it (the real camera's, with effects).
//! Windows' own camera service loads this library to be that camera.

pub mod shared;

#[cfg(windows)]
mod com;
#[cfg(windows)]
pub use com::{DllCanUnloadNow, DllGetClassObject};
#[cfg(windows)]
pub mod feed;
#[cfg(windows)]
pub mod probe;
