//! On the user's PC only (`--ignored`): looks at the mouse.

#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_link::TransportError;
use breakerbox_mouse::hidpp::{Channel, Device, feature};

/// A receiver's or a mouse's HID++ parts: the one whose reports are
/// twenty bytes long, where requests go, and the one for seven-byte
/// reports, where a short answer (a refusal, for one) comes back.
struct Long(HidDevice, Option<HidDevice>);

impl Channel for Long {
    fn send(&mut self, report: &[u8; 20]) -> Result<(), String> {
        self.0.write_report(report).map_err(|err| format!("{err:?}"))
    }
    fn receive(&mut self) -> Result<Option<Vec<u8>>, String> {
        for part in std::iter::once(&mut self.0).chain(self.1.as_mut()) {
            match part.read_report() {
                Ok(report) => return Ok(Some(report)),
                Err(TransportError::NoAnswer) => {}
                Err(err) => return Err(format!("{err:?}")),
            }
        }
        Ok(None)
    }
}

/// Reads only: finds Logitech's HID++ parts, and asks whatever answers
/// (a mouse plugged in itself, or one behind a receiver) what it is and
/// what it has. Nothing is set.
#[test]
#[ignore]
fn mouse_looked_at_on_this_pc() {
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running).or_else(|| holder(Maker::Logitech, Kind::Mat, &running)) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let mut asked = 0;
    for product in [0xC53Au16, 0xC547, 0xC539, 0xC098, 0xC099] {
        let parts = find_all(0x046D, product);
        let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
        // The receiver's own word on what is connected to it, asked in
        // the older HID++ 1.0 it speaks itself: a read of its register 2.
        if let Some(mut short) = short_path.and_then(|path| HidDevice::open(path).ok()) {
            println!("RECEIVER asked: {:?}", short.write_report(&[0x10, 0xFF, 0x81, 0x02, 0, 0, 0]));
            for _ in 0..3 {
                println!("RECEIVER said: {:02X?}", short.read_report());
            }
        }
        for path in &parts {
            let Ok(device) = HidDevice::open(path) else { continue };
            println!("PART {product:04X} write {} read {} {}", device.write_size, device.read_size, &path[..path.len().min(70)]);
            if device.write_size != 20 || device.read_size != 20 {
                continue;
            }
            let mut channel = Some(Long(device, short_path.and_then(|path| HidDevice::open(path).ok())));
            for index in [1u8, 2, 0xFF] {
                let mut mouse = Device::new(channel.take().expect("the channel"), index);
                let protocol = mouse.protocol();
                println!("DEVICE {index:02X} on {product:04X}: protocol {protocol:?}");
                if protocol.is_ok() {
                    asked += 1;
                    println!("NAME {:?}", mouse.name());
                    println!("BATTERY {:?}", mouse.battery());
                    if let Ok(Some(place)) = mouse.place_of(feature::BATTERY_UNIFIED) {
                        println!("BATTERY RAW can {:02X?}", mouse.ask(place, 0, &[]).map(|said| said[..4].to_vec()));
                        for _ in 0..3 {
                            println!("BATTERY RAW is {:02X?}", mouse.ask(place, 1, &[]).map(|said| said[..4].to_vec()));
                            std::thread::sleep(std::time::Duration::from_millis(300));
                        }
                    }
                    println!("DPI {:?} of {:?}", mouse.dpi(), mouse.dpi_choices());
                    println!("RATE {:?}", mouse.report_rate());
                    let features = mouse.features();
                    println!("FEATURES {:04X?}", features);
                    for wanted in [feature::DPI_EXTENDED, feature::REPORT_RATE_EXTENDED] {
                        println!("HAS {wanted:04X}: {:?}", mouse.place_of(wanted));
                    }
                }
                channel = Some(mouse.into_channel());
            }
        }
    }
    println!("ANSWERED {asked}");
}

/// Reads only: asks the charging mat itself (it answers through its own
/// receiver, under number 7, whether or not a mouse is awake on it) what
/// it is and what it has. Nothing is set.
#[test]
#[ignore]
fn mat_looked_at_on_this_pc() {
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mat, &running) {
        panic!("{app} is running and has the mat: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the mat's receiver, with twenty-byte reports");
    let mut channel = Some(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())));
    for index in [7u8, 1] {
        let mut mat = Device::new(channel.take().expect("the channel"), index);
        let protocol = mat.protocol();
        println!("MAT {index:02X}: protocol {protocol:?}");
        if protocol.is_ok() {
            println!("MAT {index:02X} name {:?}", mat.name());
            let features = mat.features();
            println!("MAT {index:02X} features {:04X?}", features);
            for wanted in [0x8070u16, 0x8071, 0x8080, 0x8081, 0x1300, 0x8010] {
                println!("MAT {index:02X} has {wanted:04X}: {:?}", mat.place_of(wanted));
            }
        }
        channel = Some(mat.into_channel());
    }
}

