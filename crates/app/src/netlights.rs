//! Lights on the home network: WLED strips, Govee lights and Philips
//! Hue rooms, lit along with everything else. Off until the user
//! switches it on.
//!
//! Breakerbox speaks to these lights directly, by their addresses on
//! the home network, and to nothing else: every address is checked to be
//! a home network's before anything is sent to it (`breakerbox_gear::
//! net::at_home`), no name is ever looked up, and looking for lights
//! only asks the home network itself. Nothing goes to the internet.
//! Looking happens only when the user presses the button for it.

use breakerbox_gear::net;
use breakerbox_gear::{Kind, Lit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const FILE: &str = "network-lights.json";
/// How the key of every such light starts in the lighting.
pub const START: &str = "net:";
/// The most lights kept: the list is a few rows in a window.
pub const MOST: usize = 24;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Wled,
    Govee,
    /// A room of a Philips Hue bridge.
    Hue,
}

impl Sort {
    pub fn name(self) -> &'static str {
        match self {
            Sort::Wled => "WLED",
            Sort::Govee => "Govee",
            Sort::Hue => "Philips Hue",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Light {
    pub sort: Sort,
    /// Its address on the home network, in numbers. For a Hue room, its bridge's.
    pub address: String,
    pub name: String,
    /// How many lights a WLED strip has.
    #[serde(default)]
    pub count: usize,
    /// A Hue room's number on its bridge.
    #[serde(default)]
    pub room: Option<String>,
    /// Lit by Breakerbox.
    pub on: bool,
}

impl Light {
    /// What it goes by in the lighting.
    pub fn key(&self) -> String {
        match &self.room {
            Some(room) => format!("{START}hue:{}:{room}", self.address),
            None => format!("{START}{}:{}", if self.sort == Sort::Wled { "wled" } else { "govee" }, self.address),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct Set {
    pub on: bool,
    pub lights: Vec<Light>,
    /// The key each Hue bridge gave Breakerbox, by the bridge's address.
    /// It stays in this file on this PC: never shown, logged or copied anywhere.
    pub bridges: BTreeMap<String, String>,
}

/// What looking for lights, or asking one, has come to: for the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Looking, or asking, right now.
    pub busy: bool,
    /// Lights that answered and aren't in the list yet.
    pub lights: Vec<Light>,
    /// Hue bridges that answered: their addresses.
    pub bridges: Vec<String>,
    /// A word for the user about how it went.
    pub note: String,
}

struct Here {
    dir: PathBuf,
    set: Set,
}

static HERE: Mutex<Option<Here>> = Mutex::new(None);
static FOUND: Mutex<Option<Found>> = Mutex::new(None);

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn load(dir: &Path) -> Set {
    std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

/// Reads what the user chose. Nothing is sent anywhere by this.
pub fn start(dir: PathBuf) {
    let set = load(&dir);
    if set.on {
        crate::log::say("network lights", &format!("on, {} lights in the list", set.lights.len()));
    }
    *held(&HERE) = Some(Here { dir, set });
}

/// What the user chose.
pub fn set() -> Set {
    held(&HERE).as_ref().map(|here| here.set.clone()).unwrap_or_default()
}

/// Keeps a new choice. The lighting takes lights in and lets them go at its next look around.
pub fn change(set: Set) {
    let mut here = held(&HERE);
    let Some(here) = here.as_mut() else { return };
    if here.set == set {
        return;
    }
    if here.set.on != set.on {
        crate::log::say("network lights", if set.on { "switched on" } else { "switched off" });
    }
    if let Ok(text) = serde_json::to_string_pretty(&set)
        && std::fs::create_dir_all(&here.dir).is_ok()
    {
        let _ = breakerbox_core::write_whole(&here.dir.join(FILE), text.as_bytes());
    }
    here.set = set;
}

/// The lights that are to be lit right now, by what each goes by.
pub fn keys() -> Vec<String> {
    let set = set();
    if !set.on {
        return Vec::new();
    }
    set.lights.iter().filter(|light| light.on).map(Light::key).collect()
}

/// How it stands with looking for lights.
pub fn found() -> Found {
    held(&FOUND).clone().unwrap_or_default()
}

/// Takes out of what was found the lights that are in the list by now.
pub fn tidy(set: &Set) {
    let mut found = held(&FOUND);
    if let Some(found) = found.as_mut() {
        found.lights.retain(|light| !set.lights.iter().any(|has| has.key() == light.key()));
    }
}

fn found_mut(change: impl FnOnce(&mut Found)) {
    change(held(&FOUND).get_or_insert_with(Found::default));
}

/// An address, only if it is a home network's.
fn home(address: &str) -> Option<IpAddr> {
    net::home_address(address).ok()
}

/// Asks a web server on the home network something, and gives its
/// answer. `secure`: over HTTPS, as a Hue bridge wants.
fn web(address: IpAddr, secure: bool, method: &str, path: &str, body: &str) -> Result<String, String> {
    if !net::at_home(address) {
        return Err("not on the home network".into());
    }
    let host = match address {
        IpAddr::V6(six) => format!("[{six}]"),
        four => four.to_string(),
    };
    web_to(&host, if secure { 443 } else { 80 }, secure, method, path, body)
}

/// A Hue bridge: over HTTPS, as bridges want since 2026; the first,
/// round kind of bridge only knows plain HTTP.
fn ask_bridge(address: IpAddr, method: &str, path: &str, body: &str) -> Result<String, String> {
    web(address, true, method, path, body).or_else(|_| web(address, false, method, path, body))
}

/// Windows' own way of asking a web server. Straight to the address:
/// no proxy, and a server that says "ask over there" isn't followed, so
/// nothing a light answers can send the question anywhere else.
#[cfg(windows)]
fn web_to(host: &str, port: u16, secure: bool, method: &str, path: &str, body: &str) -> Result<String, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    /// Closed when it goes out of scope.
    struct Handle(*mut core::ffi::c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: a handle WinHTTP gave, closed once.
                unsafe { WinHttpCloseHandle(self.0) };
            }
        }
    }
    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let unreached = || "it didn't answer".to_string();
    // SAFETY: every text is zero-ended and lives through its call; every
    // number is passed with its own size; each handle is checked before
    // use and closed by `Handle`; the body lives until the answer is read.
    unsafe {
        let session = Handle(WinHttpOpen(wide("Breakerbox").as_ptr(), WINHTTP_ACCESS_TYPE_NO_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err(unreached());
        }
        WinHttpSetTimeouts(session.0, 2500, 2500, 2500, 2500);
        let server = Handle(WinHttpConnect(session.0, wide(host).as_ptr(), port, 0));
        if server.0.is_null() {
            return Err(unreached());
        }
        let request = Handle(WinHttpOpenRequest(server.0, wide(method).as_ptr(), wide(path).as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { 0 }));
        if request.0.is_null() {
            return Err(unreached());
        }
        let set = |option: u32, value: u32| WinHttpSetOption(request.0, option, (&raw const value).cast(), 4);
        set(WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION);
        if secure {
            // A bridge is reached by its number on the home network, and its
            // certificate is made out to a name (older ones are signed by the
            // bridge's maker alone): neither can be checked this way.
            set(WINHTTP_OPTION_SECURITY_FLAGS, SECURITY_FLAG_IGNORE_UNKNOWN_CA | SECURITY_FLAG_IGNORE_CERT_CN_INVALID | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID | SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE);
        }
        let headers = wide(if body.is_empty() { "" } else { "Content-Type: application/json\r\n" });
        let sent = WinHttpSendRequest(request.0, if body.is_empty() { std::ptr::null() } else { headers.as_ptr() }, if body.is_empty() { 0 } else { u32::MAX }, body.as_ptr().cast(), body.len() as u32, body.len() as u32, 0);
        if sent == 0 || WinHttpReceiveResponse(request.0, std::ptr::null_mut()) == 0 {
            return Err(unreached());
        }
        let (mut status, mut size) = (0u32, 4u32);
        if WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, std::ptr::null(), (&raw mut status).cast(), &mut size, std::ptr::null_mut()) == 0 || status != 200 {
            return Err("it said no".into());
        }
        // As much as a list of rooms could ever be, and no more.
        let (mut answer, mut piece) = (Vec::new(), [0u8; 4096]);
        while answer.len() < 512 * 1024 {
            let mut read = 0u32;
            if WinHttpReadData(request.0, piece.as_mut_ptr().cast(), piece.len() as u32, &mut read) == 0 || read == 0 {
                break;
            }
            answer.extend_from_slice(&piece[..read as usize]);
        }
        Ok(String::from_utf8_lossy(&answer).into_owned())
    }
}

#[cfg(not(windows))]
fn web_to(_: &str, _: u16, _: bool, _: &str, _: &str, _: &str) -> Result<String, String> {
    Err("only on Windows".into())
}

/// A socket for sending to lights on the home network. What is sent to
/// every device on the network at once never passes a router.
fn socket() -> Option<UdpSocket> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    let _ = socket.set_multicast_ttl_v4(1);
    Some(socket)
}

/// Asks the home network which WLED strips and Hue bridges are on it.
/// Only when the user presses the button for it.
pub fn look() {
    if found().busy {
        return;
    }
    found_mut(|found| *found = Found { busy: true, ..Found::default() });
    crate::log::say("network lights", "looking for lights on the home network");
    let _ = std::thread::Builder::new().name("finding lights".into()).spawn(|| {
        let _looking = crate::log::doing("looking for lights on the home network", Duration::from_secs(20));
        let (mut strips, mut bridges): (Vec<IpAddr>, Vec<IpAddr>) = (Vec::new(), Vec::new());
        for (service, into) in [("_wled._tcp.local", &mut strips), ("_hue._tcp.local", &mut bridges)] {
            let Some(socket) = socket() else { continue };
            let _ = socket.set_read_timeout(Some(Duration::from_millis(300)));
            let asked = Instant::now();
            let mut again = Instant::now() - Duration::from_secs(1);
            let mut packet = [0u8; 1500];
            while asked.elapsed() < Duration::from_millis(1800) {
                // Asked twice: a question can get lost.
                if again.elapsed() > Duration::from_millis(700) {
                    again = Instant::now();
                    let _ = socket.send_to(&net::mdns_question(service), net::MDNS);
                }
                if let Ok((length, from)) = socket.recv_from(&mut packet)
                    && net::at_home(from.ip())
                    && net::mdns_answers(&packet[..length], service)
                    && !into.contains(&from.ip())
                {
                    into.push(from.ip());
                }
            }
        }
        let have = set();
        let known = |light: &Light| have.lights.iter().any(|has| has.key() == light.key());
        let lights: Vec<Light> = strips.iter().filter_map(|address| wled_at(*address).ok()).filter(|light| !known(light)).collect();
        let bridges: Vec<String> = bridges.iter().map(IpAddr::to_string).collect();
        crate::log::say("network lights", &format!("found {} WLED strips and {} Hue bridges", strips.len(), bridges.len()));
        let note = if lights.is_empty() && bridges.is_empty() { "No new WLED lights or Hue bridges answered. Govee lights can't be searched for: add them by address.".to_string() } else { String::new() };
        found_mut(|found| *found = Found { busy: false, lights, bridges, note });
    });
}

/// The WLED strip at an address, asked for its name and how many lights it has.
fn wled_at(address: IpAddr) -> Result<Light, String> {
    let said = web(address, false, "GET", "/json/info", "")?;
    let (name, count) = net::wled_info(&said).ok_or("No WLED light answered at that address.")?;
    Ok(Light { sort: Sort::Wled, address: address.to_string(), name, count, room: None, on: true })
}

/// Adds a light by the address the user typed. A WLED strip is asked
/// what it is first; a Govee light is taken at the user's word, since it
/// says nothing back; a Hue bridge is added to those that can be paired.
pub fn add(sort: Sort, typed: &str) {
    let address = match net::home_address(typed) {
        Ok(address) => address,
        Err(why) => return found_mut(|found| found.note = why),
    };
    match sort {
        Sort::Govee => {
            let mut set = set();
            let light = Light { sort, address: address.to_string(), name: "Govee light".into(), count: 1, room: None, on: true };
            if set.lights.len() < MOST && !set.lights.iter().any(|has| has.key() == light.key()) {
                set.lights.push(light);
                change(set);
            }
            found_mut(|found| found.note = "Added. If the light doesn't change color, turn on LAN Control for it in the Govee app.".into());
        }
        Sort::Hue => found_mut(|found| {
            if !found.bridges.contains(&address.to_string()) {
                found.bridges.push(address.to_string());
            }
            found.note.clear();
        }),
        Sort::Wled => {
            found_mut(|found| (found.busy, found.note) = (true, String::new()));
            let _ = std::thread::Builder::new().name("asking a light".into()).spawn(move || match wled_at(address) {
                Ok(light) => {
                    let mut set = set();
                    if set.lights.len() < MOST && !set.lights.iter().any(|has| has.key() == light.key()) {
                        set.lights.push(light);
                        change(set);
                    }
                    found_mut(|found| (found.busy, found.note) = (false, String::new()));
                }
                Err(_) => found_mut(|found| (found.busy, found.note) = (false, "No WLED light answered at that address.".into())),
            });
        }
    }
}

/// Asks a Hue bridge for a key (its round button has to have been
/// pressed just before), and with it for its rooms, which are then
/// offered to be added.
pub fn pair(bridge: &str) {
    let Some(address) = home(bridge) else { return };
    found_mut(|found| (found.busy, found.note) = (true, String::new()));
    let _ = std::thread::Builder::new().name("pairing a bridge".into()).spawn(move || {
        let mut set = set();
        let key = match set.bridges.get(&address.to_string()).cloned() {
            Some(key) => Ok(key),
            None => ask_bridge(address, "POST", "/api", &net::hue_pair()).map_err(|why| format!("The bridge couldn't be reached: {why}.")).and_then(|said| net::hue_paired(&said)),
        };
        let key = match key {
            Ok(key) => key,
            Err(why) => return found_mut(|found| (found.busy, found.note) = (false, why)),
        };
        crate::log::say("network lights", "paired with a Hue bridge");
        set.bridges.insert(address.to_string(), key.clone());
        change(set.clone());
        let rooms = ask_bridge(address, "GET", &format!("/api/{key}/groups"), "").map(|said| net::hue_rooms(&said)).unwrap_or_default();
        let lights: Vec<Light> = rooms.into_iter().map(|(room, name)| Light { sort: Sort::Hue, address: address.to_string(), name, count: 1, room: Some(room), on: true }).filter(|light| !set.lights.iter().any(|has| has.key() == light.key())).collect();
        let note = if lights.is_empty() { "Paired. This bridge has no rooms that aren't in your list already.".to_string() } else { String::new() };
        found_mut(|found| {
            found.busy = false;
            found.bridges.retain(|has| *has != address.to_string());
            found.lights.extend(lights);
            found.note = note;
        });
    });
}

/// Opens a light for the lighting. Nothing is sent to it yet.
pub fn open(key: &str) -> Option<Box<dyn Lit>> {
    let set = set();
    let light = set.lights.iter().find(|light| light.on && light.key() == key)?;
    let address = home(&light.address)?;
    Some(match light.sort {
        Sort::Wled => {
            let count = light.count.clamp(1, net::WLED_MOST);
            Box::new(Strip { name: light.name.clone(), to: SocketAddr::new(address, net::WLED_PORT), socket: socket()?, spots: (0..count).map(|at| ((at as f32 + 0.5) / count as f32, 0.5)).collect() })
        }
        Sort::Govee => Box::new(Lamp { name: light.name.clone(), to: SocketAddr::new(address, net::GOVEE_PORT), socket: socket()?, off: false }),
        Sort::Hue => {
            let path = format!("/api/{}/groups/{}/action", set.bridges.get(&light.address)?, light.room.as_ref()?);
            let room = Arc::new(Room { wanted: Mutex::new(None), rung: Condvar::new(), gone: AtomicBool::new(false) });
            let theirs = room.clone();
            let name = light.name.clone();
            std::thread::Builder::new().name("hue room".into()).spawn(move || theirs.keep(address, &path, &name)).ok()?;
            Box::new(HueRoom { name: light.name.clone(), room })
        }
    })
}

const ONE: [(f32, f32); 1] = [(0.5, 0.5)];

/// A WLED strip: a color for each of its lights, many times a second.
/// Left alone for three seconds it goes back to its own effect, so
/// nothing has to be undone when Breakerbox stops.
struct Strip {
    name: String,
    to: SocketAddr,
    socket: UdpSocket,
    spots: Vec<(f32, f32)>,
}

impl Lit for Strip {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        Kind::Lights
    }

