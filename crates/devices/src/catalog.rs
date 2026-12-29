//! The devices Breakerbox has an entry for.

use breakerbox_core::{Kind, Support};

/// What Breakerbox knows about one model.
#[derive(Debug)]
pub struct Known {
    pub name: &'static str,
    pub kind: Kind,
    pub support: Support,
}

/// Maker number, product number, entry. The user's own devices first
/// (found by the inventory of 2026-12-21).
static KNOWN: &[(u16, u16, Known)] = &[
    // Cooling and lighting through it have been seen working on the
    // user's own hub.
    (0x1B1C, 0x0C3F, Known { name: "iCUE LINK System Hub", kind: Kind::Hub, support: Support::Ready }),
    (0x1B1C, 0x0C1E, Known { name: "LS100 light strips", kind: Kind::Lights, support: Support::Ready }),
    (0x1B1C, 0x1BD4, Known { name: "K70 RGB PRO", kind: Kind::Keyboard, support: Support::Ready }),
    (0x046D, 0xC53A, Known { name: "POWERPLAY", kind: Kind::Mat, support: Support::Ready }),
    (0x0FD9, 0x0070, Known { name: "Wave:3", kind: Kind::Microphone, support: Support::Ready }),
    (0x0FD9, 0x0078, Known { name: "Facecam", kind: Kind::Camera, support: Support::Ready }),
];

/// Things on the USB list that aren't hardware: a vendor app's own
/// make-believe devices. Left off the Devices page.
static NOT_HARDWARE: &[(u16, u16)] = &[
    // Wave Link's virtual sound device ("Virtual UAC2 Device").
    (0x0FD9, 0x0096),
];

pub fn is_hardware(vid: u16, pid: u16) -> bool {
    !NOT_HARDWARE.contains(&(vid, pid))
}

pub fn lookup(vid: u16, pid: u16) -> Option<&'static Known> {
    KNOWN.iter().find(|(v, p, _)| *v == vid && *p == pid).map(|(_, _, known)| known)
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::{Kind, Support};

    #[test]
    fn knows_the_hub() {
        let hub = lookup(0x1B1C, 0x0C3F).unwrap();
        assert_eq!(hub.name, "iCUE LINK System Hub");
        assert_eq!(hub.kind, Kind::Hub);
        assert_eq!(hub.support, Support::Ready);
    }

    #[test]
    fn knows_everything_on_this_desk() {
        // The light strips are driven already.
        let strips = lookup(0x1B1C, 0x0C1E).expect("the LS100");
        assert_eq!((strips.kind, strips.support), (Kind::Lights, Support::Ready));
        // The keyboard's and the mat's lights too, as the user has seen.
        for (pair, kind) in [((0x1B1C, 0x1BD4), Kind::Keyboard), ((0x046D, 0xC53A), Kind::Mat)] {
            let known = lookup(pair.0, pair.1).expect("on the desk");
            assert_eq!((known.kind, known.support), (kind, Support::Ready));
        }
        for (vid, pid, kind) in [
            (0x0FD9, 0x0070, Kind::Microphone),
            (0x0FD9, 0x0078, Kind::Camera),
        ] {
            let known = lookup(vid, pid).unwrap_or_else(|| panic!("{vid:04X}:{pid:04X} is missing"));
            // The camera has its page, and the microphone feeds Mic out.
            assert_eq!((known.kind, known.support), (kind, Support::Ready));
        }
    }

    #[test]
    fn does_not_know_strangers() {
        assert!(lookup(0x1B1C, 0xFFFF).is_none());
        assert!(lookup(0x0BDA, 0x8153).is_none());
    }
}
