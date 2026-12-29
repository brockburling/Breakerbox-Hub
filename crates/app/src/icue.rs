//! Fan curves the user made in iCUE, read from iCUE's own settings file
//! so they can be brought over as presets. Only ever read, and only when
//! the user asks: iCUE's file is never changed. The file is plain text
//! (iCUE writes it out as XML); what is looked for in it was found by
//! reading the user's own file on 2026-12-24.

use breakerbox_core::{FanRule, Follows};
use std::path::PathBuf;

/// One curve of the user's own, as iCUE has it.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub name: String,
    pub rule: FanRule,
}

/// Where iCUE keeps its fan curves on this PC.
pub fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Corsair").join("CUE5").join("cooling").join("configurations"))
}

/// The curves in iCUE's file right now, or why there are none to show.
pub fn look() -> Result<Vec<Curve>, String> {
    let file = file().ok_or("iCUE's settings weren't found on this PC.")?;
    let text = std::fs::read_to_string(&file).map_err(|_| "iCUE's fan curves weren't found on this PC.".to_string())?;
    let curves = read(&text);
    if curves.is_empty() { Err("iCUE has no curves of your own to bring over.".to_string()) } else { Ok(curves) }
}

/// What is between `<tag>` and `</tag>`, the first time it comes.
fn inside<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let from = text.find(&format!("<{tag}>"))? + tag.len() + 2;
    let to = text[from..].find(&format!("</{tag}>"))? + from;
    Some(text[from..to].trim())
}

/// The curves the user made themselves (iCUE's built-in ones are left
/// out), each once: iCUE keeps a copy for every fan, so the same curve
/// comes many times over. A curve goes by the processor, the graphics
/// card or the cooler's liquid, as near as iCUE's own name for the
/// sensor says; a fixed speed comes as one.
pub fn read(text: &str) -> Vec<Curve> {
    let mut curves: Vec<Curve> = Vec::new();
    // Each one starts with its id, name and whether it is built in.
    for part in text.split("<base>").skip(1) {
        let (Some(name), Some("false")) = (inside(part, "name"), inside(part, "predefined")) else { continue };
        let rule = match inside(part, "fanMode") {
            Some("Custom") => {
                // (This one's opening tag says how many points it has, so it is found by its start.)
                let Some(points) = part.find("<customModePoints").and_then(|from| Some(&part[from..from + part[from..].find("</customModePoints>")?])) else { continue };
                let mut read: Vec<(f32, u8)> = points
                    .split("<enabled>")
                    .skip(1)
                    .filter(|point| point.starts_with("true"))
                    .filter_map(|point| Some((inside(point, "sensorValue")?.parse::<f32>().ok()?, inside(point, "rpmPercents")?.parse::<f32>().ok()?.clamp(0.0, 100.0).round() as u8)))
                    .collect();
                read.sort_by(|a, b| a.0.total_cmp(&b.0));
                if read.len() < 2 {
                    continue;
                }
                let sensor = inside(part, "sensorId").unwrap_or_default();
                let follows = if sensor.contains("TemperaturePackage") {
                    Follows::Cpu
                } else if sensor.contains("sensorSN") {
                    // A Corsair device's own probe: on a cooler, its liquid.
                    Follows::Coolant
                } else {
                    Follows::Gpu
                };
                FanRule { follows, points: read, steps: false }
            }
            Some("FixedPercentage") => {
                let Some(percent) = inside(part, "fixedPercents").and_then(|percent| percent.parse::<u8>().ok()).filter(|percent| *percent > 0) else { continue };
                FanRule { follows: Follows::Fixed(percent.min(100)), points: Vec::new(), steps: false }
            }
            _ => continue,
        };
        if !curves.iter().any(|curve| curve.rule == rule) {
            curves.push(Curve { name: name.replace("&amp;", "&"), rule });
        }
    }
    curves
}