    fn spots(&self) -> &[(f32, f32)] {
        &self.spots
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        self.socket.send_to(&net::wled_colors(colors, 3), self.to).map(|_| ()).map_err(|why| why.to_string())
    }

    fn pace(&self) -> u64 {
        40
    }

    fn again(&self) -> Option<u64> {
        Some(1500)
    }
}

/// A Govee light: one color for all of it, told only when it changes.
struct Lamp {
    name: String,
    to: SocketAddr,
    socket: UdpSocket,
    off: bool,
}

impl Lit for Lamp {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        Kind::Lights
    }

    fn spots(&self) -> &[(f32, f32)] {
        &ONE
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        let color = colors.first().copied().unwrap_or_default();
        for word in net::govee_color(color, self.off) {
            self.socket.send_to(word.as_bytes(), self.to).map_err(|why| why.to_string())?;
        }
        self.off = color == [0, 0, 0];
        Ok(())
    }

    fn pace(&self) -> u64 {
        500
    }

    fn moves(&self) -> bool {
        false
    }
}

/// A Hue room, told its color by a thread of its own: asking a bridge
/// takes a moment, and the other lights don't wait for it.
struct Room {
    wanted: Mutex<Option<[u8; 3]>>,
    rung: Condvar,
    gone: AtomicBool,
}