/// Changes the mat's light, so only with `BREAKERBOX_MAT_CHANGES=yes`:
/// red, green and blue for three seconds each, then white. The mat has
/// no way to be handed back: it shows its own lighting again when it is
/// next plugged in. Nothing is saved to it.
#[test]
#[ignore]
fn mat_light_changed_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_MAT_CHANGES").as_deref(), Ok("yes"), "this changes the mat's light: the user's yes is needed");
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mat, &running) {
        panic!("{app} is running and has the mat: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the mat's receiver");
    let mut mat = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 7);
    let zones = mat.light_zones();
    println!("MAT zones {zones:?}");
    for (name, color) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("blue", [0, 0, 255]), ("white", [255, 255, 255])] {
        for zone in 0..zones.clone().ok().flatten().unwrap_or(1) {
            println!("MAT zone {zone} {name}: {:?}", mat.light(zone, color));
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}

/// Changes the mouse's pointer speed for a moment, so only with
/// `BREAKERBOX_MOUSE_CHANGES=yes`: says whose settings the mouse
/// follows, sets the DPI 50 higher, reads it back, and puts it back.
#[test]
#[ignore]
fn mouse_dpi_changed_and_put_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref(), Ok("yes"), "this changes the mouse's speed: the user's yes is needed");
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the receiver");
    let mut mouse = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 1);
    println!("FOLLOWS {:?}", mouse.settings_from());
    let before = mouse.dpi().expect("an answer").expect("a DPI");
    println!("SPEED before {before}; set {}: {:?}", before + 50, mouse.set_dpi(before + 50));
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("SPEED reads {:?}", mouse.dpi());
    println!("SPEED put back: {:?}", mouse.set_dpi(before));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = mouse.dpi().expect("an answer").expect("a DPI");
    println!("SPEED after {after}");
    assert_eq!(after, before, "the DPI wasn't put back");
}

/// Reads only: what the mouse says of its own memory, and every sector
/// of it that holds a profile or the list of profiles, written out.
/// Nothing in the mouse changes.
#[test]
#[ignore]
fn mouse_memory_looked_at_on_this_pc() {
    use breakerbox_mouse::hidpp::sums_up;
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the receiver");
    let mut mouse = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 1);
    println!("MEMORY follows {:?}", mouse.settings_from());
    let memory = mouse.memory().expect("an answer").expect("a mouse with memory");
    println!("MEMORY {memory:?}");
    let place = mouse.place_of(feature::PROFILES).expect("an answer").expect("the feature");
    println!("MEMORY described {:02X?}", mouse.ask(place, 0, &[]));
    println!("MEMORY profile in use {:02X?}", mouse.ask(place, 4, &[]).map(|said| said[..4].to_vec()));
    // The list of profiles, then each profile it names, then the first
    // of the ones the mouse was made with.
    let mut wanted = vec![0u16];
    for at in 0..usize::from(memory.sectors) + 2 {
        let Some(sector) = wanted.get(at).copied() else { break };
        match mouse.sector(sector, memory.sector_size) {
            Ok(bytes) => {
                println!("SECTOR {sector:04X} sums up: {}", sums_up(&bytes));
                for (line, row) in bytes.chunks(16).enumerate() {
                    println!("SECTOR {sector:04X} {:03X}: {}", line * 16, row.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "));
                }
                if sector == 0 {
                    for entry in bytes.chunks(4).take_while(|entry| entry[..2] != [0xFF, 0xFF]) {
                        wanted.push(u16::from_be_bytes([entry[0], entry[1]]));
                    }
                    wanted.push(0x0101);
                }
            }
            Err(why) => println!("SECTOR {sector:04X} not read: {why:?}"),
        }
    }
}

