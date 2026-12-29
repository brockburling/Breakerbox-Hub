//! On the user's PC only (`--ignored`): the trial of a sound device
//! Breakerbox makes itself (crate `usbsound`), shown to Windows by
//! usbip-win2, which the user installed. Each test says what it changes.

#![cfg(windows)]

use breakerbox_audio::mix::peak;
use breakerbox_audio::stream::{Capture, Render};
use breakerbox_audio::{Flow, endpoints};
use breakerbox_usbsound::{Server, wire};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// usbip-win2's own command-line program (`BREAKERBOX_USBIP` names
/// another place).
fn usbip() -> std::path::PathBuf {
    std::env::var_os("BREAKERBOX_USBIP").map(Into::into).unwrap_or_else(|| r"C:\Program Files\USBip\usbip.exe".into())
}

/// Runs usbip with these words and gives back everything it said.
fn ran(words: &[&str]) -> String {
    let program = usbip();
    assert!(program.is_file(), "usbip-win2's usbip.exe isn't at {}", program.display());
    match std::process::Command::new(&program).args(words).output() {
        Ok(output) => format!("{}{}(ended with {})", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr), output.status),
        Err(why) => format!("couldn't be started: {why}"),
    }
}

/// A click to be sent, and when it left.
#[derive(Default)]
struct Click {
    wanted: AtomicBool,
    left: Mutex<Option<Instant>>,
}

/// How loud a click is, and how loud counts as having heard it.
const CLICK: f32 = 0.6;
const HEARD: f32 = 0.2;
const ROUNDS: usize = 15;

fn summed(what: &str, mut delays: Vec<Duration>, missed: usize) {
    delays.sort();
    let ms = |delay: &Duration| delay.as_secs_f64() * 1000.0;
    if delays.is_empty() {
        println!("{what}: no click came through ({missed} missed)");
        return;
    }
    println!("{what}: shortest {:.1} ms, middle {:.1} ms, longest {:.1} ms over {} clicks ({missed} missed)", ms(&delays[0]), ms(&delays[delays.len() / 2]), ms(&delays[delays.len() - 1]), delays.len());
}

/// Changes nothing: starts the server and asks usbip-win2 what it
/// offers. No device is added to Windows.
#[test]
#[ignore]
fn usb_sound_offered_on_this_pc() {
    let server = Server::start("Mic out", wire::PORT, Box::new(|_: &mut [i16]| {})).expect("the USB/IP port on this PC (3240)");
    println!("USBSOUND usbip --version: {}", ran(&["--version"]));
    let listed = ran(&["list", "-r", "127.0.0.1"]);
    println!("USBSOUND usbip list -r 127.0.0.1:\n{listed}");
    println!("USBSOUND usbip port:\n{}", ran(&["port"]));
    assert!(listed.contains("1-1"), "usbip-win2 didn't list Breakerbox's device");
    drop(server);
}

/// Detaches on the way out, also when the test fails.
struct Unplug(Option<String>);

impl Drop for Unplug {
    fn drop(&mut self) {
        let said = match &self.0 {
            Some(port) => ran(&["detach", "-p", port]),
            None => ran(&["detach", "--all"]),
        };
        println!("USBSOUND detach: {said}");
    }
}

