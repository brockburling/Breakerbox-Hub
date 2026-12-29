//! A phone as a camera. Phone camera apps (DroidCam, IP Webcam and
//! others) hand their picture to anyone on the same network who asks: a
//! row of JPEG pictures over HTTP. The user adds a phone by the address
//! its app shows, or has it looked for on USB: an iPhone through Apple's
//! own USB service, an Android phone through Android's (adb), both of
//! which answer on this PC alone.
//!
//! Nothing is looked for or connected to unless the user asks, and only
//! ever addresses inside the user's own network. Built from the apps'
//! and services' public descriptions.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// DroidCam's port, on both kinds of phone.
const DROIDCAM: u16 = 4747;
/// IP Webcam's, and many others'.
const COMMON: u16 = 8080;
/// Where Apple's and Android's USB services answer on this PC.
const APPLE: u16 = 27015;
const ANDROID: u16 = 5037;
const NOT_OWN: &str = "That address isn't on your own network. The phone has to be on the same Wi-Fi or network as this PC.";
/// No picture is bigger than this.
const MOST: usize = 12 << 20;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Network(Ipv4Addr, u16),
    Android(String, u16),
    IPhone(String, u16),
}

/// A phone the user added.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Phone {
    pub name: String,
    pub place: Place,
    /// What it is asked for; `{size}` stands for the picture's size.
    pub ask: String,
}

impl Phone {
    /// What it is told apart by, in the place of a camera's path.
    pub fn key(&self) -> String {
        match &self.place {
            Place::Network(address, port) => format!("phone:{address}:{port}"),
            Place::Android(serial, port) => format!("phone:android:{serial}:{port}"),
            Place::IPhone(serial, port) => format!("phone:iphone:{serial}:{port}"),
        }
    }
}

pub fn is_phone(path: &str) -> bool {
    path.starts_with("phone:")
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The phones added, and where they are kept (`phones.json`).
static PHONES: Mutex<(Option<PathBuf>, Vec<Phone>)> = Mutex::new((None, Vec::new()));

pub fn load(dir: &Path) {
    let file = dir.join("phones.json");
    let kept = std::fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    *held(&PHONES) = (Some(file), kept);
}

pub fn all() -> Vec<Phone> {
    held(&PHONES).1.clone()
}

fn keep(kept: &(Option<PathBuf>, Vec<Phone>)) {
    let (Some(file), Ok(text)) = (&kept.0, serde_json::to_string_pretty(&kept.1)) else { return };
    let part = file.with_extension("json.part");
    if std::fs::write(&part, text).is_ok() {
        let _ = std::fs::rename(&part, file);
    }
    crate::changes::ring();
}

pub fn add(phone: Phone) {
    let mut kept = held(&PHONES);
    kept.1.retain(|has| has.key() != phone.key());
    kept.1.push(phone);
    keep(&kept);
}

/// A made-up one, for pictures.
pub fn pretend() {
    add(Phone { name: "Pixel 9".into(), place: Place::Network(Ipv4Addr::new(192, 168, 1, 20), DROIDCAM), ask: "/video".into() });
}

pub fn remove(key: &str) {
    let mut kept = held(&PHONES);
    kept.1.retain(|has| has.key() != key);
    keep(&kept);
}

/// The address as typed: numbers, with or without a port, "http://" or a
/// page after it. Only addresses inside one's own network are taken.
fn typed(text: &str) -> Result<(Ipv4Addr, Option<u16>, Option<String>), String> {
    let help = || "Type the numbers the app on the phone shows, like 192.168.1.20:4747.".to_string();
    let text = text.trim();
    let text = text.strip_prefix("http://").unwrap_or(text);
    let (place, page) = text.split_once('/').map_or((text, ""), |(place, page)| (place, page));
    let (address, port) = place.split_once(':').map_or((place, None), |(address, port)| (address, Some(port)));
    let address: Ipv4Addr = address.parse().map_err(|_| help())?;
    let port = port.map(|port| port.parse::<u16>().ok().filter(|port| *port != 0).ok_or_else(help)).transpose()?;
    if !is_own(address) {
        return Err(NOT_OWN.into());
    }
    if page.chars().any(|letter| letter.is_whitespace() || letter.is_control()) {
        return Err(help());
    }
    Ok((address, port, (!page.is_empty()).then(|| format!("/{page}"))))
}

/// What to ask for, most wanted first.
fn asks(port: u16) -> &'static [&'static str] {
    if port == DROIDCAM { &["/video/force/{size}", "/video?{size}", "/video"] } else { &["/video", "/videofeed", "/"] }
}

