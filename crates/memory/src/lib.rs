//! The lights on memory sticks. They sit on the motherboard's SMBus, a
//! wire shared with each stick's own record of what it is and with its
//! power chip, so this crate is strict about where it writes: only to an
//! address that has first answered as a light controller Breakerbox
//! knows.

pub mod corsair;
pub mod keeper;
#[cfg(windows)]
pub mod pawnio;

/// The motherboard's SMBus, as far as lights need it. `Err` is the
/// wire's own number for what went wrong.
pub trait Smbus {
    fn read_byte(&mut self, address: u8, command: u8) -> Result<u8, i32>;
    fn write_byte(&mut self, address: u8, command: u8, value: u8) -> Result<(), i32>;
    /// Up to 32 bytes in one go.
    fn write_block(&mut self, address: u8, command: u8, data: &[u8]) -> Result<(), i32>;
}
