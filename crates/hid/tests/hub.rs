//! The real hub on this PC (the iCUE LINK System Hub, 1B1C:0C3F).
//!
//! `ignored hub_is_found_on_this_pc`: finds it in Windows' own list. It
//! opens nothing and sends nothing, so it may run with iCUE running.
//!
//! `ignored hub_answers_on_this_pc`: asks the hub which firmware it runs
//! and reads what is plugged into it, its speeds and its temperatures,
//! without taking charge of it. It changes nothing on the hub. It refuses
//! to send anything while iCUE or its background service is running.
//!
//! `ignored hub_first_contact_on_this_pc`: the same, after stopping iCUE's
//! leftover service, which it starts again afterwards. Only with the line
//! `BREAKERBOX_STOP_ICUE_SERVICE=yes`, which stands for the user's say-so.
//!
//! `ignored hub_taken_and_given_back_on_this_pc`: Breakerbox in charge of
//! the hub for about half a minute. This one CHANGES things while it
//! runs: the hub's lights go dark and then a dim white, every fan runs at
//! 40 % and the pump at 70 %, and one fan is sent to 80 % for ten seconds
//! to see it obey. Then the hub is told to work by itself again. It needs
//! both `BREAKERBOX_STOP_ICUE_SERVICE=yes` and `BREAKERBOX_HUB_CHANGES=yes`,
//! which stand for the user's say-so to exactly that.
//!
//! `ignored hub_lights_looked_into_on_this_pc`: Breakerbox in charge for
//! about 20 seconds to find out why the lights stayed dark. Fans at 100 %
//! (to be heard) and the pump at 70 % throughout. The lights are asked for three ways,
//! each in its own colour so that a person watching can say which worked:
//! white sent once, green sent ten times a second, and blue sent ten
//! times a second after asking the hub to switch its light power off and
//! on. Every answer of the hub's is shown. Same two say-so lines.
//!
//! `ignored hub_lights_kept_on_this_pc`: Breakerbox in charge for about
//! 25 seconds to find out what puts the lights out again. Fans at 40 %
//! and the pump at 70 %. White for 8 seconds with the speeds read half
//! way; green for 8 with the speeds set half way; blue for 8 with the
//! temperatures read half way. A colour that goes dark half way names
//! the culprit. Same two say-so lines.
#![cfg(windows)]

use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder, services};
use breakerbox_hid::{HidDevice, find};
use breakerbox_link::frames::{self, Endpoint};
use breakerbox_link::{Attached, Hub, HubError, Transport};
use std::time::{Duration, Instant};

const CORSAIR: u16 = 0x1B1C;
const HUB: u16 = 0x0C3F;