/// The ports of the USB services (others in a test).
#[derive(Clone, Copy)]
struct Services {
    apple: u16,
    android: u16,
}

const SERVICES: Services = Services { apple: APPLE, android: ANDROID };

/// Whether an address is on this PC or inside the user's own network.
fn is_own(address: Ipv4Addr) -> bool {
    address.is_private() || address.is_link_local() || address.is_loopback()
}

fn connect(address: Ipv4Addr, port: u16) -> Result<TcpStream, String> {
    // Asked when it was typed, too; a settings file may say anything.
    if !is_own(address) {
        return Err(NOT_OWN.into());
    }
    let stream = TcpStream::connect_timeout(&SocketAddr::from((address, port)), Duration::from_millis(2500)).map_err(|_| "The phone doesn't answer. Check that its camera app is open, and that it is on the same network.".to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// A connection to the app on the phone, whichever way it is reached.
fn reach(place: &Place, services: Services) -> Result<TcpStream, String> {
    match place {
        Place::Network(address, port) => connect(*address, *port),
        Place::Android(serial, port) => {
            let mut stream = connect(Ipv4Addr::LOCALHOST, services.android).map_err(|_| "Android's USB service isn't running.".to_string())?;
            android_ask(&mut stream, &format!("host:transport:{serial}"))?;
            android_ask(&mut stream, &format!("tcp:{port}"))?;
            Ok(stream)
        }
        Place::IPhone(serial, port) => {
            let gone = || "The iPhone isn't connected by cable.".to_string();
            let (number, _) = iphones(services.apple)?.into_iter().find(|(_, has)| has == serial).ok_or_else(gone)?;
            let mut stream = connect(Ipv4Addr::LOCALHOST, services.apple).map_err(|_| gone())?;
            // The port goes the way it is written on the network: high byte first.
            let says = apple_ask(&mut stream, &format!("<key>MessageType</key><string>Connect</string><key>DeviceID</key><integer>{number}</integer><key>PortNumber</key><integer>{}</integer>", port.swap_bytes()))?;
            if after(&says, "<key>Number</key>").and_then(|rest| between(rest, "<integer>", "</integer>")) != Some("0") {
                return Err("The iPhone doesn't answer. Check that its camera app is open.".into());
            }
            Ok(stream)
        }
    }
}

/// One question to Android's USB service: its length in four letters,
/// then the words. It says OKAY, or FAIL and why.
fn android_ask(stream: &mut TcpStream, words: &str) -> Result<(), String> {
    let failed = |_| "Android's USB service stopped answering.".to_string();
    stream.write_all(format!("{:04x}{words}", words.len()).as_bytes()).map_err(failed)?;
    let mut says = [0u8; 4];
    stream.read_exact(&mut says).map_err(failed)?;
    if &says == b"OKAY" { Ok(()) } else { Err("The phone doesn't answer over USB. Check that its camera app is open and USB debugging is allowed.".into()) }
}

/// The Android phones on USB that allow it: serial and model.
fn androids(port: u16) -> Result<Vec<(String, String)>, String> {
    let mut stream = connect(Ipv4Addr::LOCALHOST, port)?;
    android_ask(&mut stream, "host:devices-l")?;
    let mut long = [0u8; 4];
    stream.read_exact(&mut long).map_err(|err| err.to_string())?;
    let long = std::str::from_utf8(&long).ok().and_then(|long| usize::from_str_radix(long, 16).ok()).unwrap_or(0);
    let mut list = vec![0u8; long];
    stream.read_exact(&mut list).map_err(|err| err.to_string())?;
    Ok(String::from_utf8_lossy(&list)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let serial = words.next()?;
            // Ones that wait for a yes on the phone say "unauthorized". Ones by Wi-Fi have an address for a serial.
            (words.next()? == "device" && !serial.contains(':')).then_some(())?;
            let model = words.find_map(|word| word.strip_prefix("model:")).map_or("Android phone".to_string(), |model| model.replace('_', " "));
            Some((serial.to_string(), model))
        })
        .collect())
}