/// A color as iCUE writes it in a profile: `rgb(1 0.5 0)` or
/// `rgba(1 0.5 0 0.3)`, each part from 0 to 1; or one whole number with
/// how solid, red, green and blue packed into it.
fn color_of(text: &str) -> Option<[u8; 4]> {
    let text = text.trim();
    if let Ok(packed) = text.parse::<u32>() {
        let [solid, red, green, blue] = packed.to_be_bytes();
        return Some([red, green, blue, solid]);
    }
    let parts: Vec<f32> = text.split_once('(')?.1.trim_end_matches(')').split_whitespace().filter_map(|part| part.parse().ok()).collect();
    let byte = |part: f32| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
    match parts[..] {
        [red, green, blue] => Some([byte(red), byte(green), byte(blue), 255]),
        [red, green, blue, solid] => Some([byte(red), byte(green), byte(blue), byte(solid)]),
        _ => None,
    }
}

/// The lighting layers in an iCUE profile file, the top one first, as
/// near as Breakerbox's own layers come to them: each layer's name,
/// whether it is on, its effect, colors and pace. Layers that wait for
/// a key press are left out. What a layer covers comes over as far as
/// Breakerbox has the lights (`covers_of`); a layer on lights it has
/// none of is left out. The same layer on several devices is brought
/// once, covering all of them; at most `most` layers.
pub fn read_layers(text: &str, most: usize) -> Vec<breakerbox_core::LightLayer> {
    use breakerbox_core::{LayerMotion, LightLayer};
    // iCUE names a kind of thing the first time it writes one, with a
    // number; after that only the number comes.
    let mut kinds: std::collections::BTreeMap<u32, String> = std::collections::BTreeMap::new();
    for part in text.split("<polymorphic_id>").skip(1) {
        let Some(number) = part.split('<').next().and_then(|number| number.trim().parse::<u32>().ok()) else { continue };
        let after = part.split_once("</polymorphic_id>").map_or("", |(_, after)| after).trim_start();
        if let Some(name) = after.strip_prefix("<polymorphic_name>").and_then(|name| name.split('<').next()) {
            kinds.insert(number & 0x7FFF_FFFF, name.to_string());
        }
    }
    let mut layers: Vec<LightLayer> = Vec::new();
    let mut before = 0;
    for (at, _) in text.match_indices("<lighting>") {
        let head = &text[before..at];
        let body = &text[at..text[at + 1..].find("<lighting>").map_or(text.len(), |next| at + 1 + next)];
        before = at;
        let last = |tag: &str| head.rfind(&format!("<{tag}>")).and_then(|from| inside(&head[from..], tag));
        let Some(name) = last("name").filter(|name| !name.is_empty()) else { continue };
        if last("startOnKeyPress") == Some("true") {
            continue;
        }
        let kind = inside(body, "polymorphic_id").and_then(|number| number.parse::<u32>().ok()).and_then(|number| kinds.get(&(number & 0x7FFF_FFFF)));
        let motion = match kind.map(String::as_str) {
            Some("StaticLighting") => LayerMotion::Steady,
            Some("GradientLighting") => LayerMotion::Gradient,
            Some("WaveLighting" | "RippleLighting") => LayerMotion::Wave,
            Some("RainLighting") => LayerMotion::Rain,
            Some("ColorShiftLighting") => LayerMotion::Shift,
            Some("RainbowWaveLighting" | "WaterColorLighting") => LayerMotion::Rainbow,
            _ => continue,
        };
        // Its colors: places along it, or just two.
        let mut colors: Vec<(u16, [u8; 4])> = body
            .split("<time>")
            .skip(1)
            .filter_map(|point| Some(((point.split('<').next()?.trim().parse::<f32>().ok()?.clamp(0.0, 1.0) * 1000.0).round() as u16, color_of(inside(point, "color")?)?)))
            .collect();
        if colors.is_empty() {
            colors = [("first", 0), ("second", 1000)].iter().filter_map(|(tag, place)| Some((*place, color_of(inside(body, tag)?)?))).collect();
        }
        if colors.is_empty() {
            colors = inside(body, "color").and_then(color_of).map_or(vec![(0, [255, 255, 255, 255])], |color| vec![(0, color)]);
        }
        let millis = inside(body, "duration").and_then(|millis| millis.parse::<u32>().ok()).unwrap_or(3000).clamp(200, 60_000);
        // iCUE's brightness runs from 0 to 10.
        let brightness = inside(body, "brightness").and_then(|level| level.parse::<u32>().ok()).map_or(100, |level| (level * 10).min(100) as u8);
        // iCUE's angle: 0 and 180 are across, 90 and 270 up and down.
        // Which of those two is which way hasn't been seen: 270 is taken as upward.
        let angle = inside(body, "angle").and_then(|angle| angle.parse::<f32>().ok()).map_or(0.0, |angle| angle.rem_euclid(360.0));
        let down = (45.0..135.0).contains(&angle) || (225.0..315.0).contains(&angle);
        let reverse = if down { angle >= 225.0 } else { (135.0..225.0).contains(&angle) };
        // The lights it is on: the last list before its effect.
        let lit: Vec<&str> = head.rfind("<keys").map_or(Vec::new(), |from| {
            let list = &head[from..];
            let list = &list[..list.find("</keys>").unwrap_or(0)];
            list.split("<value").skip(1).filter_map(|value| value.split_once('>')?.1.split('<').next()).map(str::trim).collect()
        });
        let covers = covers_of(&lit);
        if covers.is_empty() {
            continue;
        }
        let layer = LightLayer { name: name.replace("&amp;", "&"), on: last("enabled") != Some("false"), covers, motion, colors, millis, brightness, reverse, width: 100, down, own: None };
        match layers.iter_mut().find(|has| has.name == layer.name && has.motion == layer.motion && has.colors == layer.colors) {
            // The same layer on another device: one layer, covering both.
            Some(has) => {
                let whole = |covers: &[String]| covers.iter().any(|name| name == breakerbox_core::LIGHT_KEYBOARD);
                has.covers.extend(layer.covers);
                if whole(&has.covers) {
                    has.covers.retain(|name| !name.starts_with("key:"));
                }
                has.covers.sort();
                has.covers.dedup();
            }
            None => layers.push(layer),
        }
        if layers.len() >= most {
            break;
        }
    }
    layers
}

