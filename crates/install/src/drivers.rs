//! The two drivers Setup offers to add, which stay their makers' own:
//! each has its own line in Windows' list of installed apps, and other
//! programs may use them too.

use crate::registry::{Hive, Key};

/// Whether PawnIO is on this PC already.
pub fn pawnio_is_there() -> bool {
    Key { hive: Hive::LocalMachine, path: r"SYSTEM\CurrentControlSet\Services\PawnIO".to_string() }.exists()
}

/// Whether usbip-win2 is on this PC already, whichever version.
pub fn usbip_is_there() -> bool {
    Key { hive: Hive::LocalMachine, path: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{199505b0-b93d-4521-a8c7-897818e0205a}_is1".to_string() }.exists()
}