/// One question to Apple's USB service: sixteen bytes about it, then a
/// property list.
fn apple_ask(stream: &mut TcpStream, inside: &str) -> Result<String, String> {
    let failed = |_| "Apple's USB service stopped answering.".to_string();
    let list = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>ClientVersionString</key><string>Breakerbox</string><key>ProgName</key><string>Breakerbox</string><key>kLibUSBMuxVersion</key><integer>3</integer>{inside}</dict></plist>");
    let mut message = Vec::new();
    for number in [16 + list.len() as u32, 1, 8, 1] {
        message.extend(number.to_le_bytes());
    }
    message.extend(list.as_bytes());
    stream.write_all(&message).map_err(failed)?;
    let mut head = [0u8; 16];
    stream.read_exact(&mut head).map_err(failed)?;
    let long = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if !(16..1 << 20).contains(&long) {
        return Err("Apple's USB service said something that makes no sense.".into());
    }
    let mut says = vec![0u8; long - 16];
    stream.read_exact(&mut says).map_err(failed)?;
    Ok(String::from_utf8_lossy(&says).into_owned())
}

fn after<'a>(text: &'a str, mark: &str) -> Option<&'a str> {
    text.split_once(mark).map(|(_, rest)| rest)
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    Some(after(text, start)?.split_once(end)?.0)
}

/// The iPhones and iPads on a cable: the service's number and serial.
fn iphones(port: u16) -> Result<Vec<(u32, String)>, String> {
    let mut stream = connect(Ipv4Addr::LOCALHOST, port).map_err(|_| "Apple's USB service isn't running.".to_string())?;
    let says = apple_ask(&mut stream, "<key>MessageType</key><string>ListDevices</string>")?;
    // One "Properties" for each device, its number among them.
    Ok(says
        .split("<key>Properties</key>")
        .skip(1)
        .filter(|part| after(part, "<key>ConnectionType</key>").and_then(|rest| between(rest, "<string>", "</string>")) == Some("USB"))
        .filter_map(|part| {
            let number = between(after(part, "<key>DeviceID</key>")?, "<integer>", "</integer>")?.parse().ok()?;
            Some((number, between(after(part, "<key>SerialNumber</key>")?, "<string>", "</string>")?.to_string()))
        })
        .collect())
}

/// The pictures of one connection, one after another.
struct Pictures {
    stream: TcpStream,
    have: Vec<u8>,
}