/// The light under a key of the user's keyboard, by iCUE's name for the
/// key. Letters, digits and the keys up to the menu key go by the
/// numbers keyboards use among themselves; the rest are the keyboard's own.
fn key_named(name: &str) -> Option<u8> {
    const NAMED: &[(&str, u8)] = &[
        ("Enter", 40), ("Escape", 41), ("Backspace", 42), ("Tab", 43), ("Space", 44), ("Led_SpaceLeft", 44), ("Led_SpaceRight", 44), ("MinusAndUnderscore", 45), ("EqualsAndPlus", 46), ("BracketLeft", 47), ("BracketRight", 48),
        ("Backslash", 49), ("SemicolonAndColon", 51), ("ApostropheAndDoubleQuote", 52), ("GraveAccentAndTilde", 53), ("CommaAndLessThan", 54), ("PeriodAndBiggerThan", 55), ("SlashAndQuestionMark", 56), ("CapsLock", 57),
        ("PrintScreen", 70), ("ScrollLock", 71), ("PauseBreak", 72), ("Insert", 73), ("Home", 74), ("PageUp", 75), ("Delete", 76), ("End", 77), ("PageDown", 78), ("RightArrow", 79), ("LeftArrow", 80), ("DownArrow", 81), ("UpArrow", 82),
        ("NumLock", 83), ("KeypadSlash", 84), ("KeypadAsterisk", 85), ("KeypadMinus", 86), ("KeypadPlus", 87), ("KeypadEnter", 88), ("Keypad0", 98), ("KeypadPeriodAndDelete", 99), ("Application", 101), ("Mute", 102),
        ("LeftCtrl", 105), ("LeftShift", 106), ("LeftAlt", 107), ("LeftGui", 108), ("RightCtrl", 109), ("RightShift", 110), ("RightAlt", 111), ("WinLock", 114), ("Fn", 122), ("Stop", 123), ("PlayPause", 124), ("ScanNextTrack", 125),
        ("ScanPreviousTrack", 126), ("Key_Profile", 128), ("Led_KeyboardLogo", 144),
    ];
    if let Some((_, light)) = NAMED.iter().find(|(named, _)| *named == name) {
        return Some(*light);
    }
    let number = |from: &str| from.parse::<u8>().ok();
    match name.as_bytes() {
        [letter @ b'A'..=b'Z'] => Some(4 + letter - b'A'),
        [b'0'] => Some(39),
        [digit @ b'1'..=b'9'] => Some(30 + digit - b'1'),
        _ => match (name.strip_prefix("Keypad").and_then(number), name.strip_prefix('F').and_then(number)) {
            (Some(pad @ 1..=9), _) => Some(88 + pad),
            (_, Some(row @ 1..=12)) => Some(57 + row),
            _ => None,
        },
    }
}

