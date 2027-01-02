//! A Razer keypad's keys given other jobs. The keys are taken through
//! Razer's own driver (see `breakerbox_gear::razer_keys`), and each
//! press is answered here by pressing whatever the user chose for that
//! key. Needs Razer Synapse closed, and the driver Synapse installed.
//!
//! A keypad has several layouts (a Tartarus calls them keymaps), and
//! one is in use. What Synapse 3 exports can be read in.

use breakerbox_gear::razer_keys::{DOWN, KEYS, LEFT, RIGHT, THUMB, UP};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const FILE: &str = "keypad.json";

/// What a key presses: a key by its code as Windows counts them (set
/// 1), with Ctrl, Shift or Alt held if wanted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Out {
    pub scan: u16,
    pub extended: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub name: String,
    /// Only the keys that do something else than what is printed on them.
    pub keys: BTreeMap<u8, Out>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Set {
    pub on: bool,
    pub layout: usize,
    pub layouts: Vec<Layout>,
}

impl Set {
    fn load(dir: &Path) -> Set {
        std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    fn save(&self, dir: &Path) {
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join(FILE), text);
        }
    }

    /// What a key presses now.
    pub fn out(&self, key: u8) -> Out {
        let own = || KEYS.iter().find(|(has, _, _)| *has == key).map(|(_, scan, extended)| Out { scan: *scan, extended: *extended, ..Out::default() }).unwrap_or_default();
        self.layouts.get(self.layout).and_then(|layout| layout.keys.get(&key).copied()).unwrap_or_else(own)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Off,
    /// No keypad Breakerbox can do this for is plugged in.
    NoKeypad,
    /// The keypad is there, Razer's driver isn't.
    NoDriver,
    Running,
    Trouble(String),
}

#[derive(Default)]
struct Shared {
    set: Set,
    status: Status,
    here: bool,
}