impl Pictures {
    /// Asks the app for its picture.
    fn ask(mut stream: TcpStream, host: &str, page: &str) -> Result<Pictures, String> {
        let gone = "The phone stopped answering.";
        // The old way of asking: the answer then comes as it is, not in pieces.
        stream.write_all(format!("GET {page} HTTP/1.0\r\nHost: {host}\r\nUser-Agent: Breakerbox\r\nAccept: */*\r\n\r\n").as_bytes()).map_err(|_| gone.to_string())?;
        let mut pictures = Pictures { stream, have: Vec::new() };
        let head = loop {
            if let Some(end) = find(&pictures.have, b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&pictures.have[..end]).to_lowercase();
                pictures.have.drain(..end + 4);
                break head;
            }
            if pictures.have.len() > 16 << 10 || !pictures.more()? {
                return Err("What answers there isn't a phone's camera app.".into());
            }
        };
        let status = head.split_whitespace().nth(1).unwrap_or_default();
        if status == "401" {
            return Err("The app asks for a name and a password. Turn that off in the app's settings.".into());
        }
        if status != "200" || !head.contains("multipart/") {
            return Err("The app answers but gives no picture. Another program may be using the phone's camera already.".into());
        }
        if head.contains("transfer-encoding: chunked") {
            return Err("The app sends its picture in a way Breakerbox doesn't know.".into());
        }
        Ok(pictures)
    }

    fn more(&mut self) -> Result<bool, String> {
        let mut piece = [0u8; 64 << 10];
        let count = self.stream.read(&mut piece).map_err(|_| "The phone stopped sending its picture.".to_string())?;
        self.have.extend_from_slice(&piece[..count]);
        Ok(count > 0)
    }

    /// The next whole JPEG.
    fn next(&mut self) -> Result<Vec<u8>, String> {
        let ended = || "The phone ended the picture.".to_string();
        // Up to the picture's start, with what is said about it before.
        let start = loop {
            if let Some(start) = find(&self.have, &[0xFF, 0xD8, 0xFF]) {
                break start;
            }
            if self.have.len() > 64 << 10 {
                return Err("What the phone sends isn't a picture Breakerbox can read.".into());
            }
            if !self.more()? {
                return Err(ended());
            }
        };
        let head = String::from_utf8_lossy(&self.have[..start]).to_lowercase();
        let said: Option<usize> = after(&head, "content-length:").and_then(|rest| rest.split_whitespace().next()?.parse().ok()).filter(|long| (4..=MOST).contains(long));
        self.have.drain(..start);
        let mut looked = 0;
        let long = loop {
            match said {
                Some(long) if self.have.len() >= long => break long,
                Some(_) => {}
                // Not said: up to its end mark with the next part's line behind it.
                None => {
                    if let Some(at) = find_end(&self.have[looked..]) {
                        break looked + at;
                    }
                    looked = self.have.len().saturating_sub(8);
                }
            }
            if self.have.len() > MOST {
                return Err("What the phone sends isn't a picture Breakerbox can read.".into());
            }
            if !self.more()? {
                return Err(ended());
            }
        };
        Ok(self.have.drain(..long).collect())
    }
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).position(|part| part == what)
}

/// Where a JPEG ends: a small picture inside it has an end mark too, but
/// no line of dashes after it.
fn find_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(6).position(|part| part[..2] == [0xFF, 0xD9] && (&part[2..4] == b"--" || &part[2..] == b"\r\n--")).map(|at| at + 2)
}

/// A whole picture as red, green, blue and a spare byte.
fn read(jpeg: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA).set_max_width(4096).set_max_height(4096);
    let mut decoder = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(jpeg), options);
    let rgba = decoder.decode().ok()?;
    let (wide, high) = decoder.dimensions()?;
    (rgba.len() == wide * high * 4).then_some((wide as u32, high as u32, rgba))
}

/// A picture as wide as 16 is to 9, no bigger than `most`: the kind other
/// programs expect of a camera. One of another shape (an upright phone's)
/// gets black at its sides, or above and below.
fn fitted(wide: u32, high: u32, rgba: Vec<u8>, most: (u32, u32)) -> (u32, u32, Vec<u8>) {
    if wide <= most.0 && high <= most.1 && wide * 9 == high * 16 && wide.is_multiple_of(2) && high.is_multiple_of(2) {
        return (wide, high, rgba);
    }
    let full_high = high.max(wide * 9 / 16).clamp(2, most.1) & !1;
    let full_wide = (full_high * 16 / 9).clamp(2, most.0) & !1;
    let scale = (f64::from(full_wide) / f64::from(wide)).min(f64::from(full_high) / f64::from(high)).min(1.0);
    let part_wide = ((f64::from(wide) * scale) as u32).clamp(1, full_wide) as usize;
    let part_high = ((f64::from(high) * scale) as u32).clamp(1, full_high) as usize;
    let (left, top) = ((full_wide as usize - part_wide) / 2, (full_high as usize - part_high) / 2);
    let mut out = [0u8, 0, 0, 255].repeat((full_wide * full_high) as usize);
    let row_bytes = wide as usize * 4;
    // Where each column comes from: the two dots beside it and how much of the second, in 256ths.
    let from = |at: usize, part: usize, full: u32| {
        let place = ((at as f64 + 0.5) * f64::from(full) / part as f64 - 0.5).max(0.0);
        let first = (place as usize).min(full as usize - 1);
        (first, (first + 1).min(full as usize - 1), ((place - first as f64) * 256.0) as u32)
    };
    let columns: Vec<(usize, usize, u32)> = (0..part_wide).map(|column| from(column, part_wide, wide)).collect();
    for row in 0..part_high {
        let to = &mut out[((top + row) * full_wide as usize + left) * 4..][..part_wide * 4];
        let (upper, lower, down) = from(row, part_high, high);
        let (upper, lower) = (&rgba[upper * row_bytes..][..row_bytes], &rgba[lower * row_bytes..][..row_bytes]);
        for (dot, (first, second, across)) in to.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            for (color, out) in dot.iter_mut().take(3).enumerate() {
                let mix = |row: &[u8]| u32::from(row[first * 4 + color]) * (256 - across) + u32::from(row[second * 4 + color]) * across;
                *out = ((mix(upper) * (256 - down) + mix(lower) * down) >> 16) as u8;
            }
        }
    }
    (full_wide, full_high, out)
}

