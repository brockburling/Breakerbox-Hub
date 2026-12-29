//! The cameras' own settings, for the Camera page. A camera is opened
//! only while the page is asking, on a thread of its own (a sleeping
//! camera takes most of a second to wake), and let go a few seconds
//! after the page stops, so it can sleep again. Its picture is never
//! started.

use breakerbox_camera::{Range, Setting};

#[derive(Clone, Debug, PartialEq)]
pub struct CameraNow {
    pub name: String,
    /// Windows' own path for it: what it is told apart by.
    pub path: String,
    pub settings: Vec<(Setting, Range)>,
    pub extras: Extras,
}

/// Settings that aren't a slider. Each is there only on a camera that
/// has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Extras {
    /// 0 off, 1 for 50 Hz mains, 2 for 60 Hz.
    pub anti_flicker: Option<u8>,
    pub noise_reduction: Option<bool>,
    /// 1 center-weighted, 2 average; 0 while exposure is set by hand.
    pub metering: Option<u8>,
}

/// One of them, to be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Extra {
    AntiFlicker(u8),
    NoiseReduction(bool),
    Metering(u8),
}

impl Extras {
    /// These, with one of them changed.
    pub fn with(mut self, extra: Extra) -> Extras {
        match extra {
            Extra::AntiFlicker(value) => self.anti_flicker = self.anti_flicker.map(|_| value.min(2)),
            Extra::NoiseReduction(on) => self.noise_reduction = self.noise_reduction.map(|_| on),
            // Only the two ways of metering there are.
            Extra::Metering(value) if value == 1 || value == 2 => self.metering = self.metering.map(|_| value),
            Extra::Metering(_) => {}
        }
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum CamerasNow {
    /// Not looked yet, or a camera is still waking.
    Looking,
    /// A program that has the camera's settings itself is running.
    Paused(String),
    /// Every camera that has settings. None is a find too.
    Found(Vec<CameraNow>),
    Problem(String),
}

pub trait Cameras {
    /// How things stood at the last look, and a new look begun.
    fn look(&mut self) -> CamerasNow;
    /// Sets a setting by hand, or leaves it to the camera.
    fn set(&mut self, path: &str, setting: Setting, value: i32, auto: bool);
    fn set_extra(&mut self, path: &str, extra: Extra);
    /// Shows one camera's picture, or none. Its light is on meanwhile.
    fn preview(&mut self, path: Option<&str>);
    /// The newest picture of the camera being shown, or why there is
    /// none to be had.
    fn picture(&mut self) -> Result<Option<Picture>, String>;
    /// What is done to the picture on the PC.
    fn effects(&mut self) -> Effects;
    /// Changes it. `Err` (a look's file that can't be used) changes
    /// nothing.
    fn set_effects(&mut self, effects: Effects) -> Result<(), String>;
    /// Why the background blur isn't working, when it is on and isn't.
    fn blur_trouble(&mut self) -> Option<String> {
        None
    }
    /// Called each time a new picture is ready for the page, so the page
    /// shows each one as it comes instead of looking by its own clock
    /// (which shows some twice and misses others).
    fn wake_with(&mut self, _: Waker) {}
}

pub type Waker = std::sync::Arc<dyn Fn() + Send + Sync>;

/// How smoothly the page is showing a camera: the pictures it drew over
/// the last two seconds, and those that came and went undrawn between.
#[derive(Default)]
pub struct Smoothness {
    drawn: std::collections::VecDeque<(std::time::Instant, u64)>,
    last: Option<u64>,
    /// How long the window's slowest draws took, of late.
    slow: std::collections::VecDeque<(std::time::Instant, std::time::Duration)>,
}

impl Smoothness {
    const OVER: std::time::Duration = std::time::Duration::from_secs(2);

    /// The page drew picture `number`.
    pub fn drew(&mut self, number: u64, now: std::time::Instant) {
        let missed = self.last.replace(number).map_or(0, |last| number.saturating_sub(last + 1));
        self.drawn.push_back((now, missed));
        while self.drawn.front().is_some_and(|(at, _)| now.duration_since(*at) > Self::OVER) {
            self.drawn.pop_front();
        }
    }

    /// One draw of the window took this long.
    pub fn took(&mut self, long: std::time::Duration, now: std::time::Instant) {
        self.slow.push_back((now, long));
        while self.slow.front().is_some_and(|(at, _)| now.duration_since(*at) > Self::OVER) {
            self.slow.pop_front();
        }
    }

    /// "60 pictures a second", and how many were missed if any were,
    /// with the window's slowest draw: a draw longer than the time
    /// between two pictures is what misses one.
    pub fn says(&self) -> String {
        let (a_second, missed) = (self.drawn.len() as u64 / Self::OVER.as_secs(), self.drawn.iter().map(|(_, missed)| missed).sum::<u64>());
        let slowest = self.slow.iter().map(|(_, long)| long.as_millis()).max().unwrap_or(0);
        if missed == 0 { format!("{a_second} pictures a second") } else { format!("{a_second} pictures a second, {missed} missed (slowest draw {slowest} ms)") }
    }
}

/// The color look given to the picture.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Look {
    #[default]
    None,
    BuiltIn(breakerbox_camera::effects::BuiltIn),
    /// The user's own `.cube` file, by its path.
    File(String),
}

/// A .png picture read and fitted to a camera's size: it fills the
/// frame, cut at the sides or at top and bottom where its shape
/// differs, and comes as NV12. `None` if it can't be read.
pub fn background_nv12(file: &std::path::Path, wide: u32, high: u32) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(file).ok()?));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut bytes = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut bytes).ok()?;
    let step = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale => 1,
        _ => return None,
    };
    let (has_wide, has_high) = (info.width as usize, info.height as usize);
    if has_wide == 0 || has_high == 0 || wide == 0 || high == 0 {
        return None;
    }
    // The biggest part of the picture with the camera's shape, from its middle.
    let (wide, high) = (wide as usize, high as usize);
    let (part_wide, part_high) = if has_wide * high > has_high * wide { (has_high * wide / high, has_high) } else { (has_wide, has_wide * high / wide) };
    let (left, top) = ((has_wide - part_wide) / 2, (has_high - part_high) / 2);
    let mut rgba = vec![255u8; wide * high * 4];
    for row in 0..high {
        let from_row = top + row * part_high / high;
        for column in 0..wide {
            let from = from_row * info.line_size + (left + column * part_wide / wide) * step;
            let dot = &bytes[from..from + step];
            let colors = if step >= 3 { [dot[0], dot[1], dot[2]] } else { [dot[0]; 3] };
            rgba[(row * wide + column) * 4..(row * wide + column) * 4 + 3].copy_from_slice(&colors);
        }
    }
    let mut nv12 = Vec::new();
    breakerbox_vcam::shared::nv12_from_rgba(&rgba, wide as u32, high as u32, &mut nv12)?;
    Some(nv12)
}

/// What is done to the camera's picture on the PC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effects {
    pub mirror: bool,
    pub flip: bool,
    pub look: Look,
    /// How much of the look, in percent.
    pub strength: u8,
    /// Whether the Camera page opens with the picture showing.
    pub preview: bool,
    /// Whether everything but the person is blurred (NVIDIA's, where
    /// the PC has it), and by how much, in percent.
    pub blur: bool,
    pub blur_strength: u8,
    /// Whether Breakerbox Camera is offered to other programs.
    pub offered: bool,
    /// Whether the plain camera behind it is named "Unfiltered camera" meanwhile.
    pub guard: bool,
    /// The size (720 or 1080 high) Breakerbox Camera gives, and how
    /// many pictures a second it and the preview show (30 or 60).
    pub high: u16,
    pub per_second: u8,
    /// A picture put behind the person in place of the room (a .png
    /// file's path), where the PC has NVIDIA's effects. Empty for none.
    /// Takes the blur's place while it is set.
    pub background: String,
    /// The camera last shown (its path): Breakerbox Camera goes on with
    /// it while the page is closed. Empty for the first there is.
    pub used: String,
}

