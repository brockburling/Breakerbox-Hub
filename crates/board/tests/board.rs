//! The real board on this PC. `the_board_is_read_on_this_pc` only asks
//! questions: no light changes.

use breakerbox_board::{About, PRODUCT, STEADY, VENDOR, ZONES, ask_header, ask_zone, header_from, places, set_zone, zone_from};
use breakerbox_hid::{HidDevice, find_all};
use breakerbox_link::Transport;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().take(20).map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

#[test]
#[ignore = "asks the motherboard's light controller on this PC questions"]
fn the_board_is_read_on_this_pc() {
    let paths = find_all(VENDOR, PRODUCT);
    println!("BOARD {} way(s) in", paths.len());
    let mut opened = None;
    for path in &paths {
        match HidDevice::open(path) {
            Ok(device) => {
                println!("BOARD opened {path}: writes {} bytes, reads {}", device.write_size, device.read_size);
                opened = Some(device);
                break;
            }
            Err(why) => println!("BOARD couldn't open {path}: {why:?}"),
        }
    }
    let mut board = opened.expect("the board's light controller");
    for about in [About::Present, About::Counts, About::Swapped] {
        match board.exchange(&ask_header(about)) {
            Ok(answer) => println!("BOARD {about:?}: {}", hex(&answer)),
            Err(why) => println!("BOARD {about:?}: no answer ({why:?})"),
        }
    }
    for (zone, name) in ZONES.iter().enumerate() {
        match board.exchange(&ask_zone(zone as u8)) {
            Ok(answer) => println!("BOARD place {zone} ({name}): {}", hex(&answer)),
            Err(why) => println!("BOARD place {zone} ({name}): no answer ({why:?})"),
        }
    }
}

/// CHANGES THE BOARD'S LIGHTS, so it needs `BREAKERBOX_BOARD_LIGHTS=yes`
/// and the user's yes in the chat: every place the board has is set to a
/// steady dim blue for eight seconds, read back, then set back to how it
/// was. Nothing is stored in the board.
#[test]
#[ignore = "changes the motherboard's lights on this PC"]
fn the_board_shows_a_color_and_goes_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_BOARD_LIGHTS").as_deref(), Ok("yes"), "not agreed to");
    let path = find_all(VENDOR, PRODUCT).into_iter().next().expect("the board's light controller");
    let mut board = HidDevice::open(&path).expect("opened");
    let present = header_from(&board.exchange(&ask_header(About::Present)).expect("which places"))[0];
    let counts = header_from(&board.exchange(&ask_header(About::Counts)).expect("how many lights")).to_vec();
    let swapped = header_from(&board.exchange(&ask_header(About::Swapped)).expect("which are swapped"))[0];
    let has = places(present, &counts);
    println!("BOARD has {has:?}; swapped {swapped:#04X}");
    let mut before = Vec::new();
    for (zone, _, _) in &has {
        let was = zone_from(&board.exchange(&ask_zone(*zone)).expect("how it is set"), *zone).expect("an answer about it");
        before.push((*zone, was));
        let answer = board.exchange(&set_zone(*zone, STEADY, [0, 0, 120], 0, swapped & (1 << zone) != 0, false)).expect("set");
        println!("BOARD place {zone} was {was:?}; set to blue, the board said {}", hex(&answer));
    }
    // Eight seconds, or as long as `BREAKERBOX_BOARD_SECONDS` says.
    let seconds = std::env::var("BREAKERBOX_BOARD_SECONDS").ok().and_then(|seconds| seconds.parse().ok()).unwrap_or(8);
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    for (zone, _, _) in &has {
        println!("BOARD place {zone} now reads {:?}", zone_from(&board.exchange(&ask_zone(*zone)).expect("read back"), *zone));
    }
    for (zone, (effect, color, speed)) in before {
        // As read, byte for byte: "swapped" sends the three in the order given.
        board.exchange(&set_zone(zone, effect, color, speed, true, false)).expect("put back");
    }
    println!("BOARD put back as it was");
}
