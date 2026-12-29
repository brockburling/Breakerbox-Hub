//! On the user's PC only (`--ignored`): looks at the graphics card.

#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};
use breakerbox_nvidia::ene::Controller;
use breakerbox_nvidia::{ASUS, CardWire, Nvapi};

/// Programs that drive the card's lights themselves: nothing is asked of
/// the card while one of them runs.
fn someone_else_has_the_lights() -> Option<String> {
    let running = WindowsLister.running();
    holder(Maker::Corsair, Kind::Hub, &running).map(str::to_string).or_else(|| breakerbox_nvidia::keeper::held_by(&running))
}

/// Reads only: lists the NVIDIA cards and, on one ASUS built, reads the
/// sixteen bytes its lights' controller is known by (address 0x67 on the
/// card's wire 1, registers 0xA0 to 0xAF, which read 0 to 15 when it is
/// there). Nothing is written and no light changes.
#[test]
#[ignore]
fn card_looked_at_on_this_pc() {
    if let Some(app) = someone_else_has_the_lights() {
        panic!("{app} is running and may be driving the card's lights: close it first");
    }
    let nvapi = Nvapi::load().expect("NVIDIA's library should load and start");
    let cards = nvapi.cards();
    println!("CARDS {}", cards.len());
    for card in &cards {
        println!("CARD device {:08X} subsystem {:08X} asus {}", card.device, card.subsystem, card.builder() == ASUS);
        if card.builder() != ASUS {
            continue;
        }
        let mut seen = Vec::new();
        for register in 0xA0..=0xAFu8 {
            let mut byte = [0u8; 1];
            seen.push(nvapi.read(card, 1, 0x67, register, &mut byte).map(|()| byte[0]));
        }
        println!("CONTROLLER at 0x67 on wire 1: {seen:02X?}");
        let there = seen.iter().enumerate().all(|(place, byte)| *byte == Ok(place as u8));
        println!("CONTROLLER there: {there}");
    }
    assert!(!cards.is_empty(), "NVAPI listed no card");
}

/// Changes the card's lights, so only with `BREAKERBOX_CARD_CHANGES=yes`,
/// given when the user has agreed to exactly this: takes the lights of an
/// ASUS built card over, shows red, green and blue for four seconds
/// each, and hands them back to the card's own saved effect. Nothing is
/// saved on the card.
#[test]
#[ignore]
fn card_lights_changed_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_CARD_CHANGES").as_deref(), Ok("yes"), "this changes the card's lights: the user's yes is needed");
    if let Some(app) = someone_else_has_the_lights() {
        panic!("{app} is running and may be driving the card's lights: close it first");
    }
    let nvapi = std::sync::Arc::new(Nvapi::load().expect("NVIDIA's library should load and start"));
    let card = nvapi.cards().into_iter().find(|card| card.builder() == ASUS).expect("an ASUS built card");
    let wire = CardWire { nvapi: nvapi.clone(), card, port: 1, address: 0x67 };
    let mut controller = Controller::find(wire).expect("the wire should answer").expect("a controller Breakerbox knows");
    println!("CONTROLLER {} lights {} config {:02X?}", controller.name, controller.lights, &controller.config[..32]);
    println!("TAKE {:?}", controller.take());
    let mut worst = Ok(());
    for (name, colour) in [("red", [255, 0, 0]), ("green", [0, 255, 0]), ("blue", [0, 0, 255])] {
        let sent = controller.colours(&vec![colour; controller.lights]);
        println!("COLOR {name} {sent:?}");
        worst = worst.and(sent);
        std::thread::sleep(std::time::Duration::from_secs(4));
    }
    println!("GIVE BACK {:?}", controller.give_back());
    worst.expect("every color should be taken");
}

/// The card's own fans, read: how many, how fast, and who decides.
/// Changes nothing.
#[test]
#[ignore]
fn card_fans_looked_at_on_this_pc() {
    let nvapi = Nvapi::load().expect("NVAPI");
    for card in nvapi.cards() {
        println!("FANS card {:08X}: {:?}; {:?} C", card.subsystem, nvapi.fans(&card), nvapi.temperature(&card));
    }
}

/// Sets the card's fans by hand for half a minute and hands them back.
/// Changes fan speeds, so only with `BREAKERBOX_CARD_FANS=yes`, given
/// when the user has agreed to exactly this. The fans go to a moderate
/// speed (never under what the card allows, never over 60 %), and are
/// handed back to the card whatever happens, even if a check fails.
#[test]
#[ignore]
fn card_fans_set_and_handed_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_CARD_FANS").as_deref(), Ok("yes"), "this changes the graphics card's fan speed: the user's yes is needed");
    struct Back<'a>(&'a Nvapi, breakerbox_nvidia::Card);
    impl Drop for Back<'_> {
        fn drop(&mut self) {
            println!("FANS handed back: {:?}", self.0.set_fans(&self.1, None));
        }
    }
    let nvapi = Nvapi::load().expect("NVAPI");
    let card = nvapi.cards().into_iter().next().expect("a card");
    let before = nvapi.fans(&card).expect("the fans, read");
    println!("FANS before: {before:?}");
    assert!(!before.is_empty(), "the card lists no fans");
    assert!(before.iter().all(|fan| !fan.by_hand), "another program is setting the fans by hand: left alone");
    let wanted = before.iter().map(|fan| fan.lowest).max().unwrap_or(30).clamp(45, 60);
    let back = Back(&nvapi, card);
    nvapi.set_fans(&card, Some(wanted)).expect("set by hand");
    let mut seen = Vec::new();
    for second in 0..15 {
        std::thread::sleep(std::time::Duration::from_secs(2));
        let now = nvapi.fans(&card).expect("the fans, read");
        println!("FANS {:>2} s at {wanted} %: {:?}", (second + 1) * 2, now.iter().map(|fan| (fan.rpm, fan.percent, fan.by_hand)).collect::<Vec<_>>());
        seen = now;
    }
    assert!(seen.iter().all(|fan| fan.by_hand && fan.percent == wanted), "the card didn't keep the speed: {seen:?}");
    drop(back);
    std::thread::sleep(std::time::Duration::from_secs(4));
    let after = nvapi.fans(&card).expect("the fans, read");
    println!("FANS after: {after:?}");
    assert!(after.iter().all(|fan| !fan.by_hand), "the fans weren't handed back: {after:?}");
}