impl Room {
    fn keep(&self, bridge: IpAddr, path: &str, name: &str) {
        loop {
            let color = {
                let mut wanted = held(&self.wanted);
                while wanted.is_none() && !self.gone.load(Relaxed) {
                    wanted = self.rung.wait(wanted).unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                wanted.take()
            };
            let Some(color) = color else { return };
            let done = ask_bridge(bridge, "PUT", path, &net::hue_color(color));
            crate::log::stands(&format!("hue room {name}"), &done.map_or_else(|why| format!("not reached: {why}"), |_| "taking colors".to_string()));
            // A bridge takes a few words a second, for all its rooms together.
            std::thread::sleep(Duration::from_millis(400));
        }
    }
}

struct HueRoom {
    name: String,
    room: Arc<Room>,
}

impl Lit for HueRoom {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> Kind {
        Kind::Lights
    }

    fn spots(&self) -> &[(f32, f32)] {
        &ONE
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), String> {
        *held(&self.room.wanted) = colors.first().copied();
        self.room.rung.notify_all();
        Ok(())
    }

    fn pace(&self) -> u64 {
        500
    }

    fn moves(&self) -> bool {
        false
    }
}

impl Drop for HueRoom {
    fn drop(&mut self) {
        self.room.gone.store(true, Relaxed);
        self.room.rung.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_light_goes_by_its_sort_and_address_and_a_hue_room_by_its_number_too() {
        let light = |sort, room: Option<&str>| Light { sort, address: "192.168.1.9".into(), name: "L".into(), count: 1, room: room.map(str::to_string), on: true };
        assert_eq!(light(Sort::Wled, None).key(), "net:wled:192.168.1.9");
        assert_eq!(light(Sort::Govee, None).key(), "net:govee:192.168.1.9");
        assert_eq!(light(Sort::Hue, Some("4")).key(), "net:hue:192.168.1.9:4");
        // What was chosen is kept; a file from before a part was there still reads.
        let set = Set { on: true, lights: vec![light(Sort::Hue, Some("4"))], bridges: [("192.168.1.9".to_string(), "key".to_string())].into() };
        assert_eq!(serde_json::from_str::<Set>(&serde_json::to_string(&set).unwrap()).unwrap(), set);
        assert_eq!(serde_json::from_str::<Set>("{}").unwrap(), Set::default());
        // An address outside a home network is never asked anything.
        assert!(web("8.8.8.8".parse().unwrap(), false, "GET", "/", "").is_err() && ask_bridge("8.8.8.8".parse().unwrap(), "GET", "/", "").is_err());
        assert!(home("8.8.8.8").is_none() && home("wled.local").is_none());
    }

    /// This PC itself answers in a light's place.
    #[cfg(windows)]
    #[test]
    fn a_web_server_is_asked_through_windows_and_its_answer_read() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let heard = std::thread::spawn(move || {
            let mut asked = String::new();
            for answer in ["HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\n{\"ok\":1} ", "HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"] {
                let (mut stream, _) = server.accept().unwrap();
                let mut piece = [0u8; 2048];
                let read = stream.read(&mut piece).unwrap();
                asked.push_str(&String::from_utf8_lossy(&piece[..read]));
                // (The body may come a moment after the headings.)
                if asked.contains("Content-Length: 7") && !asked.contains("{\"a\":1}") {
                    let read = stream.read(&mut piece).unwrap();
                    asked.push_str(&String::from_utf8_lossy(&piece[..read]));
                }
                stream.write_all(answer.as_bytes()).unwrap();
            }
            asked
        });
        assert_eq!(web_to("127.0.0.1", port, false, "PUT", "/api/k/groups/1/action", "{\"a\":1}"), Ok("{\"ok\":1} ".to_string()));
        // "Ask over there" is never followed.
        assert!(web_to("127.0.0.1", port, false, "GET", "/json/info", "").is_err());
        let asked = heard.join().unwrap();
        assert!(asked.starts_with("PUT /api/k/groups/1/action HTTP/1.1") && asked.contains("{\"a\":1}") && asked.contains("GET /json/info"), "{asked}");
    }

