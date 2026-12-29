//! The Corsair iCUE LINK System Hub (1B1C:0C3F): the messages it takes and
//! the answers it gives. Nothing here touches a device; `frames` only
//! builds and reads bytes.
//!
//! How the hub behaves was learned from open projects that already drive
//! it: OpenLinkHub (GPL-3.0), a liquidctl driver sketch by the same
//! author, and the Fan Control CorsairLink plugin. They are references
//! for the hub's behaviour only. No code of theirs is used here.

#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod frames;
pub mod hub;

pub use frames::{Attached, Endpoint, Firmware, FrameError, Kind};
pub use hub::{Hub, HubError, Transport, TransportError};
