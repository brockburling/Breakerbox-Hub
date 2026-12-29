//! The server, talked to the way a USB/IP client talks to it: a
//! stand-in client on this machine's own network loop. No driver, no
//! Windows: this runs anywhere.

use breakerbox_usbsound::wire::{self, Slot};
use breakerbox_usbsound::{PACKET_FRAMES, Server};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicI16, Ordering};
use std::time::{Duration, Instant};

/// A server whose sound counts upwards, so gaps and repeats show.
fn counting() -> Server {
    let at = Arc::new(AtomicI16::new(0));
    Server::start(
        "Mic out",
        0,
        Box::new(move |sound: &mut [i16]| {
            for frame in sound.chunks_mut(2) {
                let value = at.fetch_add(1, Ordering::Relaxed);
                frame.fill(value);
            }
        }),
    )
    .expect("a server")
}

fn connected(server: &Server) -> TcpStream {
    let stream = TcpStream::connect(("127.0.0.1", server.port())).expect("the server's port");
    stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    stream.set_nodelay(true).unwrap();
    stream
}

fn took(stream: &mut TcpStream, bytes: usize) -> Vec<u8> {
    let mut found = vec![0u8; bytes];
    stream.read_exact(&mut found).expect("the server's answer");
    found
}

fn number(bytes: &[u8]) -> u32 {
    u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// A client that has the device at "1-1".
fn imported(server: &Server) -> TcpStream {
    imported_at(server, "1-1")
}

/// A client that has the device at this place.
fn imported_at(server: &Server, place: &str) -> TcpStream {
    let mut stream = connected(server);
    let mut hello = vec![0x01, 0x11, 0x80, 0x03, 0, 0, 0, 0];
    let mut name = [0u8; 32];
    name[..place.len()].copy_from_slice(place.as_bytes());
    hello.extend_from_slice(&name);
    stream.write_all(&hello).unwrap();
    let answer = took(&mut stream, 8);
    assert_eq!(number(&answer[4..]), 0, "the import was refused");
    took(&mut stream, 312);
    stream
}

fn submit(seq: u32, incoming: bool, endpoint: u32, length: u32, packets: u32, setup: [u8; 8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [1, seq, 0x0001_0002, u32::from(incoming), endpoint, 0, length, 0, packets, 1] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&setup);
    for packet in 0..packets {
        for value in [packet * 192, 192, 0, 0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
    }
    bytes
}

/// A control request and its answer: (status, data).
fn asked(stream: &mut TcpStream, seq: u32, setup: [u8; 8]) -> (i32, Vec<u8>) {
    let incoming = setup[0] & 0x80 != 0;
    let length = u32::from(u16::from_le_bytes([setup[6], setup[7]]));
    stream.write_all(&submit(seq, incoming, 0, if incoming { length } else { 0 }, 0, setup)).unwrap();
    let head = took(stream, 48);
    assert_eq!((number(&head[0..]), number(&head[4..])), (3, seq));
    let data = if incoming { took(stream, number(&head[24..]) as usize) } else { Vec::new() };
    (number(&head[20..]) as i32, data)
}

/// The answer to a request for sound: (number, sound, slots).
fn sound(stream: &mut TcpStream) -> (u32, Vec<i16>, Vec<Slot>) {
    let head = took(stream, 48);
    assert_eq!((number(&head[0..]), number(&head[20..])), (3, 0), "an answer with sound, gone well");
    let data = took(stream, number(&head[24..]) as usize);
    let slots = (0..number(&head[32..]))
        .map(|_| {
            let slot = took(stream, 16);
            Slot { offset: number(&slot[0..]), length: number(&slot[4..]), actual: number(&slot[8..]), status: number(&slot[12..]) as i32 }
        })
        .collect();
    (number(&head[4..]), data.chunks(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect(), slots)
}

#[test]
fn the_device_is_on_the_list() {
    let server = counting();
    let mut stream = connected(&server);
    stream.write_all(&[0x01, 0x11, 0x80, 0x05, 0, 0, 0, 0]).unwrap();
    let head = took(&mut stream, 12);
    assert_eq!((&head[..4], number(&head[4..]), number(&head[8..])), (&[0x01, 0x11, 0x00, 0x05][..], 0, 1));
    let device = took(&mut stream, 312);
    assert_eq!(&device[256..260], b"1-1\0");
    assert_eq!(device[311], 2, "two interfaces");
    // Both are sound (class 1): the control one and the stream.
    assert_eq!(took(&mut stream, 8), vec![1, 1, 0, 0, 1, 2, 0, 0]);
}

#[test]
fn a_client_that_has_its_answer_is_let_go_of() {
    let server = counting();
    let mut stream = connected(&server);
    stream.write_all(&[0x01, 0x11, 0x80, 0x05, 0, 0, 0, 0]).unwrap();
    took(&mut stream, 12 + 312 + 8);
    // The end of the connection, and not a wait for more: the server keeps no hold on it.
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    assert_eq!(stream.read(&mut [0; 1]).expect("the connection should have ended"), 0);
}

#[test]
fn a_device_that_isnt_there_is_refused_and_so_is_a_second_client() {
    let server = counting();
    let mut stream = connected(&server);
    let mut hello = vec![0x01, 0x11, 0x80, 0x03, 0, 0, 0, 0];
    let mut name = [0u8; 32];
    name[..3].copy_from_slice(b"9-9");
    hello.extend_from_slice(&name);
    stream.write_all(&hello).unwrap();
    assert_eq!(number(&took(&mut stream, 8)[4..]), 1);

    let _first = imported(&server);
    assert!(server.seen().attached);
    let mut second = connected(&server);
    name[..3].copy_from_slice(b"1-1");
    hello.truncate(8);
    hello.extend_from_slice(&name);
    second.write_all(&hello).unwrap();
    assert_eq!(number(&took(&mut second, 8)[4..]), 1);
}

#[test]
fn it_describes_itself_and_refuses_what_it_doesnt_know() {
    let server = counting();
    let mut stream = imported(&server);
    let (status, device) = asked(&mut stream, 1, [0x80, 6, 0, 1, 0, 0, 18, 0]);
    assert_eq!((status, device.len(), device[1]), (0, 18, 1));
    let (status, whole) = asked(&mut stream, 2, [0x80, 6, 0, 2, 0, 0, 0xFF, 0]);
    assert_eq!((status, whole.len()), (0, usize::from(u16::from_le_bytes([whole[2], whole[3]]))));
    let (status, name) = asked(&mut stream, 3, [0x80, 6, 4, 3, 9, 4, 0xFF, 0]);
    let units: Vec<u16> = name[2..].chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
    assert_eq!((status, String::from_utf16(&units).unwrap()), (0, "Mic out".to_string()));
    let (status, nothing) = asked(&mut stream, 4, [0x80, 6, 0, 6, 0, 0, 10, 0]);
    assert_eq!((status, nothing.len()), (wire::REFUSED, 0));
    // Still talking afterwards.
    assert_eq!(asked(&mut stream, 5, [0x00, 9, 1, 0, 0, 0, 0, 0]).0, 0);
}

#[test]
fn sound_leaves_a_millisecond_a_packet_with_nothing_missing() {
    let server = counting();
    let mut stream = imported(&server);
    asked(&mut stream, 1, [0x00, 9, 1, 0, 0, 0, 0, 0]);
    asked(&mut stream, 2, [0x01, 11, 1, 0, 1, 0, 0, 0]);
    assert!(server.seen().streaming);
    // The way a sound driver asks: a few requests ahead, a new one for each answered.
    let began = Instant::now();
    for seq in 10..13 {
        stream.write_all(&submit(seq, true, 1, 1920, 10, [0; 8])).unwrap();
    }
    let mut all = Vec::new();
    for round in 0..10u32 {
        let (seq, heard, slots) = sound(&mut stream);
        assert_eq!(seq, 10 + round);
        assert_eq!(slots.len(), 10);
        for (place, slot) in slots.iter().enumerate() {
            assert_eq!(*slot, Slot { offset: place as u32 * 192, length: 192, actual: 192, status: 0 });
        }
        all.extend(heard);
        stream.write_all(&submit(13 + round, true, 1, 1920, 10, [0; 8])).unwrap();
    }
    let took = began.elapsed();
    // A hundred milliseconds of sound in a hundred milliseconds (with room for a busy machine).
    assert!(took >= Duration::from_millis(99) && took < Duration::from_millis(160), "100 ms of sound took {took:?}");
    assert_eq!(all.len(), 100 * PACKET_FRAMES * 2);
    for (place, frame) in all.chunks(2).enumerate() {
        assert_eq!(frame, [place as i16, place as i16], "frame {place}");
    }
    let seen = server.seen();
    assert_eq!((seen.packets_at_a_time, seen.starts), (10, 1));
    assert!((2..=3).contains(&seen.waiting_most), "requests wait a few ahead: {}", seen.waiting_most);
}

#[test]
fn a_forgotten_request_gets_no_sound() {
    let server = counting();
    let mut stream = imported(&server);
    stream.write_all(&submit(20, true, 1, 9600, 50, [0; 8])).unwrap();
    stream.write_all(&submit(21, true, 1, 9600, 50, [0; 8])).unwrap();
    // "Forget request 21."
    let mut unlink = Vec::new();
    for value in [2u32, 22, 0x0001_0002, 0, 0, 21] {
        unlink.extend_from_slice(&value.to_be_bytes());
    }
    unlink.extend_from_slice(&[0u8; 24]);
    stream.write_all(&unlink).unwrap();
    let answer = took(&mut stream, 48);
    assert_eq!((number(&answer[0..]), number(&answer[4..]), number(&answer[20..]) as i32), (4, 22, wire::UNLINKED));
    let (seq, heard, _) = sound(&mut stream);
    assert_eq!((seq, heard.len()), (20, 50 * PACKET_FRAMES * 2));
    // Forgetting one that was already answered says so.
    unlink[4..8].copy_from_slice(&23u32.to_be_bytes());
    unlink[20..24].copy_from_slice(&20u32.to_be_bytes());
    stream.write_all(&unlink).unwrap();
    let answer = took(&mut stream, 48);
    assert_eq!((number(&answer[4..]), number(&answer[20..])), (23, 0));
    // And nothing more comes: request 21 is gone.
    stream.set_read_timeout(Some(Duration::from_millis(150))).unwrap();
    assert!(stream.read(&mut [0u8; 1]).is_err());
}

#[test]
fn stopping_the_server_unplugs_the_device() {
    let server = counting();
    let mut stream = imported(&server);
    stream.write_all(&submit(30, true, 1, 192_000, 1000, [0; 8])).unwrap();
    std::thread::sleep(Duration::from_millis(30));
    drop(server);
    // The connection closes: a read ends with nothing.
    assert_eq!(stream.read(&mut [0u8; 1]).ok(), Some(0));
}

/// Everything a speaker has been handed, with the moment it came.
type Got = Arc<std::sync::Mutex<Vec<(Instant, Vec<i16>)>>>;

fn listening() -> (Server, Got) {
    let got = Arc::new(std::sync::Mutex::new(Vec::new()));
    let theirs = got.clone();
    let server = Server::start_playing("Game", 0, Box::new(move |sound: &[i16]| theirs.lock().unwrap().push((Instant::now(), sound.to_vec())))).expect("a server");
    (server, got)
}

/// A request bringing `packets` milliseconds of sound that counts upwards from `from`.
fn bringing(seq: u32, packets: u32, from: i16) -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [1, seq, 0x0001_0002, 0, 1, 0, packets * 192, 0, packets, 1] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
    bytes.extend_from_slice(&[0u8; 8]);
    for frame in 0..packets as i16 * 48 {
        let value = (from + frame).to_le_bytes();
        bytes.extend_from_slice(&[value[0], value[1], value[0], value[1]]);
    }
    for packet in 0..packets {
        for value in [packet * 192, 192, 0, 0] {
            bytes.extend_from_slice(&value.to_be_bytes());
        }
    }
    bytes
}

#[test]
fn a_speaker_passes_sound_on_at_once_and_keeps_the_pace() {
    let (server, got) = listening();
    let mut stream = imported(&server);
    let (_, whole) = asked(&mut stream, 1, [0x80, 6, 0, 2, 0, 0, 0xFF, 0]);
    assert!(whole.windows(4).any(|part| part == [9, 5, 0x01, 0x09]), "an endpoint that takes sound from the PC");
    asked(&mut stream, 2, [0x00, 9, 1, 0, 0, 0, 0, 0]);
    asked(&mut stream, 3, [0x01, 11, 1, 0, 1, 0, 0, 0]);
    let began = Instant::now();
    for round in 0..3u32 {
        stream.write_all(&bringing(10 + round, 10, round as i16 * 480)).unwrap();
    }
    for round in 0..5u32 {
        let head = took(&mut stream, 48);
        // Answered in order, all 1920 bytes taken, with the ten packets' outcomes and no sound coming back.
        assert_eq!((number(&head[0..]), number(&head[4..]), number(&head[20..]), number(&head[24..]), number(&head[32..])), (3, 10 + round, 0, 1920, 10));
        for place in 0..10u32 {
            let slot = took(&mut stream, 16);
            assert_eq!((number(&slot[0..]), number(&slot[8..]), number(&slot[12..])), (place * 192, 192, 0));
        }
        stream.write_all(&bringing(13 + round, 10, (3 + round) as i16 * 480)).unwrap();
    }
    let took = began.elapsed();
    assert!(took >= Duration::from_millis(49) && took < Duration::from_millis(110), "50 ms of sound was answered in {took:?}");
    std::thread::sleep(Duration::from_millis(20));
    let got = got.lock().unwrap();
    // The first three stretches were passed on as they came, long before their turn.
    assert!(got[2].0.duration_since(began) < Duration::from_millis(9), "sound waited for its turn before being passed on");
    let all: Vec<i16> = got.iter().flat_map(|(_, sound)| sound.iter().copied()).collect();
    assert_eq!(all.len(), 8 * 480 * 2);
    for (place, frame) in all.chunks(2).enumerate() {
        assert_eq!(frame, [place as i16, place as i16], "frame {place}");
    }
}

#[test]
fn each_device_refuses_sound_going_the_wrong_way() {
    let (server, got) = listening();
    let mut stream = imported(&server);
    // A speaker asked for sound.
    stream.write_all(&submit(40, true, 1, 1920, 10, [0; 8])).unwrap();
    let head = took(&mut stream, 48);
    assert_eq!((number(&head[4..]), number(&head[20..]) as i32), (40, wire::REFUSED));
    assert!(got.lock().unwrap().is_empty());
    // A microphone brought sound.
    let mic = counting();
    let mut stream = imported(&mic);
    stream.write_all(&bringing(41, 10, 0)).unwrap();
    let head = took(&mut stream, 48);
    assert_eq!((number(&head[4..]), number(&head[20..]) as i32), (41, wire::REFUSED));
}

#[test]
fn several_devices_live_side_by_side_and_come_and_go() {
    let server = Server::listen(0).expect("a server");
    let heard: Vec<Got> = (0..2).map(|_| Got::default()).collect();
    let mic = server.add_microphone("Mic out", "M1", Box::new(|sound: &mut [i16]| sound.fill(7)));
    let places: Vec<String> = ["Game", "Music"]
        .iter()
        .zip(&heard)
        .map(|(name, got)| {
            let theirs = got.clone();
            server.add_speaker(name, &format!("S-{name}"), Box::new(move |sound: &[i16]| theirs.lock().unwrap().push((Instant::now(), sound.to_vec()))))
        })
        .collect();
    assert_eq!((mic.as_str(), places[0].as_str(), places[1].as_str()), ("1-1", "1-2", "1-3"));

    // All three are on the list.
    let mut stream = connected(&server);
    stream.write_all(&[0x01, 0x11, 0x80, 0x05, 0, 0, 0, 0]).unwrap();
    assert_eq!(number(&took(&mut stream, 12)[8..]), 3);
    for place in ["1-1", "1-2", "1-3"] {
        let device = took(&mut stream, 312 + 8);
        assert_eq!(&device[256..259], place.as_bytes());
    }

    // Each has a client at the same time, and each one's sound stays its own.
    let mut at_mic = imported_at(&server, "1-1");
    let mut at_game = imported_at(&server, "1-2");
    let mut at_music = imported_at(&server, "1-3");
    let (_, serial) = asked(&mut at_music, 1, [0x80, 6, 3, 3, 9, 4, 0xFF, 0]);
    assert_eq!(String::from_utf16(&serial[2..].chunks(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect::<Vec<_>>()).unwrap(), "S-Music");
    at_mic.write_all(&submit(1, true, 1, 1920, 10, [0; 8])).unwrap();
    at_game.write_all(&bringing(1, 10, 100)).unwrap();
    at_music.write_all(&bringing(1, 10, 5000)).unwrap();
    let (_, from_mic, _) = sound(&mut at_mic);
    assert!(from_mic.iter().all(|value| *value == 7));
    took(&mut at_game, 48 + 160);
    took(&mut at_music, 48 + 160);
    assert_eq!((heard[0].lock().unwrap()[0].1[0], heard[1].lock().unwrap()[0].1[0]), (100, 5000));
    assert_eq!((heard[0].lock().unwrap().len(), heard[1].lock().unwrap().len()), (1, 1));

    // Taking Game away unplugs it alone; its place is free for the next device.
    server.remove("1-2");
    assert_eq!(at_game.read(&mut [0u8; 1]).ok(), Some(0));
    assert!(server.seen_of("1-2").is_none() && server.seen_of("1-3").is_some_and(|seen| seen.attached));
    at_music.write_all(&bringing(2, 10, 6000)).unwrap();
    took(&mut at_music, 48 + 160);
    assert_eq!(server.add_speaker("Discord", "S-Discord", Box::new(|_: &[i16]| {})), "1-2");
}