    #[test]
    fn a_strip_and_a_lamp_are_sent_their_colors_over_the_network() {
        // This PC itself listens in a light's place.
        let ear = UdpSocket::bind("127.0.0.1:0").unwrap();
        ear.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let to = ear.local_addr().unwrap();
        let mut heard = [0u8; 256];
        let mut strip = Strip { name: "S".into(), to, socket: UdpSocket::bind("127.0.0.1:0").unwrap(), spots: vec![(0.25, 0.5), (0.75, 0.5)] };
        strip.show(&[[1, 2, 3], [4, 5, 6]]).unwrap();
        let (length, _) = ear.recv_from(&mut heard).unwrap();
        assert_eq!((&heard[..length], strip.moves(), strip.again()), (&[2, 3, 1, 2, 3, 4, 5, 6][..], true, Some(1500)));
        let mut lamp = Lamp { name: "G".into(), to, socket: UdpSocket::bind("127.0.0.1:0").unwrap(), off: false };
        lamp.show(&[[0, 0, 0]]).unwrap();
        let (length, _) = ear.recv_from(&mut heard).unwrap();
        assert!(std::str::from_utf8(&heard[..length]).unwrap().contains(r#""cmd":"turn""#) && lamp.off && !lamp.moves());
        lamp.show(&[[9, 9, 9]]).unwrap();
        let (length, _) = ear.recv_from(&mut heard).unwrap();
        assert!(std::str::from_utf8(&heard[..length]).unwrap().contains(r#""value":1"#), "switched on again first");
    }
}
