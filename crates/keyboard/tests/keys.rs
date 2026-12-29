//! On the user's PC only (`--ignored`): the K70 PRO.

#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_keyboard::{FIRMWARE, K70_PRO_LIGHTS, Keyboard, PRODUCT, Port};
use breakerbox_link::Transport;

struct Usb(HidDevice);

impl Port for Usb {
    fn exchange(&mut self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.0.exchange(message).map_err(|err| format!("{err:?}"))
    }
    fn send(&mut self, message: &[u8]) -> Result<(), String> {
        self.0.write_report(message).map_err(|err| format!("{err:?}"))
    }
    fn size(&self) -> usize {
        self.0.write_size
    }
}

fn open() -> Usb {
    if let Some(app) = holder(Maker::Corsair, Kind::Keyboard, &WindowsLister.running()) {
        panic!("{app} is running and may be driving the keyboard: close it first");
    }
    let all = find_all(0x1B1C, 0x1BD4);
    for path in &all {
        match HidDevice::open(path) {
            Ok(device) => println!("WAY IN write {} read {}: {path}", device.write_size, device.read_size),
            Err(err) => println!("WAY IN not opened ({err:?}): {path}"),
        }
    }
    let found = all.into_iter().filter(|path| path.to_lowercase().contains("mi_01")).filter_map(|path| HidDevice::open(&path).ok()).find(|device| device.write_size > 64);
    Usb(found.expect("the keyboard's lighting way in should be in Windows' list"))
}

/// Reads only: who draws the lights, the product number, the firmware.
#[test]
#[ignore]
fn keys_looked_at_on_this_pc() {
    let mut keyboard = Keyboard::new(open());
    println!("KEYS who draws {:?}", keyboard.who_draws());
    println!("KEYS product {:X?}", keyboard.read(PRODUCT));
    println!("KEYS firmware {:X?}", keyboard.read(FIRMWARE));
}

/// Changes the keyboard's lights, so only with
/// `BREAKERBOX_KEY_CHANGES=yes`: red, green and blue for three seconds
/// each, then the keyboard's own lighting back. Nothing is saved to it.
#[test]
#[ignore]
fn keys_changed_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_KEY_CHANGES").as_deref(), Ok("yes"), "this changes the keyboard's lights: the user's yes is needed");
    let mut keyboard = Keyboard::new(open());
    println!("KEYS who draws before {:?}", keyboard.who_draws());
    println!("TAKE {:?}", keyboard.take());
    println!("KEYS who draws now {:?}", keyboard.who_draws());
    for (name, color) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("blue", [0, 0, 255])] {
        println!("COLOR {name} {:?}", keyboard.colors(&[color; K70_PRO_LIGHTS]));
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
    // The lights' own messages again, each answer shown as it came.
    let mut usb = open();
    for (name, bytes) in [("begin", vec![0u8, 0x08, 0x0D, 1, 0x22]), ("end", vec![0, 0x08, 0x05, 1, 1])] {
        let mut message = vec![0u8; usb.size()];
        message[..bytes.len()].copy_from_slice(&bytes);
        println!("ANSWER to {name}: {:02X?}", usb.exchange(&message).map(|answer| answer[..6].to_vec()));
    }
    println!("GIVE BACK {:?}", keyboard.give_back());
    println!("KEYS who draws after {:?}", keyboard.who_draws());
}

/// Changes the keyboard's lights (`BREAKERBOX_KEY_CHANGES=yes`): sends
/// a turning color as fast as the keyboard takes it for four seconds
/// and says how many sends that was, then hands back.
#[test]
#[ignore]
fn keys_rate_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_KEY_CHANGES").as_deref(), Ok("yes"), "this changes the keyboard's lights: the user's yes is needed");
    let mut keyboard = Keyboard::new(open());
    keyboard.take().expect("take");
    let (start, mut sends, mut slowest) = (std::time::Instant::now(), 0u32, std::time::Duration::ZERO);
    let mut refused = 0;
    while start.elapsed() < std::time::Duration::from_secs(4) {
        let before = std::time::Instant::now();
        let turn = (sends % 60) as u8 * 4;
        if keyboard.colors(&[[turn, 255 - turn, 80]; K70_PRO_LIGHTS]).is_err() {
            refused += 1;
        }
        slowest = slowest.max(before.elapsed());
        sends += 1;
    }
    println!("RATE keys: {sends} sends in 4 s, {refused} refused, slowest {slowest:?}");
    println!("GIVE BACK {:?}", keyboard.give_back());
}