/// Adds a sound device to Windows for the length of the test, so only
/// with `BREAKERBOX_USB_SOUND=yes`: attaches Breakerbox's "Mic out"
/// through usbip-win2, says what Windows calls it and whether Windows'
/// usual microphone changed, records from it while clicks are sent, and
/// says how long each took. Then detaches it. Nothing is played.
#[test]
#[ignore]
fn usb_sound_attached_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds a sound device to Windows while it runs: the user's yes is needed");
    let before = endpoints().expect("the sound devices");
    let usual = |list: &[breakerbox_audio::Endpoint]| list.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.default).map(|endpoint| endpoint.name.clone());
    println!("USBSOUND usual microphone before: {:?}", usual(&before));

    let click = Arc::new(Click::default());
    let theirs = click.clone();
    let server = Server::start(
        "Mic out",
        wire::PORT,
        Box::new(move |sound: &mut [i16]| {
            if theirs.wanted.swap(false, Ordering::Relaxed) {
                // One millisecond, at the very start of what leaves now.
                let loud = sound.len().min(96);
                sound[..loud].fill((CLICK * 32767.0) as i16);
                *theirs.left.lock().unwrap() = Some(Instant::now());
            }
        }),
    )
    .expect("the USB/IP port on this PC (3240)");

    // usbip-win2 keeps trying to get back a device whose server went
    // away without a detach (seen 2026-12-23): if it did, it is already
    // attached by now.
    std::thread::sleep(Duration::from_millis(1500));
    if server.seen().attached {
        println!("USBSOUND usbip-win2 took the device back by itself, from an attach that was never ended");
    }
    let began = Instant::now();
    let attached = if server.seen().attached { String::new() } else { ran(&["attach", "-r", "127.0.0.1", "-b", "1-1"]) };
    println!("USBSOUND attach: {attached}");
    // usbip says "... attached to port 1".
    let port = attached.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty());
    let unplug = Unplug(port);
    assert!(server.seen().attached || attached.contains("port"), "usbip-win2 didn't attach the device");

    // Windows sets the device up (the first time, it installs its own USB sound driver for it).
    let mut found = None;
    while began.elapsed() < Duration::from_secs(45) && found.is_none() {
        std::thread::sleep(Duration::from_millis(250));
        let now = endpoints().expect("the sound devices");
        if let Some(new) = now.into_iter().find(|endpoint| endpoint.flow == Flow::Records && !before.iter().any(|old| old.id == endpoint.id)) {
            println!("USBSOUND in Windows' sound list after {:.1} s", began.elapsed().as_secs_f64());
            found = Some(new);
        }
    }
    let now = endpoints().expect("the sound devices");
    for endpoint in now.iter().filter(|endpoint| !before.iter().any(|old| old.id == endpoint.id)) {
        println!("USBSOUND new device: {:?} {:?} {} level {:?}", endpoint.flow, endpoint.name, endpoint.id, endpoint.level());
    }
    println!("USBSOUND usual microphone with it attached: {:?}", usual(&now));
    println!("USBSOUND server saw: {:?}", server.seen());
    let mic = found.expect("no new microphone appeared in Windows' sound list");

    let mut capture = Capture::open(&mic).expect("recording from the new device");
    let mut heard = Vec::new();
    // Is it steady? Two seconds should bring two seconds of sound.
    std::thread::sleep(Duration::from_millis(500));
    let _ = capture.read(&mut heard);
    heard.clear();
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(5));
        capture.read(&mut heard).expect("recording");
    }
    println!("USBSOUND in {:.3} s: {} frames recorded (48000 a second is right), loudest {:.3}", from.elapsed().as_secs_f64(), heard.len() / 2, peak(&heard));

    let (mut delays, mut missed) = (Vec::new(), 0);
    for _ in 0..ROUNDS {
        // Quiet first, and everything so far thrown away.
        let quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(250) {
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
        }
        *click.left.lock().unwrap() = None;
        click.wanted.store(true, Ordering::Relaxed);
        let asked = Instant::now();
        let mut delay = None;
        while asked.elapsed() < Duration::from_secs(2) && delay.is_none() {
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
            if peak(&heard) > HEARD {
                delay = click.left.lock().unwrap().map(|left| left.elapsed());
            }
        }
        match delay {
            Some(delay) => delays.push(delay),
            None => missed += 1,
        }
    }
    summed("USBSOUND delay, from the sound leaving Breakerbox to a recording program having it", delays, missed);
    let seen = server.seen();
    println!("USBSOUND server saw: {seen:?}");
    println!("USBSOUND Windows asks for {} ms of sound at a time: sound that arrives just after one hand-over waits up to that long for the next, on top of the delay above", seen.packets_at_a_time);
    drop(capture);
    drop(unplug);
    let gone = Instant::now();
    let mut still = true;
    while gone.elapsed() < Duration::from_secs(10) && still {
        std::thread::sleep(Duration::from_millis(250));
        still = endpoints().expect("the sound devices").iter().any(|endpoint| endpoint.id == mic.id);
    }
    let after = endpoints().expect("the sound devices");
    println!("USBSOUND after detaching: {} ({:.1} s); usual microphone: {:?}", if still { "STILL in the sound list" } else { "gone from the sound list" }, gone.elapsed().as_secs_f64(), usual(&after));
    drop(server);
    assert!(!still, "the device stayed in Windows' sound list after detaching");
}

