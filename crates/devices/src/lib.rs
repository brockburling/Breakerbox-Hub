//! What is connected: Windows' own device list, matched against the
//! devices Breakerbox knows. Nothing here opens a device or sends it
//! anything.

pub mod catalog;
pub mod ids;
pub mod services;
#[cfg(windows)]
pub mod windows_list;

#[cfg(windows)]
pub use windows_list::WindowsLister;

pub use catalog::{Known, lookup};
pub use ids::{UsbId, maker_of, parse_instance_id};

use breakerbox_core::{DeviceInfo, Kind, Maker, Support};

/// One entry of the system's device list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Present {
    /// The system's id for it, such as `USB\VID_1B1C&PID_0C3F\...`.
    pub instance_id: String,
    /// The name the device gives for itself, when the system has it.
    pub reported_name: Option<String>,
}

/// Where the device list and the list of running programs come from: the
/// system for real, a hand-made list in tests.
pub trait Lister: Send + Sync {
    fn present(&self) -> Vec<Present>;
    /// Names of running programs, without `.exe`.
    fn running(&self) -> Vec<String>;
}

/// What holds Corsair's devices when iCUE itself has been closed but its
/// background service is still running.
pub const ICUE_SERVICE: &str = "iCUE's service";

/// The vendor app that has a device of this maker and kind right now, if
/// it is running. Breakerbox leaves such a device alone.
pub fn holder(maker: Maker, kind: Kind, running: &[String]) -> Option<&'static str> {
    let runs = |wanted: &dyn Fn(&str) -> bool| running.iter().any(|name| wanted(&name.to_lowercase()));
    // A lighting program for every maker's lights at once has whatever
    // it can light: two programs sending colors to one device make it flicker.
    // Only lights: a mouse's buttons and speeds, a microphone or a camera aren't theirs.
    if matches!((maker, kind), (Maker::Corsair, _) | (Maker::Logitech, Kind::Mat)) {
        if runs(&|name| name.contains("openrgb")) {
            return Some("OpenRGB");
        }
        if runs(&|name| name.contains("signalrgb")) {
            return Some("SignalRGB");
        }
    }
    match (maker, kind) {
        // iCUE itself; or, with iCUE closed, a service of its that goes
        // on running and can still reach the devices. Each is called
        // what it is: a closed iCUE isn't said to be running.
        (Maker::Corsair, _) if runs(&|name| name == "icue") => Some("iCUE"),
        (Maker::Corsair, _) => runs(&|name| matches!(name, "corsair.service" | "corsairdevicecontrolservice")).then_some(ICUE_SERVICE),
        (Maker::Logitech, _) => runs(&|name| name == "lghub_agent").then_some("G HUB"),
        (Maker::Elgato, Kind::Camera) => {
            runs(&|name| name.contains("camerahub") || name.contains("camera hub")).then_some("Camera Hub")
        }
        (Maker::Elgato, _) => runs(&|name| name == "elgato.wavelink").then_some("Wave Link"),
        _ => None,
    }
}

fn maker_name(maker: Maker) -> &'static str {
    match maker {
        Maker::Corsair => "Corsair",
        Maker::Logitech => "Logitech",
        Maker::Elgato => "Elgato",
        Maker::Asus => "ASUS",
        Maker::Razer => "Razer",
        Maker::Nzxt => "NZXT",
        Maker::Other => "Unknown",
    }
}

