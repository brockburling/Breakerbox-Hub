//! On the user's PC only (`--ignored`): the sound devices.

#![cfg(windows)]

use breakerbox_audio::endpoints;
use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};

/// Reads only: every sound device Windows has switched on, and how loud
/// each is set.
#[test]
#[ignore]
fn sound_looked_at_on_this_pc() {
    if let Some(app) = holder(Maker::Elgato, Kind::Microphone, &WindowsLister.running()) {
        panic!("{app} is running and has the microphone: close it first");
    }
    let endpoints = endpoints().expect("the sound devices");
    println!("SOUND {} devices", endpoints.len());
    for endpoint in &endpoints {
        println!("SOUND {:?}{} {:?} {} -> {:?}", endpoint.flow, if endpoint.default { " (default)" } else { "" }, endpoint.name, endpoint.id, endpoint.level());
    }
}

/// Changes the microphone's level, so only with
/// `BREAKERBOX_SOUND_CHANGES=yes`: the Wave:3's level goes down a
/// little, is read back, and is put back where it was. Nothing that
/// plays is touched.
#[test]
#[ignore]
fn microphone_level_changed_and_put_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_SOUND_CHANGES").as_deref(), Ok("yes"), "this changes the microphone's level: the user's yes is needed");
    if let Some(app) = holder(Maker::Elgato, Kind::Microphone, &WindowsLister.running()) {
        panic!("{app} is running and has the microphone: close it first");
    }
    let endpoints = endpoints().expect("the sound devices");
    let mic = endpoints.iter().find(|endpoint| endpoint.flow == breakerbox_audio::Flow::Records && endpoint.name.contains("Wave:3")).expect("the Wave:3");
    let before = mic.level().expect("its level");
    let other = if before.now > 0.5 { before.now - 0.1 } else { before.now + 0.1 };
    println!("MIC before {before:?}; set {other}: {:?}", mic.set_level(other));
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("MIC reads {:?}", mic.level());
    println!("MIC put back: {:?}", mic.set_level(before.now));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = mic.level().expect("its level");
    println!("MIC after {after:?}");
    assert!((after.now - before.now).abs() < 0.005 && after.muted == before.muted, "the level wasn't put back");
}

/// Changes no setting: plays a soft tone into VB-CABLE's "CABLE Input"
/// for a second and a half while recording from its "CABLE Output", and
/// says what came through. Nothing is heard unless something on the PC
/// is set to listen to the cable.
#[test]
#[ignore]
fn cable_carries_sound_on_this_pc() {
    use breakerbox_audio::Flow;
    use breakerbox_audio::mix::{RATE, peak};
    use breakerbox_audio::stream::{Capture, Render};
    use std::time::{Duration, Instant};
    let found = endpoints().expect("the sound devices");
    for endpoint in &found {
        println!("CABLE device {:?} {:?}{}", endpoint.flow, endpoint.name, if endpoint.default { " (default)" } else { "" });
    }
    let into = found.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("CABLE Input")).expect("VB-CABLE's CABLE Input");
    let out_of = found.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.contains("CABLE Output")).expect("VB-CABLE's CABLE Output");
    let mut capture = Capture::open(out_of).expect("recording from the cable");
    let mut render = Render::open(into).expect("playing into the cable");
    let (mut heard, mut sent, mut turn) = (Vec::new(), 0usize, 0.0f32);
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(1500) {
        // Ten milliseconds of a 440 Hz tone at a time, as fast as the
        // cable takes it.
        let tone: Vec<f32> = (0..RATE / 100)
            .flat_map(|_| {
                turn += 440.0 * std::f32::consts::TAU / RATE as f32;
                let value = turn.sin() * 0.5;
                [value, value]
            })
            .collect();
        if render.waiting().expect("the cable") < RATE / 20 {
            sent += render.write(&tone).expect("the cable took sound");
        }
        capture.read(&mut heard).expect("the cable gave sound");
        std::thread::sleep(Duration::from_millis(5));
    }
    println!("CABLE sent {sent} frames, heard {} frames, loudest {:.2}", heard.len() / 2, peak(&heard));
    assert!(sent > RATE as usize && heard.len() / 2 > RATE as usize / 2, "too little sound went through");
    assert!((0.3..0.7).contains(&peak(&heard)), "the tone didn't come through at its loudness");
}

/// Changes no setting: this test plays a soft tone itself (into
/// VB-CABLE, where nobody hears it, then very softly on what the user
/// listens on) and asks Windows for the sound of this very program, the
/// way a channel for one app would. Says what came through each time.
#[test]
#[ignore]
fn one_programs_sound_is_heard_on_this_pc() {
    use breakerbox_audio::Flow;
    use breakerbox_audio::mix::{RATE, peak};
    use breakerbox_audio::stream::{AppCapture, Render};
    use std::time::{Duration, Instant};
    let found = endpoints().expect("the sound devices");
    let cable = found.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("CABLE Input"));
    let usual = found.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.default);
    let mut any = false;
    for (name, endpoint, loud) in [("the cable", cable, 0.5f32), ("what the user listens on", usual, 0.03)] {
        let Some(endpoint) = endpoint else { continue };
        let mut listening = match AppCapture::open(std::process::id()) {
            Ok(listening) => listening,
            Err(why) => {
                println!("APP couldn't be listened to: {why}");
                continue;
            }
        };
        let mut render = Render::open(endpoint).expect("playing");
        let (mut heard, mut turn) = (Vec::new(), 0.0f32);
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(1500) {
            let tone: Vec<f32> = (0..RATE / 100)
                .flat_map(|_| {
                    turn += 440.0 * std::f32::consts::TAU / RATE as f32;
                    [turn.sin() * loud; 2]
                })
                .collect();
            if render.waiting().expect("playing") < RATE / 20 {
                render.write(&tone).expect("playing");
            }
            listening.read(&mut heard).expect("listening");
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("APP playing {loud} into {name}: heard {} frames, loudest {:.3}", heard.len() / 2, peak(&heard));
        any |= peak(&heard) > loud * 0.3;
    }
    assert!(any, "this program's own sound wasn't heard either way");
}