/// Changes no setting, for comparison: the same clicks through
/// VB-CABLE, played into "CABLE Input" and recorded from "CABLE
/// Output", fed the way Mic out feeds it (ten milliseconds at a time,
/// never more than twenty waiting). Nothing is heard unless something
/// on the PC listens to the cable.
#[test]
#[ignore]
fn cable_delay_on_this_pc() {
    let found = endpoints().expect("the sound devices");
    let into = found.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("CABLE Input")).expect("VB-CABLE's CABLE Input");
    let out_of = found.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.contains("CABLE Output")).expect("VB-CABLE's CABLE Output");
    let mut capture = Capture::open(out_of).expect("recording from the cable");
    let mut render = Render::open(into).expect("playing into the cable");
    let silence = vec![0.0f32; 960];
    let mut loud = silence.clone();
    loud[..96].fill(CLICK);
    let mut heard = Vec::new();
    let (mut delays, mut missed, mut ahead) = (Vec::new(), 0, Vec::new());
    for _ in 0..ROUNDS {
        let quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(250) {
            if render.waiting().expect("the cable") < 480 {
                render.write(&silence).expect("the cable");
            }
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
        }
        // The click goes in at the next moment the cable wants sound.
        let mut left = None;
        let asked = Instant::now();
        let mut delay = None;
        while asked.elapsed() < Duration::from_secs(2) && delay.is_none() {
            let waiting = render.waiting().expect("the cable");
            if waiting < 480 {
                if left.is_none() {
                    ahead.push(waiting);
                    render.write(&loud).expect("the cable");
                    left = Some(Instant::now());
                } else {
                    render.write(&silence).expect("the cable");
                }
            }
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
            if peak(&heard) > HEARD {
                delay = left.map(|left: Instant| left.elapsed());
            }
        }
        match delay {
            Some(delay) => delays.push(delay),
            None => missed += 1,
        }
    }
    summed("CABLE delay, from the sound leaving Breakerbox to a recording program having it", delays, missed);
    ahead.sort_unstable();
    println!("CABLE sound already waiting in the cable when a click went in: {:.1} to {:.1} ms", f64::from(ahead[0]) / 48.0, f64::from(ahead[ahead.len() - 1]) / 48.0);
}