/// Everything connected that comes from a maker Breakerbox covers, each
/// device once, sorted by maker and then name.
pub fn discover(lister: &dyn Lister) -> Vec<DeviceInfo> {
    let running = lister.running();
    let mut seen = std::collections::HashSet::new();
    let mut found = Vec::new();
    for present in lister.present() {
        let Some(usb) = parse_instance_id(&present.instance_id) else { continue };
        let maker = maker_of(usb.vid);
        let known = lookup(usb.vid, usb.pid);
        if (maker == Maker::Other && known.is_none()) || !catalog::is_hardware(usb.vid, usb.pid) {
            continue;
        }
        if !seen.insert(present.instance_id.to_uppercase()) {
            continue;
        }
        let (name, kind, support) = match known {
            Some(known) => (known.name.to_string(), known.kind, known.support),
            None => {
                let name = present
                    .reported_name
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| format!("{} device {:04X}:{:04X}", maker_name(maker), usb.vid, usb.pid));
                (name, Kind::Other, Support::Unknown)
            }
        };
        let held_by = holder(maker, kind, &running).map(str::to_string);
        found.push(DeviceInfo { id: present.instance_id, vid: usb.vid, pid: usb.pid, name, maker, kind, support, held_by });
    }
    found.sort_by_key(|device| (device.maker, device.name.to_lowercase()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use breakerbox_core::{Kind, Maker, Support};
    use std::sync::Mutex;

    /// A device list and a process list that tests set by hand.
    struct Fake {
        present: Mutex<Vec<Present>>,
        running: Vec<String>,
    }

    impl Fake {
        fn new(ids: &[(&str, Option<&str>)], running: &[&str]) -> Self {
            Self {
                present: Mutex::new(ids.iter().map(|(id, name)| present(id, *name)).collect()),
                running: running.iter().map(|s| s.to_string()).collect(),
            }
        }
    }

    fn present(id: &str, name: Option<&str>) -> Present {
        Present { instance_id: id.to_string(), reported_name: name.map(str::to_string) }
    }

    impl Lister for Fake {
        fn present(&self) -> Vec<Present> {
            self.present.lock().unwrap().clone()
        }
        fn running(&self) -> Vec<String> {
            self.running.clone()
        }
    }

    const HUB: &str = r"USB\VID_1B1C&PID_0C3F\A1B2C3D4E5F6";
    const WAVE: &str = r"USB\VID_0FD9&PID_0070\BS00A0A00000";

    #[test]
    fn icue_holds_corsair_only() {
        let run = vec!["iCUE".to_string()];
        assert_eq!(holder(Maker::Corsair, Kind::Hub, &run), Some("iCUE"));
        assert_eq!(holder(Maker::Logitech, Kind::Mat, &run), None);
    }

    #[test]
    fn icues_background_services_hold_corsair_devices_too() {
        // With iCUE's window and tray icon closed, these two still talk
        // to the devices.
        // iCUE itself is closed, so it isn't named: its service is.
        for service in ["Corsair.Service", "CorsairDeviceControlService", "corsair.service"] {
            let run = vec![service.to_string()];
            assert_eq!(holder(Maker::Corsair, Kind::Hub, &run), Some(ICUE_SERVICE), "{service} is running");
        }
        // These don't: one reads the processor's name, one looks for updates.
        let run = vec!["CorsairCpuIdService".to_string(), "iCUEUpdateService".to_string()];
        assert_eq!(holder(Maker::Corsair, Kind::Hub, &run), None);
    }

    #[test]
    fn icue_itself_is_named_while_it_is_running() {
        let run = vec!["Corsair.Service".to_string(), "iCUE".to_string()];
        assert_eq!(holder(Maker::Corsair, Kind::Hub, &run), Some("iCUE"));
    }

    #[test]
    fn holders_are_matched_without_case() {
        let run = vec!["LGHUB_AGENT".to_string(), "elgato.wavelink".to_string(), "Camera Hub".to_string()];
        assert_eq!(holder(Maker::Logitech, Kind::Mat, &run), Some("G HUB"));
        assert_eq!(holder(Maker::Elgato, Kind::Microphone, &run), Some("Wave Link"));
        assert_eq!(holder(Maker::Elgato, Kind::Camera, &run), Some("Camera Hub"));
    }

    #[test]
    fn a_lighting_program_for_every_maker_holds_the_lights_and_not_the_sound() {
        let run = vec!["OpenRGB.exe".to_string()];
        assert_eq!(holder(Maker::Corsair, Kind::Hub, &run), Some("OpenRGB"));
        assert_eq!(holder(Maker::Logitech, Kind::Mat, &run), Some("OpenRGB"));
        assert_eq!(holder(Maker::Logitech, Kind::Mouse, &run), None, "the mouse's buttons and speeds aren't lights");
        assert_eq!(holder(Maker::Elgato, Kind::Microphone, &run), None);
        assert_eq!(holder(Maker::Corsair, Kind::Lights, &["SignalRgb".to_string()]), Some("SignalRGB"));
    }

    #[test]
    fn wave_link_does_not_hold_the_camera() {
        let run = vec!["Elgato.WaveLink".to_string()];
        assert_eq!(holder(Maker::Elgato, Kind::Camera, &run), None);
    }

    #[test]
    fn discover_lists_sorts_and_marks_held() {
        let fake = Fake::new(
            &[
                (WAVE, Some("Elgato Wave:3")),
                (r"USB\VID_0BDA&PID_8153\000001", Some("Realtek USB GbE")),
                (r"USB\VID_1B1C&PID_FFFF\X1", Some("Corsair Mystery Box")),
                (HUB, Some("iCUE LINK System Hub")),
                (r"USB\VID_1B1C&PID_0C3F&MI_00\B&12345678&0&0000", None),
            ],
            &["iCUE"],
        );
        let found = discover(&fake);
        let names: Vec<&str> = found.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Corsair Mystery Box", "iCUE LINK System Hub", "Wave:3"]);
        assert_eq!(found[0].support, Support::Unknown);
        assert_eq!(found[0].kind, Kind::Other);
        assert_eq!(found[1].support, Support::Ready);
        assert_eq!(found[1].held_by.as_deref(), Some("iCUE"));
        assert_eq!((found[1].vid, found[1].pid), (0x1B1C, 0x0C3F));
        assert_eq!(found[1].id, HUB);
        assert_eq!(found[2].held_by, None);
    }

    #[test]
    fn an_unnamed_unknown_device_still_gets_a_name() {
        let fake = Fake::new(&[(r"USB\VID_1532&PID_0084\5", None)], &[]);
        let found = discover(&fake);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].maker, Maker::Razer);
        assert_eq!(found[0].name, "Razer device 1532:0084");
    }

    #[test]
    fn the_same_device_is_listed_once() {
        let fake = Fake::new(&[(HUB, None), (HUB, None)], &[]);
        assert_eq!(discover(&fake).len(), 1);
    }

    #[test]
    fn wave_links_virtual_sound_device_is_not_hardware() {
        let fake = Fake::new(&[(r"USB\VID_0FD9&PID_0096\12345678901234", Some("Virtual UAC2 Device")), (WAVE, None)], &[]);
        let names: Vec<String> = discover(&fake).into_iter().map(|d| d.name).collect();
        assert_eq!(names, ["Wave:3"]);
    }

    #[test]
    fn list_follows_plugging() {
        let fake = Fake::new(&[(HUB, None)], &[]);
        assert_eq!(discover(&fake).len(), 1);
        fake.present.lock().unwrap().push(present(WAVE, None));
        assert_eq!(discover(&fake).len(), 2);
        fake.present.lock().unwrap().clear();
        assert!(discover(&fake).is_empty());
    }
}