impl Default for Effects {
    fn default() -> Self {
        Effects { mirror: false, flip: false, look: Look::None, strength: 50, preview: true, blur: false, blur_strength: 50, offered: false, guard: true, high: 1080, per_second: 30, background: String::new(), used: String::new() }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct EffectsOnDisk {
    #[serde(default)]
    mirror: bool,
    #[serde(default)]
    flip: bool,
    /// "", a built-in look's word, or "file:" and a path.
    #[serde(default)]
    look: String,
    #[serde(default)]
    strength: Option<u8>,
    #[serde(default)]
    preview_off: bool,
    #[serde(default)]
    blur: bool,
    #[serde(default)]
    blur_strength: Option<u8>,
    #[serde(default)]
    offered: bool,
    #[serde(default)]
    guard_off: bool,
    #[serde(default)]
    high: Option<u16>,
    #[serde(default)]
    per_second: Option<u8>,
    #[serde(default)]
    background: Option<String>,
    #[serde(default)]
    used: String,
}

impl Effects {
    pub fn turn(&self) -> breakerbox_camera::effects::Turn {
        breakerbox_camera::effects::Turn { mirror: self.mirror, flip: self.flip }
    }

    /// The look's table of colors: none, a built-in one, or the user's
    /// file read afresh. `Err` says why a file can't be used.
    pub fn lut(&self) -> Result<Option<breakerbox_camera::effects::Lut>, String> {
        match &self.look {
            Look::None => Ok(None),
            Look::BuiltIn(look) => Ok(Some(look.lut())),
            Look::File(path) => {
                let text = std::fs::read_to_string(path).map_err(|err| format!("The look's file couldn't be read: {err}."))?;
                breakerbox_camera::effects::Lut::from_cube(&text).map(Some)
            }
        }
    }

    /// The look at its strength, ready to be given to pictures.
    pub fn shaped(&self) -> Result<Option<breakerbox_camera::effects::Shaped>, String> {
        Ok(self.lut()?.map(|lut| breakerbox_camera::effects::Shaped::new(lut, self.strength)))
    }

    /// What Breakerbox Camera gives other programs.
    pub fn format(&self) -> breakerbox_vcam::shared::Format {
        breakerbox_vcam::shared::Format::of(u32::from(self.high), u32::from(self.per_second))
    }

    pub fn load(dir: &std::path::Path) -> Effects {
        let kept: EffectsOnDisk = std::fs::read_to_string(dir.join("camera-effects.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let look = match kept.look.strip_prefix("file:") {
            Some(path) => Look::File(path.to_string()),
            None => breakerbox_camera::effects::BuiltIn::from_key(&kept.look).map_or(Look::None, Look::BuiltIn),
        };
        Effects { mirror: kept.mirror, flip: kept.flip, look, strength: kept.strength.unwrap_or(50).min(100), preview: !kept.preview_off, blur: kept.blur, blur_strength: kept.blur_strength.unwrap_or(50).min(100), offered: kept.offered, guard: !kept.guard_off, high: if kept.high == Some(720) { 720 } else { 1080 }, per_second: if kept.per_second == Some(60) { 60 } else { 30 }, background: kept.background.clone().unwrap_or_default(), used: kept.used }
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &std::path::Path) {
        let look = match &self.look {
            Look::None => String::new(),
            Look::BuiltIn(look) => look.key().to_string(),
            Look::File(path) => format!("file:{path}"),
        };
        let Ok(text) = serde_json::to_string_pretty(&EffectsOnDisk { mirror: self.mirror, flip: self.flip, look, strength: Some(self.strength), preview_off: !self.preview, blur: self.blur, blur_strength: Some(self.blur_strength), offered: self.offered, guard_off: !self.guard, high: Some(self.high), per_second: Some(self.per_second), background: (!self.background.is_empty()).then(|| self.background.clone()), used: self.used.clone() }) else { return };
        let part = dir.join("camera-effects.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("camera-effects.json"));
        }
        crate::changes::ring();
    }
}

/// One picture of a camera being shown. `number` goes up with each.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub path: String,
    pub number: u64,
    pub frame: std::sync::Arc<breakerbox_camera::Frame>,
}

/// About how wide the page's picture is: big enough to fill its place
/// on the page and look sharp, small enough to show sixty a second.
pub const PICTURE_WIDE: u32 = 960;

/// The order settings are shown in: the ones reached for most first.
pub const ORDER: [Setting; 17] = [
    Setting::Zoom,
    Setting::Exposure,
    Setting::Brightness,
    Setting::WhiteBalance,
    Setting::Contrast,
    Setting::Saturation,
    Setting::Sharpness,
    Setting::Focus,
    Setting::Gain,
    Setting::Gamma,
    Setting::Hue,
    Setting::BacklightCompensation,
    Setting::Pan,
    Setting::Tilt,
    Setting::Roll,
    Setting::Iris,
    Setting::ColorEnable,
];

pub fn name_of(setting: Setting) -> &'static str {
    match setting {
        Setting::Brightness => "Brightness",
        Setting::Contrast => "Contrast",
        Setting::Hue => "Hue",
        Setting::Saturation => "Saturation",
        Setting::Sharpness => "Sharpness",
        Setting::Gamma => "Gamma",
        Setting::ColorEnable => "Color",
        Setting::WhiteBalance => "White balance",
        Setting::BacklightCompensation => "Backlight",
        Setting::Gain => "Gain",
        Setting::Pan => "Pan",
        Setting::Tilt => "Tilt",
        Setting::Roll => "Roll",
        Setting::Zoom => "Zoom",
        Setting::Exposure => "Exposure",
        Setting::Iris => "Iris",
        Setting::Focus => "Focus",
    }
}

/// Brightness with exposure left to the camera is how much lighter or
/// darker than its own judgment the picture is made: 128 is "as the
/// camera judges", and 27 steps are one stop (twice or half the light).
pub const EXPOSURE_AS_JUDGED: i32 = 128;

/// That, in stops, as it is shown: "+0.0", "-2.1".
pub fn stops(brightness: i32) -> String {
    format!("{:+.1}", f64::from(brightness - EXPOSURE_AS_JUDGED) / 27.0)
}

/// What the user set on each camera here, kept (camera-settings.json)
/// and given back to the camera each time it is opened: a camera forgets
/// when it loses power, and its maker's own program sets its own.
#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq)]
pub struct KeptSettings {
    /// By the camera's path, in lower case.
    #[serde(default)]
    cameras: std::collections::BTreeMap<String, KeptCamera>,
}

#[derive(serde::Serialize, serde::Deserialize, Default, Clone, Debug, PartialEq)]
struct KeptCamera {
    /// By the setting's name: the value, and whether it is left to the
    /// camera.
    #[serde(default)]
    settings: std::collections::BTreeMap<String, (i32, bool)>,
    #[serde(default)]
    anti_flicker: Option<u8>,
    #[serde(default)]
    noise_reduction: Option<bool>,
    #[serde(default)]
    metering: Option<u8>,
}

impl KeptSettings {
    pub fn load(dir: &std::path::Path) -> KeptSettings {
        std::fs::read_to_string(dir.join("camera-settings.json")).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &std::path::Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("camera-settings.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("camera-settings.json"));
        }
        crate::changes::ring();
    }

    pub fn set(&mut self, path: &str, setting: Setting, value: i32, auto: bool) {
        self.cameras.entry(path.to_lowercase()).or_default().settings.insert(format!("{setting:?}"), (value, auto));
    }

    pub fn set_extra(&mut self, path: &str, extra: Extra) {
        let camera = self.cameras.entry(path.to_lowercase()).or_default();
        match extra {
            Extra::AntiFlicker(value) => camera.anti_flicker = Some(value),
            Extra::NoiseReduction(on) => camera.noise_reduction = Some(on),
            Extra::Metering(value) => camera.metering = Some(value),
        }
    }

