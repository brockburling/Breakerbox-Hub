//! The motherboard's SMBus through PawnIO, the signed driver the user
//! installs with Breakerbox, and its official module for AMD boards
//! (`SmbusPIIX4.bin`, shipped unchanged).

use crate::Smbus;
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

/// PawnIO's device type, and its control codes: buffered, any access.
const fn code(function: u32) -> u32 {
    (41394 << 16) | (function << 2)
}
const LOAD: u32 = code(0x821);
const EXECUTE: u32 = code(0x841);
/// A function's name takes this many bytes, zero filled.
const NAME: usize = 32;

const READ: u64 = 1;
const WRITE: u64 = 0;
const BYTE_DATA: u64 = 2;
const BLOCK_DATA: u64 = 5;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// AMD's SMBus, with the module loaded and the wire the memory is on
/// chosen. Puts the wire's choice back when dropped.
pub struct Piix4 {
    driver: HANDLE,
    /// Every program that uses this wire takes this Windows lock around
    /// each transfer, so two never talk at once.
    lock: HANDLE,
    port_before: Option<u64>,
}

// SAFETY: the handles are plain Windows handles, usable from any one
// thread at a time, which `&mut self` on every call sees to.
unsafe impl Send for Piix4 {}

impl Piix4 {
    /// `module` is the bytes of `SmbusPIIX4.bin`. `Err` says in plain
    /// words what is missing.
    pub fn open(module: &[u8]) -> Result<Piix4, String> {
        // SAFETY: opens PawnIO's device by its documented name and hands
        // it the module's bytes with their true length; the lock is made
        // by name with no special rights.
        unsafe {
            let driver = CreateFileW(wide(r"\\?\GLOBALROOT\Device\PawnIO").as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            if driver == INVALID_HANDLE_VALUE {
                return Err(format!("PawnIO isn't installed, or wouldn't open ({}).", std::io::Error::last_os_error()));
            }
            let lock = CreateMutexW(std::ptr::null(), 0, wide(r"Global\Access_SMBUS.HTP.Method").as_ptr());
            let mut bus = Piix4 { driver, lock, port_before: None };
            let mut returned = 0u32;
            if DeviceIoControl(driver, LOAD, module.as_ptr().cast(), module.len() as u32, std::ptr::null_mut(), 0, &mut returned, std::ptr::null_mut()) == 0 {
                return Err(format!("PawnIO wouldn't take its SMBus module for this board ({}).", std::io::Error::last_os_error()));
            }
            // The memory is on the wire's first port.
            let before = bus.execute("ioctl_piix4_port_sel", &[0], 1).map_err(|err| format!("The board's SMBus couldn't be chosen ({err})."))?;
            bus.port_before = before.first().copied();
            Ok(bus)
        }
    }

    /// Runs one of the module's functions, under the shared lock.
    fn execute(&mut self, name: &str, numbers: &[u64], out: usize) -> Result<Vec<u64>, i32> {
        let mut input = vec![0u8; NAME];
        input[..name.len().min(NAME - 1)].copy_from_slice(&name.as_bytes()[..name.len().min(NAME - 1)]);
        input.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        let mut output = vec![0u64; out];
        let mut returned = 0u32;
        // SAFETY: both buffers are alive for the call and passed with
        // their true lengths in bytes; the lock is waited for and given
        // back around the one call.
        let done = unsafe {
            let waited = if self.lock.is_null() { WAIT_OBJECT_0 } else { WaitForSingleObject(self.lock, 2000) };
            if waited != WAIT_OBJECT_0 && waited != WAIT_ABANDONED {
                return Err(-16);
            }
            let done = DeviceIoControl(self.driver, EXECUTE, input.as_ptr().cast::<c_void>(), input.len() as u32, output.as_mut_ptr().cast::<c_void>(), (out * 8) as u32, &mut returned, std::ptr::null_mut());
            if !self.lock.is_null() {
                ReleaseMutex(self.lock);
            }
            done
        };
        if done == 0 {
            return Err(-(std::io::Error::last_os_error().raw_os_error().unwrap_or(1)));
        }
        Ok(output)
    }
}

/// A block as the module takes it: its length, then its bytes, packed
/// low byte first into five 64-bit numbers.
fn packed(data: &[u8]) -> [u64; 5] {
    let mut bytes = [0u8; 40];
    bytes[0] = data.len() as u8;
    bytes[1..=data.len()].copy_from_slice(data);
    std::array::from_fn(|number| u64::from_le_bytes(std::array::from_fn(|byte| bytes[number * 8 + byte])))
}

impl Smbus for Piix4 {
    fn read_byte(&mut self, address: u8, command: u8) -> Result<u8, i32> {
        let out = self.execute("ioctl_smbus_xfer", &[address as u64, READ, command as u64, BYTE_DATA], 1)?;
        Ok(out[0] as u8)
    }
    fn write_byte(&mut self, address: u8, command: u8, value: u8) -> Result<(), i32> {
        self.execute("ioctl_smbus_xfer", &[address as u64, WRITE, command as u64, BYTE_DATA, value as u64], 1).map(|_| ())
    }
    fn write_block(&mut self, address: u8, command: u8, data: &[u8]) -> Result<(), i32> {
        if data.is_empty() || data.len() > 32 {
            return Err(-22);
        }
        let mut numbers = vec![address as u64, WRITE, command as u64, BLOCK_DATA];
        numbers.extend(packed(data));
        self.execute("ioctl_smbus_xfer", &numbers, 5).map(|_| ())
    }
}

impl Drop for Piix4 {
    fn drop(&mut self) {
        if let Some(port) = self.port_before.take().filter(|port| *port != 0) {
            let _ = self.execute("ioctl_piix4_port_sel", &[port], 1);
        }
        // SAFETY: closes the two handles this owns, once.
        unsafe {
            CloseHandle(self.driver);
            if !self.lock.is_null() {
                CloseHandle(self.lock);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_control_codes_are_pawnios() {
        assert_eq!(LOAD, 0xA1B2_2084);
        assert_eq!(EXECUTE, 0xA1B2_2104);
    }

    #[test]
    fn a_block_is_packed_length_first_low_byte_first() {
        let numbers = packed(&[0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99]);
        assert_eq!(numbers[0], 0x7766_5544_3322_1109);
        assert_eq!(numbers[1], 0x0000_0000_0000_9988);
        assert_eq!(packed(&[0xAB; 32])[4] >> 8, 0, "nothing past the 33rd byte");
    }
}
