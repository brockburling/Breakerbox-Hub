//! The few registry lines an install writes.

use crate::wide;
use serde::{Deserialize, Serialize};
use std::io;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW,
};

/// Whose part of the registry: this user's, or the whole PC's (which needs
/// Windows' permission to change).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

/// A registry key: where a few named values are kept.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Key {
    pub hive: Hive,
    pub path: String,
}

fn failed(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code as i32)
}

impl Key {
    fn root(&self) -> HKEY {
        match self.hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }

    pub fn exists(&self) -> bool {
        let path = wide(&self.path);
        let mut opened: HKEY = std::ptr::null_mut();
        // SAFETY: a zero-ended name; the handle is closed straight away.
        unsafe {
            if RegOpenKeyExW(self.root(), path.as_ptr(), 0, KEY_READ, &mut opened) != ERROR_SUCCESS {
                return false;
            }
            RegCloseKey(opened);
        }
        true
    }

    fn set(&self, name: &str, kind: u32, data: &[u8]) -> io::Result<()> {
        let (path, name) = (wide(&self.path), wide(name));
        // SAFETY: zero-ended names; the data is passed with its length;
        // the handle is closed before returning.
        let done = unsafe {
            let mut opened: HKEY = std::ptr::null_mut();
            let made = RegCreateKeyExW(
                self.root(),
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut opened,
                std::ptr::null_mut(),
            );
            if made != ERROR_SUCCESS {
                return Err(failed(made));
            }
            let done = RegSetValueExW(opened, name.as_ptr(), 0, kind, data.as_ptr(), data.len() as u32);
            RegCloseKey(opened);
            done
        };
        if done == ERROR_SUCCESS { Ok(()) } else { Err(failed(done)) }
    }

    pub fn set_text(&self, name: &str, text: &str) -> io::Result<()> {
        let text: Vec<u8> = wide(text).into_iter().flat_map(u16::to_le_bytes).collect();
        self.set(name, REG_SZ, &text)
    }

    pub fn set_number(&self, name: &str, number: u32) -> io::Result<()> {
        self.set(name, REG_DWORD, &number.to_le_bytes())
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let (path, name) = (wide(&self.path), wide(name));
        let mut text = [0u16; 2048];
        let mut bytes = (text.len() * 2) as u32;
        // SAFETY: zero-ended names, and a buffer passed with its size in
        // bytes; only text is asked for.
        let found = unsafe {
            RegGetValueW(self.root(), path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut bytes)
        };
        (found == ERROR_SUCCESS).then(|| {
            let end = text.iter().position(|&unit| unit == 0).unwrap_or(text.len());
            String::from_utf16_lossy(&text[..end])
        })
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        let (path, name) = (wide(&self.path), wide(name));
        let mut number = 0u32;
        let mut bytes = 4u32;
        // SAFETY: zero-ended names, and four bytes for a number.
        let found = unsafe {
            RegGetValueW(
                self.root(),
                path.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                std::ptr::null_mut(),
                (&mut number as *mut u32).cast(),
                &mut bytes,
            )
        };
        (found == ERROR_SUCCESS).then_some(number)
    }

    /// Removes one value. Fine if it, or the key, is already gone.
    pub fn remove_value(&self, name: &str) -> io::Result<()> {
        let (path, name) = (wide(&self.path), wide(name));
        // SAFETY: zero-ended names; the handle is closed before returning.
        let done = unsafe {
            let mut opened: HKEY = std::ptr::null_mut();
            match RegOpenKeyExW(self.root(), path.as_ptr(), 0, KEY_WRITE, &mut opened) {
                ERROR_SUCCESS => {}
                ERROR_FILE_NOT_FOUND => return Ok(()),
                other => return Err(failed(other)),
            }
            let done = RegDeleteValueW(opened, name.as_ptr());
            RegCloseKey(opened);
            done
        };
        match done {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(failed(other)),
        }
    }

    /// Removes the key and everything under it. Fine if it is already
    /// gone.
    pub fn remove(&self) -> io::Result<()> {
        let path = wide(&self.path);
        // SAFETY: a zero-ended name. First everything under the key, then
        // the key itself.
        let done = unsafe {
            match RegDeleteTreeW(self.root(), path.as_ptr()) {
                ERROR_SUCCESS => RegDeleteKeyW(self.root(), path.as_ptr()),
                other => other,
            }
        };
        match done {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            other => Err(failed(other)),
        }
    }
}