    /// Everything kept for one camera, as things to set on it.
    pub fn of(&self, path: &str) -> (Vec<(Setting, i32, bool)>, Vec<Extra>) {
        let Some(camera) = self.cameras.get(&path.to_lowercase()) else { return (Vec::new(), Vec::new()) };
        let settings = Setting::ALL.iter().filter_map(|setting| camera.settings.get(&format!("{setting:?}")).map(|(value, auto)| (*setting, *value, *auto))).collect();
        let extras = [camera.anti_flicker.map(Extra::AntiFlicker), camera.noise_reduction.map(Extra::NoiseReduction), camera.metering.map(Extra::Metering)].into_iter().flatten().collect();
        (settings, extras)
    }
}

/// A value as it is shown. Windows counts exposure in halvings of a
/// second (-5 is 1/32 s); white balance is in kelvin.
pub fn shown(setting: Setting, value: i32) -> String {
    match setting {
        Setting::Exposure if value < 0 => format!("1/{} s", 1u32 << value.unsigned_abs().min(20)),
        Setting::Exposure => format!("{} s", 1u32 << (value as u32).min(20)),
        Setting::WhiteBalance => format!("{value} K"),
        _ => value.to_string(),
    }
}

/// The one set of cameras, kept for as long as the program runs and
/// lent to each window in turn.
pub struct Lent(pub std::rc::Rc<std::cell::RefCell<Box<dyn Cameras>>>);

impl Cameras for Lent {
    fn look(&mut self) -> CamerasNow {
        self.0.borrow_mut().look()
    }
    fn set(&mut self, path: &str, setting: Setting, value: i32, auto: bool) {
        self.0.borrow_mut().set(path, setting, value, auto)
    }
    fn set_extra(&mut self, path: &str, extra: Extra) {
        self.0.borrow_mut().set_extra(path, extra)
    }
    fn preview(&mut self, path: Option<&str>) {
        self.0.borrow_mut().preview(path)
    }
    fn picture(&mut self) -> Result<Option<Picture>, String> {
        self.0.borrow_mut().picture()
    }
    fn effects(&mut self) -> Effects {
        self.0.borrow_mut().effects()
    }
    fn set_effects(&mut self, effects: Effects) -> Result<(), String> {
        self.0.borrow_mut().set_effects(effects)
    }
    fn blur_trouble(&mut self) -> Option<String> {
        self.0.borrow_mut().blur_trouble()
    }
    fn wake_with(&mut self, waker: Waker) {
        self.0.borrow_mut().wake_with(waker)
    }
}

/// The phones added, as the page lists them.
fn phones() -> Vec<CameraNow> {
    crate::phone::all().into_iter().map(|phone| CameraNow { path: phone.key(), name: phone.name, settings: Vec::new(), extras: Extras::default() }).collect()
}

/// No cameras at all: what a test run has.
pub struct NoCameras;

impl Cameras for NoCameras {
    fn look(&mut self) -> CamerasNow {
        CamerasNow::Found(Vec::new())
    }
    fn set(&mut self, _: &str, _: Setting, _: i32, _: bool) {}
    fn set_extra(&mut self, _: &str, _: Extra) {}
    fn preview(&mut self, _: Option<&str>) {}
    fn picture(&mut self) -> Result<Option<Picture>, String> {
        Ok(None)
    }
    fn effects(&mut self) -> Effects {
        Effects::default()
    }
    fn set_effects(&mut self, _: Effects) -> Result<(), String> {
        Ok(())
    }
}

/// A made-up camera with the Facecam's settings, for pictures and tests.
/// What it is set to, it then shows. The second part is the camera
/// whose picture is being shown, if any.
#[cfg_attr(not(debug_assertions), allow(dead_code, reason = "the last part counts pictures for the videos, which only a test build makes"))]
pub struct Sample(pub CamerasNow, pub Option<String>, pub Effects, pub u64);

impl Default for Sample {
    fn default() -> Self {
        let range = |lowest, highest, step, usual, can_auto| Range { lowest, highest, step, usual, can_auto, now: usual, auto: can_auto };
        Sample(CamerasNow::Found(vec![CameraNow {
            name: "Elgato Facecam".into(),
            path: "sample".into(),
            settings: vec![
                (Setting::Brightness, range(0, 255, 1, 40, false)),
                (Setting::Contrast, range(0, 10, 1, 5, false)),
                (Setting::Saturation, range(0, 63, 1, 32, false)),
                (Setting::Sharpness, range(0, 4, 1, 2, false)),
                (Setting::WhiteBalance, range(2800, 12500, 100, 5000, true)),
                (Setting::Zoom, range(1, 31, 1, 1, false)),
                (Setting::Exposure, range(-13, -2, 1, -5, true)),
            ],
            extras: Extras { anti_flicker: Some(2), noise_reduction: Some(true), metering: Some(1) },
        }]), None, Effects::default(), 0)
    }
}

impl Cameras for Sample {
    fn look(&mut self) -> CamerasNow {
        match self.0.clone() {
            CamerasNow::Found(cameras) => CamerasNow::Found(cameras.into_iter().chain(phones()).collect()),
            other => other,
        }
    }
    fn set(&mut self, path: &str, setting: Setting, value: i32, auto: bool) {
        let CamerasNow::Found(cameras) = &mut self.0 else { return };
        for (_, range) in cameras.iter_mut().filter(|camera| camera.path == path).flat_map(|camera| camera.settings.iter_mut()).filter(|(has, _)| *has == setting) {
            (range.now, range.auto) = (range.fitted(value), auto && range.can_auto);
        }
    }
    fn set_extra(&mut self, path: &str, extra: Extra) {
        let CamerasNow::Found(cameras) = &mut self.0 else { return };
        for camera in cameras.iter_mut().filter(|camera| camera.path == path) {
            camera.extras = camera.extras.with(extra);
        }
    }
    fn preview(&mut self, path: Option<&str>) {
        self.1 = path.map(str::to_string);
    }
    /// A made-up picture: light from one corner to the other.
    fn picture(&mut self) -> Result<Option<Picture>, String> {
        let Some(path) = self.1.clone() else { return Ok(None) };
        // A film has a picture of its own: `plain.rgba` and `blurred.rgba`, 1280 by 720.
        #[cfg(debug_assertions)]
        if let Some(rgba) = std::env::var_os("BREAKERBOX_FILM_CAMERA").and_then(|folder| std::fs::read(std::path::Path::new(&folder).join(if self.2.blur { "blurred.rgba" } else { "plain.rgba" })).ok()).filter(|rgba| rgba.len() == 1280 * 720 * 4) {
            let mut frame = breakerbox_camera::Frame { width: 1280, height: 720, rgba };
            breakerbox_camera::effects::apply(&mut frame, self.2.turn(), self.2.shaped().ok().flatten().as_ref());
            // Thirty new ones a second, as a camera gives.
            self.3 = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |since| since.as_millis() as u64 * 3 / 100);
            return Ok(Some(Picture { path, number: self.3, frame: std::sync::Arc::new(frame) }));
        }
        let (wide, high) = (64u32, 36u32);
        let rgba = (0..high).flat_map(|row| (0..wide).flat_map(move |dot| [(dot * 3) as u8, (row * 5) as u8, 120, 255])).collect();
        let mut frame = breakerbox_camera::Frame { width: wide, height: high, rgba };
        breakerbox_camera::effects::apply(&mut frame, self.2.turn(), self.2.shaped().ok().flatten().as_ref());
        Ok(Some(Picture { path, number: 1, frame: std::sync::Arc::new(frame) }))
    }
    fn effects(&mut self) -> Effects {
        self.2.clone()
    }
    fn set_effects(&mut self, effects: Effects) -> Result<(), String> {
        effects.lut()?;
        self.2 = effects;
        Ok(())
    }
}

#[cfg(windows)]
pub use real::open;