/// Writes to the mouse's memory, so only with `BREAKERBOX_MOUSE_CHANGES=yes`
/// and the user's say for this very test. It proves the way of writing
/// on a profile slot that isn't in use: slot 5, switched off in the
/// mouse's list of profiles. The slot is read, the very same bytes are
/// written back, and it is read again: nothing should differ. The
/// profile in use (slot 1) is read before and after and must not change.
#[test]
#[ignore]
fn mouse_spare_profile_rewritten_on_this_pc() {
    use breakerbox_mouse::hidpp::sums_up;
    assert_eq!(std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref(), Ok("yes"), "this writes to the mouse's memory: the user's yes is needed");
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the receiver");
    let mut mouse = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 1);
    let memory = mouse.memory().expect("an answer").expect("a mouse with memory");
    let list = mouse.sector(0, memory.sector_size).expect("the list of profiles");
    assert!(sums_up(&list), "the list of profiles doesn't sum up: nothing is written");
    let spare = list.chunks(4).take_while(|entry| entry[..2] != [0xFF, 0xFF]).find(|entry| entry[..2] == [0, 5]).expect("slot 5 in the list");
    assert_eq!(spare[2], 0, "slot 5 is switched on: it isn't spare, so nothing is written");
    let in_use_before = mouse.sector(1, memory.sector_size).expect("slot 1");
    let before = mouse.sector(5, memory.sector_size).expect("slot 5");
    assert!(sums_up(&before), "slot 5 doesn't sum up: nothing is written");
    let written = mouse.write_sector(5, &before);
    println!("SPARE written: {written:?}");
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = mouse.sector(5, memory.sector_size);
    println!("SPARE reads the same: {:?}, sums up: {:?}", after.as_ref().map(|after| *after == before), after.as_ref().map(|after| sums_up(after)));
    if let Ok(after) = &after {
        for (line, (was, is)) in before.chunks(16).zip(after.chunks(16)).enumerate().filter(|(_, (was, is))| was != is) {
            println!("SPARE differs at {:03X}: was {was:02X?} is {is:02X?}", line * 16);
        }
    }
    let in_use_after = mouse.sector(1, memory.sector_size).expect("slot 1");
    println!("SPARE the profile in use is untouched: {}", in_use_after == in_use_before);
    let place = mouse.place_of(feature::PROFILES).expect("an answer").expect("the feature");
    println!("SPARE follows {:?}, profile in use {:02X?}", mouse.settings_from(), mouse.ask(place, 4, &[]).map(|said| said[..2].to_vec()));
    assert!(written.is_ok() && after.is_ok_and(|after| after == before) && in_use_after == in_use_before);
}

/// Writes to the mouse's memory (`BREAKERBOX_MOUSE_CHANGES=yes`, and the
/// user's say for the spare slots): on slot 5, which is switched off,
/// the last button is given F13, the slot is read back to see that the
/// change is really kept, and then the slot is put back as it was and
/// read once more. Slot 1, the one in use, must not change.
#[test]
#[ignore]
fn mouse_spare_profile_changed_and_put_back_on_this_pc() {
    use breakerbox_mouse::buttons::{Job, Profile};
    use breakerbox_mouse::hidpp::sums_up;
    assert_eq!(std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref(), Ok("yes"), "this writes to the mouse's memory: the user's yes is needed");
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the receiver");
    let mut mouse = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 1);
    let memory = mouse.memory().expect("an answer").expect("a mouse with memory");
    let buttons = usize::from(memory.buttons);
    let list = mouse.sector(0, memory.sector_size).expect("the list of profiles");
    assert!(sums_up(&list));
    let spare = list.chunks(4).take_while(|entry| entry[..2] != [0xFF, 0xFF]).find(|entry| entry[..2] == [0, 5]).expect("slot 5 in the list");
    assert_eq!(spare[2], 0, "slot 5 is switched on: it isn't spare, so nothing is written");
    let in_use_before = mouse.sector(1, memory.sector_size).expect("slot 1");
    let before = Profile::read(mouse.sector(5, memory.sector_size).expect("slot 5"), buttons).expect("a profile in slot 5");
    let changed = before.with(buttons - 1, Job::Key { held: 0, key: 104 });
    println!("CHANGE was {:?}; written: {:?}", before.job(buttons - 1).says(), mouse.write_sector(5, &changed.0));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let kept = mouse.sector(5, memory.sector_size).ok().and_then(|bytes| Profile::read(bytes, buttons));
    println!("CHANGE kept: {:?}, the rest as written: {:?}", kept.as_ref().map(|kept| kept.job(buttons - 1).says()), kept.as_ref().map(|kept| *kept == changed));
    println!("CHANGE put back: {:?}", mouse.write_sector(5, &before.0));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = mouse.sector(5, memory.sector_size).expect("slot 5");
    println!("CHANGE slot 5 is as it was: {}", after == before.0);
    let in_use_after = mouse.sector(1, memory.sector_size).expect("slot 1");
    println!("CHANGE the profile in use is untouched: {}", in_use_after == in_use_before);
    assert!(kept.is_some_and(|kept| kept == changed) && after == before.0 && in_use_after == in_use_before);
}

