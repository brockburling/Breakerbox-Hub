//! Putting Breakerbox on a PC and taking it off again. Setup and the
//! uninstaller are thin programs over this.
//!
//! Everything an install touches is named in `Places`, so the tests can
//! install into places of their own. What an install made is written down
//! in a `Manifest` in the install folder, and uninstalling removes exactly
//! that and nothing else.

mod drivers;
mod elevate;
mod manifest;
mod places;
mod registry;
mod remove;
mod setup;
pub mod shortcut;

pub use elevate::{can_write_in, is_elevated, run_elevated, start_elevated};
pub use manifest::{MANIFEST_FILE, Manifest};
pub use places::{OLD_UNINSTALL_KEY, Places, RUN_KEY, Scope, UNINSTALL_KEY, common_files, installed_at, old_install_at, program_files, program_folders};
pub use registry::{Hive, Key};
pub use remove::{replace_old_install, uninstall};
pub use setup::{APP_FILE, OLD_APP_FILE, PAWNIO_LICENSE_FILE, PAWNIO_SETUP_FILE, Payload, UNINSTALL_FILE, USBIP_LICENSE_FILE, USBIP_SETUP_FILE, install, stop_running};
pub use drivers::{Extra, PAWNIO_ARGUMENTS, USBIP_ARGUMENTS, add_extra, extras, pawnio_is_there, remove_extra, signed, usbip_is_there};
pub use shortcut::{create as create_shortcut, pick_folder, target as shortcut_target};

/// What went wrong, in words for the person installing.
#[derive(Debug)]
pub struct SetupError(pub String);

impl std::fmt::Display for SetupError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SetupError {}

/// Turns a system error into one that says what was being done.
pub(crate) fn while_doing(what: impl std::fmt::Display) -> impl FnOnce(std::io::Error) -> SetupError {
    move |err| SetupError(format!("Couldn't {what}: {err}"))
}

/// Text as Windows wants it: UTF-16 with a zero at the end.
pub(crate) fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}
