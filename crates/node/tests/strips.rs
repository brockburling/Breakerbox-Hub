//! On the user's PC only (`--ignored`): the LS100.

#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_link::Transport;
use breakerbox_node::{Node, Port};

struct Usb(HidDevice);

impl Port for Usb {
    fn exchange(&mut self, message: &[u8; 65]) -> Result<Vec<u8>, String> {
        self.0.exchange(message).map_err(|err| format!("{err:?}"))
    }
}

fn open() -> Usb {
    if let Some(app) = holder(Maker::Corsair, Kind::Hub, &WindowsLister.running()) {
        panic!("{app} is running and may be driving the strips: close it first");
    }
    let found = find_all(0x1B1C, 0x0C1E).into_iter().filter_map(|path| HidDevice::open(&path).ok()).find(|device| device.write_size == 65);
    Usb(found.expect("the LS100 should be in Windows' list, with 64-byte messages"))
}

/// Reads only: asks the LS100 for its firmware version.
#[test]
#[ignore]
fn strips_looked_at_on_this_pc() {
    let mut node = Node::new(open());
    println!("LS100 firmware {:?}", node.firmware());
}

/// Changes the strips' lights, so only with
/// `BREAKERBOX_STRIP_CHANGES=yes`: red, green and blue for three seconds
/// each on the first hundred lights, then the controller's own effect
/// back.
#[test]
#[ignore]
fn strips_changed_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_STRIP_CHANGES").as_deref(), Ok("yes"), "this changes the strips' lights: the user's yes is needed");
    let mut node = Node::new(open());
    println!("LS100 firmware {:?}", node.firmware());
    println!("TAKE {:?}", node.take(0));
    for (name, color) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("blue", [0, 0, 255])] {
        println!("COLOR {name} {:?}", node.colors(0, &[color; 100]));
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            node.still_here().expect("still here");
        }
    }
    println!("GIVE BACK {:?}", node.give_back(0));
}

/// Changes the strips' lights (`BREAKERBOX_STRIP_CHANGES=yes`): sends
/// a turning color as fast as the controller takes it for four seconds
/// and says how many sends that was, then hands back.
#[test]
#[ignore]
fn strips_rate_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_STRIP_CHANGES").as_deref(), Ok("yes"), "this changes the strips' lights: the user's yes is needed");
    let mut node = Node::new(open());
    node.take(0).expect("take");
    let (start, mut sends, mut slowest) = (std::time::Instant::now(), 0u32, std::time::Duration::ZERO);
    while start.elapsed() < std::time::Duration::from_secs(4) {
        let before = std::time::Instant::now();
        let turn = (sends % 60) as u8 * 4;
        node.colors(0, &[[turn, 255 - turn, 80]; breakerbox_node::MOST_LIGHTS]).expect("colors");
        slowest = slowest.max(before.elapsed());
        sends += 1;
    }
    println!("RATE strips: {sends} sends of 200 lights in 4 s, slowest {slowest:?}");
    println!("GIVE BACK {:?}", node.give_back(0));
}
