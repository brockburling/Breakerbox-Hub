//! A trial (2026-12-23): a sound device Breakerbox makes itself, with a
//! name of its own, and no sound driver of Breakerbox's.
//!
//! How it works: USB/IP is an open way of carrying a USB device's
//! conversation over a network connection. A USB/IP client on the PC
//! (usbip-win2 on Windows, the kernel's own vhci on Linux) shows Windows
//! a USB device whose every answer comes from a server. Here Breakerbox
//! is that server, on this PC only (127.0.0.1), and the device it
//! describes is a plain USB microphone or speaker (USB Audio Class
//! 1.0), which Windows runs with its own USB sound driver.
//!
//! Written from the two open standards: the USB/IP protocol as the
//! Linux kernel documents it (Documentation/usb/usbip_protocol.rst) and
//! the USB Device Class Definition for Audio Devices 1.0. No code from
//! any USB/IP project is used.
//!
//! - `wire`: USB/IP's messages as bytes.
//! - `device`: what the microphone, or the speaker, says about itself.
//! - `server`: the listening side, and the clock the sound leaves by.

pub mod device;
pub mod server;
pub mod wire;

pub use device::{CHANNELS, PACKET_FRAMES, RATE, Way};
pub use server::{Seen, Server, Sink, Source};