/// Adds a sound device to Windows for the length of the test, so only
/// with `BREAKERBOX_USB_SOUND=yes`: attaches a speaker called "Game"
/// through usbip-win2, says what Windows calls it and whether Windows'
/// usual output changed (if it did, what the user listens to goes to
/// this device, unheard, until it is detached), plays clicks into it
/// and says how long each took to reach Breakerbox. Then detaches it.
#[test]
#[ignore]
fn usb_sound_played_into_on_this_pc() {
    use std::sync::atomic::AtomicU64;
    assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds a sound device to Windows while it runs: the user's yes is needed");
    let before = endpoints().expect("the sound devices");
    let usual = |list: &[breakerbox_audio::Endpoint]| list.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.default).map(|endpoint| endpoint.name.clone());
    println!("USBPLAY usual output before: {:?}", usual(&before));

    // What arrived: when the first loud value came, how loud the loudest was, how many frames, how many at a time.
    #[derive(Default)]
    struct Arrived {
        loud_at: Mutex<Option<Instant>>,
        loudest: Mutex<f32>,
        frames: AtomicU64,
        at_a_time: AtomicU64,
    }
    let arrived = Arc::new(Arrived::default());
    let theirs = arrived.clone();
    let server = Server::start_playing(
        "Game",
        wire::PORT,
        Box::new(move |sound: &[i16]| {
            let loudest = sound.iter().fold(0.0f32, |most, value| most.max(f32::from(*value).abs() / 32768.0));
            let mut so_far = theirs.loudest.lock().unwrap();
            *so_far = so_far.max(loudest);
            if loudest > HEARD {
                theirs.loud_at.lock().unwrap().get_or_insert_with(Instant::now);
            }
            theirs.frames.fetch_add(sound.len() as u64 / 2, Ordering::Relaxed);
            theirs.at_a_time.store(sound.len() as u64 / 2, Ordering::Relaxed);
        }),
    )
    .expect("the USB/IP port on this PC (3240)");
    std::thread::sleep(Duration::from_millis(1500));
    if server.seen().attached {
        println!("USBPLAY usbip-win2 took the device back by itself, from an attach that was never ended");
    }
    let began = Instant::now();
    let attached = if server.seen().attached { String::new() } else { ran(&["attach", "-r", "127.0.0.1", "-b", "1-1"]) };
    println!("USBPLAY attach: {attached}");
    let port = attached.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty());
    let unplug = Unplug(port);
    assert!(server.seen().attached || attached.contains("port"), "usbip-win2 didn't attach the device");

    let mut found = None;
    while began.elapsed() < Duration::from_secs(45) && found.is_none() {
        std::thread::sleep(Duration::from_millis(250));
        let now = endpoints().expect("the sound devices");
        if let Some(new) = now.into_iter().find(|endpoint| endpoint.flow == Flow::Plays && !before.iter().any(|old| old.id == endpoint.id)) {
            println!("USBPLAY in Windows' sound list after {:.1} s", began.elapsed().as_secs_f64());
            found = Some(new);
        }
    }
    let now = endpoints().expect("the sound devices");
    for endpoint in now.iter().filter(|endpoint| !before.iter().any(|old| old.id == endpoint.id)) {
        println!("USBPLAY new device: {:?} {:?} {} level {:?}", endpoint.flow, endpoint.name, endpoint.id, endpoint.level());
    }
    println!("USBPLAY usual output with it attached: {:?}", usual(&now));
    let speaker = found.expect("no new output appeared in Windows' sound list");

    let mut render = Render::open(&speaker).expect("playing into the new device");
    let silence = vec![0.0f32; 960];
    let mut loud = silence.clone();
    loud[..96].fill(CLICK);
    // Fed the way a program plays: ten milliseconds at a time, never more than twenty waiting.
    let feed = |render: &mut Render, sound: &[f32]| -> bool {
        if render.waiting().expect("playing") < 480 {
            render.write(sound).expect("playing");
            return true;
        }
        false
    };
    // Is it steady? Two seconds played should bring two seconds of sound.
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_millis(500) {
        feed(&mut render, &silence);
        std::thread::sleep(Duration::from_millis(1));
    }
    let (from, frames_then) = (Instant::now(), arrived.frames.load(Ordering::Relaxed));
    while from.elapsed() < Duration::from_secs(2) {
        feed(&mut render, &silence);
        std::thread::sleep(Duration::from_millis(1));
    }
    println!("USBPLAY in {:.3} s: {} frames reached Breakerbox (48000 a second is right), {} at a time", from.elapsed().as_secs_f64(), arrived.frames.load(Ordering::Relaxed) - frames_then, arrived.at_a_time.load(Ordering::Relaxed));

    let (mut delays, mut missed, mut noisy) = (Vec::new(), 0, 0);
    for _ in 0..ROUNDS {
        *arrived.loud_at.lock().unwrap() = None;
        let quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(250) {
            feed(&mut render, &silence);
            std::thread::sleep(Duration::from_millis(1));
        }
        // Something else on the PC is playing into it (it became the usual output): this round says nothing.
        if arrived.loud_at.lock().unwrap().take().is_some() {
            noisy += 1;
            continue;
        }
        let mut left = None;
        let asked = Instant::now();
        let mut delay = None;
        while asked.elapsed() < Duration::from_secs(2) && delay.is_none() {
            if left.is_none() {
                if feed(&mut render, &loud) {
                    left = Some(Instant::now());
                }
            } else {
                feed(&mut render, &silence);
            }
            std::thread::sleep(Duration::from_millis(1));
            if let (Some(left), Some(came)) = (left, *arrived.loud_at.lock().unwrap()) {
                delay = Some(came.saturating_duration_since(left));
            }
        }
        match delay {
            Some(delay) => delays.push(delay),
            None => missed += 1,
        }
    }
    summed("USBPLAY delay, from a program playing a sound to Breakerbox having it", delays, missed);
    println!("USBPLAY rounds left out because other sound was arriving: {noisy}; loudest value that arrived: {:.3}", *arrived.loudest.lock().unwrap());
    println!("USBPLAY server saw: {:?}", server.seen());
    drop(render);
    drop(unplug);
    let gone = Instant::now();
    let mut still = true;
    while gone.elapsed() < Duration::from_secs(10) && still {
        std::thread::sleep(Duration::from_millis(250));
        still = endpoints().expect("the sound devices").iter().any(|endpoint| endpoint.id == speaker.id);
    }
    let after = endpoints().expect("the sound devices");
    println!("USBPLAY after detaching: {} ({:.1} s); usual output: {:?}", if still { "STILL in the sound list" } else { "gone from the sound list" }, gone.elapsed().as_secs_f64(), usual(&after));
    drop(server);
    assert!(!still, "the device stayed in Windows' sound list after detaching");
}

