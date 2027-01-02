//! For the helper: `ignored sound_keeps_time_while_the_processor_is_full`.
//! It fills the processor for some ten seconds, so other sound on the PC
//! may break up meanwhile: only with the user's yes. Adds no device.
#![cfg(windows)]

use breakerbox_usbsound::Server;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Ten milliseconds of silence brought to a speaker, as a USB/IP client asks.
fn bringing(seq: u32) -> Vec<u8> {
    let (packets, length) = (10u32, 1920u32);
    let mut bytes: Vec<u8> = [1, seq, 0x0001_0002, 0, 1, 0, length, 0, packets, 1].iter().flat_map(|value: &u32| value.to_be_bytes()).collect();
    bytes.extend_from_slice(&[0; 8]);
    bytes.resize(bytes.len() + length as usize, 0);
    bytes.extend((0..packets).flat_map(|packet| [packet * 192, 192, 0, 0]).flat_map(u32::to_be_bytes));
    bytes
}

/// A speaker played into for five seconds with every processor thread
/// busy twice over: the longest between two stretches arriving, and the
/// latest an answer left.
fn under_load(live: fn()) -> (Duration, Duration) {
    let server = Server::listen_with(0, live).unwrap();
    let came: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let theirs = came.clone();
    let place = server.add_speaker("Game", "TEST", Box::new(move |_: &[i16]| theirs.lock().unwrap().push(Instant::now())));
    let stop = Arc::new(AtomicBool::new(false));
    let load: Vec<_> = (0..std::thread::available_parallelism().unwrap().get() * 2)
        .map(|_| {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut value = 1.0f64;
                while !stop.load(Ordering::Relaxed) {
                    for _ in 0..10_000 {
                        value = std::hint::black_box(value * 1.000_001 + 0.1).sqrt();
                    }
                }
            })
        })
        .collect();
    // The side Windows' driver is on: always on time here, so only Breakerbox's own half is measured.
    breakerbox_audio::sound_thread();
    let mut stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    stream.set_nodelay(true).unwrap();
    let mut hello = vec![0x01, 0x11, 0x80, 0x03, 0, 0, 0, 0];
    let mut name = [0u8; 32];
    name[..place.len()].copy_from_slice(place.as_bytes());
    hello.extend_from_slice(&name);
    stream.write_all(&hello).unwrap();
    stream.read_exact(&mut [0u8; 8 + 312]).unwrap();
    let began = Instant::now();
    for seq in 1..=3 {
        stream.write_all(&bringing(seq)).unwrap();
    }
    let mut seq = 3;
    while began.elapsed() < Duration::from_secs(5) {
        stream.read_exact(&mut [0u8; 48 + 160]).unwrap();
        seq += 1;
        stream.write_all(&bringing(seq)).unwrap();
    }
    let late = server.seen_of(&place).unwrap().late_most_us;
    stop.store(true, Ordering::Relaxed);
    for thread in load {
        let _ = thread.join();
    }
    let came = came.lock().unwrap();
    (came.windows(2).map(|two| two[1] - two[0]).max().unwrap_or_default(), Duration::from_micros(late))
}

#[test]
#[ignore]
fn sound_keeps_time_while_the_processor_is_full() {
    assert_eq!(std::env::var("BREAKERBOX_FULL_LOAD").as_deref(), Ok("yes"), "this fills the processor: the user's yes is needed");
    let before = std::thread::spawn(|| under_load(|| {})).join().unwrap();
    let now = std::thread::spawn(|| under_load(breakerbox_audio::sound_thread)).join().unwrap();
    println!("BUSY as it was: longest between stretches {:?}, latest answer {:?}", before.0, before.1);
    println!("BUSY marked as live sound: longest between stretches {:?}, latest answer {:?}", now.0, now.1);
    assert!(now.1 < Duration::from_millis(8), "still late: {now:?}");
}