fn start(phone: &Phone, wide: u32, services: Services) -> Result<Pictures, String> {
    let host = match &phone.place {
        Place::Network(address, port) => format!("{address}:{port}"),
        Place::Android(_, port) | Place::IPhone(_, port) => format!("127.0.0.1:{port}"),
    };
    Pictures::ask(reach(&phone.place, services)?, &host, &phone.ask.replace("{size}", &format!("{wide}x{}", wide * 9 / 16)))
}

/// Tries the ways an app at this place may be asked, and keeps the first
/// one a picture comes from.
fn first_picture(name: &str, place: &Place, asks: &[&str], services: Services) -> Result<Phone, String> {
    let mut why = String::new();
    for (number, ask) in asks.iter().enumerate() {
        if number > 0 {
            // The app needs a moment to see that the last one has gone.
            std::thread::sleep(Duration::from_millis(300));
        }
        let phone = Phone { name: name.to_string(), place: place.clone(), ask: ask.to_string() };
        match start(&phone, 1280, services).and_then(|mut pictures| pictures.next()).and_then(|jpeg| read(&jpeg).ok_or_else(|| "What the phone sends isn't a picture Breakerbox can read.".to_string())) {
            Ok(_) => return Ok(phone),
            Err(says) => why = says,
        }
    }
    Err(why)
}

/// The phone at the address the user typed, once a picture came from it.
/// Takes some seconds: not for the window's own thread.
pub fn at_address(text: &str) -> Result<Phone, String> {
    let (address, port, page) = typed(text)?;
    let ports = port.map_or(vec![DROIDCAM, COMMON], |port| vec![port]);
    let mut why = String::new();
    for port in ports {
        let name = format!("Phone ({address})");
        let found = match &page {
            Some(page) => first_picture(&name, &Place::Network(address, port), &[page], SERVICES),
            None => first_picture(&name, &Place::Network(address, port), asks(port), SERVICES),
        };
        match found {
            Ok(phone) => return Ok(phone),
            Err(says) => why = says,
        }
    }
    Err(why)
}

/// The phone on a cable whose camera app answers. Takes some seconds.
pub fn on_usb() -> Result<Phone, String> {
    if androids(ANDROID).is_err() {
        start_android_service();
    }
    find_on_usb(SERVICES)
}

fn find_on_usb(services: Services) -> Result<Phone, String> {
    let apple = iphones(services.apple);
    let android = androids(services.android);
    let mut places: Vec<(String, Place)> = Vec::new();
    for (_, serial) in apple.iter().flatten() {
        places.push(("iPhone".into(), Place::IPhone(serial.clone(), DROIDCAM)));
    }
    for (serial, model) in android.iter().flatten() {
        for port in [DROIDCAM, COMMON] {
            places.push((model.clone(), Place::Android(serial.clone(), port)));
        }
    }
    let seen = !places.is_empty();
    for (name, place) in places {
        let (Place::Android(_, port) | Place::IPhone(_, port) | Place::Network(_, port)) = place;
        if let Ok(phone) = first_picture(&name, &place, asks(port), services) {
            return Ok(phone);
        }
    }
    Err(if seen { "The phone is there, but its camera app doesn't answer. Open DroidCam on it and try again.".into() } else { "No phone found on USB.".into() })
}

