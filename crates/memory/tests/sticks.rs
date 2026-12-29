//! On the user's PC only (`--ignored`), with PawnIO installed.

#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};
use breakerbox_memory::corsair::Stick;
use breakerbox_memory::pawnio::Piix4;

const MODULE: &[u8] = include_bytes!("../../../third_party/pawnio/modules/SmbusPIIX4.bin");

/// iCUE, or its service, drives the memory's lights itself.
fn refuse_while_icue_runs() {
    if let Some(app) = holder(Maker::Corsair, Kind::Hub, &WindowsLister.running()) {
        panic!("{app} is running and may be driving the memory's lights: close it first");
    }
}

/// Finds the memory sticks with lights and says what each is. A stick
/// that answers as a light controller is asked what it is (two small
/// writes to it that choose what it reads back); nothing else on the
/// wire is written to and no light changes.
#[test]
#[ignore]
fn memory_looked_at_on_this_pc() {
    refuse_while_icue_runs();
    let mut bus = Piix4::open(MODULE).expect("PawnIO and its module");
    let sticks = Stick::find_all(&mut bus);
    println!("STICKS {}", sticks.len());
    for stick in &sticks {
        println!("STICK at {:02X} product {:04X} protocol {} lights {}", stick.address, stick.product, stick.protocol, stick.lights);
    }
}

/// Changes the memory's lights, so only with
/// `BREAKERBOX_MEMORY_CHANGES=yes`: every stick red, green, then blue
/// for three seconds each. Nothing is saved on the sticks.
#[test]
#[ignore]
fn memory_lights_changed_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_MEMORY_CHANGES").as_deref(), Ok("yes"), "this changes the memory's lights: the user's yes is needed");
    refuse_while_icue_runs();
    let mut bus = Piix4::open(MODULE).expect("PawnIO and its module");
    let sticks = Stick::find_all(&mut bus);
    assert!(!sticks.is_empty(), "no stick Breakerbox knows was found");
    for (name, color) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("blue", [0, 0, 255])] {
        for stick in &sticks {
            println!("COLOR {name} at {:02X}: {:?}", stick.address, stick.set(&mut bus, &[color; 10]));
        }
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}