struct Keypad {
    dir: PathBuf,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

static KEYPAD: OnceLock<Keypad> = OnceLock::new();

fn held(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Starts looking after the keypad. Nothing is touched while the switch is off.
pub fn start(dir: PathBuf) {
    let shared = Arc::new(Mutex::new(Shared { set: Set::load(&dir), ..Shared::default() }));
    let stop = Arc::new(AtomicBool::new(false));
    #[cfg(windows)]
    let thread = {
        let (shared, stop) = (shared.clone(), stop.clone());
        std::thread::Builder::new().name("keypad".into()).spawn(move || real::run(&shared, &stop)).ok()
    };
    #[cfg(not(windows))]
    let thread = None;
    let _ = KEYPAD.set(Keypad { dir, shared, stop, thread: Mutex::new(thread) });
}

/// Hands the keys back, before the program is gone.
pub fn end() {
    if let Some(keypad) = KEYPAD.get() {
        keypad.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = keypad.thread.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            let _ = thread.join();
        }
    }
}

/// What the page shows: the settings, how things stand, and whether a keypad is plugged in.
pub fn look() -> (Set, Status, bool) {
    KEYPAD.get().map(|keypad| held(&keypad.shared)).map(|shared| (shared.set.clone(), shared.status.clone(), shared.here)).unwrap_or_default()
}

/// Changes the settings, and keeps them.
pub fn change(act: impl FnOnce(&mut Set)) {
    if let Some(keypad) = KEYPAD.get() {
        let set = {
            let mut shared = held(&keypad.shared);
            act(&mut shared.set);
            if shared.set.layout >= shared.set.layouts.len() {
                shared.set.layout = 0;
            }
            shared.set.clone()
        };
        set.save(&keypad.dir);
    }
}

/// A key's name from its code, for the page: "Ctrl + 1", "G", "Numpad 0".
pub fn said(out: Out) -> String {
    let key = match (out.scan, out.extended) {
        (0x02..=0x0A, false) => ((b'1' + (out.scan - 2) as u8) as char).to_string(),
        (0x0B, false) => "0".to_string(),
        (0x10..=0x19, false) => "QWERTYUIOP"[(out.scan - 0x10) as usize..][..1].to_string(),
        (0x1E..=0x26, false) => "ASDFGHJKL"[(out.scan - 0x1E) as usize..][..1].to_string(),
        (0x2C..=0x32, false) => "ZXCVBNM"[(out.scan - 0x2C) as usize..][..1].to_string(),
        (0x3B..=0x44, false) => format!("F{}", out.scan - 0x3A),
        (0x01, false) => "Esc".to_string(),
        (0x0F, false) => "Tab".to_string(),
        (0x1C, false) => "Enter".to_string(),
        (0x1D, false) => "Left Ctrl".to_string(),
        (0x1D, true) => "Right Ctrl".to_string(),
        (0x29, false) => "`".to_string(),
        (0x2A, false) => "Left Shift".to_string(),
        (0x36, false) => "Right Shift".to_string(),
        (0x38, false) => "Left Alt".to_string(),
        (0x38, true) => "Right Alt".to_string(),
        (0x39, false) => "Space".to_string(),
        (0x3A, false) => "Caps Lock".to_string(),
        (0x0C, false) => "-".to_string(),
        (0x0D, false) => "=".to_string(),
        (0x0E, false) => "Backspace".to_string(),
        (0x1A, false) => "[".to_string(),
        (0x1B, false) => "]".to_string(),
        (0x2B, false) => "\\".to_string(),
        (0x27, false) => ";".to_string(),
        (0x28, false) => "'".to_string(),
        (0x33, false) => ",".to_string(),
        (0x34, false) => ".".to_string(),
        (0x35, false) => "/".to_string(),
        (0x57, false) => "F11".to_string(),
        (0x58, false) => "F12".to_string(),
        (0x4E, false) => "Numpad +".to_string(),
        (0x4A, false) => "Numpad -".to_string(),
        (0x37, false) => "Numpad *".to_string(),
        (0x53, false) => "Numpad .".to_string(),
        (0x48, true) => "Up".to_string(),
        (0x50, true) => "Down".to_string(),
        (0x4B, true) => "Left".to_string(),
        (0x4D, true) => "Right".to_string(),
        (0x52, true) => "Insert".to_string(),
        (0x53, true) => "Delete".to_string(),
        (0x47, true) => "Home".to_string(),
        (0x4F, true) => "End".to_string(),
        (0x49, true) => "Page Up".to_string(),
        (0x51, true) => "Page Down".to_string(),
        (0x52, false) => "Numpad 0".to_string(),
        (0x4F, false) => "Numpad 1".to_string(),
        (0x50, false) => "Numpad 2".to_string(),
        (0x51, false) => "Numpad 3".to_string(),
        (0x4B, false) => "Numpad 4".to_string(),
        (0x4C, false) => "Numpad 5".to_string(),
        (0x4D, false) => "Numpad 6".to_string(),
        (0x47, false) => "Numpad 7".to_string(),
        (0x48, false) => "Numpad 8".to_string(),
        (0x49, false) => "Numpad 9".to_string(),
        (scan, extended) => format!("Key {scan:02X}{}", if extended { " (extended)" } else { "" }),
    };
    [(out.ctrl, "Ctrl"), (out.shift, "Shift"), (out.alt, "Alt")].iter().filter(|(held, _)| *held).map(|(_, name)| name.to_string()).chain([key]).collect::<Vec<_>>().join(" + ")
}

/// Every key that can be picked on the page, in the order they are listed.
pub fn choices() -> Vec<Out> {
    let plain = |scan| Out { scan, ..Out::default() };
    let wide = |scan| Out { scan, extended: true, ..Out::default() };
    let letters = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    let others = [0x39, 0x0F, 0x1C, 0x0E, 0x01, 0x3A, 0x1D, 0x2A, 0x38];
    let signs = [0x29, 0x0C, 0x0D, 0x1A, 0x1B, 0x2B, 0x27, 0x28, 0x33, 0x34, 0x35];
    let around = [0x48, 0x50, 0x4B, 0x4D, 0x52, 0x53, 0x47, 0x4F, 0x49, 0x51, 0x1D, 0x38];
    let numpad = [0x52, 0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49, 0x4E, 0x4A, 0x37, 0x53];
    (letters.into_iter().chain(0x02..=0x0B).chain(0x3B..=0x44).chain([0x57, 0x58]).chain(others).chain([0x36]).chain(signs).map(plain)).chain(around.into_iter().map(wide)).chain(numpad.into_iter().map(plain)).collect()
}

/// Gives a key of the layout in use another job. One that is what is
/// printed on the key isn't kept: the layout only says what differs.
pub fn give(set: &mut Set, key: u8, out: Out) {
    let own = KEYS.iter().find(|(has, _, _)| *has == key).map(|(_, scan, extended)| Out { scan: *scan, extended: *extended, ..Out::default() });
    if let Some(layout) = set.layouts.get_mut(set.layout) {
        if own == Some(out) {
            layout.keys.remove(&key);
        } else {
            layout.keys.insert(key, out);
        }
    }
}

/// Adds a layout in which every key does what is printed on it, and puts it in use.
pub fn add_layout(set: &mut Set) {
    let name = (1..).map(|number| format!("Layout {number}")).find(|name| !set.layouts.iter().any(|one| one.name == *name)).unwrap_or_default();
    set.layouts.push(Layout { name, keys: BTreeMap::new() });
    set.layout = set.layouts.len() - 1;
}

/// Reads the layouts out of a profile exported from Razer Synapse 3 (a
/// .synapse3 file). Also says how many of its assignments have no
/// counterpart here (the wheel, macros, HyperShift, the pad as a stick).
pub fn import(file: &Path) -> Result<(Vec<Layout>, usize), String> {
    let bytes = std::fs::read(file).map_err(|error| format!("The file couldn't be read: {error}."))?;
    let text = unzipped(&bytes, "<Keymappings").ok_or("This doesn't look like a profile exported from Razer Synapse 3.")?;
    let found = layouts(&text);
    if found.0.is_empty() { Err("The profile has no key layouts in it.".into()) } else { Ok(found) }
}

/// What stands between `<name>` and `</name>`, the first time.
fn inside<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{name}>"))? + name.len() + 2;
    Some(text[from..].split(&format!("</{name}>")).next()?.trim())
}