/// The bytes of an answer up to the last one that isn't zero, in hex.
fn hex(bytes: &[u8]) -> String {
    let end = bytes.iter().rposition(|&byte| byte != 0).map_or(0, |last| last + 1);
    bytes[..end.max(8).min(bytes.len())].iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

#[test]
#[ignore]
fn hub_is_found_on_this_pc() {
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    println!("HUB found at {path}");
    assert!(find(CORSAIR, 0xFFFF, 0).is_none(), "a device that isn't there was found");
}

#[test]
#[ignore]
fn hub_answers_on_this_pc() {
    ask_the_hub();
}

/// Starts services again when it goes, whatever happened in between.
struct StartAgain(Vec<String>);

impl Drop for StartAgain {
    fn drop(&mut self) {
        for name in &self.0 {
            match services::start(name, Duration::from_secs(30)) {
                Ok(()) => println!("SERVICE {name} was started again"),
                Err(err) => println!("SERVICE {name} COULD NOT BE STARTED AGAIN: {err}"),
            }
        }
    }
}

/// Stops the services of iCUE's that can still reach the hub and waits
/// for their programs to go. What it gives back starts them again when
/// it is dropped. Refuses, having stopped nothing, without the user's
/// say-so or while iCUE itself is open.
fn icue_out_of_the_way() -> StartAgain {
    assert_eq!(
        std::env::var("BREAKERBOX_STOP_ICUE_SERVICE").as_deref(),
        Ok("yes"),
        "nothing was stopped and nothing was sent: this needs the user's say-so"
    );
    if holder(Maker::Corsair, Kind::Hub, &WindowsLister.running()) == Some("iCUE") {
        panic!("iCUE itself is open. Nothing was stopped and nothing was sent: quit iCUE from its tray icon first.");
    }
    let running: Vec<_> = services::find(&services::ICUE_HOLDING).expect("Windows' list of services").into_iter().filter(|service| service.running).collect();
    let mut stopped = StartAgain(Vec::new());
    for service in &running {
        services::stop(&service.name, Duration::from_secs(30)).unwrap_or_else(|err| panic!("\"{}\" couldn't be stopped: {err}", service.title));
        println!("SERVICE \"{}\" ({}) was stopped", service.title, service.name);
        stopped.0.push(service.name.clone());
    }
    // Its program takes a moment to go.
    let waiting = Instant::now();
    while holder(Maker::Corsair, Kind::Hub, &WindowsLister.running()).is_some() {
        assert!(waiting.elapsed() < Duration::from_secs(15), "the service's program is still there after 15 seconds; nothing was sent");
        std::thread::sleep(Duration::from_millis(200));
    }
    stopped
}

/// What the hub says about one channel right now.
fn now(hub: &mut Hub<HidDevice>, channel: u8) -> String {
    let speed = hub.speeds().map(|speeds| speeds.get(channel as usize).copied().flatten());
    let heat = hub.temperatures().map(|heats| heats.get(channel as usize).copied().flatten());
    format!("{speed:?} RPM, {heat:?} degrees")
}

/// Everything done while Breakerbox is in charge. The hub is given back
/// by the caller whatever happens in here.
fn in_charge(hub: &mut Hub<HidDevice>) -> Result<(), HubError> {
    hub.take_charge()?;
    println!("HUB taken charge of");
    let answer = hub.raw(Endpoint::Devices)?;
    println!("HUB attached answer: {}", hex(&answer));
    let attached: Vec<Attached> = frames::parse_attached(&answer)?;
    for thing in &attached {
        println!("HUB channel {}: {:?} (number {}) model {} serial {} lights {}", thing.channel, thing.kind, thing.number, thing.model, thing.serial, thing.lights());
    }
    assert!(!attached.is_empty(), "the hub listed nothing: leaving it at that");

    // Nothing is left without an order: fans at 40 %, anything else (the
    // pump) at 70 %.
    let steady: Vec<(u8, u8)> = attached.iter().map(|thing| (thing.channel, if thing.kind == breakerbox_link::Kind::Fan { 40 } else { 70 })).collect();
    hub.set_speeds(&steady)?;
    println!("HUB speeds set: {steady:?}");
    match hub.set_colour(&attached, [102, 102, 102]) {
        Ok(()) => println!("HUB lights set to white at 40 %"),
        Err(err) => println!("HUB lights could not be set: {err}"),
    }

    println!("HUB speeds answer: {}", hex(&hub.raw(Endpoint::Speeds)?));
    println!("HUB temperatures answer: {}", hex(&hub.raw(Endpoint::Temperatures)?));
    for second in [2, 4, 6, 8, 10] {
        std::thread::sleep(Duration::from_secs(2));
        hub.set_speeds(&steady)?;
        // Both lists once, then each channel's place in them.
        let (speeds, heats) = (hub.speeds()?, hub.temperatures()?);
        let all: Vec<String> = attached
            .iter()
            .map(|thing| {
                let place = thing.channel as usize;
                format!("ch{} {:?} RPM {:?} degrees", thing.channel, speeds.get(place).copied().flatten(), heats.get(place).copied().flatten())
            })
            .collect();
        println!("HUB after {second} s at 40 and 70 %: {}", all.join("; "));
    }

    // One fan to 80 % for ten seconds, to see it obey.
    if let Some(fan) = attached.iter().find(|thing| thing.kind == breakerbox_link::Kind::Fan) {
        let mut one_up = steady.clone();
        for target in one_up.iter_mut().filter(|target| target.0 == fan.channel) {
            target.1 = 80;
        }
        for second in [2, 4, 6, 8, 10] {
            hub.set_speeds(&one_up)?;
            std::thread::sleep(Duration::from_secs(2));
            println!("HUB channel {} at 80 % for {second} s: {}", fan.channel, now(hub, fan.channel));
        }
        hub.set_speeds(&steady)?;
    }
    Ok(())
}

#[test]
#[ignore]
fn hub_taken_and_given_back_on_this_pc() {
    assert_eq!(
        std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(),
        Ok("yes"),
        "nothing was stopped and nothing was sent: changing things on the hub needs the user's say-so"
    );
    let _services = icue_out_of_the_way();
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let device = HidDevice::open(&path).expect("the hub should open");
    let mut hub = Hub::new(device);
    let firmware = hub.firmware().expect("the hub should say which firmware it runs");
    println!("HUB firmware {}.{}.{}", firmware.major, firmware.minor, firmware.build);

    // Whatever happens while in charge, the hub is given back.
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| in_charge(&mut hub)));
    match hub.give_back() {
        Ok(()) => println!("HUB given back: it works by itself again"),
        Err(err) => println!("HUB COULD NOT BE TOLD TO WORK BY ITSELF: {err} (it does so anyway once nothing talks to it)"),
    }
    match done {
        Ok(Ok(())) => {}
        Ok(Err(err)) => panic!("while in charge: {err}"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
    // Back by itself, it should refuse to be read again.
    std::thread::sleep(Duration::from_secs(2));
    println!("HUB asked for its speeds after being given back: {:?}", hub.speeds());
}

/// The first contact, with iCUE's leftover service out of the way: stops
/// the services of iCUE's that can still reach the hub, asks the hub what
/// `hub_answers_on_this_pc` asks (which changes nothing on it), and starts
/// those services again whatever happened.
///
/// Stopping a service is only done when the user has said so for this
/// session: the line `BREAKERBOX_STOP_ICUE_SERVICE=yes` says they have.
#[test]
#[ignore]
fn hub_first_contact_on_this_pc() {
    let _services = icue_out_of_the_way();
    ask_the_hub();
}

/// Asks the hub which firmware it runs and reads what is plugged into it,
/// its speeds and its temperatures, without taking charge of it.
fn ask_the_hub() {
    if let Some(app) = holder(Maker::Corsair, Kind::Hub, &WindowsLister.running()) {
        panic!("{app} is running, so nothing was sent to the hub. Stop it and run this again.");
    }
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let mut device = HidDevice::open(&path).expect("the hub should open");
    println!("HUB messages are {} bytes out and {} bytes in, each with one byte in front", device.write_size, device.read_size);

    // The firmware question, with its whole answer shown: it changes
    // nothing, and shows how the hub lays its answers out.
    device.lock().expect("a turn at the hub");
    let answer = device.exchange(&frames::firmware());
    device.unlock();
    let answer = answer.expect("the hub should answer");
    println!("HUB firmware answer: {}", hex(&answer));
    match frames::parse_firmware(&answer) {
        Ok(firmware) => println!("HUB firmware {}.{}.{}", firmware.major, firmware.minor, firmware.build),
        Err(err) => println!("HUB firmware couldn't be read: {err}"),
    }

    // What is on it, read without taking charge. Each raw answer is
    // shown, whether or not it can be read as expected.
    let mut hub = Hub::new(device);
    match hub.raw(Endpoint::Devices) {
        Ok(answer) => {
            println!("HUB attached answer: {}", hex(&answer));
            match frames::parse_attached(&answer) {
                Ok(attached) => {
                    for thing in &attached {
                        println!("HUB channel {}: {:?} model {} serial {}", thing.channel, thing.kind, thing.model, thing.serial);
                    }
                }
                Err(err) => println!("HUB attached couldn't be read: {err}"),
            }
        }
        Err(err) => println!("HUB attached: {err}"),
    }
    match hub.raw(Endpoint::Speeds) {
        Ok(answer) => {
            println!("HUB speeds answer: {}", hex(&answer));
            println!("HUB speeds: {:?}", frames::parse_speeds(&answer));
        }
        Err(err) => println!("HUB speeds: {err}"),
    }
    match hub.raw(Endpoint::Temperatures) {
        Ok(answer) => {
            println!("HUB temperatures answer: {}", hex(&answer));
            println!("HUB temperatures: {:?}", frames::parse_temperatures(&answer));
        }
        Err(err) => println!("HUB temperatures: {err}"),
    }
}

/// One message to the hub and its answer, as a turn of its own.
fn say(hub: &mut Hub<HidDevice>, what: &str, message: &[u8]) -> Vec<u8> {
    let device = hub.transport_mut();
    device.lock().expect("a turn at the hub");
    let answer = device.exchange(message);
    device.unlock();
    let answer = answer.unwrap_or_else(|err| panic!("{what}: {err:?}"));
    println!("HUB {what}: {}", hex(&answer[..answer.len().min(48)]));
    answer
}

/// The same colour on every light, sent once. Only the first answer in a
/// run of the same is shown when `quiet`.
fn paint(hub: &mut Hub<HidDevice>, lights: usize, rgb: [u8; 3], quiet: bool) {
    for (index, piece) in frames::colour_messages(&rgb.repeat(lights)).iter().enumerate() {
        if quiet {
            let device = hub.transport_mut();
            device.lock().expect("a turn at the hub");
            let answer = device.exchange(piece);
            device.unlock();
            let answer = answer.expect("the hub should answer");
            assert_eq!(answer[3], 0, "a color message was refused: {}", hex(&answer[..16]));
        } else {
            say(hub, &format!("color piece {index} of {rgb:?}"), piece);
        }
    }
}

fn lights_looked_into(hub: &mut Hub<HidDevice>) -> Result<(), HubError> {
    hub.take_charge()?;
    println!("HUB taken charge of");
    let attached = hub.attached()?;
    let lights: usize = attached.iter().map(|thing| thing.lights()).sum();
    println!("HUB {} things, {lights} lights by Breakerbox's count", attached.len());
    // Fans flat out, so they can be heard (the user asked for that).
    let steady: Vec<(u8, u8)> = attached.iter().map(|thing| (thing.channel, if thing.kind == breakerbox_link::Kind::Fan { 100 } else { 70 })).collect();
    hub.set_speeds(&steady)?;

    // What the hub itself says about lights: its list at door 0x20.
    say(hub, "close 0x20", &frames::packet(&[0x05, 0x01, 0x01], &[0x20]));
    say(hub, "open 0x20", &frames::packet(&[0x0D, 0x01], &[0x20]));
    let list = say(hub, "read 0x20", &frames::read());
    println!("HUB lights list, whole: {}", hex(&list));
    say(hub, "close 0x20", &frames::packet(&[0x05, 0x01, 0x01], &[0x20]));

    // 1: white, once, as before, with every answer shown.
    say(hub, "close color door", &frames::close(Endpoint::Colour));
    say(hub, "open color door", &frames::open_colour());
    paint(hub, lights, [102, 102, 102], false);
    println!("HUB 1: WHITE sent once");
    std::thread::sleep(Duration::from_secs(5));

    // 2: green, ten times a second.
    hub.set_speeds(&steady)?;
    println!("HUB 2: GREEN, ten times a second");
    for _ in 0..50 {
        paint(hub, lights, [0, 102, 0], true);
        std::thread::sleep(Duration::from_millis(100));
    }

    // 3: the light power switched off and on, then blue ten times a second.
    hub.set_speeds(&steady)?;
    say(hub, "light power off and on (15 01)", &frames::packet(&[0x15, 0x01], &[]));
    std::thread::sleep(Duration::from_millis(500));
    println!("HUB 3: BLUE, ten times a second, after the light power was switched");
    for _ in 0..50 {
        paint(hub, lights, [0, 0, 102], true);
        std::thread::sleep(Duration::from_millis(100));
    }
    let speeds = hub.speeds()?;
    println!("HUB speeds at the end: {:?}", attached.iter().map(|thing| speeds.get(thing.channel as usize).copied().flatten()).collect::<Vec<_>>());
    Ok(())
}

#[test]
#[ignore]
fn hub_lights_looked_into_on_this_pc() {
    assert_eq!(
        std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(),
        Ok("yes"),
        "nothing was stopped and nothing was sent: changing things on the hub needs the user's say-so"
    );
    let _services = icue_out_of_the_way();
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let mut hub = Hub::new(HidDevice::open(&path).expect("the hub should open"));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lights_looked_into(&mut hub)));
    match hub.give_back() {
        Ok(()) => println!("HUB given back: it works by itself again"),
        Err(err) => println!("HUB COULD NOT BE TOLD TO WORK BY ITSELF: {err} (it does so anyway once nothing talks to it)"),
    }
    match done {
        Ok(Ok(())) => {}
        Ok(Err(err)) => panic!("while in charge: {err}"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

fn lights_kept(hub: &mut Hub<HidDevice>) -> Result<(), HubError> {
    hub.take_charge()?;
    let attached = hub.attached()?;
    let lights: usize = attached.iter().map(|thing| thing.lights()).sum();
    let steady: Vec<(u8, u8)> = attached.iter().map(|thing| (thing.channel, if thing.kind == breakerbox_link::Kind::Fan { 40 } else { 70 })).collect();
    hub.set_speeds(&steady)?;
    let half = Duration::from_secs(4);

    hub.set_colour(&attached, [102, 102, 102])?;
    println!("HUB WHITE sent once ({lights} lights)");
    std::thread::sleep(half);
    println!("HUB speeds read: {}", hex(&hub.raw(Endpoint::Speeds)?[..24]));
    std::thread::sleep(half);

    hub.set_colour(&attached, [0, 102, 0])?;
    println!("HUB GREEN sent once");
    std::thread::sleep(half);
    hub.set_speeds(&steady)?;
    println!("HUB speeds set");
    std::thread::sleep(half);

    hub.set_colour(&attached, [0, 0, 102])?;
    println!("HUB BLUE sent once");
    std::thread::sleep(half);
    println!("HUB temperatures read: {}", hex(&hub.raw(Endpoint::Temperatures)?[..24]));
    std::thread::sleep(half);
    Ok(())
}

#[test]
#[ignore]
fn hub_lights_kept_on_this_pc() {
    assert_eq!(
        std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(),
        Ok("yes"),
        "nothing was stopped and nothing was sent: changing things on the hub needs the user's say-so"
    );
    let _services = icue_out_of_the_way();
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let mut hub = Hub::new(HidDevice::open(&path).expect("the hub should open"));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lights_kept(&mut hub)));
    match hub.give_back() {
        Ok(()) => println!("HUB given back: it works by itself again"),
        Err(err) => println!("HUB COULD NOT BE TOLD TO WORK BY ITSELF: {err} (it does so anyway once nothing talks to it)"),
    }
    match done {
        Ok(Ok(())) => {}
        Ok(Err(err)) => panic!("while in charge: {err}"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// Changes the hub's lights, so only with `BREAKERBOX_HUB_CHANGES=yes`:
/// takes charge, sends a moving rainbow as fast as the hub takes it for
/// about six seconds, reading speeds now and then as the engine does,
/// and says how many times a second the colors went through. Then gives
/// the hub back.
#[test]
#[ignore]
fn hub_color_rate_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(), Ok("yes"), "changing things on the hub needs the user's say-so");
    let _services = icue_out_of_the_way();
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let mut hub = Hub::new(HidDevice::open(&path).expect("the hub should open"));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), String> {
        hub.take_charge().map_err(|err| format!("taking charge: {err}"))?;
        let attached = hub.attached().map_err(|err| format!("listing: {err}"))?;
        let lights: usize = attached.iter().map(|thing| thing.lights()).sum();
        println!("RATE things {} lights {lights}", attached.len());
        let start = std::time::Instant::now();
        let (mut sent, mut slowest) = (0u32, std::time::Duration::ZERO);
        while start.elapsed() < std::time::Duration::from_secs(6) {
            let before = std::time::Instant::now();
            let turn = start.elapsed().as_secs_f32();
            hub.set_colours(&attached, |thing| {
                let phase = turn * 2.0 + thing.channel as f32 * 0.7;
                [0.0f32, 2.094, 4.189].map(|shift| (((phase + shift).sin() * 0.5 + 0.5) * 60.0) as u8)
            })
            .map_err(|err| format!("color {sent}: {err}"))?;
            slowest = slowest.max(before.elapsed());
            sent += 1;
            if sent % 20 == 0 {
                hub.speeds().map_err(|err| format!("speeds after {sent}: {err}"))?;
            }
        }
        let took = start.elapsed().as_secs_f32();
        println!("RATE {sent} sent in {took:.1} s: {:.1} a second, slowest {} ms", sent as f32 / took, slowest.as_millis());
        Ok(())
    }));
    match hub.give_back() {
        Ok(()) => println!("HUB given back: it works by itself again"),
        Err(err) => println!("HUB COULD NOT BE TOLD TO WORK BY ITSELF: {err}"),
    }
    match done {
        Ok(Ok(())) => {}
        Ok(Err(err)) => panic!("while in charge: {err}"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// Changes the hub's lights, so only with `BREAKERBOX_HUB_CHANGES=yes`:
/// the hub's keeper, as the app uses it, with a rainbow moving across
/// the fans for eight seconds (a round each second, the lights painted
/// twenty times a second between), then lets go.
#[test]
#[ignore]
fn hub_effect_on_this_pc() {
    use breakerbox_cooling::{Effect, Keeper, Lights, Reads, Standing};
    assert_eq!(std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(), Ok("yes"), "changing things on the hub needs the user's say-so");
    let _services = icue_out_of_the_way();
    let mut keeper = Keeper::new(|| HidDevice::open(&find(CORSAIR, HUB, 0)?).ok());
    let first = keeper.round(true, None, &[], &Reads::default());
    assert_eq!(first.standing, Standing::InCharge, "the keeper couldn't take the hub");
    let place = first.fans.iter().enumerate().map(|(index, fan)| (fan.serial.clone(), (index * 100 / first.fans.len().max(1)) as u8)).collect();
    keeper.set_lights(Lights { effect: Effect::Rainbow, speed: 4, brightness: 30, place, ..Lights::default() });
    let (mut painted, mut failed) = (0u32, 0u32);
    for second in 0..8 {
        let status = keeper.round(true, None, &[], &Reads::default());
        assert_eq!(status.standing, Standing::InCharge, "lost the hub in second {second}");
        for _ in 0..18 {
            if keeper.paint() { painted += 1 } else { failed += 1 }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    println!("EFFECT painted {painted} times, {failed} not taken");
    keeper.let_go();
    assert!(failed == 0, "some paints weren't taken");
}

/// Changes a fan's speed, so only with `BREAKERBOX_HUB_CHANGES=yes`:
/// asks one fan for 0 % for twelve seconds while the rest stay at 40 %
/// (the pump at 70 %), says what it turns at, then asks it for 40 %
/// again and says what it turns at after eight seconds more. Then gives
/// the hub back.
#[test]
#[ignore]
fn hub_fan_stopped_and_started_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_HUB_CHANGES").as_deref(), Ok("yes"), "changing things on the hub needs the user's say-so");
    let _services = icue_out_of_the_way();
    let path = find(CORSAIR, HUB, 0).expect("the hub should be in Windows' list of HID devices");
    let mut hub = Hub::new(HidDevice::open(&path).expect("the hub should open"));
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| -> Result<(), HubError> {
        hub.take_charge()?;
        let attached = hub.attached()?;
        let chosen = attached.iter().find(|thing| thing.kind == breakerbox_link::Kind::Fan).expect("a fan on the hub").channel;
        let speeds_with = |percent: u8| -> Vec<(u8, u8)> {
            attached.iter().map(|thing| (thing.channel, if thing.channel == chosen { percent } else if thing.kind == breakerbox_link::Kind::Fan { 40 } else { 70 })).collect()
        };
        let turning = |hub: &mut Hub<HidDevice>| hub.speeds().map(|speeds| speeds.get(chosen as usize).copied().flatten());
        hub.set_colour(&attached, [60, 60, 60])?;
        hub.set_speeds(&speeds_with(40))?;
        std::thread::sleep(Duration::from_secs(4));
        println!("STOP before: fan on port {chosen} at {:?} RPM", turning(&mut hub)?);
        for second in 0..12 {
            // Told again each second, as the app would.
            hub.set_speeds(&speeds_with(0))?;
            std::thread::sleep(Duration::from_secs(1));
            if second % 3 == 2 {
                println!("STOP asked for 0 %, after {} s: {:?} RPM", second + 1, turning(&mut hub)?);
            }
        }
        for second in 0..8 {
            hub.set_speeds(&speeds_with(40))?;
            std::thread::sleep(Duration::from_secs(1));
            if second % 4 == 3 {
                println!("STOP asked for 40 % again, after {} s: {:?} RPM", second + 1, turning(&mut hub)?);
            }
        }
        Ok(())
    }));
    match hub.give_back() {
        Ok(()) => println!("HUB given back: it works by itself again"),
        Err(err) => println!("HUB COULD NOT BE TOLD TO WORK BY ITSELF: {err}"),
    }
    match done {
        Ok(Ok(())) => {}
        Ok(Err(err)) => panic!("while in charge: {err}"),
        Err(panic) => std::panic::resume_unwind(panic),
    }
}