#[cfg(windows)]
mod real {
    use super::{CameraNow, Cameras, CamerasNow, Effects, Extra, Extras, PICTURE_WIDE, Picture};
    use breakerbox_camera::effects::{Shaped, apply};
    use crate::phone::{Watch, is_phone};
    use breakerbox_vcam::feed::Feed;
    use breakerbox_vcam::shared::{looks_whole_range, nv12_from_rgba, nv12_to_tv_range, nv12_turned};
    use std::sync::atomic::{AtomicBool, Ordering};
    use breakerbox_camera::{ANTI_FLICKER, Camera, GUID, Setting, Taken, cameras, facecam};
    use breakerbox_core::{Kind, Maker};
    use breakerbox_devices::{Lister, WindowsLister, holder};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::mpsc::{self, RecvTimeoutError, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    /// How often the thread looks up when nothing is asked of it.
    const TICK: Duration = Duration::from_millis(400);
    /// A program counts as using Breakerbox Camera for this long after
    /// it last asked for a picture.
    const STILL_WANTED: Duration = Duration::from_secs(2);
    /// A camera is let go this long after the page last asked.
    const LET_GO_AFTER: Duration = Duration::from_secs(5);
    /// Every setting is read afresh at most this often while the page is
    /// open: each one takes the camera some tens of milliseconds to
    /// answer. What was just set is read back at once.
    const READ_ALL_EVERY: Duration = Duration::from_secs(3);
    /// How long a camera is given to wake.
    const WAKE_WITHIN: Duration = Duration::from_millis(1500);

    enum Ask {
        Look,
        Set(String, Setting, i32, bool),
        Extra(String, Extra),
        Preview(Option<String>),
    }

    /// The newest picture, or why there is none.
    type Shown = Arc<Mutex<Result<Option<Picture>, String>>>;

    /// What is done to each picture, with the look's colors worked out.
    type Shaping = Arc<Mutex<(Effects, Option<Arc<Shaped>>)>>;

    pub struct Real {
        asks: Sender<Ask>,
        now: Arc<Mutex<CamerasNow>>,
        shown: Shown,
        blur_trouble: Arc<Mutex<Option<String>>>,
        shaping: Shaping,
        dir: std::path::PathBuf,
        waker: Arc<Mutex<Option<super::Waker>>>,
    }

    impl Cameras for Real {
        fn look(&mut self) -> CamerasNow {
            let _ = self.asks.send(Ask::Look);
            self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
        }
        fn set(&mut self, path: &str, setting: Setting, value: i32, auto: bool) {
            let _ = self.asks.send(Ask::Set(path.to_string(), setting, value, auto));
        }
        fn set_extra(&mut self, path: &str, extra: Extra) {
            let _ = self.asks.send(Ask::Extra(path.to_string(), extra));
        }
        fn preview(&mut self, path: Option<&str>) {
            let _ = self.asks.send(Ask::Preview(path.map(str::to_string)));
        }
        fn picture(&mut self) -> Result<Option<Picture>, String> {
            let mut shown = self.shown.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            // Why there is none is said once: the next try starts clean.
            if shown.is_err() { std::mem::replace(&mut *shown, Ok(None)) } else { shown.clone() }
        }
        fn effects(&mut self) -> Effects {
            self.shaping.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0.clone()
        }
        fn blur_trouble(&mut self) -> Option<String> {
            self.blur_trouble.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
        }
        fn wake_with(&mut self, waker: super::Waker) {
            *self.waker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(waker);
        }
        fn set_effects(&mut self, effects: Effects) -> Result<(), String> {
            let shaped = effects.shaped()?.map(Arc::new);
            effects.save(&self.dir);
            *self.shaping.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = (effects, shaped);
            Ok(())
        }
    }

    /// A camera that is open, and what was found out about it when it
    /// was opened: asking a camera for what it hasn't got, or which of
    /// its parts is which, takes time, so it is asked once.
    struct Opened {
        camera: Camera,
        /// Found out the first time the page asks: not needed (and not
        /// waited for) when only the picture is wanted.
        known: std::cell::OnceCell<Known>,
    }

    /// How often a picture that won't start is tried again, with the
    /// camera opened afresh, before the page says so.
    const START_TRIES: u32 = 3;

    struct Known {
        has: Vec<Setting>,
        flicker: bool,
        /// The Facecam's own part, where this camera is one.
        part: Option<u32>,
    }

    impl Opened {
        fn new(camera: Camera) -> Opened {
            Opened { camera, known: std::cell::OnceCell::new() }
        }

        fn known(&self) -> &Known {
            self.known.get_or_init(|| {
                let camera = &self.camera;
                let has = super::ORDER.iter().copied().filter(|setting| camera.range(*setting).is_some()).collect();
                let flicker = camera.raw_picture(ANTI_FLICKER).is_ok();
                let part = facecam::is(&camera.path).then(|| camera.own_part(GUID::from_u128(facecam::OWN), facecam::NOISE_REDUCTION)).flatten();
                Known { has, flicker, part }
            })
        }

        fn extras(&self) -> Extras {
            let own = GUID::from_u128(facecam::OWN);
            let byte = |part: u32, number: u32| self.camera.part_value(part, own, number, 1).ok().and_then(|value| value.first().copied());
            Extras {
                anti_flicker: self.known().flicker.then(|| self.camera.raw_picture(ANTI_FLICKER).ok()).flatten().map(|range| range.now.clamp(0, 2) as u8),
                noise_reduction: self.known().part.and_then(|part| byte(part, facecam::NOISE_REDUCTION)).map(|value| value != 0),
                metering: self.known().part.and_then(|part| byte(part, facecam::METERING)),
            }
        }

        fn set_extra(&self, extra: Extra) {
            let own = GUID::from_u128(facecam::OWN);
            let _ = match (extra, self.known().part) {
                (Extra::AntiFlicker(value), _) if self.known().flicker => self.camera.set_raw_picture(ANTI_FLICKER, value.min(2) as i32),
                (Extra::NoiseReduction(on), Some(part)) => self.camera.set_part_value(part, own, facecam::NOISE_REDUCTION, &[on as u8]),
                // Only the two ways of metering there are: nothing else
                // is ever written there.
                (Extra::Metering(value), Some(part)) if value == 1 || value == 2 => self.camera.set_part_value(part, own, facecam::METERING, &[value]),
                _ => Ok(()),
            };
        }

        fn now(&self) -> CameraNow {
            CameraNow {
                // The name the user knows it by, not "Unfiltered camera (…)".
                name: crate::guard::after_our_camera_name(&self.camera.name).and_then(|rest| rest.strip_prefix(" (")?.strip_suffix(')')).unwrap_or(&self.camera.name).to_string(),
                path: self.camera.path.clone(),
                settings: self.known().has.iter().filter_map(|setting| Some((*setting, self.camera.range(*setting)?))).collect(),
                extras: self.extras(),
            }
        }
    }

    /// The background effect as the picture thread keeps it: set up, or why it
    /// couldn't be (not tried again until the blur is switched off and
    /// on).
    enum Blurring {
        Off,
        Ready(breakerbox_camera::behind::Behind),
        Failed,
    }

    impl Blurring {
        /// The blur, ready for pictures of this size, when it is
        /// switched on and can be had. `trouble` is told why not, and
        /// that all is well again.
        fn ready(&mut self, on: bool, size: (u32, u32), trouble: &dyn Fn(Option<String>)) -> Option<&mut breakerbox_camera::behind::Behind> {
            if !on {
                if !matches!(self, Blurring::Off) {
                    *self = Blurring::Off;
                    // NVIDIA's own libraries keep some 400 MB after the
                    // model is let go of (measured 2026-12-25): what
                    // isn't used any more goes back to Windows.
                    crate::platform::hand_back_memory();
                    crate::platform::hand_back_effect_memory();
                    trouble(None);
                }
                return None;
            }
            if matches!(self, Blurring::Off) || matches!(self, Blurring::Ready(blur) if blur.size() != size) {
                crate::platform::effect_starts();
                *self = match breakerbox_camera::behind::Behind::new(size.0, size.1) {
                    Ok(blur) => Blurring::Ready(blur),
                    Err(why) => {
                        trouble(Some(why));
                        Blurring::Failed
                    }
                };
            }
            match self {
                Blurring::Ready(blur) => Some(blur),
                _ => None,
            }
        }
    }

    /// Kept by the closure that the picture thread runs.
    struct OnPictureThread(Blurring);
    // SAFETY: NVIDIA's blur is made, used and let go of on the picture
    // thread alone: the closure holding this is handed to that thread
    // before its first call, and dropped there.
    unsafe impl Send for OnPictureThread {}

    /// The cameras' settings, looked at on a thread of their own. The
    /// thread ends when the window that asks is gone.
    /// What the camera is being read for: which camera, how wide and how
    /// smooth, and whether the pictures go to Breakerbox Camera.
    type Reading = (String, u32, u32, bool);

    /// What a picture is being read from, for as long as this is kept.
    struct Source {
        _camera: Option<breakerbox_camera::Preview>,
        phone: Option<Watch>,
    }

    /// The cameras' settings and pictures, looked after on a thread of
    /// their own for as long as the program runs: for the Camera page
    /// while it is open, and for Breakerbox Camera while a program is
    /// using it. One reading of the camera serves both.
    pub fn open(dir: std::path::PathBuf) -> Box<dyn Cameras> {
        crate::phone::load(&dir);
        // A look's file that has gone since: the picture goes without.
        let kept = Effects::load(&dir);
        let shaped = kept.shaped().ok().flatten().map(Arc::new);
        let shaping: Shaping = Arc::new(Mutex::new((kept, shaped)));
        let shapes = shaping.clone();
        let blur_trouble: Arc<Mutex<Option<String>>> = Arc::default();
        let troubles = blur_trouble.clone();
        let waker: Arc<Mutex<Option<super::Waker>>> = Arc::default();
        let wakes = waker.clone();
        let (asks, asked) = mpsc::channel::<Ask>();
        let now = Arc::new(Mutex::new(CamerasNow::Looking));
        let told = now.clone();
        let shown: Shown = Arc::new(Mutex::new(Ok(None)));
        let pictures = shown.clone();
        let settings_dir = dir.clone();
        std::thread::spawn(move || {
            let tell = |state: CamerasNow| *told.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
            let mut kept = super::KeptSettings::load(&settings_dir);
            let mut open: Option<Vec<Opened>> = None;
            // A picture that wouldn't start: the camera is opened afresh
            // and asked again before the page is told. Another program
            // that had the camera (its maker's, say) can leave the opened
            // one shut.
            let (mut reopen, mut failed_starts) = (false, 0u32);
            // Cameras that were given time to wake and had no settings: not
            // waited for again. A phone app's own webcam is one: its picture
            // is there to show all the same.
            let mut nothing_to_set: BTreeSet<String> = BTreeSet::new();
            // What the cameras last said, and when all of it was read.
            let mut said: Option<(Vec<CameraNow>, Instant)> = None;
            // The camera whose picture the page wants, and what is being
            // read. Declared after the cameras, so it is let go first.
            let mut wanted: Option<String> = None;
            let mut showing: Option<(Reading, Source)> = None;
            // A phone that gave up is tried again after this, while a program waits for it.
            let mut phone_again: Option<Instant> = None;
            let show = |state: Result<Option<Picture>, String>| *pictures.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = state;
            // When the page last asked for anything, and whether it is
            // watching (the picture thread goes by this).
            // With Breakerbox Camera on, the cameras are looked over once
            // at the start, so the first program to use it waits less.
            let warm = shapes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0.offered;
            let mut looked: Option<Instant> = warm.then(Instant::now);
            let watched = Arc::new(AtomicBool::new(false));
            // Breakerbox Camera's picture block, how many pictures
            // programs had asked it for at the last look, and when that
            // last went up.
            let mut feed: Option<Arc<Feed>> = None;
            let mut asked_for: Option<(u32, Instant)> = None;
            // The plain camera behind Breakerbox Camera, once known; when
            // it was last seen to; and who was on it at the look before.
            let mut raw: Option<String> = None;
            let (mut guarded, mut on_raw) = (None::<Instant>, Vec::<String>::new());
            if !warm {
                crate::guard::give_cameras_back(&settings_dir, None);
            }
            // Whether a picture was being read at the last round, and
            // when to hand unused memory back after one stopped.
            let (mut was_showing, mut hand_back) = (false, None::<Instant>);
            loop {
                let first = match asked.recv_timeout(TICK) {
                    Ok(ask) => Some(ask),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // A picture that stopped leaves a good deal behind (the
                // background model's libraries above all): given back a
                // moment later, once everything has been let go of.
                if std::mem::replace(&mut was_showing, showing.is_some()) && showing.is_none() {
                    hand_back = Some(Instant::now() + Duration::from_secs(2));
                }
                if hand_back.is_some_and(|at| at <= Instant::now()) {
                    hand_back = None;
                    crate::platform::hand_back_memory();
                    crate::platform::hand_back_effect_memory();
                }
                if first.is_some() {
                    looked = Some(Instant::now());
                }
                // Everything asked meanwhile, the last word on each
                // setting only: a dragged slider asks many times.
                let mut sets: BTreeMap<(String, Setting), (i32, bool)> = BTreeMap::new();
                let mut extra_sets: Vec<(String, Extra)> = Vec::new();
                let mut newly_kept = false;
                for ask in first.into_iter().chain(asked.try_iter()) {
                    match ask {
                        Ask::Set(path, setting, value, auto) => {
                            kept.set(&path, setting, value, auto);
                            newly_kept = true;
                            sets.insert((path, setting), (value, auto));
                        }
                        Ask::Extra(path, extra) => {
                            kept.set_extra(&path, extra);
                            newly_kept = true;
                            extra_sets.push((path, extra));
                        }
                        Ask::Preview(path) => wanted = path,
                        Ask::Look => {}
                    }
                }
                if newly_kept {
                    kept.save(&settings_dir);
                }
                let watching = looked.is_some_and(|at| at.elapsed() < LET_GO_AFTER);
                watched.store(watching, Ordering::SeqCst);
                if !watching {
                    wanted = None;
                }
                // Is a program using Breakerbox Camera? It says so by
                // asking for pictures.
                let effects = shapes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0.clone();
                let sending = asked_for.is_some_and(|(_, at)| at.elapsed() < STILL_WANTED);
                if !effects.offered {
                    (feed, asked_for) = (None, None);
                } else if feed.is_none() || !sending {
                    // Looked for afresh while idle: Windows makes a new
                    // block when it starts the camera again.
                    feed = Feed::open().map(Arc::new);
                }
                if let Some(feed) = &feed {
                    let asks = feed.asks();
                    match asked_for {
                        Some((before, _)) if before == asks => {}
                        // The first look only notes where it stands.
                        None => asked_for = Some((asks, Instant::now() - STILL_WANTED)),
                        Some(_) => asked_for = Some((asks, Instant::now())),
                    }
                }
                let sending = feed.is_some() && asked_for.is_some_and(|(_, at)| at.elapsed() < STILL_WANTED);
                // Every two seconds: the plain camera is named for what it
                // is while Breakerbox Camera is on, and who uses it all
                // the same is noted.
                if let Some((reading, _)) = showing.as_ref().filter(|(reading, _)| !is_phone(&reading.0)) {
                    raw = Some(reading.0.clone());
                } else if let (None, Some(first)) = (&raw, open.as_ref().and_then(|cameras| cameras.first())) {
                    raw = Some(first.camera.path.clone());
                }
                if raw.is_some() && guarded.is_none_or(|at| at.elapsed() >= Duration::from_secs(2)) {
                    guarded = Some(Instant::now());
                    let guard = effects.offered && effects.guard;
                    crate::guard::give_cameras_back(&settings_dir, raw.as_deref().filter(|_| guard));
                    if let Some(raw) = raw.as_deref().filter(|_| guard) {
                        crate::guard::name_camera(&settings_dir, raw);
                    }
                    // Windows says who uses a camera, not which: with nobody
                    // on Breakerbox Camera, it is the plain one. Two looks in
                    // a row, as a program takes a moment to start on Breakerbox's.
                    let now = if guard && !sending { crate::guard::using_a_camera().unwrap_or_default() } else { Vec::new() };
                    crate::guard::set_on_raw_camera(now.iter().filter(|name| on_raw.contains(name)).cloned().collect());
                    on_raw = now;
                }
                if !watching && !sending {
                    // Nobody is looking: the cameras may sleep.
                    if showing.is_some() || open.is_some() {
                        showing = None;
                        show(Ok(None));
                        open = None;
                        said = None;
                    }
                    continue;
                }
                if let Some(app) = holder(Maker::Elgato, Kind::Camera, &WindowsLister.running()) {
                    (showing, wanted) = (None, None);
                    show(Ok(None));
                    open = None;
                    said = None;
                    tell(CamerasNow::Paused(app.to_string()));
                    continue;
                }
                if std::mem::take(&mut reopen) {
                    open = None;
                }
                if open.is_none() {
                    match cameras() {
                        Ok(found) => {
                            let (mut opened, mut plain) = (Vec::new(), Vec::new());
                            for camera in found {
                                // Breakerbox's own camera is not one to read.
                                if camera.name.starts_with(breakerbox_vcam::shared::CAMERA_NAME) {
                                    continue;
                                }
                                if nothing_to_set.contains(&camera.path) {
                                    plain.push(Opened::new(camera));
                                } else if camera.wait_until_awake(WAKE_WITHIN) {
                                    // What the user set here before is given
                                    // back: the camera may have lost it, or
                                    // its maker's program set its own.
                                    let opened_camera = Opened::new(camera);
                                    let (settings, extras) = kept.of(&opened_camera.camera.path);
                                    for (setting, value, auto) in settings {
                                        if let Some(range) = opened_camera.camera.range(setting)
                                            && (range.now, range.auto) != (range.fitted(value), auto && range.can_auto)
                                        {
                                            let _ = opened_camera.camera.set(setting, range.fitted(value), auto && range.can_auto);
                                        }
                                    }
                                    for extra in extras {
                                        opened_camera.set_extra(extra);
                                    }
                                    opened.push(opened_camera);
                                } else {
                                    nothing_to_set.insert(camera.path.clone());
                                    plain.push(Opened::new(camera));
                                }
                            }
                            // The ones with settings first: without a choice, the first is used.
                            opened.extend(plain);
                            open = Some(opened);
                        }
                        Err(why) => {
                            tell(CamerasNow::Problem(why));
                            continue;
                        }
                    }
                }
                let Some(cameras) = open.as_ref() else { continue };
                let phones = crate::phone::all();
                if let Some(why) = showing.as_ref().and_then(|(_, source)| source.phone.as_ref()?.over()) {
                    showing = None;
                    show(Err(why));
                    if !sending {
                        wanted = None;
                    }
                    phone_again = Some(Instant::now() + Duration::from_secs(3));
                }
                // What to read now: for Breakerbox Camera at its full
                // size (the page's picture is cut from the same), or
                // small for the page alone, or nothing.
                let per_second = u32::from(effects.per_second);
                let reading: Option<Reading> = if sending {
                    wanted.clone().or_else(|| {
                        let mut there = cameras.iter().map(|opened| opened.camera.path.clone()).chain(phones.iter().map(|phone| phone.key()));
                        let first = there.clone().next();
                        there.find(|path| *path == effects.used).or(first)
                    }).map(|path| (path, effects.format().wide, per_second, true))
                } else {
                    // Read at the camera's full chosen size, and made
                    // smaller with care: a camera's own small sizes
                    // look poor.
                    wanted.clone().map(|path| (path, effects.format().wide, per_second, false))
                };
                let waits = sending && phone_again.is_some_and(|at| at > Instant::now()) && reading.as_ref().is_some_and(|reading| is_phone(&reading.0));
                if !waits && showing.as_ref().map(|(reading, _)| reading) != reading.as_ref() {
                    showing = None;
                    show(Ok(None));
                    if let Some(reading) = reading {
                        let (path, wide, per_second, out) = reading.clone();
                        let started = {
                            let from = path.clone();
                            let (pictures, shapes, troubles, watched, wakes) = (pictures.clone(), shapes.clone(), troubles.clone(), watched.clone(), wakes.clone());
                            let feed = feed.clone().filter(|_| out);
                            let mut blurring = OnPictureThread(Blurring::Off);
                            let (mut number, mut nv12, mut back, mut whole_range) = (0u64, Vec::new(), Vec::new(), false);
                            // The picture put behind the person, fitted to the camera's own size: which file, and the picture.
                            let mut behind: Option<(String, u32, u32, Vec<u8>)> = None;
                            let mut sink = move |taken: Taken<'_>| {
                                // The camera's own kind of picture, always:
                                // its colors are then read one way, here.
                                // The whole keeper is taken in, not the blur
                                // inside it: it is what may change threads.
                                let blurring = &mut blurring;
                                let Taken::Nv12 { bytes, wide, high, colors } = taken else { return };
                                let (effects, shaped) = shapes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                                let trouble = |why: Option<String>| *troubles.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = why;
                                let strength = f32::from(effects.blur_strength.min(100)) / 100.0;
                                nv12.clear();
                                nv12.extend_from_slice(bytes);
                                // Handed on the way programs expect a camera's
                                // picture: darks and lights inside the TV
                                // range. Some cameras say they keep to it and
                                // don't: their darkest dots tell.
                                whole_range = whole_range || colors.full || looks_whole_range(&nv12[..((wide * high) as usize).min(nv12.len())]);
                                if whole_range {
                                    nv12_to_tv_range(&mut nv12, wide, high);
                                }
                                let colors = breakerbox_camera::Yuv { full: false, hd: colors.hd };
                                // The blur first, on the picture as the camera gave it.
                                let replace = !effects.background.is_empty();
                                if replace && behind.as_ref().is_none_or(|(file, has_wide, has_high, _)| *file != effects.background || (*has_wide, *has_high) != (wide, high)) {
                                    behind = Some((effects.background.clone(), wide, high, super::background_nv12(std::path::Path::new(&effects.background), wide, high).unwrap_or_default()));
                                }
                                if let Some(blur) = blurring.0.ready(effects.blur || replace, (wide, high), &trouble) {
                                    let done = match behind.as_ref().filter(|(_, _, _, picture)| replace && !picture.is_empty()) {
                                        Some((_, _, _, picture)) => blur.replace(&mut nv12, wide, high, picture),
                                        // A picture that can't be read: the room is left as it is.
                                        None if replace => Ok(()),
                                        None => blur.blur(&mut nv12, wide, high, strength),
                                    };
                                    if let Err(why) = done {
                                        trouble(Some(why));
                                        blurring.0 = Blurring::Failed;
                                    }
                                }
                                let to_page = feed.is_none() || watched.load(Ordering::SeqCst);
                                let small = match shaped.as_deref() {
                                    // No look: turned where it lies, sent
                                    // on, and a small one cut for the page.
                                    None => {
                                        nv12_turned(&mut nv12, wide, high, effects.mirror, effects.flip);
                                        if let Some(feed) = &feed {
                                            feed.write(wide, high, &nv12);
                                        }
                                        to_page.then(|| breakerbox_camera::Frame::small_from_nv12(&nv12, wide, high, PICTURE_WIDE, colors)).flatten()
                                    }
                                    // A look works on red, green and blue:
                                    // there and back, which costs more.
                                    Some(look) => {
                                        let Some(mut frame) = breakerbox_camera::Frame::small_from_nv12(&nv12, wide, high, wide, colors) else { return };
                                        apply(&mut frame, effects.turn(), Some(look));
                                        if let Some(feed) = &feed
                                            && let Some((wide, high)) = nv12_from_rgba(&frame.rgba, frame.width, frame.height, &mut back)
                                        {
                                            feed.write(wide, high, &back);
                                        }
                                        to_page.then(|| if frame.width > PICTURE_WIDE { frame.shrunk(PICTURE_WIDE) } else { frame })
                                    }
                                };
                                if let Some(frame) = small {
                                    number += 1;
                                    *pictures.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Ok(Some(Picture { path: path.clone(), number, frame: Arc::new(frame) }));
                                    let wake = wakes.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
                                    if let Some(wake) = wake {
                                        wake();
                                    }
                                }
                            };
                            if let Some(phone) = phones.iter().find(|phone| phone.key() == from) {
                                let mut nv12 = Vec::new();
                                let watch = Watch::start(phone.clone(), (wide, wide * 9 / 16), move |wide, high, rgba| {
                                    if let Some((wide, high)) = nv12_from_rgba(rgba, wide, high, &mut nv12) {
                                        sink(Taken::Nv12 { bytes: &nv12, wide, high, colors: breakerbox_camera::Yuv { full: false, hd: false } });
                                    }
                                });
                                Ok(Source { _camera: None, phone: Some(watch) })
                            } else {
                                match cameras.iter().find(|opened| opened.camera.path == from) {
                                    Some(opened) => opened.camera.preview_as(true, wide, per_second, sink).map(|preview| Source { _camera: Some(preview), phone: None }),
                                    None => Err("That camera isn't there any more.".to_string()),
                                }
                            }
                        };
                        match started {
                            Ok(preview) => {
                                failed_starts = 0;
                                showing = Some((reading, preview));
                            }
                            Err(_) if failed_starts < START_TRIES => {
                                failed_starts += 1;
                                reopen = true;
                            }
                            Err(why) => {
                                failed_starts = 0;
                                wanted = None;
                                show(Err(why));
                            }
                        }
                    }
                }
                if !watching {
                    continue;
                }
                let changed = !extra_sets.is_empty();
                for ((path, setting), (value, auto)) in sets {
                    if let Some(opened) = cameras.iter().find(|opened| opened.camera.path == path)
                        && let Some(range) = opened.camera.range(setting)
                    {
                        let _ = opened.camera.set(setting, range.fitted(value), auto && range.can_auto);
                        // Read back at once, into what was last said.
                        if let Some((known, _)) = said.as_mut()
                            && let Some(slot) = known.iter_mut().filter(|camera| camera.path == path).flat_map(|camera| camera.settings.iter_mut()).find(|(has, _)| *has == setting)
                            && let Some(now) = opened.camera.range(setting)
                        {
                            slot.1 = now;
                        }
                    }
                }
                for (path, extra) in extra_sets {
                    if let Some(opened) = cameras.iter().find(|opened| opened.camera.path == path) {
                        opened.set_extra(extra);
                    }
                }
                if changed || said.as_ref().is_none_or(|(_, at)| at.elapsed() >= READ_ALL_EVERY) {
                    said = Some((cameras.iter().map(Opened::now).collect(), Instant::now()));
                }
                if let Some((known, _)) = &said {
                    tell(CamerasNow::Found(known.iter().cloned().chain(super::phones()).collect()));
                }
            }
        });
        Box::new(Real { asks, now, shown, blur_trouble, shaping, dir, waker })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_background_picture_is_fitted_to_the_cameras_size_from_its_middle() {
        // Six dots by two: black at the sides, white in the middle four.
        let file = std::env::temp_dir().join(format!("breakerbox-background-{}.png", std::process::id()));
        {
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(&file).expect("a file")), 6, 2);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("a header");
            let row: Vec<u8> = [0u8, 255, 255, 255, 255, 0].iter().flat_map(|light| [*light; 3]).collect();
            writer.write_image_data(&[row.clone(), row].concat()).expect("written");
        }
        // A camera four by four: the picture's middle four columns, as tall as it goes.
        let nv12 = super::background_nv12(&file, 4, 4).expect("read");
        assert_eq!(nv12.len(), 4 * 4 * 3 / 2);
        assert!(nv12[..16].iter().all(|light| *light >= 230), "the black sides are cut away: {:?}", &nv12[..16]);
        // One two by eight: the whole width, the black sides with it.
        let nv12 = super::background_nv12(&file, 6, 2).expect("read");
        assert!(nv12[0] <= 20 && nv12[1] >= 230 && nv12[5] <= 20, "{:?}", &nv12[..6]);
        assert!(super::background_nv12(std::path::Path::new("no such file.png"), 4, 4).is_none());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn the_pictures_effects_are_there_again_after_a_restart_and_a_bad_look_is_refused() {
        use breakerbox_camera::effects::BuiltIn;
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-camera-effects-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Effects::load(&dir), Effects::default());
        assert_eq!((Effects::default().preview, Effects::default().blur, Effects::default().strength), (true, false, 50));
        let chosen = Effects { mirror: true, flip: false, look: Look::BuiltIn(BuiltIn::Warm), strength: 30, preview: false, blur: true, blur_strength: 1, offered: true, guard: false, high: 720, per_second: 60, background: "D:\\room.png".to_string(), used: "phone:192.168.1.20:4747".into() };
        chosen.save(&dir);
        assert_eq!(Effects::load(&dir), chosen);
        // The user's own file, by its path.
        let file = dir.join("mine.cube");
        std::fs::write(&file, "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n").unwrap();
        let own = Effects { look: Look::File(file.to_string_lossy().into_owned()), ..chosen.clone() };
        own.save(&dir);
        assert_eq!(Effects::load(&dir), own);
        assert!(own.lut().unwrap().is_some());
        // A made-up camera takes a good look and refuses a missing file.
        let mut sample = Sample::default();
        assert_eq!(sample.set_effects(own.clone()), Ok(()));
        let missing = Effects { look: Look::File(dir.join("gone.cube").to_string_lossy().into_owned()), ..chosen };
        assert!(sample.set_effects(missing).unwrap_err().contains("couldn't be read"));
        assert_eq!(sample.effects(), own, "a look that can't be used replaced the one in use");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mirror_shows_in_the_made_up_cameras_picture() {
        let mut sample = Sample::default();
        sample.preview(Some("sample"));
        let plain = sample.picture().unwrap().unwrap().frame;
        sample.set_effects(Effects { mirror: true, ..Effects::default() }).unwrap();
        let mirrored = sample.picture().unwrap().unwrap().frame;
        let last = (plain.width as usize - 1) * 4;
        assert_eq!(mirrored.rgba[..4], plain.rgba[last..last + 4]);
    }

    #[test]
    fn what_is_set_on_a_camera_is_kept_for_the_next_time_it_is_opened() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-camera-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut kept = KeptSettings::load(&dir);
        assert_eq!(kept.of("cam"), (Vec::new(), Vec::new()));
        kept.set("CAM", Setting::Brightness, 128, false);
        kept.set("cam", Setting::Exposure, -5, true);
        kept.set("cam", Setting::Brightness, 140, false);
        kept.set_extra("cam", Extra::NoiseReduction(false));
        kept.set_extra("cam", Extra::Metering(1));
        kept.set("other", Setting::Zoom, 3, false);
        kept.save(&dir);
        let again = KeptSettings::load(&dir);
        assert_eq!(again, kept);
        // The newest word on each setting, for that camera only, however
        // its path is written.
        assert_eq!(again.of("Cam"), (vec![(Setting::Brightness, 140, false), (Setting::Exposure, -5, true)], vec![Extra::NoiseReduction(false), Extra::Metering(1)]));
        assert_eq!(again.of("other").0, [(Setting::Zoom, 3, false)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_page_says_how_many_pictures_it_draws_and_how_many_it_missed() {
        use std::time::{Duration, Instant};
        let began = Instant::now();
        let mut smooth = Smoothness::default();
        // Fifty a second for three seconds, every one drawn.
        for number in 0..150u64 {
            smooth.drew(number, began + Duration::from_millis(number * 20));
        }
        assert_eq!(smooth.says(), "50 pictures a second");
        // Then every other one missed, for three seconds: the last two
        // seconds hold 51 drawn, each with one missed before it.
        for step in 0..75u64 {
            smooth.drew(151 + step * 2, began + Duration::from_millis(3000 + step * 40));
        }
        assert_eq!(smooth.says(), "25 pictures a second, 51 missed (slowest draw 0 ms)");
        smooth.took(Duration::from_millis(70), began + Duration::from_secs(6));
        smooth.took(Duration::from_millis(4), began + Duration::from_secs(6));
        assert_eq!(smooth.says(), "25 pictures a second, 51 missed (slowest draw 70 ms)");
    }

    #[test]
    fn exposure_compensation_is_shown_in_stops_around_the_cameras_own_judgment() {
        assert_eq!([128, 71, 155, 101, 255].map(stops), ["+0.0", "-2.1", "+1.0", "-1.0", "+4.7"]);
    }

    #[test]
    fn values_are_shown_the_way_people_say_them() {
        assert_eq!(shown(Setting::Exposure, -5), "1/32 s");
        assert_eq!(shown(Setting::Exposure, -13), "1/8192 s");
        assert_eq!(shown(Setting::Exposure, 1), "2 s");
        assert_eq!(shown(Setting::WhiteBalance, 5000), "5000 K");
        assert_eq!(shown(Setting::Zoom, 3), "3");
    }

    #[test]
    fn an_extra_is_changed_only_where_the_camera_has_it_and_metering_only_to_a_way_there_is() {
        let all = Extras { anti_flicker: Some(2), noise_reduction: Some(true), metering: Some(1) };
        assert_eq!(all.with(Extra::AntiFlicker(1)).anti_flicker, Some(1));
        assert_eq!(all.with(Extra::NoiseReduction(false)).noise_reduction, Some(false));
        assert_eq!(all.with(Extra::Metering(2)).metering, Some(2));
        assert_eq!(all.with(Extra::Metering(0)).metering, Some(1), "metering was set to nothing");
        assert_eq!(all.with(Extra::Metering(7)).metering, Some(1));
        assert_eq!(Extras::default().with(Extra::NoiseReduction(true)), Extras::default(), "a camera without it got it");
    }

    #[test]
    fn every_setting_has_a_place_in_the_order_and_a_name() {
        for setting in Setting::ALL {
            assert_eq!(ORDER.iter().filter(|has| **has == setting).count(), 1, "{setting:?}");
            assert!(!name_of(setting).is_empty());
        }
    }

    #[test]
    fn the_made_up_camera_shows_what_it_is_set_to_fitted_to_its_range() {
        let mut sample = Sample::default();
        sample.set("sample", Setting::WhiteBalance, 6449, false);
        sample.set("sample", Setting::Zoom, 99, true);
        let CamerasNow::Found(cameras) = sample.look() else { panic!("no cameras") };
        let of = |setting| cameras[0].settings.iter().find(|(has, _)| *has == setting).map(|(_, range)| (range.now, range.auto));
        assert_eq!(of(Setting::WhiteBalance), Some((6400, false)));
        assert_eq!(of(Setting::Zoom), Some((31, false)), "zoom can't be left to the camera");
    }

    /// Changes nothing: has the worker show the camera the way the page
    /// does, for eight seconds, and says how evenly the pictures for the
    /// page come (each wake is one picture ready to draw).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn page_picture_timing_on_this_pc() {
        use std::sync::{Arc, Mutex};
        use std::time::{Duration, Instant};
        let mut cams = open(std::env::temp_dir().join(format!("breakerbox-pc-camera-timing-{}", std::process::id())));
        let began = Instant::now();
        let camera = loop {
            if let CamerasNow::Found(cameras) = cams.look()
                && let Some(camera) = cameras.into_iter().next()
            {
                break camera;
            }
            assert!(began.elapsed() < Duration::from_secs(6), "no camera found");
            std::thread::sleep(Duration::from_millis(100));
        };
        let mut effects = cams.effects();
        (effects.per_second, effects.high, effects.offered) = (60, 1080, false);
        if std::env::var("BREAKERBOX_TEST_BLUR").is_ok() {
            (effects.blur, effects.blur_strength) = (true, 60);
        }
        cams.set_effects(effects).expect("effects");
        let times: Arc<Mutex<Vec<Instant>>> = Arc::default();
        let into = times.clone();
        cams.wake_with(Arc::new(move || into.lock().unwrap().push(Instant::now())));
        cams.preview(Some(&camera.path));
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(9) {
            // As the page does at every draw.
            cams.look();
            let _ = cams.picture();
            std::thread::sleep(Duration::from_millis(16));
        }
        cams.preview(None);
        let times = times.lock().unwrap().clone();
        let gaps: Vec<f64> = times.windows(2).skip(120).map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0).collect();
        assert!(gaps.len() > 60, "too few pictures: {}", times.len());
        let mut sorted = gaps.clone();
        sorted.sort_by(f64::total_cmp);
        let late: Vec<String> = gaps.iter().enumerate().filter(|(_, gap)| **gap > 25.0).map(|(at, gap)| format!("{at}:{gap:.0}")).collect();
        println!("PAGE TIMING {} pictures; gap mean {:.1} ms, least {:.1}, middle {:.1}, 95th {:.1}, most {:.1}; over 25 ms: {} {late:?}; under 8 ms: {}", gaps.len(), gaps.iter().sum::<f64>() / gaps.len() as f64, sorted[0], sorted[sorted.len() / 2], sorted[sorted.len() * 95 / 100], sorted[sorted.len() - 1], late.len(), gaps.iter().filter(|gap| **gap < 8.0).count());
    }

    /// On the user's PC only: the real worker shows the first camera's
    /// picture for a moment (its light comes on; nothing is set), and
    /// stops when told.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn camera_picture_through_the_worker_on_this_pc() {
        use std::time::{Duration, Instant};
        let mut cams = open(std::env::temp_dir().join(format!("breakerbox-pc-camera-{}", std::process::id())));
        let began = Instant::now();
        let camera = loop {
            if let CamerasNow::Found(cameras) = cams.look()
                && let Some(camera) = cameras.into_iter().next()
            {
                break camera;
            }
            assert!(began.elapsed() < Duration::from_secs(6), "no camera found: {:?}", cams.look());
            std::thread::sleep(Duration::from_millis(100));
        };
        cams.preview(Some(&camera.path));
        let began = Instant::now();
        let picture = loop {
            cams.look();
            match cams.picture() {
                Ok(Some(picture)) if picture.number >= 3 => break picture,
                Err(why) => panic!("no picture: {why}"),
                _ => {}
            }
            assert!(began.elapsed() < Duration::from_secs(6), "no picture in time");
            std::thread::sleep(Duration::from_millis(20));
        };
        println!("PICTURE {} of {:?} after {:?}: {}x{}", picture.number, camera.name, began.elapsed(), picture.frame.width, picture.frame.height);
        assert!(picture.frame.width <= PICTURE_WIDE && picture.path == camera.path);
        cams.preview(None);
        let began = Instant::now();
        while cams.picture() != Ok(None) {
            cams.look();
            assert!(began.elapsed() < Duration::from_secs(3), "still showing after being told to stop");
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("STOPPED after {:?}", began.elapsed());
    }

    /// On the user's PC only: Breakerbox Camera made inside this test
    /// (nothing registered, a picture block of the test's own), read
    /// for some seconds while the real worker sends it the first
    /// camera's picture at 1080p and 60 a second. The camera's light
    /// comes on; nothing is set. Says how smooth it came through and
    /// how much of a processor it took.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn breakerbox_camera_gets_the_real_cameras_picture_on_this_pc() {
        use breakerbox_vcam::probe::Probe;
        use std::time::Duration;
        // SAFETY: set before any other thread of this test exists.
        unsafe { std::env::set_var("BREAKERBOX_CAMERA_BLOCK", format!("BreakerboxTest{}", std::process::id())) };
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-vcam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let blur = std::env::var("BREAKERBOX_TEST_BLUR").is_ok();
        let look = if std::env::var("BREAKERBOX_TEST_LOOK").is_ok() { Look::BuiltIn(breakerbox_camera::effects::BuiltIn::Warm) } else { Look::None };
        Effects { offered: true, high: 1080, per_second: 60, preview: false, mirror: true, blur, look: look.clone(), ..Effects::default() }.save(&dir);
        let probe = Probe::open().expect("the camera, inside this test");
        let cams = open(dir.clone());
        // The worker needs a moment to see that someone is asking, wake
        // the camera and start reading it.
        let warming = probe.watch(Duration::from_secs(8)).expect("pictures");
        println!("SENT warming up: {warming:?}");
        let seen = probe.watch(Duration::from_secs(5)).expect("pictures");
        let (a_second, of_a_processor) = (f64::from(seen.pictures) / seen.took.as_secs_f64(), seen.worked.as_secs_f64() / seen.took.as_secs_f64() * 100.0);
        println!("SENT blur {blur}, look {}: {seen:?}", look != Look::None);
        println!("SENT {} of {} pictures were the one before again", seen.repeats, seen.pictures);
        println!("SENT {a_second:.1} pictures a second, {} stills, {of_a_processor:.0} % of one processor", seen.stills);
        assert_eq!(seen.stills, 0, "the still was shown while the camera was being read");
        assert!(seen.pictures >= 5 * 20, "too few pictures");
        drop(probe);
        drop(cams);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// On the user's PC only, and it changes a camera setting, so only
    /// with `BREAKERBOX_CAMERA_CHANGES=yes`: the real worker finds the
    /// Facecam, moves its zoom one step, and puts it back.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn camera_worker_on_this_pc() {
        assert_eq!(std::env::var("BREAKERBOX_CAMERA_CHANGES").as_deref(), Ok("yes"), "this changes a camera setting: the user's yes is needed");
        let mut cams = open(std::env::temp_dir().join(format!("breakerbox-pc-camera-{}", std::process::id())));
        let found = |cams: &mut Box<dyn Cameras>| {
            for _ in 0..40 {
                if let CamerasNow::Found(cameras) = cams.look()
                    && let Some(camera) = cameras.into_iter().find(|camera| camera.path.to_lowercase().contains("vid_0fd9&pid_0078"))
                {
                    return camera;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            panic!("the worker never found the Facecam: {:?}", cams.look());
        };
        let zoom_of = |camera: &CameraNow| camera.settings.iter().find(|(setting, _)| *setting == Setting::Zoom).map(|(_, range)| range.now).expect("its zoom");
        let start = std::time::Instant::now();
        let camera = found(&mut cams);
        println!("WORKER found {:?} with {} settings after {:?}", camera.name, camera.settings.len(), start.elapsed());
        println!("WORKER extras {:?}", camera.extras);
        assert!(camera.extras.anti_flicker.is_some() && camera.extras.noise_reduction.is_some() && camera.extras.metering.is_some(), "the Facecam's extras weren't read");
        let before = zoom_of(&camera);
        // Looks until the zoom is what it was set to, and says how long
        // that took.
        let until = |cams: &mut Box<dyn Cameras>, wanted: i32| {
            let start = std::time::Instant::now();
            loop {
                let zoom = zoom_of(&found(cams));
                if zoom == wanted || start.elapsed() > std::time::Duration::from_secs(4) {
                    return (zoom, start.elapsed());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        };
        cams.set(&camera.path, Setting::Zoom, before + 1, false);
        let (moved, took) = until(&mut cams, before + 1);
        println!("WORKER zoom {before} -> {moved} seen after {took:?}");
        cams.set(&camera.path, Setting::Zoom, before, false);
        let (after, took) = until(&mut cams, before);
        println!("WORKER zoom back to {after} seen after {took:?}");
        assert_eq!((moved, after), (before + 1, before));
    }

    /// How much memory NVIDIA's background model takes and what comes
    /// back when it is let go of: no camera, a made-up picture, numbers
    /// printed. Only measures.
    #[cfg(windows)]
    #[test]
    #[ignore = "loads NVIDIA's video effects on this PC"]
    fn blur_memory_on_this_pc() {
        use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let now = |what: &str| {
            // SAFETY: Windows fills a struct of the size it is told.
            let counters = unsafe {
                let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
                counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS, counters.cb);
                counters
            };
            println!("MEMORY {what}: {} MB in use, {} MB its own", counters.WorkingSetSize / 1_048_576, counters.PrivateUsage / 1_048_576);
        };
        now("at the start");
        let (wide, high) = (1920u32, 1080u32);
        let mut nv12 = vec![128u8; (wide * high * 3 / 2) as usize];
        crate::platform::effect_starts();
        let mut blur = breakerbox_camera::nvidia::Blur::new(wide, high).expect("NVIDIA's video effects");
        for _ in 0..20 {
            blur.run_nv12(&mut nv12, wide, high, 0.5).expect("a picture blurred");
        }
        now("with the model at work");
        drop(blur);
        now("after it was let go of");
        std::thread::sleep(std::time::Duration::from_secs(2));
        // What is done while sound is flowing: only the effect's share.
        crate::platform::hand_back_effect_memory();
        now("after the effect's share was handed back");
        std::thread::sleep(std::time::Duration::from_secs(1));
        now("a second on");
        // SAFETY: asks Windows to take back what this program isn't using.
        unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
        now("after Windows took back what isn't used");
        std::thread::sleep(std::time::Duration::from_secs(3));
        now("three seconds on");
    }
}
