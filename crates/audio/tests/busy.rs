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