/// Changes the keyboard's lights (`BREAKERBOX_KEY_CHANGES=yes`), to
/// check by eye that Breakerbox knows which light is under which key.
/// Three pictures, eight seconds each, then the keyboard's own lighting
/// back; nothing is saved to it:
/// 1. every key Breakerbox knows green, every other light red;
/// 2. a rainbow from the left edge to the right;
/// 3. each row of keys its own color, top to bottom: red, orange,
///    yellow, green, blue, purple.
#[test]
#[ignore]
fn keys_map_on_this_pc() {
    use breakerbox_keyboard::layout::{K70_PRO as KEYS, SIZE, colors};
    assert_eq!(std::env::var("BREAKERBOX_KEY_CHANGES").as_deref(), Ok("yes"), "this changes the keyboard's lights: the user's yes is needed");
    let mut keyboard = Keyboard::new(open());
    keyboard.take().expect("take");
    let rainbow = |along: f32| -> [u8; 3] {
        // Red, through yellow, green and blue, to purple.
        let turn = along.clamp(0.0, 1.0) * 4.5;
        let up = |from: f32| ((turn - from).clamp(0.0, 1.0) * 255.0) as u8;
        match turn as u32 {
            0 => [255, up(0.0), 0],
            1 => [255 - up(1.0), 255, 0],
            2 => [0, 255, up(2.0)],
            3 => [0, 255 - up(3.0), 255],
            _ => [up(4.0), 0, 255],
        }
    };
    let known: Vec<(u8, [u8; 3])> = KEYS.iter().map(|key| (key.light, [0, 255, 0])).collect();
    let across: Vec<(u8, [u8; 3])> = KEYS.iter().map(|key| (key.light, rainbow((key.x + key.wide / 2.0) / SIZE.0))).collect();
    const ROWS: [[u8; 3]; 6] = [[255, 0, 0], [255, 90, 0], [255, 220, 0], [0, 255, 0], [0, 60, 255], [160, 0, 255]];
    let rows: Vec<(u8, [u8; 3])> = KEYS.iter().map(|key| (key.light, ROWS[((key.y - 1.25).max(0.0) as usize).min(5)])).collect();
    for (name, all, own) in [("known green, others red", [255, 0, 0], &known), ("rainbow left to right", [0, 0, 0], &across), ("rows", [0, 0, 0], &rows)] {
        println!("MAP {name}: {:?}", keyboard.colors(&colors(all, own)));
        std::thread::sleep(std::time::Duration::from_secs(8));
    }
    println!("GIVE BACK {:?}", keyboard.give_back());
}

/// The seven colors of `keys_unknown_on_this_pc`, easy to tell apart.
const TELLING: [(&str, [u8; 3]); 7] = [("red", [255, 0, 0]), ("yellow", [255, 200, 0]), ("green", [0, 255, 0]), ("cyan", [0, 255, 255]), ("blue", [0, 0, 255]), ("pink", [255, 0, 200]), ("white", [255, 255, 255])];

/// Changes the keyboard's lights (`BREAKERBOX_KEY_CHANGES=yes`), to find
/// the lights Breakerbox has no key for (and the space bar's). The keys
/// it knows go dark; every other light gets one of seven colors in a
/// first picture and one in a second, fifteen seconds each. The two
/// colors seen on a key say which light is under it. Then the keyboard's
/// own lighting back; nothing is saved to it.
#[test]
#[ignore]
fn keys_unknown_on_this_pc() {
    use breakerbox_keyboard::layout::{K70_PRO as KEYS, colors};
    assert_eq!(std::env::var("BREAKERBOX_KEY_CHANGES").as_deref(), Ok("yes"), "this changes the keyboard's lights: the user's yes is needed");
    // The space bar showed as unknown: its light is looked for too.
    let unknown: Vec<u8> = (0..K70_PRO_LIGHTS as u8).filter(|light| *light == 44 || !KEYS.iter().any(|key| key.light == *light)).collect();
    for (place, light) in unknown.iter().enumerate() {
        println!("UNKNOWN light {light}: first {}, then {}", TELLING[place / 7].0, TELLING[place % 7].0);
    }
    let mut keyboard = Keyboard::new(open());
    keyboard.take().expect("take");
    for second in [false, true] {
        let own: Vec<(u8, [u8; 3])> = unknown.iter().enumerate().map(|(place, light)| (*light, TELLING[if second { place % 7 } else { place / 7 }].1)).collect();
        println!("UNKNOWN picture {}: {:?}", if second { 2 } else { 1 }, keyboard.colors(&colors([0, 0, 0], &own)));
        std::thread::sleep(std::time::Duration::from_secs(15));
    }
    println!("GIVE BACK {:?}", keyboard.give_back());
}