/// Every stretch between `<name>` and `</name>`.
fn pieces<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{name}>"), format!("</{name}>"));
    text.split(open.as_str()).skip(1).filter_map(|rest| rest.split(close.as_str()).next()).collect()
}

/// The layouts in Synapse 3's own words, taken apart.
fn layouts(text: &str) -> (Vec<Layout>, usize) {
    // Which key of the keypad sends which of the keyboard's numbered keys (USB's numbering).
    const BY_USB: [(u16, u8); 21] =
        [(30, 1), (31, 2), (32, 3), (33, 4), (34, 5), (43, 6), (20, 7), (26, 8), (8, 9), (21, 10), (57, 11), (4, 12), (22, 13), (7, 14), (9, 15), (225, 16), (29, 17), (27, 18), (6, 19), (44, 20), (226, THUMB)];
    let (mut found, mut left_out) = (Vec::new(), 0);
    for keymap in pieces(text, "Keymapping") {
        let mut layout = Layout { name: inside(keymap, "Name").unwrap_or("Layout").to_string(), keys: BTreeMap::new() };
        for mapping in pieces(keymap, "Mapping") {
            let group = inside(mapping, "MappingGroup").unwrap_or_default();
            let key = match inside(mapping, "InputType") {
                Some("KeyInput") => inside(mapping, "HID_Id").and_then(|id| id.parse::<u16>().ok()).and_then(|id| BY_USB.iter().find(|(usb, _)| *usb == id)).map(|(_, key)| *key),
                Some("DPADInput") if group == "Keyboard" => match inside(mapping, "DPADInput") {
                    Some("DIRECTION_UP") => Some(UP),
                    Some("DIRECTION_DOWN") => Some(DOWN),
                    Some("DIRECTION_LEFT") => Some(LEFT),
                    Some("DIRECTION_RIGHT") => Some(RIGHT),
                    _ => None,
                },
                // The pad as a stick (its default beside the arrows) isn't an assignment of the user's.
                Some("DPADInput") => continue,
                _ => None,
            };
            let own = mapping.contains("<IsDefault>false</IsDefault>") || inside(mapping, "InputType") == Some("KeyInput");
            let hyper = mapping.contains("<IsHyperShift>true</IsHyperShift>");
            let out = inside(mapping, "KeyAssignment").filter(|_| group == "Keyboard" && !hyper).and_then(|told| {
                let scan = inside(told, "Scancode")?.parse::<u16>().ok()?;
                let has = |modifier: &str| told.contains(&format!("<Modifier>{modifier}</Modifier>"));
                Some(Out { scan, extended: has("Extended_Key"), ctrl: has("Left_Ctrl") || has("Right_Ctrl"), shift: has("Left_Shift") || has("Right_Shift"), alt: has("Left_Alt") || has("Right_Alt") })
            });
            match (key, out) {
                (Some(key), Some(out)) => {
                    // Kept only where the key does something else than what is printed on it.
                    if KEYS.iter().any(|(has, scan, extended)| *has == key && (*scan, *extended, false, false, false) != (out.scan, out.extended, out.ctrl, out.shift, out.alt)) {
                        layout.keys.insert(key, out);
                    }
                }
                // Something the user set that has no counterpart here: the wheel given a key, a macro, a HyperShift layer.
                _ if own && !hyper && (key.is_none() || group != "Keyboard") && mapping.contains("<IsDefault>false</IsDefault>") => left_out += 1,
                (Some(_), None) if !hyper && group != "Keyboard" => left_out += 1,
                _ => {}
            }
        }
        found.push(layout);
    }
    (found, left_out)
}