/// Detaches these ports on the way out (all of usbip-win2's, when none is known), also when the test fails.
struct UnplugAll(Vec<String>);

impl Drop for UnplugAll {
    fn drop(&mut self) {
        if self.0.is_empty() {
            println!("USBMANY detach: {}", ran(&["detach", "--all"]));
        }
        for port in &self.0 {
            println!("USBMANY detach: {}", ran(&["detach", "-p", port]));
        }
    }
}

/// Adds three sound devices to Windows for the length of the test, so
/// only with `BREAKERBOX_USB_SOUND=yes`: a microphone "Mic out" and
/// speakers "Game" and "Music", all served at once. Whenever Windows
/// makes one of them the usual output or microphone, the one from
/// before is put back at once (the only setting this changes, and only
/// back to what it was), and the test says how often and how fast.
/// Then clicks go through all three while all three run, and they are
/// detached.
#[test]
#[ignore]
fn usb_sound_several_on_this_pc() {
    use breakerbox_audio::{set_usual, usual};
    assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds sound devices to Windows while it runs: the user's yes is needed");
    let before = endpoints().expect("the sound devices");
    let named = |id: &Option<String>, list: &[breakerbox_audio::Endpoint]| id.as_ref().map(|id| list.iter().find(|endpoint| &endpoint.id == id).map_or_else(|| id.clone(), |endpoint| endpoint.name.clone()));
    let usual_before = [usual(Flow::Plays).expect("the usual outputs"), usual(Flow::Records).expect("the usual microphones")];
    for (flow, ids) in [Flow::Plays, Flow::Records].iter().zip(&usual_before) {
        println!("USBMANY usual before, {flow:?} (sounds, music, calls): {:?}", ids.iter().map(|id| named(id, &before)).collect::<Vec<_>>());
    }

    let click = Arc::new(Click::default());
    let theirs = click.clone();
    let server = Server::listen(wire::PORT).expect("the USB/IP port on this PC (3240)");
    let mut places = vec![server.add_microphone(
        "Mic out",
        "BREAKERBOX-0002",
        Box::new(move |sound: &mut [i16]| {
            if theirs.wanted.swap(false, Ordering::Relaxed) {
                let loud = sound.len().min(96);
                sound[..loud].fill((CLICK * 32767.0) as i16);
                *theirs.left.lock().unwrap() = Some(Instant::now());
            }
        }),
    )];
    // When the first loud value reached each speaker.
    let arrived: Vec<Arc<Mutex<Option<Instant>>>> = (0..2).map(|_| Arc::default()).collect();
    for ((name, serial), came) in [("Game", "BREAKERBOX-P003"), ("Music", "BREAKERBOX-P004")].iter().zip(&arrived) {
        let came = came.clone();
        places.push(server.add_speaker(
            name,
            serial,
            Box::new(move |sound: &[i16]| {
                if sound.iter().any(|value| f32::from(*value).abs() / 32768.0 > HEARD) {
                    came.lock().unwrap().get_or_insert_with(Instant::now);
                }
            }),
        ));
    }
    std::thread::sleep(Duration::from_millis(1500));
    let began = Instant::now();
    let mut ports = Vec::new();
    let mut all_known = true;
    for place in &places {
        if server.seen_of(place).is_some_and(|seen| seen.attached) {
            println!("USBMANY {place}: usbip-win2 took it back by itself");
            all_known = false;
            continue;
        }
        let said = ran(&["attach", "-r", "127.0.0.1", "-b", place]);
        println!("USBMANY attach {place}: {said}");
        match said.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty()) {
            Some(port) => ports.push(port),
            None => all_known = false,
        }
    }
    let unplug = UnplugAll(if all_known { ports } else { Vec::new() });

    // Watch Windows' usual devices a hundred times a second and put back whatever it changes.
    let mut put_back: Vec<String> = Vec::new();
    let put_back_once = |put_back: &mut Vec<String>| {
        for (flow, was) in [Flow::Plays, Flow::Records].iter().zip(&usual_before) {
            let Ok(now) = usual(*flow) else { continue };
            for role in 0..3 {
                if now[role] != was[role] {
                    let saw = Instant::now();
                    if let Some(id) = &was[role] {
                        let done = set_usual(id, role);
                        put_back.push(format!("{flow:?} choice {role} at {:.2} s, put back in {:.1} ms: {done:?}", began.elapsed().as_secs_f64(), saw.elapsed().as_secs_f64() * 1000.0));
                    }
                }
            }
        }
    };
    let mut new: Vec<breakerbox_audio::Endpoint> = Vec::new();
    let mut complete = None;
    let mut looked = Instant::now() - Duration::from_secs(1);
    while began.elapsed() < Duration::from_secs(45) && complete.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(3)) {
        put_back_once(&mut put_back);
        if complete.is_none() && looked.elapsed() > Duration::from_millis(250) {
            looked = Instant::now();
            new = endpoints().expect("the sound devices").into_iter().filter(|endpoint| !before.iter().any(|old| old.id == endpoint.id)).collect();
            if new.len() >= 3 {
                println!("USBMANY all three in Windows' sound list after {:.1} s", began.elapsed().as_secs_f64());
                complete = Some(Instant::now());
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    for endpoint in &new {
        println!("USBMANY new device: {:?} {:?}", endpoint.flow, endpoint.name);
    }
    println!("USBMANY Windows changed a usual device {} times:", put_back.len());
    for line in &put_back {
        println!("USBMANY   {line}");
    }
    let usual_now = [usual(Flow::Plays).expect("the usual outputs"), usual(Flow::Records).expect("the usual microphones")];
    println!("USBMANY usual devices are {} with all three attached", if usual_now == usual_before { "as before" } else { "NOT as before" });

    let mic = new.iter().find(|endpoint| endpoint.flow == Flow::Records).expect("the new microphone");
    let game = new.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("Game")).expect("the speaker called Game");
    let music = new.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("Music")).expect("the speaker called Music");
    let mut capture = Capture::open(mic).expect("recording from Mic out");
    let mut renders = [Render::open(game).expect("playing into Game"), Render::open(music).expect("playing into Music")];
    let silence = vec![0.0f32; 960];
    let mut loud = silence.clone();
    loud[..96].fill(CLICK);
    let mut heard = Vec::new();
    let (mut delays, mut missed, mut strayed) = ([Vec::new(), Vec::new(), Vec::new()], [0usize; 3], 0);
    for round in 0..ROUNDS {
        let target = round % 2;
        let quiet = Instant::now();
        while quiet.elapsed() < Duration::from_millis(250) {
            for render in &mut renders {
                if render.waiting().expect("playing") < 480 {
                    render.write(&silence).expect("playing");
                }
            }
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
            put_back_once(&mut put_back);
        }
        for came in &arrived {
            *came.lock().unwrap() = None;
        }
        *click.left.lock().unwrap() = None;
        click.wanted.store(true, Ordering::Relaxed);
        let (mut left, mut played, mut recorded) = (None, None, None);
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(2) && (played.is_none() || recorded.is_none()) {
            for (which, render) in renders.iter_mut().enumerate() {
                if render.waiting().expect("playing") < 480 {
                    let click_now = which == target && left.is_none();
                    render.write(if click_now { &loud } else { &silence }).expect("playing");
                    if click_now {
                        left = Some(Instant::now());
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(1));
            heard.clear();
            capture.read(&mut heard).expect("recording");
            if recorded.is_none() && peak(&heard) > HEARD {
                recorded = click.left.lock().unwrap().map(|left| left.elapsed());
            }
            if let (None, Some(left), Some(came)) = (played, left, *arrived[target].lock().unwrap()) {
                played = Some(came.saturating_duration_since(left));
            }
        }
        // A click meant for one speaker must not turn up in the other.
        strayed += usize::from(arrived[1 - target].lock().unwrap().is_some());
        for (which, delay) in [(target, played), (2, recorded)] {
            match delay {
                Some(delay) => delays[which].push(delay),
                None => missed[which] += 1,
            }
        }
    }
    let [game_delays, music_delays, mic_delays] = delays;
    summed("USBMANY Game, from a program playing to Breakerbox having it", game_delays, missed[0]);
    summed("USBMANY Music, the same", music_delays, missed[1]);
    summed("USBMANY Mic out, from Breakerbox to a recording program", mic_delays, missed[2]);
    println!("USBMANY clicks that turned up in the wrong speaker: {strayed}");
    for place in &places {
        println!("USBMANY server saw at {place}: {:?}", server.seen_of(place));
    }
    drop(capture);
    drop(renders);
    drop(unplug);
    let gone = Instant::now();
    let mut still = true;
    while gone.elapsed() < Duration::from_secs(10) && still {
        std::thread::sleep(Duration::from_millis(250));
        still = endpoints().expect("the sound devices").iter().any(|endpoint| new.iter().any(|ours| ours.id == endpoint.id));
    }
    let usual_after = [usual(Flow::Plays).expect("the usual outputs"), usual(Flow::Records).expect("the usual microphones")];
    println!("USBMANY after detaching: {} ({:.1} s); usual devices {}; put back {} times in all", if still { "STILL in the sound list" } else { "all gone from the sound list" }, gone.elapsed().as_secs_f64(), if usual_after == usual_before { "as before" } else { "NOT as before" }, put_back.len());
    drop(server);
    assert!(!still, "a device stayed in Windows' sound list after detaching");
    assert!(usual_after == usual_before, "Windows' usual devices aren't what they were");
}

/// Adds a speaker to Windows for the length of the test and makes it
/// Windows' usual output for a few seconds, so only with
/// `BREAKERBOX_USB_SOUND=yes`: says whether Windows takes one of
/// Breakerbox's speakers as its usual output when asked, how soon after
/// attaching, and puts the usual output back.
#[test]
#[ignore]
fn usual_output_can_be_a_channel_on_this_pc() {
    use breakerbox_audio::{set_usual, usual};
    assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds a sound device to Windows while it runs: the user's yes is needed");
    let before = endpoints().expect("the sound devices");
    let was = usual(Flow::Plays).expect("the usual outputs");
    let server = Server::listen(wire::PORT).expect("the USB/IP port on this PC (3240)");
    let place = server.add_speaker("Game", "BREAKERBOX-P003", Box::new(|_: &[i16]| {}));
    std::thread::sleep(Duration::from_millis(1500));
    let said = if server.seen_of(&place).is_some_and(|seen| seen.attached) { String::new() } else { ran(&["attach", "-r", "127.0.0.1", "-b", &place]) };
    let unplug = UnplugAll(said.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty()).into_iter().collect());
    let began = Instant::now();
    let mut game = None;
    while began.elapsed() < Duration::from_secs(30) && game.is_none() {
        std::thread::sleep(Duration::from_millis(100));
        game = endpoints().expect("the sound devices").into_iter().find(|endpoint| endpoint.flow == Flow::Plays && !before.iter().any(|old| old.id == endpoint.id));
    }
    let game = game.expect("the speaker");
    println!("USUAL the speaker {:?} is there after {:.1} s; Windows' usual output is now {}", game.name, began.elapsed().as_secs_f64(), if usual(Flow::Plays).expect("outputs")[0].as_ref() == Some(&game.id) { "it" } else { "another" });
    // Asked at once, then again every second: when does it take?
    for round in 0..8 {
        let asked = set_usual(&game.id, 0);
        std::thread::sleep(Duration::from_millis(300));
        let now = usual(Flow::Plays).expect("outputs");
        println!("USUAL {:.1} s after it appeared: asked {asked:?}; Windows' usual output is {}", began.elapsed().as_secs_f64(), if now[0].as_ref() == Some(&game.id) { "the speaker" } else if now[0] == was[0] { "as before" } else { "something else" });
        if round == 3 {
            // Back, and asked for again: does it go both ways?
            if let Some(id) = &was[0] {
                println!("USUAL put back: {:?}", set_usual(id, 0));
            }
        }
        std::thread::sleep(Duration::from_millis(700));
    }
    for (choice, id) in was.iter().enumerate() {
        if let Some(id) = id {
            let _ = set_usual(id, choice);
        }
    }
    drop(unplug);
    std::thread::sleep(Duration::from_secs(1));
    let after = usual(Flow::Plays).expect("the usual outputs");
    drop(server);
    assert!(after == was, "Windows' usual outputs aren't what they were");
}

/// Adds a speaker to Windows for the length of the test, so only with
/// `BREAKERBOX_USB_SOUND=yes`: asks Windows to have this test program
/// (and no other) play into Breakerbox's speaker, plays a soft tone on
/// "the usual output" as a program would, and says where it went: to
/// the speaker (so only Breakerbox gets it) or not. Then gives the
/// program back to the usual output.
#[test]
#[ignore]
fn one_programs_output_can_be_a_channel_on_this_pc() {
    use breakerbox_audio::{set_program_output, usual};
    assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds a sound device to Windows while it runs: the user's yes is needed");
    let before = endpoints().expect("the sound devices");
    let was = usual(Flow::Plays).expect("the usual outputs");
    let loudest = Arc::new(Mutex::new(0.0f32));
    let theirs = loudest.clone();
    let server = Server::listen(wire::PORT).expect("the USB/IP port on this PC (3240)");
    let place = server.add_speaker(
        "Game",
        "BREAKERBOX-P003",
        Box::new(move |sound: &[i16]| {
            let most = sound.iter().fold(0.0f32, |most, value| most.max(f32::from(*value).abs() / 32768.0));
            let mut so_far = theirs.lock().unwrap();
            *so_far = so_far.max(most);
        }),
    );
    std::thread::sleep(Duration::from_millis(1500));
    let said = if server.seen_of(&place).is_some_and(|seen| seen.attached) { String::new() } else { ran(&["attach", "-r", "127.0.0.1", "-b", &place]) };
    let unplug = UnplugAll(said.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty()).into_iter().collect());
    let began = Instant::now();
    let mut game = None;
    while began.elapsed() < Duration::from_secs(30) && game.is_none() {
        std::thread::sleep(Duration::from_millis(100));
        game = endpoints().expect("the sound devices").into_iter().find(|endpoint| endpoint.flow == Flow::Plays && !before.iter().any(|old| old.id == endpoint.id));
    }
    let game = game.expect("the speaker");
    std::thread::sleep(Duration::from_secs(1));
    // A tone on whatever Windows gives this program as its usual output.
    let tone = |seconds: f32| {
        let found = endpoints().expect("the sound devices");
        let mine = usual(Flow::Plays).expect("outputs")[0].clone();
        let Some(out) = found.iter().find(|endpoint| Some(&endpoint.id) == mine.as_ref()) else { return "nothing".to_string() };
        let mut render = Render::open(out).expect("playing");
        let (from, mut turn) = (Instant::now(), 0.0f32);
        while from.elapsed().as_secs_f32() < seconds {
            if render.waiting().expect("playing") < 480 {
                let sound: Vec<f32> = (0..480)
                    .flat_map(|_| {
                        turn += 440.0 * std::f32::consts::TAU / 48_000.0;
                        [turn.sin() * 0.03; 2]
                    })
                    .collect();
                render.write(&sound).expect("playing");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        out.name.clone()
    };
    let asked = set_program_output(std::process::id(), Some(&game.id));
    std::thread::sleep(Duration::from_millis(500));
    *loudest.lock().unwrap() = 0.0;
    let went = tone(1.0);
    println!("PROGRAM asked for this program to play into {:?}: {asked:?}; its usual output is then {went:?}; the speaker heard {:.3}", game.name, *loudest.lock().unwrap());
    println!("PROGRAM everyone else's usual output is {}", if usual(Flow::Plays).expect("outputs") == was { "as before (seen from here it can't be told apart)" } else { "seen changed from here" });
    let cleared = set_program_output(std::process::id(), None);
    std::thread::sleep(Duration::from_millis(500));
    *loudest.lock().unwrap() = 0.0;
    let went = tone(0.5);
    println!("PROGRAM given back: {cleared:?}; its usual output is then {went:?}; the speaker heard {:.3}", *loudest.lock().unwrap());
    drop(unplug);
    drop(server);
}
