//! Reaching a USB device of the kind the hub is (a "HID" device, the
//! family keyboards and mice belong to): finding it in Windows' own list,
//! opening it, and passing one message out and one answer back.
//!
//! Finding a device opens nothing and sends nothing. Only `HidDevice`
//! talks to one.

#[cfg(windows)]
mod windows;

#[cfg(windows)]
pub use windows::{Buttons, Door, HidDevice, Listed, camera_plugged, doors, find, find_all, list, xbox, xbox_battery};

/// Whether a device path from Windows' list is the HID device of this
/// maker and product, on this one of the product's USB interfaces.
pub fn path_matches(path: &str, vid: u16, pid: u16, interface: u8) -> bool {
    let path = path.to_lowercase();
    path.contains(&format!("vid_{vid:04x}&pid_{pid:04x}&mi_{interface:02x}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HUB: &str = r"\\?\hid#vid_1b1c&pid_0c3f&mi_00#c&1234567&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";

    #[test]
    fn a_path_is_matched_by_maker_product_and_interface() {
        assert!(path_matches(HUB, 0x1B1C, 0x0C3F, 0));
        assert!(path_matches(&HUB.to_uppercase(), 0x1B1C, 0x0C3F, 0), "Windows isn't steady about the case");
        assert!(!path_matches(HUB, 0x1B1C, 0x0C3F, 1), "the hub's other interface");
        assert!(!path_matches(HUB, 0x1B1C, 0x0C1E, 0), "another Corsair device");
        assert!(!path_matches(HUB, 0x046D, 0x0C3F, 0), "another maker");
    }
}