/// What a layer covers in Breakerbox, from iCUE's names for the lights
/// it is on: single keys of the keyboard (the whole keyboard when it is
/// on nearly all of them), everything on the hub for any light of a
/// hub or controller (which fan a light of iCUE's is on isn't known),
/// and the mouse mat. Lights Breakerbox has none of give nothing.
pub fn covers_of(lit: &[&str]) -> Vec<String> {
    use breakerbox_keyboard::layout::K70_PRO;
    let mut keys: Vec<u8> = lit.iter().filter_map(|name| key_named(name)).filter(|light| K70_PRO.iter().any(|key| key.light == *light)).collect();
    keys.sort_unstable();
    keys.dedup();
    let mut covers: Vec<String> = Vec::new();
    // iCUE has no name for a key or two of this keyboard's: nearly all is all.
    if keys.len() + 4 >= K70_PRO.len() {
        covers.push(breakerbox_core::LIGHT_KEYBOARD.to_string());
    } else {
        covers.extend(keys.into_iter().map(crate::engine::key_light));
    }
    if lit.iter().any(|name| name.starts_with("Led_Cmd_")) {
        covers.push(breakerbox_core::LIGHT_HUB.to_string());
    }
    if lit.iter().any(|name| name.starts_with("MouseMat_")) {
        covers.push(breakerbox_core::LIGHT_MAT.to_string());
    }
    covers.sort();
    covers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, built_in: bool, mode: &str, fixed: u8, sensor: &str, points: &[(bool, f32, u8)]) -> String {
        let points: String = points
            .iter()
            .enumerate()
            .map(|(place, (on, at, percent))| format!("<value{place}><enabled>{on}</enabled>\n<sensorValue>{at}</sensorValue><rpmPercents>{percent}</rpmPercents></value{place}>"))
            .collect();
        format!(
            "<data><base><id>{{x}}</id>\n\t<name>{name}</name><predefined>{built_in}</predefined><coolingMode>Normal</coolingMode></base><type>QxRgbFan</type><fixedPercents>{fixed}</fixedPercents><customModePoints size=\"dynamic\">{points}</customModePoints><sensorId>{sensor}</sensorId><fanMode>{mode}</fanMode></data>"
        )
    }

    #[test]
    fn the_users_own_curves_are_read_once_each_and_built_in_ones_left_out() {
        let cpu = "vid&lt;1b1c&gt;senstype&lt;TemperaturePackage&gt;sensindex&lt;0&gt;";
        let liquid = "senstype&lt;temperature&gt;sensindex&lt;0&gt;sensorSN&lt;0232EA&gt;";
        let card = "pid&lt;000007&gt;index&lt;1&gt;senstype&lt;Temperature&gt;";
        let text = [
            one("QX Rgb Quiet", true, "Custom", 75, cpu, &[(true, 49.0, 0), (true, 60.0, 20)]),
            one("CPU", false, "Custom", 40, cpu, &[(true, 42.0, 20), (true, 21.0, 0), (false, 99.0, 5), (true, 75.0, 100)]),
            one("GPU", false, "Custom", 40, card, &[(true, 20.0, 0), (true, 75.0, 100)]),
            one("Custom 2", false, "Custom", 0, liquid, &[(true, 30.0, 20), (true, 40.0, 70)]),
            one("Custom 5", false, "Custom", 0, liquid, &[(true, 30.0, 20), (true, 40.0, 70)]),
            one("Half", false, "FixedPercentage", 50, cpu, &[]),
            one("OFF", false, "FixedPercentage", 0, cpu, &[]),
            one("Odd", false, "FixedRpm", 0, cpu, &[(true, 30.0, 20), (true, 40.0, 70)]),
        ]
        .concat();
        let curves = read(&text);
        let names: Vec<&str> = curves.iter().map(|curve| curve.name.as_str()).collect();
        assert_eq!(names, ["CPU", "GPU", "Custom 2", "Half"]);
        assert_eq!(curves[0].rule, FanRule { follows: Follows::Cpu, points: vec![(21.0, 0), (42.0, 20), (75.0, 100)], steps: false }, "in order, without the point switched off");
        assert_eq!((curves[1].rule.follows, curves[2].rule.follows, curves[3].rule.follows), (Follows::Gpu, Follows::Coolant, Follows::Fixed(50)));
        assert!(read("not iCUE's file at all").is_empty());
    }

    #[test]
    fn a_profiles_layers_come_over_with_their_effects_colors_and_pace() {
        let layer = |name: &str, on: bool, press: bool, kind: &str, inside: &str| {
            format!("<value><data><base><id>{{x}}</id><name>{name}</name><keys size=\"dynamic\"><value0>F1</value0></keys><enabled>{on}</enabled><executionHints><startOnKeyPress>{press}</startOnKeyPress></executionHints></base><lighting>{kind}<ptr_wrapper><data><base><name></name><id>{{y}}</id><duration>4000</duration><brightness>5</brightness></base>{inside}</data></ptr_wrapper></lighting></data></value>")
        };
        let wave = "<transitions size=\"dynamic\"><value0><time>0</time><color>rgba(0 0.5 1 0)</color></value0><value1><time>0.25</time><color>rgb(1 1 1)</color></value1></transitions><angle>180</angle>";
        let text = [
            layer("Sweep", true, false, "<polymorphic_id>2147483681</polymorphic_id><polymorphic_name>WaveLighting</polymorphic_name>", wave),
            layer("Drops", false, false, "<polymorphic_id>2147483695</polymorphic_id><polymorphic_name>RainLighting</polymorphic_name>", "<colors><first>4278223811</first><second>4278223811</second></colors>"),
            layer("Sweep 2", true, false, "<polymorphic_id>33</polymorphic_id>", "<transitions size=\"dynamic\"><value0><time>1</time><color>rgb(1 0 0)</color></value0></transitions>"),
            layer("Sweep", true, false, "<polymorphic_id>33</polymorphic_id>", wave),
            layer("On a key", true, true, "<polymorphic_id>33</polymorphic_id>", wave),
            layer("Unknown", true, false, "<polymorphic_id>2147483700</polymorphic_id><polymorphic_name>SomethingNew</polymorphic_name>", ""),
        ]
        .concat();
        let layers = read_layers(&text, 24);
        let names: Vec<&str> = layers.iter().map(|layer| layer.name.as_str()).collect();
        assert_eq!(names, ["Sweep", "Drops", "Sweep 2"], "the same layer comes once; one that waits for a key and a kind Breakerbox doesn't know are left out");
        use breakerbox_core::LayerMotion;
        assert_eq!((layers[0].motion, layers[0].millis, layers[0].brightness, layers[0].reverse, layers[0].on), (LayerMotion::Wave, 4000, 50, true, true));
        assert_eq!(layers[0].covers, ["key:58"], "on F1 alone, as in the file");
        assert!(!layers[0].down && !layers[1].down, "180 is across, the other way");
        let upward = read_layers(&layer("Rise", true, false, "<polymorphic_id>2147483681</polymorphic_id><polymorphic_name>WaveLighting</polymorphic_name>", "<color>rgb(1 0 0)</color><angle>270</angle>"), 24);
        assert_eq!((upward[0].down, upward[0].reverse), (true, true));
        assert_eq!(layers[0].colors, vec![(0, [0, 128, 255, 0]), (250, [255, 255, 255, 255])]);
        assert_eq!((layers[1].motion, layers[1].on, layers[1].colors[0]), (LayerMotion::Rain, false, (0, [0x00, 0x83, 0xC3, 0xFF])));
        assert_eq!((layers[2].motion, layers[2].colors.clone()), (LayerMotion::Wave, vec![(1000, [255, 0, 0, 255])]), "a kind named once is known by its number after");
        assert_eq!(read_layers(&text, 1).len(), 1);
        assert!(read_layers("nothing", 24).is_empty());
    }

    #[test]
    fn what_a_layer_covers_comes_over_as_far_as_breakerbox_has_the_lights() {
        assert_eq!(covers_of(&["A", "Escape", "F12", "Keypad9", "0", "LeftShift", "G5", "DialKey"]), ["key:106", "key:39", "key:4", "key:41", "key:69", "key:97"], "keys this keyboard hasn't got are passed over");
        assert_eq!(covers_of(&["Led_Cmd_Led12", "Led_Cmd_Led13", "MouseMat_Zone3"]), ["hub", "mat"]);
        assert!(covers_of(&["HeadsetStand_Zone1", "Led_TopZone4", "G1"]).is_empty());
        assert!(covers_of(&[]).is_empty());
        // Every key iCUE can name on this keyboard: the keyboard as a whole.
        let letters: Vec<String> = (b'A'..=b'Z').map(|letter| (letter as char).to_string()).chain((0..=9).map(|digit| digit.to_string())).chain((1..=12).map(|row| format!("F{row}"))).chain((0..=9).map(|pad| format!("Keypad{pad}"))).collect();
        let mut all: Vec<&str> = letters.iter().map(String::as_str).collect();
        all.extend(["Enter", "Escape", "Backspace", "Tab", "Space", "MinusAndUnderscore", "EqualsAndPlus", "BracketLeft", "BracketRight", "Backslash", "SemicolonAndColon", "ApostropheAndDoubleQuote", "GraveAccentAndTilde", "CommaAndLessThan", "PeriodAndBiggerThan", "SlashAndQuestionMark", "CapsLock", "PrintScreen", "ScrollLock", "PauseBreak", "Insert", "Home", "PageUp", "Delete", "End", "PageDown", "RightArrow", "LeftArrow", "DownArrow", "UpArrow", "NumLock", "KeypadSlash", "KeypadAsterisk", "KeypadMinus", "KeypadPlus", "KeypadEnter", "KeypadPeriodAndDelete", "Application", "Mute", "LeftCtrl", "LeftShift", "LeftAlt", "LeftGui", "RightCtrl", "RightShift", "RightAlt", "WinLock", "Fn", "Stop", "PlayPause", "ScanNextTrack", "ScanPreviousTrack", "Key_Profile", "Led_KeyboardLogo", "Led_Cmd_Led1"]);
        assert_eq!(covers_of(&all), ["hub", "keyboard"]);
        // The same layer on the keyboard and on the hub is one layer on both; one on lights Breakerbox has none of is left out.
        let layer = |name: &str, lit: &str| format!("<value><data><base><id>{{x}}</id><name>{name}</name><keys size=\"dynamic\">{lit}</keys><enabled>true</enabled><executionHints><startOnKeyPress>false</startOnKeyPress></executionHints></base><lighting><polymorphic_id>2147483681</polymorphic_id><polymorphic_name>StaticLighting</polymorphic_name><ptr_wrapper><data><color>rgb(1 0 0)</color></data></ptr_wrapper></lighting></data></value>");
        let text = [layer("Red", "<value0>A</value0><value1>B</value1>"), layer("Stand", "<value0>HeadsetStand_Zone1</value0>"), layer("Red", "<value0>Led_Cmd_Led3</value0>"), layer("Nowhere", "")].concat();
        let layers = read_layers(&text, 24);
        assert_eq!(layers.len(), 1, "{layers:?}");
        assert_eq!((layers[0].name.as_str(), &layers[0].covers[..]), ("Red", &["hub".to_string(), "key:4".to_string(), "key:5".to_string()][..]));
    }

    /// Reads a profile file named in `BREAKERBOX_PROFILE` and says what came of it. Only a read.
    #[test]
    #[ignore = "reads a profile file on this PC"]
    fn profile_layers_on_this_pc() {
        let text = std::fs::read_to_string(std::env::var("BREAKERBOX_PROFILE").expect("a file's name")).expect("read");
        let layers = read_layers(&text, 24);
        for layer in &layers {
            println!("LAYER {} | on {} | {:?} | {} ms | {} % | {:?} | covers {:?}", layer.name, layer.on, layer.motion, layer.millis, layer.brightness, layer.colors, layer.covers);
        }
        assert!(!layers.is_empty());
    }

    /// Reads this PC's own iCUE file and says what it found. Only a read.
    #[test]
    #[ignore = "reads iCUE's settings on this PC"]
    fn icue_curves_on_this_pc() {
        let curves = look().expect("curves");
        for curve in &curves {
            println!("{} | {:?} | {:?}", curve.name, curve.rule.follows, curve.rule.points);
        }
        assert!(curves.iter().all(|curve| curve.rule.points.len() >= 2 || matches!(curve.rule.follows, Follows::Fixed(_))));
    }
}