/// The first file in a zip archive whose text has `wanted` in it.
fn unzipped(bytes: &[u8], wanted: &str) -> Option<String> {
    let number = |at: usize, long: usize| -> Option<usize> { Some(bytes.get(at..at + long)?.iter().rev().fold(0usize, |sum, byte| (sum << 8) | usize::from(*byte))) };
    // The list of files is at the end, after a mark.
    let end = (0..bytes.len().saturating_sub(21)).rev().find(|at| bytes[*at..].starts_with(&[0x50, 0x4B, 0x05, 0x06]))?;
    let (count, mut at) = (number(end + 10, 2)?, number(end + 16, 4)?);
    for _ in 0..count.min(4096) {
        if !bytes.get(at..)?.starts_with(&[0x50, 0x4B, 0x01, 0x02]) {
            return None;
        }
        let (method, packed, whole, name, extra, comment, local) = (number(at + 10, 2)?, number(at + 20, 4)?, number(at + 24, 4)?, number(at + 28, 2)?, number(at + 30, 2)?, number(at + 32, 2)?, number(at + 42, 4)?);
        at += 46 + name + extra + comment;
        // Only what could be the layouts: not empty, and not huge.
        if whole == 0 || whole > 8_000_000 || !bytes.get(local..)?.starts_with(&[0x50, 0x4B, 0x03, 0x04]) {
            continue;
        }
        let data = local + 30 + number(local + 26, 2)? + number(local + 28, 2)?;
        let packed = bytes.get(data..data + packed)?;
        let plain = match method {
            0 => packed.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(packed, 8_000_000).ok()?,
            _ => continue,
        };
        let text = String::from_utf8_lossy(&plain);
        if text.contains(wanted) {
            return Some(text.into_owned());
        }
    }
    None
}

