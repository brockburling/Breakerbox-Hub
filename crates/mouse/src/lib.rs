//! Logitech mice. They speak HID++ 2.0: every ability of a device is a
//! numbered "feature", the device says where each one it has sits, and a
//! request names a feature's place, one of its functions, and up to
//! sixteen bytes. How this works is known from Logitech's published
//! notes and the open projects Solaar and libratbag; the code is
//! Breakerbox's own.

pub mod buttons;
pub mod hidpp;
pub mod mind;
