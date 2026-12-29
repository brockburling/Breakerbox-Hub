//! Reading a USB maker and product number out of Windows' id for a device.

use breakerbox_core::Maker;

/// A USB device's numbers, from its Windows id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsbId {
    pub vid: u16,
    pub pid: u16,
    pub serial: Option<String>,
}

/// Reads `USB\VID_xxxx&PID_xxxx\...`: a whole device on the USB bus. The
/// separate functions of one device (`&MI_00`) and ids from other buses
/// give `None`, so each device is counted once.
pub fn parse_instance_id(id: &str) -> Option<UsbId> {
    let mut parts = id.split('\\');
    if !parts.next()?.eq_ignore_ascii_case("USB") {
        return None;
    }
    let (mut vid, mut pid) = (None, None);
    for piece in parts.next()?.split('&') {
        let (key, value) = piece.split_once('_')?;
        match key.to_ascii_uppercase().as_str() {
            "VID" => vid = Some(four_hex(value)?),
            "PID" => pid = Some(four_hex(value)?),
            "REV" => {}
            _ => return None,
        }
    }
    let serial = parts.next().filter(|s| !s.is_empty()).map(str::to_string);
    Some(UsbId { vid: vid?, pid: pid?, serial })
}

fn four_hex(text: &str) -> Option<u16> {
    if text.len() != 4 {
        return None;
    }
    u16::from_str_radix(text, 16).ok()
}

/// Whose device a USB maker number is.
pub fn maker_of(vid: u16) -> Maker {
    match vid {
        0x1B1C => Maker::Corsair,
        0x046D => Maker::Logitech,
        0x0FD9 => Maker::Elgato,
        0x0B05 => Maker::Asus,
        0x1532 => Maker::Razer,
        0x1E71 => Maker::Nzxt,
        _ => Maker::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::Maker;

    #[test]
    fn parses_a_top_level_id() {
        let u = parse_instance_id(r"USB\VID_1B1C&PID_0C3F\A1B2C3D4").unwrap();
        assert_eq!((u.vid, u.pid, u.serial.as_deref()), (0x1B1C, 0x0C3F, Some("A1B2C3D4")));
    }

    #[test]
    fn lower_case_is_read_too() {
        let u = parse_instance_id(r"usb\vid_046d&pid_c53a\8&f2cb6fa&0&12").unwrap();
        assert_eq!((u.vid, u.pid), (0x046D, 0xC53A));
    }

    #[test]
    fn skips_interfaces_and_other_buses() {
        assert!(parse_instance_id(r"USB\VID_1B1C&PID_0C3F&MI_00\B&12345678&0&0000").is_none());
        assert!(parse_instance_id(r"HID\VID_046D&PID_C53A&MI_02&COL01\A&6CEF3DB&0&0000").is_none());
        assert!(parse_instance_id(r"SWD\MMDEVAPI\{0.0.0.00000000}.{D5DB5B68}").is_none());
    }

    #[test]
    fn nonsense_is_not_a_device() {
        assert!(parse_instance_id("").is_none());
        assert!(parse_instance_id(r"USB\VID_ZZZZ&PID_0C3F\1").is_none());
        assert!(parse_instance_id(r"USB\VID_1B1C").is_none());
        assert!(parse_instance_id(r"USB\VID_1B1C&PID_0C\1").is_none());
    }

    #[test]
    fn a_revision_part_is_allowed() {
        let u = parse_instance_id(r"USB\VID_0FD9&PID_0078&REV_0100\FW09").unwrap();
        assert_eq!((u.vid, u.pid, u.serial.as_deref()), (0x0FD9, 0x0078, Some("FW09")));
    }

    #[test]
    fn makers_by_number() {
        assert_eq!(maker_of(0x1B1C), Maker::Corsair);
        assert_eq!(maker_of(0x046D), Maker::Logitech);
        assert_eq!(maker_of(0x0FD9), Maker::Elgato);
        assert_eq!(maker_of(0x0B05), Maker::Asus);
        assert_eq!(maker_of(0x1532), Maker::Razer);
        assert_eq!(maker_of(0x1E71), Maker::Nzxt);
        assert_eq!(maker_of(0x0BDA), Maker::Other);
    }
}