#[cfg(windows)]
mod real {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, SendInput};

    /// Presses or lets go of one key, by its code.
    fn key(scan: u16, extended: bool, down: bool) {
        let flags = KEYEVENTF_SCANCODE | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if down { 0 } else { KEYEVENTF_KEYUP };
        let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        // SAFETY: one whole input, with its own size, as Windows asks.
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    }

    /// What a key of the keypad does when it goes down or up: the keys held with it first, and let go last.
    fn press(out: Out, down: bool) {
        let with = [(out.ctrl, 0x1D), (out.shift, 0x2A), (out.alt, 0x38)];
        if down {
            with.iter().filter(|(held, _)| *held).for_each(|(_, scan)| key(*scan, false, true));
            key(out.scan, out.extended, true);
        } else {
            key(out.scan, out.extended, false);
            with.iter().rev().filter(|(held, _)| *held).for_each(|(_, scan)| key(*scan, false, false));
        }
    }

    pub fn run(shared: &Mutex<Shared>, stop: &AtomicBool) {
        let mut keypad: Option<breakerbox_gear::RazerKeypad> = None;
        // What each key that is down right now pressed: let go as it was pressed, whatever was changed since.
        let mut down: BTreeMap<u8, Out> = BTreeMap::new();
        let mut looked: Option<Instant> = None;
        let mut said = Status::Off;
        // Every key of the keypad is written down once per start, the first time it is heard.
        let mut heard = std::collections::BTreeSet::new();
        let let_go = |down: &mut BTreeMap<u8, Out>| std::mem::take(down).into_values().for_each(|out| press(out, false));
        while !stop.load(Ordering::Relaxed) {
            let wanted = held(shared).set.on;
            if let Some(taken) = keypad.as_mut().filter(|_| wanted) {
                match taken.next(50) {
                    Ok(Some((key, pressed))) => {
                        if pressed && heard.insert(key) {
                            crate::log::say("keypad", &format!("heard {} for the first time", breakerbox_gear::razer_keys::name(key)));
                        }
                        if pressed {
                            // A key held down repeats: only its first press counts.
                            if let std::collections::btree_map::Entry::Vacant(free) = down.entry(key) {
                                let out = held(shared).set.out(key);
                                press(*free.insert(out), true);
                            }
                        } else if let Some(out) = down.remove(&key) {
                            press(out, false);
                        }
                    }
                    Ok(None) => {}
                    Err(why) => {
                        let_go(&mut down);
                        keypad = None;
                        crate::log::say("keypad", &format!("stopped: {why}"));
                        // Not tried again by itself: the switch is turned off, with the reason left on the page.
                        let mut shared = held(shared);
                        (shared.set.on, shared.status) = (false, Status::Trouble(format!("{why} The keys were handed back.")));
                        said = shared.status.clone();
                    }
                }
                continue;
            }
            if keypad.is_some() {
                let_go(&mut down);
                keypad = None;
                crate::log::say("keypad", "keys handed back");
            }
            // Off, or waiting for the keypad: a look every two seconds.
            if looked.is_none_or(|at| at.elapsed() >= Duration::from_secs(2)) {
                looked = Some(Instant::now());
                let here = breakerbox_gear::razer_keypad_here();
                let mut status = match (wanted, here) {
                    (false, _) => Status::Off,
                    (true, None) => Status::NoKeypad,
                    (true, Some((_, false))) => Status::NoDriver,
                    (true, Some((_, true))) => match breakerbox_gear::RazerKeypad::take() {
                        Ok(taken) => {
                            if let Some((count, first)) = taken.left_by_others() {
                                crate::log::say("keypad", &format!("cleared {count} lines another program had left in Razer's driver; the first began {first:02X?}"));
                            }
                            keypad = Some(taken);
                            Status::Running
                        }
                        Err(why) => {
                            // Waiting for Synapse to be closed is tried again by itself. Anything else isn't:
                            // the switch goes off, so the keypad isn't asked over and over.
                            if !why.contains("in use by another program") {
                                held(shared).set.on = false;
                            }
                            Status::Trouble(why)
                        }
                    },
                };
                let mut shared = held(shared);
                shared.here = here.is_some();
                // A reason given when the keys were handed back stays until the switch is turned again.
                if status == Status::Off && matches!(shared.status, Status::Trouble(_)) && !wanted && !shared.set.on {
                    status = shared.status.clone();
                }
                if status != said {
                    crate::log::say("keypad", &format!("{status:?}"));
                    said = status.clone();
                }
                shared.status = status;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let_go(&mut down);
        drop(keypad);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A profile as Synapse 3 writes one, cut down: one layout left as
    /// it comes, and one with keys given other jobs.
    const EXPORT: &str = r#"<?xml version="1.0"?>
<Keymappings><KeymapList>
<Keymapping><Name>Keymap 1</Name><MappingList>
<Mapping><MappingGroup>Mouse</MappingGroup><InputType>MouseInput</InputType><MouseInput>ScrollButton</MouseInput><MouseGroup><MouseAssignment>ScrollClick</MouseAssignment></MouseGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>30</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>2</Scancode></KeyAssignment></KeyGroup></Mapping>
<Mapping><MappingGroup>Joystick</MappingGroup><InputType>DPADInput</InputType><DPADInput>BUTTON_UP</DPADInput><JoystickGroup><JoystickMode>DIRECTION</JoystickMode></JoystickGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>DPADInput</InputType><KeyGroup><KeyAssignment><Scancode>72</Scancode><Modifier>Extended_Key</Modifier><ExtendedKey>Extended_00</ExtendedKey></KeyAssignment></KeyGroup><DPADInput>DIRECTION_UP</DPADInput></Mapping>
</MappingList></Keymapping>
<Keymapping><Name>Keymap 2</Name><MappingList>
<Mapping><IsDefault>false</IsDefault><MappingGroup>Keyboard</MappingGroup><InputType>MouseInput</InputType><MouseInput>ScrollButton</MouseInput><KeyGroup><KeyAssignment><Scancode>46</Scancode><VirtualKey>67</VirtualKey></KeyAssignment></KeyGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>30</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>2</Scancode><VirtualKey>49</VirtualKey><Modifier>Left_Ctrl</Modifier></KeyAssignment></KeyGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>57</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>16</Scancode><VirtualKey>81</VirtualKey></KeyAssignment></KeyGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>226</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>41</Scancode><VirtualKey>192</VirtualKey></KeyAssignment></KeyGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>44</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>82</Scancode><VirtualKey>45</VirtualKey></KeyAssignment><UIMappingType>Numpad</UIMappingType></KeyGroup></Mapping>
<Mapping><MappingGroup>Keyboard</MappingGroup><InputType>KeyInput</InputType><KeyInput><HID_Page>7</HID_Page><HID_Id>4</HID_Id></KeyInput><KeyGroup><KeyAssignment><Scancode>30</Scancode></KeyAssignment></KeyGroup></Mapping>
<Mapping><IsDefault>false</IsDefault><MappingGroup>Keyboard</MappingGroup><InputType>DPADInput</InputType><KeyGroup><KeyAssignment><Scancode>17</Scancode><VirtualKey>87</VirtualKey></KeyAssignment></KeyGroup><DPADInput>DIRECTION_UP</DPADInput></Mapping>
<Mapping><IsHyperShift>true</IsHyperShift><MappingGroup>Keyboard</MappingGroup><InputType>DPADInput</InputType><KeyGroup><KeyAssignment><Scancode>80</Scancode><Modifier>Extended_Key</Modifier></KeyAssignment></KeyGroup><DPADInput>DIRECTION_DOWN</DPADInput></Mapping>
</MappingList></Keymapping>
</KeymapList></Keymappings>"#;

    #[test]
    fn a_synapse_3_profile_gives_its_layouts_with_only_the_keys_that_were_changed() {
        let (found, left_out) = layouts(EXPORT);
        assert_eq!((found.len(), found[0].name.as_str(), found[0].keys.len()), (2, "Keymap 1", 0), "a layout left as it comes has nothing to say");
        let second = &found[1];
        assert_eq!(second.keys.get(&1), Some(&Out { scan: 2, ctrl: true, ..Out::default() }), "01 presses Ctrl + 1");
        assert_eq!(second.keys.get(&11), Some(&Out { scan: 16, ..Out::default() }), "Caps Lock's key presses Q");
        assert_eq!((second.keys.get(&THUMB).map(|out| out.scan), second.keys.get(&20).map(|out| (out.scan, out.extended))), (Some(41), Some((82, false))));
        assert_eq!(second.keys.get(&UP), Some(&Out { scan: 17, ..Out::default() }), "the pad's up presses W");
        assert!(!second.keys.contains_key(&12) && !second.keys.contains_key(&DOWN), "a key left as printed, and HyperShift's layer, aren't kept");
        assert_eq!(left_out, 1, "the wheel's click given a key is counted as left out");
        let set = Set { on: true, layout: 1, layouts: found };
        assert_eq!((said(set.out(1)), said(set.out(11)), said(set.out(20)), said(set.out(12)), said(set.out(DOWN))), ("Ctrl + 1".into(), "Q".into(), "Numpad 0".into(), "A".into(), "Down".into()));
        assert_eq!(serde_json::from_str::<Set>(&serde_json::to_string(&set).unwrap()).unwrap(), set);
    }

    #[test]
    fn a_key_is_given_another_job_and_its_own_back() {
        let mut set = Set::default();
        give(&mut set, 1, Out { scan: 0x10, ..Out::default() });
        assert!(set.layouts.is_empty(), "no layout, nothing to change");
        add_layout(&mut set);
        add_layout(&mut set);
        assert_eq!((set.layout, set.layouts[0].name.as_str(), set.layouts[1].name.as_str()), (1, "Layout 1", "Layout 2"));
        give(&mut set, 1, Out { scan: 0x10, shift: true, ..Out::default() });
        assert_eq!((said(set.out(1)), set.layouts[0].keys.len()), ("Shift + Q".into(), 0));
        give(&mut set, 1, Out { scan: 0x02, ..Out::default() });
        assert!(set.layouts[1].keys.is_empty(), "what is printed on a key isn't kept as a change");
        // Every key offered has a name of its own.
        let names: std::collections::BTreeSet<String> = choices().into_iter().map(said).collect();
        assert_eq!(names.len(), choices().len());
        assert!(!names.iter().any(|name| name.starts_with("Key ")), "{names:?}");
    }

    /// A real export, when one has been put in the build folder (it isn't part of the source: it names its owner's keypad).
    #[test]
    #[ignore = "reads a real profile from the build folder"]
    fn a_real_profile_on_this_pc() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../claude-build/friend.synapse3");
        let (found, left_out) = import(&file).unwrap();
        for layout in &found {
            let keys: Vec<String> = layout.keys.iter().map(|(key, out)| format!("{}={}", breakerbox_gear::razer_keys::name(*key), said(*out))).collect();
            println!("PROFILE {}: {}", layout.name, keys.join(", "));
        }
        println!("PROFILE left out: {left_out}");
        assert_eq!(found.len(), 3);
    }

    #[test]
    fn the_layouts_are_found_inside_the_archive_synapse_writes() {
        // A zip with two files stored as they are: one beside the point, one with the layouts.
        let mut zip = Vec::new();
        let mut list = Vec::new();
        for (name, text) in [("DeviceInfo.xml", "<Device/>"), ("Features/a/b.xml", EXPORT)] {
            let at = zip.len() as u32;
            let long = text.len() as u32;
            zip.extend([0x50, 0x4B, 0x03, 0x04]);
            zip.extend([0u8; 14]);
            zip.extend(long.to_le_bytes());
            zip.extend(long.to_le_bytes());
            zip.extend((name.len() as u16).to_le_bytes());
            zip.extend([0, 0]);
            zip.extend(name.bytes());
            zip.extend(text.bytes());
            list.extend([0x50, 0x4B, 0x01, 0x02]);
            list.extend([0u8; 16]);
            list.extend(long.to_le_bytes());
            list.extend(long.to_le_bytes());
            list.extend((name.len() as u16).to_le_bytes());
            list.extend([0u8; 12]);
            list.extend(at.to_le_bytes());
            list.extend(name.bytes());
        }
        let list_at = zip.len() as u32;
        zip.extend(&list);
        zip.extend([0x50, 0x4B, 0x05, 0x06, 0, 0, 0, 0, 2, 0, 2, 0]);
        zip.extend((list.len() as u32).to_le_bytes());
        zip.extend(list_at.to_le_bytes());
        zip.extend([0, 0]);
        assert!(unzipped(&zip, "<Keymappings").is_some_and(|text| text.contains("Keymap 2")));
        assert!(unzipped(&zip, "<Nothing").is_none() && unzipped(b"not a zip at all, just words", "<Keymappings").is_none());
        let file = std::env::temp_dir().join(format!("breakerbox-keypad-{}.synapse3", std::process::id()));
        std::fs::write(&file, &zip).unwrap();
        assert_eq!(import(&file).map(|(found, left_out)| (found.len(), left_out)), Ok((2, 1)));
        std::fs::write(&file, b"words").unwrap();
        assert!(import(&file).is_err());
        let _ = std::fs::remove_file(&file);
    }
}