/// The whole way a program's sound goes: out through Windows, by way of
/// usbip-win2, to Breakerbox, with the processor full. Says how far the
/// sound falls behind, which is how much has to be kept in hand.
/// For the helper: `ignored sound_through_windows_while_the_processor_is_full`
/// with BREAKERBOX_FULL_LOAD=yes. Adds a sound device for half a minute.
#[test]
#[ignore]
fn sound_through_windows_while_the_processor_is_full() {
    use breakerbox_audio::{Flow, endpoints, set_usual, usual};
    assert_eq!(std::env::var("BREAKERBOX_FULL_LOAD").as_deref(), Ok("yes"), "this fills the processor: the user's yes is needed");
    const USBIP: &str = r"C:\Program Files\USBip\usbip.exe";
    let run = |words: &[&str]| std::process::Command::new(USBIP).args(words).output().map(|out| format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))).unwrap_or_else(|why| why.to_string());
    let server = Server::listen_with(0, breakerbox_audio::sound_thread).unwrap();
    let came: Arc<Mutex<Vec<(Instant, usize)>>> = Arc::default();
    let theirs = came.clone();
    let place = server.add_speaker("Load test", "BBX-LOADTEST", Box::new(move |sound: &[i16]| theirs.lock().unwrap().push((Instant::now(), sound.len() / 2))));
    let before = usual(Flow::Plays).unwrap();
    let port = server.port().to_string();
    let said = run(&["--tcp-port", &port, "attach", "-r", "127.0.0.1", "-b", &place]);
    println!("ATTACH {}", said.trim());
    let number: String = said.split("port").last().unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
    let back = || {
        for (choice, id) in before.iter().enumerate() {
            if let Some(id) = id
                && usual(Flow::Plays).is_ok_and(|now| now[choice].as_ref() != Some(id))
            {
                let _ = set_usual(id, choice);
            }
        }
    };
    let mut found = None;
    for _ in 0..100 {
        std::thread::sleep(Duration::from_millis(100));
        back();
        found = endpoints().unwrap_or_default().into_iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("Load test"));
        if found.is_some() {
            break;
        }
    }
    if let Some(endpoint) = found {
        let stop = Arc::new(AtomicBool::new(false));
        let playing = {
            let (stop, id) = (stop.clone(), endpoint.id.clone());
            std::thread::spawn(move || {
                breakerbox_audio::sound_thread();
                let endpoint = endpoints().unwrap().into_iter().find(|endpoint| endpoint.id == id).unwrap();
                let mut out = breakerbox_audio::stream::Render::open(&endpoint).unwrap();
                let quiet = vec![0.000_1f32; 960];
                while !stop.load(Ordering::Relaxed) {
                    // Always some hundredths ahead, as a game's own sound is.
                    while out.waiting().is_ok_and(|waiting| waiting < 1920) && out.write(&quiet).is_ok_and(|took| took > 0) {}
                    std::thread::sleep(Duration::from_millis(3));
                }
            })
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, NORMAL_PRIORITY_CLASS, SetPriorityClass, SetThreadPriority, THREAD_PRIORITY_NORMAL};
        // As a game is, not below it as the helper's work is.
        // SAFETY: about this program only.
        unsafe {
            let _ = SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS);
        }
        // Like a build (a thread for each of the processor's, never resting),
        // like a game (the same, with a short rest each round), and worse than either.
        for (loaded, times, rests) in [(false, 1, false), (true, 1, false), (true, 1, true), (true, 2, false), (true, 1, false), (true, 2, true)] {
            std::thread::sleep(Duration::from_secs(2));
            let busy = Arc::new(AtomicBool::new(loaded));
            let load: Vec<_> = (0..if loaded { std::thread::available_parallelism().unwrap().get() * times } else { 0 })
                .map(|_| {
                    let busy = busy.clone();
                    std::thread::spawn(move || {
                        // SAFETY: about this thread only.
                        unsafe {
                            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_NORMAL);
                        }
                        let mut value = 1.0f64;
                        let mut round = Instant::now();
                        while busy.load(Ordering::Relaxed) {
                            if rests && round.elapsed() > Duration::from_millis(6) {
                                std::thread::sleep(Duration::from_millis(1));
                                round = Instant::now();
                            }
                            for _ in 0..10_000 {
                                value = std::hint::black_box(value * 1.000_001 + 0.1).sqrt();
                            }
                        }
                    })
                })
                .collect();
            came.lock().unwrap().clear();
            std::thread::sleep(Duration::from_secs(10));
            let sound = came.lock().unwrap().clone();
            busy.store(false, Ordering::Relaxed);
            for thread in load {
                let _ = thread.join();
            }
            // How far behind its own best moment the sound ever was: that much must be in hand.
            let (mut total, mut best, mut behind) = (0usize, f64::MIN, 0f64);
            for (at, frames) in &sound {
                total += frames;
                let ahead = total as f64 / 48.0 - at.duration_since(sound[0].0).as_secs_f64() * 1000.0;
                best = best.max(ahead);
                behind = behind.max(best - ahead);
            }
            let longest = sound.windows(2).map(|two| two[1].0 - two[0].0).max().unwrap_or_default();
            println!("WAY loaded {loaded}, {times} each, rests {rests}: {} stretches, {:.0} ms of sound in 10 s, longest between two {longest:?}, most behind {behind:.1} ms, seen {:?}", sound.len(), total as f64 / 48.0, server.seen_of(&place).map(|seen| (seen.starts, format!("woken {} write {} asked {}", seen.woken_late_us, seen.write_most_us, seen.asked_late_us))));
        }
        stop.store(true, Ordering::Relaxed);
        let _ = playing.join();
    } else {
        println!("WAY the device never came");
    }
    if !number.is_empty() {
        println!("DETACH {}", run(&["detach", "-p", &number]).trim());
    }
    server.remove(&place);
    std::thread::sleep(Duration::from_secs(1));
    back();
}