/// Writes to the mouse's memory (`BREAKERBOX_MOUSE_CHANGES=yes`, the
/// user's yes): makes a profile named "Breakerbox test" in the first
/// free place, renames it, removes it, puts it back on the list (the
/// Undo) and removes it again, then writes that place and the
/// mouse's list back exactly as they were, and checks they are. The
/// profile in use is never written, and the mouse is never switched to
/// another profile.
#[test]
#[ignore]
fn mouse_profile_made_named_removed_and_put_back_on_this_pc() {
    use breakerbox_mouse::buttons::{List, make, profiles, put_back, remove, rename};
    assert_eq!(std::env::var("BREAKERBOX_MOUSE_CHANGES").as_deref(), Ok("yes"), "this writes to the mouse's memory: the user's yes is needed");
    let running = WindowsLister.running();
    if let Some(app) = holder(Maker::Logitech, Kind::Mouse, &running) {
        panic!("{app} is running and has the mouse: close it first");
    }
    let parts = find_all(0x046D, 0xC53A);
    let short_path = parts.iter().find(|path| HidDevice::open(path).is_ok_and(|device| device.write_size == 7 && device.read_size == 7));
    let long = parts.iter().filter_map(|path| HidDevice::open(path).ok()).find(|device| device.write_size == 20 && device.read_size == 20).expect("the receiver");
    let mut mouse = Device::new(Long(long, short_path.and_then(|path| HidDevice::open(path).ok())), 1);
    let memory = mouse.memory().expect("an answer").expect("a mouse with memory");
    let list_before = mouse.sector(0, memory.sector_size).expect("the list");
    let list = List::read(list_before.clone()).expect("a list that reads");
    let (free, _) = list.places().into_iter().find(|(_, on)| !on).expect("a free place");
    let place_before = mouse.sector(free, memory.sector_size).expect("the free place");
    let shown_before = profiles(&mut mouse).expect("the profiles");
    println!("PROFILES before {shown_before:?}; free place {free}");
    let made = make(&mut mouse, "Breakerbox test");
    println!("PROFILES made {made:?}: {:?}", profiles(&mut mouse));
    let renamed = made.clone().and_then(|sector| rename(&mut mouse, sector, "Renamed test"));
    println!("PROFILES renamed {renamed:?}: {:?}", profiles(&mut mouse));
    let removed = made.clone().and_then(|sector| remove(&mut mouse, sector));
    println!("PROFILES removed {removed:?}: {:?}", profiles(&mut mouse));
    // The Undo: back on the list under the name it had, then off again.
    let undone = made.clone().and_then(|sector| put_back(&mut mouse, sector));
    let shown_undone = profiles(&mut mouse);
    println!("PROFILES undone {undone:?}: {shown_undone:?}");
    let removed_again = made.clone().and_then(|sector| remove(&mut mouse, sector));
    // Whatever happened, the place and the list go back as they were.
    let place_back = mouse.write_sector(free, &place_before);
    let list_back = mouse.write_sector(0, &list_before);
    let (place_after, list_after) = (mouse.sector(free, memory.sector_size).expect("the place"), mouse.sector(0, memory.sector_size).expect("the list"));
    println!("PROFILES put back {place_back:?} {list_back:?}; place as before: {}; list as before: {}; shown {:?}", place_after == place_before, list_after == list_before, profiles(&mut mouse));
    assert!(place_after == place_before && list_after == list_before, "THE MOUSE'S MEMORY ISN'T AS IT WAS");
    assert_eq!((made, renamed, removed), (Ok(free), Ok(()), Ok(())));
    assert_eq!((undone, removed_again), (Ok(()), Ok(())));
    assert!(shown_undone.is_ok_and(|shown| shown.contains(&(free, "Renamed test".to_string()))), "the undone profile wasn't listed");
    assert_eq!(profiles(&mut mouse).expect("the profiles"), shown_before);
}