/// Starts Android's USB service where DroidCam's Windows program brought
/// it. Only from Program Files: a program anyone could have swapped isn't
/// started with Breakerbox's rights.
fn start_android_service() {
    #[cfg(windows)]
    for folder in ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os) {
        let program = PathBuf::from(folder).join(r"DroidCam\adb\adb.exe");
        if program.is_file() {
            use std::os::windows::process::CommandExt;
            /// CREATE_NO_WINDOW
            const QUIET: u32 = 0x0800_0000;
            let _ = std::process::Command::new(program).arg("start-server").creation_flags(QUIET).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
            return;
        }
    }
}

/// The newest picture that hasn't been worked on, and whether more will come.
#[derive(Default)]
struct Newest {
    picture: Mutex<(Option<Vec<u8>>, bool)>,
    came: Condvar,
}

/// A phone being read, on threads of its own until this is dropped.
pub struct Watch {
    stop: Arc<AtomicBool>,
    stream: Arc<Mutex<Option<TcpStream>>>,
    trouble: Arc<Mutex<Option<String>>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl Watch {
    /// `sink` gets each picture with its size, on one thread, on which it
    /// is let go of too. Pictures that come while it works are passed
    /// over but for the newest, so the picture never falls behind.
    pub fn start(phone: Phone, most: (u32, u32), sink: impl FnMut(u32, u32, &[u8]) + Send + 'static) -> Watch {
        Watch::start_by(phone, most, SERVICES, sink)
    }

    fn start_by(phone: Phone, most: (u32, u32), services: Services, mut sink: impl FnMut(u32, u32, &[u8]) + Send + 'static) -> Watch {
        let (stop, stream, trouble, newest) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)), Arc::new(Mutex::new(None)), Arc::new(Newest::default()));
        let mut threads = Vec::new();
        let (stopped, open, says, slot) = (stop.clone(), stream.clone(), trouble.clone(), newest.clone());
        threads.extend(std::thread::Builder::new().name("phone".into()).spawn(move || {
            let mut last: Option<Instant> = None;
            let why = loop {
                let result = start(&phone, most.0, services).and_then(|mut pictures| {
                    *held(&open) = pictures.stream.try_clone().ok();
                    while !stopped.load(SeqCst) {
                        let picture = pictures.next()?;
                        last = Some(Instant::now());
                        held(&slot.picture).0 = Some(picture);
                        slot.came.notify_one();
                    }
                    Ok(())
                });
                let why = result.err().unwrap_or_default();
                // One that worked a moment ago gets some seconds to come back.
                if stopped.load(SeqCst) || last.is_none_or(|at| at.elapsed() > Duration::from_secs(12)) {
                    break why;
                }
                std::thread::sleep(Duration::from_millis(500));
            };
            *held(&says) = Some(why);
            held(&slot.picture).1 = true;
            slot.came.notify_one();
        }).ok());
        threads.extend(std::thread::Builder::new().name("phone's pictures".into()).spawn(move || {
            loop {
                let mut slot = held(&newest.picture);
                while slot.0.is_none() && !slot.1 {
                    slot = newest.came.wait(slot).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                let Some(jpeg) = slot.0.take() else { return };
                drop(slot);
                if let Some((wide, high, rgba)) = read(&jpeg) {
                    let (wide, high, rgba) = fitted(wide, high, rgba, most);
                    sink(wide, high, &rgba);
                }
            }
        }).ok());
        Watch { stop, stream, trouble, threads }
    }

    /// Why it has given up, once it has.
    pub fn over(&self) -> Option<String> {
        held(&self.trouble).clone()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(stream) = held(&self.stream).take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn picture(wide: usize, high: usize, color: [u8; 3]) -> Vec<u8> {
        breakerbox_gear::jpeg::encode(&vec![color; wide * high], wide, high)
    }

    /// Answers one request the way a phone's app does; false when the page isn't one it has.
    fn answer(stream: &mut TcpStream, page: &str, lengths: bool, count: usize) -> bool {
        let mut asked = Vec::new();
        let mut byte = [0u8; 1];
        while !asked.ends_with(b"\r\n\r\n") {
            if stream.read(&mut byte).unwrap_or(0) == 0 {
                return false;
            }
            asked.push(byte[0]);
        }
        if !String::from_utf8_lossy(&asked).starts_with(&format!("GET {page} ")) {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Type: text/html\r\n\r\nno");
            return false;
        }
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=--dcmjpeg\r\n\r\n");
        let jpeg = picture(64, 36, [200, 40, 40]);
        for _ in 0..count {
            let long = if lengths { format!("Content-Length: {}\r\n", jpeg.len()) } else { String::new() };
            let _ = stream.write_all(format!("--dcmjpeg\r\nContent-Type: image/jpeg\r\n{long}\r\n").as_bytes());
            let _ = stream.write_all(&jpeg);
            let _ = stream.write_all(b"\r\n");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = stream.write_all(b"--dcmjpeg--");
        true
    }

    fn phone_app(page: &'static str, lengths: bool) -> u16 {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in door.incoming() {
                answer(&mut stream.unwrap(), page, lengths, 6);
            }
        });
        port
    }

    #[test]
    fn an_address_is_taken_as_typed_and_only_from_ones_own_network() {
        let home = Ipv4Addr::new(192, 168, 1, 20);
        assert_eq!(typed(" http://192.168.1.20:4747/video "), Ok((home, Some(4747), Some("/video".into()))));
        assert_eq!(typed("192.168.1.20"), Ok((home, None, None)));
        assert_eq!(typed("192.168.1.20:8080/"), Ok((home, Some(8080), None)));
        for wrong in ["", "phone", "192.168.1", "192.168.1.20:0", "192.168.1.20:99999", "192.168.1.20/a b"] {
            assert!(typed(wrong).unwrap_err().starts_with("Type the numbers"), "{wrong}");
        }
        assert!(typed("8.8.8.8:80").unwrap_err().contains("own network"));
    }

    #[test]
    fn a_phone_is_found_at_its_address_and_its_pictures_come_with_or_without_their_length() {
        for lengths in [true, false] {
            let port = phone_app("/videofeed", lengths);
            let phone = at_address(&format!("127.0.0.1:{port}")).unwrap();
            assert_eq!((phone.ask.as_str(), phone.key()), ("/videofeed", format!("phone:127.0.0.1:{port}")));
            let (tell, seen) = std::sync::mpsc::channel();
            let watch = Watch::start(phone, (1920, 1080), move |wide, high, rgba| {
                let _ = tell.send((wide, high, [rgba[0], rgba[1], rgba[2]]));
            });
            let (wide, high, [red, green, blue]) = seen.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!((wide, high), (64, 36));
            assert!(red.abs_diff(200) < 8 && green.abs_diff(40) < 8 && blue.abs_diff(40) < 8, "{red} {green} {blue}");
            // It ends its picture after six, and is asked again by itself.
            assert!((0..8).all(|_| seen.recv_timeout(Duration::from_secs(5)).is_ok()));
            assert_eq!(watch.over(), None);
        }
    }

    #[test]
    fn a_phone_that_isnt_there_is_given_up_with_a_reason() {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let phone = Phone { name: "Phone".into(), place: Place::Network(Ipv4Addr::LOCALHOST, port), ask: "/video".into() };
        let watch = Watch::start(phone, (1280, 720), |_, _, _| {});
        let since = Instant::now();
        while watch.over().is_none() && since.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(watch.over().unwrap().contains("doesn't answer"));
    }

    #[test]
    fn an_android_phone_is_found_through_its_usb_service() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let android = door.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in door.incoming() {
                let mut stream = stream.unwrap();
                let mut words = || {
                    let mut long = [0u8; 4];
                    stream.read_exact(&mut long).ok()?;
                    let mut words = vec![0u8; usize::from_str_radix(std::str::from_utf8(&long).unwrap(), 16).unwrap()];
                    stream.read_exact(&mut words).ok()?;
                    let words = String::from_utf8(words).unwrap();
                    stream.write_all(if words == "tcp:8080" { b"FAIL" } else { b"OKAY" }).unwrap();
                    Some(words)
                };
                match words().as_deref() {
                    Some("host:devices-l") => {
                        let list = "ABC123 device product:x model:Pixel_9 transport_id:1\nZZZ unauthorized\n192.168.1.9:5555 device model:TV\n";
                        stream.write_all(format!("{:04x}{list}", list.len()).as_bytes()).unwrap();
                    }
                    Some("host:transport:ABC123") if words().as_deref() == Some("tcp:4747") => {
                        answer(&mut stream, "/video/force/1280x720", true, 3);
                    }
                    _ => {}
                }
            }
        });
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let phone = find_on_usb(Services { apple: nobody, android }).unwrap();
        assert_eq!((phone.name.as_str(), phone.place), ("Pixel 9", Place::Android("ABC123".into(), 4747)));
        assert_eq!(find_on_usb(Services { apple: nobody, android: nobody }).unwrap_err(), "No phone found on USB.");
    }

    #[test]
    fn an_iphone_is_found_through_apples_usb_service() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let apple = door.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in door.incoming() {
                let mut stream = stream.unwrap();
                let mut head = [0u8; 16];
                stream.read_exact(&mut head).unwrap();
                let mut asked = vec![0u8; u32::from_le_bytes(head[..4].try_into().unwrap()) as usize - 16];
                stream.read_exact(&mut asked).unwrap();
                let asked = String::from_utf8(asked).unwrap();
                let connects = asked.contains("<string>Connect</string>");
                let says = if connects {
                    // 4747 with its two bytes the other way round.
                    assert!(asked.contains("<integer>7</integer>") && asked.contains("<key>PortNumber</key><integer>35602</integer>"), "{asked}");
                    "<plist><dict><key>MessageType</key><string>Result</string><key>Number</key><integer>0</integer></dict></plist>".to_string()
                } else {
                    let one = |number: u32, kind: &str| format!("<dict><key>DeviceID</key><integer>{number}</integer><key>Properties</key><dict><key>ConnectionType</key><string>{kind}</string><key>DeviceID</key><integer>{number}</integer><key>SerialNumber</key>\n<string>0000-{number}</string></dict></dict>");
                    format!("<plist><dict><key>DeviceList</key><array>{}{}</array></dict></plist>", one(3, "Network"), one(7, "USB"))
                };
                let mut message = Vec::new();
                for number in [16 + says.len() as u32, 1, 8, 1] {
                    message.extend(number.to_le_bytes());
                }
                message.extend(says.as_bytes());
                stream.write_all(&message).unwrap();
                if connects {
                    answer(&mut stream, "/video/force/1280x720", false, 3);
                }
            }
        });
        let nobody = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let phone = find_on_usb(Services { apple, android: nobody }).unwrap();
        assert_eq!((phone.name.as_str(), phone.place), ("iPhone", Place::IPhone("0000-7".into(), 4747)));
    }

    #[test]
    fn a_phone_somewhere_on_the_internet_is_never_reached() {
        // As a settings file changed by something else might have it.
        let away = Place::Network(Ipv4Addr::new(203, 0, 113, 9), 80);
        let began = Instant::now();
        assert_eq!(reach(&away, SERVICES).err().as_deref(), Some(NOT_OWN));
        assert!(began.elapsed() < Duration::from_millis(500), "it was tried");
    }

    #[test]
    fn a_picture_of_another_shape_is_fitted_with_black_beside_it() {
        let white = |wide: u32, high: u32| vec![255u8; (wide * high * 4) as usize];
        let dot = |(wide, _, rgba): &(u32, u32, Vec<u8>), x: u32, y: u32| rgba[((y * wide + x) * 4) as usize];
        let same = fitted(1280, 720, white(1280, 720), (1920, 1080));
        assert_eq!((same.0, same.1), (1280, 720));
        let upright = fitted(1080, 1920, white(1080, 1920), (1920, 1080));
        assert_eq!((upright.0, upright.1, dot(&upright, 10, 500), dot(&upright, 960, 500)), (1920, 1080, 0, 255));
        let square = fitted(640, 480, white(640, 480), (1920, 1080));
        assert_eq!((square.0, square.1, dot(&square, 5, 5), dot(&square, 400, 0)), (852, 480, 0, 255));
        let big = fitted(3840, 2160, white(3840, 2160), (1280, 720));
        assert_eq!((big.0, big.1, dot(&big, 0, 0), dot(&big, 1279, 719)), (1280, 720, 255, 255));
    }
}
