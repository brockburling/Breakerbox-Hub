//! What a change is called: "Game volume", from "60%" to "40%".

use super::patch::{Op, Step, at};
use serde_json::Value;

/// What changed, and what it was and is, where that can be said in a few words.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Said {
    pub what: String,
    pub from: String,
    pub to: String,
}

/// How a value is shown.
#[derive(Clone, Copy, PartialEq)]
enum As {
    /// A percentage.
    Percent,
    OnOff,
    /// Kept the other way round from how it is said.
    OffOn,
    Color,
    Text,
    Unit(&'static str),
    /// Said in the name alone.
    Hidden,
}

/// Settings Breakerbox keeps up by itself: never a change of the user's.
pub fn skipped(area: &str, op: &Op) -> bool {
    let first = match op.path.first() {
        Some(Step::Key(key)) => key.as_str(),
        _ => "",
    };
    matches!((area, first), ("cooling.json", "seen") | ("card-fans.json", "before") | ("camera-effects.json", "used" | "preview_off"))
}

/// Ones that follow from another setting: they go back with it, and nothing is said about them.
fn silent(area: &str, path: &str) -> bool {
    match area {
        "micout.json" => matches!(path, "listen_alone" | "own_devices" | "second_mix") || path.ends_with("in_second") || path.ends_with("second_level"),
        "cooling.json" => path == "steady" || path.starts_with("lighting/place"),
        "card-fans.json" => path == "points",
        "controllers.json" => path.ends_with("seen"),
        _ => false,
    }
}

fn area_name(area: &str) -> &'static str {
    match area {
        "micout.json" => "Sound",
        "cooling.json" | "card-fans.json" => "Cooling",
        "lights" => "Lights",
        "look.json" => "Look",
        "case.json" => "Fan places in the picture",
        "camera-effects.json" | "camera-settings.json" => "Camera",
        "mouse.json" | "mouse-memory" | "mouse-profiles" => "Mouse",
        "headsets.json" => "Headset",
        "controllers.json" => "Controller buttons",
        "profiles.json" => "Profiles",
        "scenes.json" => "Lighting scenes",
        "effects.json" => "Your lighting effects",
        "phones.json" => "Phone cameras",
        _ => "Settings",
    }
}

fn joined(path: &[Step]) -> String {
    path.iter()
        .map(|step| match step {
            Step::Key(key) => key.replace('/', "|"),
            Step::Item(..) => "*".into(),
            Step::At(_) => "#".into(),
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// "BacklightCompensation" and "auto_off" as words.
fn spaced(name: &str) -> String {
    let mut words = String::new();
    for (at, letter) in name.chars().enumerate() {
        if letter == '_' {
            words.push(' ');
        } else if letter.is_uppercase() && at > 0 {
            words.push(' ');
            words.extend(letter.to_lowercase());
        } else if at == 0 {
            words.extend(letter.to_uppercase());
        } else {
            words.push(letter);
        }
    }
    words
}

fn text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.as_f64().map_or_else(String::new, |number| format!("{}", (number * 100.0).round() / 100.0)),
        Value::Bool(on) => if *on { "On" } else { "Off" }.into(),
        _ => String::new(),
    }
}

fn shown(value: Option<&Value>, how: As) -> String {
    let Some(value) = value.filter(|value| !value.is_null()) else { return String::new() };
    match how {
        As::Hidden => String::new(),
        As::Percent => format!("{}%", text(value)),
        As::OnOff => if value.as_bool() == Some(true) { "On" } else { "Off" }.into(),
        As::OffOn => if value.as_bool() == Some(true) { "Off" } else { "On" }.into(),
        As::Color => match value.as_array().map(|parts| parts.iter().filter_map(Value::as_u64).collect::<Vec<_>>()).as_deref() {
            Some([red, green, blue]) => format!("#{red:02X}{green:02X}{blue:02X}"),
            _ => String::new(),
        },
        As::Text => {
            let whole = text(value);
            if whole.chars().count() > 32 { whole.chars().take(31).chain(['…']).collect() } else { whole }
        }
        As::Unit(unit) => format!("{}{unit}", text(value)),
    }
}

/// A voice or channel effect's own name.
fn effect_name(effect: &Value) -> String {
    let what = &effect["what"];
    if let Some(name) = what["Plugin"]["name"].as_str() {
        return name.to_string();
    }
    match what.as_object().and_then(|what| what.keys().next()).map(String::as_str) {
        Some("Eq") => "EQ".into(),
        Some("DeEsser") => "De-esser".into(),
        Some("Gate") => "Noise gate".into(),
        Some(name) => spaced(name),
        None => "Effect".into(),
    }
}

fn light_name(key: &str, cooling: &Value) -> String {
    match key {
        "graphics-card" => "Graphics card".into(),
        "memory" => "Memory".into(),
        "strips" => "Light strips".into(),
        "keyboard" => "Keyboard".into(),
        "mat" => "Mouse mat".into(),
        "motherboard" => "Motherboard".into(),
        "hub" => "Fans and pump".into(),
        key if key.starts_with("key:") => "Key".into(),
        key if key.starts_with("gear:") => "Device".into(),
        serial => fan_name(serial, cooling),
    }
}

fn fan_name(serial: &str, cooling: &Value) -> String {
    if let Some(name) = cooling["names"][serial].as_str() {
        return if name.to_lowercase().contains("fan") { name.to_string() } else { format!("{name} fan") };
    }
    match cooling["seen"].as_array().and_then(|seen| seen.iter().find(|fan| fan["serial"] == serial)) {
        Some(fan) if fan["pump"] == true => "Pump".into(),
        Some(fan) => format!("Fan on port {}", fan["channel"]),
        None => "Fan".into(),
    }
}

/// One change in words, and how its values are shown. `with` is the
/// settings that hold what it belongs to.
fn one(area: &str, op: &Op, with: &Value) -> (String, As) {
    let path = joined(&op.path);
    let parts: Vec<&str> = path.split('/').collect();
    // What the thing in a list calls itself, looked up where it was or is.
    let item = |steps: usize| {
        let own = at(with, &op.path[..steps]).or(op.after.as_ref()).or(op.before.as_ref());
        own.and_then(|thing| thing["name"].as_str()).unwrap_or_default().to_string()
    };
    let plain = |what: &str, how: As| (what.to_string(), how);
    let last = parts.last().copied().unwrap_or_default();
    match (area, parts.as_slice()) {
        ("micout.json", ["on"]) => plain("Your microphone", As::OnOff),
        ("micout.json", ["channels_on"]) => plain("Channels", As::OnOff),
        ("micout.json", ["mic"]) => plain("Microphone", As::Hidden),
        ("micout.json", ["level"]) => plain("Microphone volume", As::Percent),
        ("micout.json", ["muted"]) => plain("Microphone mute", As::OnOff),
        ("micout.json", ["hear_self"]) => plain("Hear yourself", As::OnOff),
        ("micout.json", ["effects_on"]) => plain("Microphone effects", As::OnOff),
        ("micout.json", ["effects"]) => plain("Microphone effects", As::Hidden),
        ("micout.json", ["effects", "#", rest @ ..]) => (format!("{} on your microphone", at(with, &op.path[..2]).map(effect_name).unwrap_or_default()), if rest == ["on"] { As::OnOff } else { As::Hidden }),
        ("micout.json", ["listen_on"]) => plain("What you listen on", As::Hidden),
        ("micout.json", ["listen_second"]) => plain("Second output", As::Hidden),
        ("micout.json", ["second_when_off"]) => plain("Second output when the headset is off", As::OnOff),
        ("micout.json", ["mic_name"]) => plain("Microphone name", As::Text),
        ("micout.json", ["guard"]) => plain("Keep other apps on this microphone", As::OnOff),
        ("micout.json", ["stream"]) => plain("Stream mix", As::OnOff),
        ("micout.json", ["clip_categories"]) => plain("Soundboard categories", As::Hidden),
        ("micout.json", ["eq_saved"]) => plain("Your EQ presets", As::Hidden),
        ("micout.json", ["voice_in_mixes", ..]) => plain("Microphone in your mixes", As::Hidden),
        ("micout.json", ["clips_in_mixes", ..]) => plain("Soundboard in your mixes", As::Hidden),
        ("micout.json", ["mixes", "*", rest @ ..]) => {
            let name = item(2);
            match rest {
                ["level"] => (format!("{name} volume"), As::Percent),
                ["name"] => plain("Mix name", As::Text),
                [] => came(op, "Mix", &name),
                _ => (format!("{name} outputs"), As::Hidden),
            }
        }
        ("micout.json", ["clips", "*", rest @ ..]) => {
            let name = item(2);
            match rest {
                ["level"] => (format!("{name} volume"), As::Percent),
                [] => came(op, "Sound", &name),
                ["category"] => (format!("{name} category"), As::Text),
                _ => (format!("{name} on the soundboard"), As::Hidden),
            }
        }
        ("micout.json", ["clips", ..]) => plain("Soundboard", As::Hidden),
        ("micout.json", ["channels", "*", rest @ ..]) => {
            let name = item(2);
            match rest {
                [] => came(op, "Channel", &name),
                ["name"] => plain("Channel name", As::Text),
                ["level"] => (format!("{name} volume"), As::Percent),
                ["muted"] => (format!("{name} mute"), As::OnOff),
                ["to_mic"] => (format!("Friends hear {name}"), As::OnOff),
                ["usual"] => (format!("{name} as Windows' output"), As::OnOff),
                ["programs"] => (format!("{name} apps"), As::Hidden),
                ["off_stream"] => (format!("{name} on stream"), As::OffOn),
                ["effects", "#", more @ ..] => (format!("{} on {name}", at(with, &op.path[..4]).map(effect_name).unwrap_or_default()), if more == ["on"] { As::OnOff } else { As::Hidden }),
                ["effects", ..] => (format!("{name} effects"), As::Hidden),
                ["color"] => (format!("{name} color"), As::Hidden),
                ["icon"] => (format!("{name} icon"), As::Hidden),
                ["the_rest"] => (format!("{name} gets all other apps"), As::OnOff),
                ["mic_level"] => (format!("{name} volume for friends"), As::Percent),
                ["stream_level"] => (format!("{name} volume on stream"), As::Percent),
                ["in_mixes", ..] => (format!("{name} in your mixes"), As::Hidden),
                ["games_start_at"] => (format!("New game volume in {name}"), As::Percent),
                ["games_start_full"] => (format!("New games at full volume in {name}"), As::OnOff),
                ["out_of_shares"] => (format!("{name} kept out of screen shares"), As::OnOff),
                _ => (name, As::Hidden),
            }
        }
        ("cooling.json", ["on"]) => plain("Fan control", As::OnOff),
        ("cooling.json", ["names", ..]) => plain("Fan name", As::Text),
        ("cooling.json", ["warnings", ..]) => plain("Temperature warnings", As::Hidden),
        ("cooling.json", ["assigned", _]) => match op.path.last() {
            Some(Step::Key(serial)) => (format!("{} preset", fan_name(serial, with)), As::Hidden),
            _ => plain("Fan presets", As::Hidden),
        },
        ("cooling.json", ["presets", "*", rest @ ..]) => match rest {
            [] => came(op, "Fan preset", &item(2)),
            ["name"] => plain("Fan preset name", As::Text),
            _ => (format!("Fan preset {}", item(2)), As::Hidden),
        },
        ("cooling.json", ["presets"]) => plain("Fan presets", As::Hidden),
        ("cooling.json", ["lighting", rest @ ..]) => match rest {
            ["off"] => plain("Lights", As::OffOn),
            ["all"] => plain("Color for everything", As::Color),
            ["each", _] => match op.path.last() {
                Some(Step::Key(key)) => (format!("{} color", light_name(key, with)), As::Color),
                _ => plain("Colors", As::Hidden),
            },
            ["brightness"] => plain("Light brightness", As::Percent),
            [key @ ("card" | "memory" | "strips" | "keyboard" | "mat")] => (format!("Breakerbox lights the {}", match *key { "card" => "graphics card", "strips" => "light strips", "mat" => "mouse mat", other => other }), As::OnOff),
            ["effect"] => plain("Lighting effect", As::Text),
            ["speed"] => plain("Lighting speed", As::Text),
            ["second"] => plain("Second ring color", As::Color),
            ["first_ring"] => plain("Fan rings", As::Hidden),
            ["layers", "*", more @ ..] => match more {
                [] => came(op, "Lighting layer", &item(3)),
                ["on"] => (format!("Layer {}", item(3)), As::OnOff),
                ["brightness"] => (format!("Layer {} brightness", item(3)), As::Percent),
                _ => (format!("Layer {}", item(3)), As::Hidden),
            },
            ["layers", ..] => plain("Lighting layers", As::Hidden),
            ["own", ..] => plain("Lighting effect", As::Hidden),
            _ => plain("Lights", As::Hidden),
        },
        ("card-fans.json", ["steady"]) => plain("Graphics card fans", As::Percent),
        ("card-fans.json", _) => plain("Graphics card fans", As::Hidden),
        ("mouse.json", ["dpi"]) => plain("Pointer speed", As::Unit(" DPI")),
        ("mouse.json", ["rate"]) => plain("Report rate", As::Unit(" ms")),
        ("mouse.json", ["live"]) => plain("Onboard memory", As::OffOn),
        ("mouse-memory", ["speeds"]) => plain("Speeds stored in the mouse", As::Hidden),
        ("mouse-memory", ["profile"]) => plain("Mouse profile", As::Hidden),
        ("mouse-memory", [button]) => (format!("Mouse {button}"), As::Hidden),
        ("mouse-profiles", [_]) => match (op.before.as_ref().and_then(Value::as_str), op.after.as_ref().and_then(Value::as_str)) {
            (Some(name), None) => (format!("Mouse profile {name} removed"), As::Hidden),
            (None, Some(name)) => (format!("Mouse profile {name} added"), As::Hidden),
            _ => plain("Mouse profile name", As::Text),
        },
        ("look.json", ["mode"]) => plain("Dark or light", As::Text),
        ("look.json", ["accent"]) => plain("Accent color", As::Color),
        ("look.json", ["second"]) => plain("Second color", As::Color),
        ("look.json", ["dark" | "light", part]) => (format!("{} color", match *part { "background" => "Background", "surface" => "Tile", _ => "Text" }), As::Color),
        ("look.json", ["panel_radius"]) => plain("Tile corners", As::Text),
        ("look.json", ["control_radius"]) => plain("Button corners", As::Text),
        ("look.json", ["glass_opacity"]) => plain("See-through tiles", As::Hidden),
        ("look.json", ["glow"]) => plain("Glow", As::Text),
        ("look.json", ["density"]) => plain("Spacing", As::Text),
        ("look.json", ["text_size"]) => plain("Text size", As::Text),
        ("look.json", ["ui_scale"]) => plain("Interface size", As::Text),
        ("look.json", ["scale_with_window"]) => plain("Size follows the window", As::OnOff),
        ("camera-effects.json", [key]) => match *key {
            "mirror" => plain("Mirrored camera", As::OnOff),
            "flip" => plain("Camera upside down", As::OnOff),
            "look" => plain("Camera color look", As::Hidden),
            "strength" => plain("Color look strength", As::Percent),
            "blur" => plain("Background blur", As::OnOff),
            "blur_strength" => plain("Blur strength", As::Percent),
            "offered" => plain("Breakerbox Camera", As::OnOff),
            "guard_off" => plain("Keep other apps on Breakerbox Camera", As::OffOn),
            "high" => plain("Camera picture size", As::Unit("p")),
            "per_second" => plain("Camera frame rate", As::Unit(" fps")),
            "background" => plain("Picture behind you", As::Hidden),
            _ => plain("Camera", As::Hidden),
        },
        ("camera-settings.json", ["cameras", _, "settings", _]) => match op.path.last() {
            Some(Step::Key(name)) => (format!("Camera {}", spaced(name).to_lowercase()), As::Hidden),
            _ => plain("Camera", As::Hidden),
        },
        ("camera-settings.json", ["cameras", _, _]) => (format!("Camera {}", spaced(last).to_lowercase()), As::Text),
        ("headsets.json", [_, "sidetone"]) => plain("Headset sidetone", As::Text),
        ("headsets.json", [_, "auto_off"]) => plain("Headset turns off after", As::Unit(" min")),
        ("headsets.json", [_, "bands"]) => plain("Headset equalizer", As::Hidden),
        ("scenes.json", ["all", "*", ..]) => came(op, "Lighting scene", &item(2)),
        ("effects.json", [_, "*", ..]) => came(op, "Lighting effect", &item(2)),
        ("phones.json", ["*", ..]) => came(op, "Phone camera", &item(1)),
        ("profiles.json", ["active"]) => plain("Profile", As::Text),
        ("profiles.json", ["all", "*", rest @ ..]) => match rest {
            [] => came(op, "Profile", &item(2)),
            ["name"] => plain("Profile name", As::Text),
            ["shortcut"] => (format!("Profile {} shortcut", item(2)), As::Hidden),
            _ => (format!("Profile {}", item(2)), As::Hidden),
        },
        ("backups.json", _) => plain("Automatic backups", As::Text),
        ("start-with-windows", _) => plain("Start with Windows", As::OnOff),
        ("volumes", ["ears"]) => plain("Main volume", As::Percent),
        ("volumes", [program]) => (format!("{} volume", program.strip_suffix(".exe").unwrap_or(program)), As::Percent),
        ("key-remaps", _) => plain("Key remaps (after you sign out or restart)", As::Hidden),
        ("saved-looks", [name]) => came(op, "Look", name),
        _ => (area_name(area).to_string(), As::Hidden),
    }
}

/// Something of its own that was added, removed or changed as a whole.
fn came(op: &Op, sort: &str, name: &str) -> (String, As) {
    let there = |value: &Option<Value>| value.as_ref().is_some_and(|value| !value.is_null());
    let how = match (there(&op.before), there(&op.after)) {
        (false, true) if op.path.len() < 4 => " added",
        (true, false) if op.path.len() < 4 => " removed",
        _ => "",
    };
    (format!("{sort} {name}{how}"), As::Hidden)
}

/// What a camera setting reads.
fn camera_value(value: Option<&Value>) -> String {
    match value.and_then(Value::as_array).map(Vec::as_slice) {
        Some([_, Value::Bool(true)]) => "Auto".into(),
        Some([value, _]) => text(value),
        _ => String::new(),
    }
}

/// All that one change did, said in one line. `None` when none of it is worth a word.
pub fn describe(area: &str, ops: &[Op], before: &Value, after: &Value) -> Option<Said> {
    let mut ops: Vec<&Op> = ops.iter().filter(|op| !silent(area, &joined(&op.path))).collect();
    // A profile that is made, renamed or removed takes "the one in use" along.
    if area == "profiles.json" && ops.len() > 1 {
        ops.retain(|op| joined(&op.path) != "active");
    }
    let [first, others @ ..] = ops.as_slice() else { return None };
    // Something went and something came at the same place under another name: it was renamed.
    if let ([other], Some(Step::Item(field, _))) = (others, first.path.last())
        && field == "name"
        && (first.at, first.path.len()) == (other.at, other.path.len())
        && first.after.is_none()
        && other.before.is_none()
    {
        let name = |value: &Option<Value>| value.as_ref().and_then(|value| value["name"].as_str()).unwrap_or_default().to_string();
        let what = one(area, first, before).0;
        let sort = what.strip_suffix(&format!(" {} removed", name(&first.before))).unwrap_or(area_name(area));
        return Some(Said { what: format!("{sort} name"), from: name(&first.before), to: name(&other.after) });
    }
    let said = |op: &Op| one(area, op, if op.after.is_some() { after } else { before });
    let (what, how) = said(first);
    if others.is_empty() {
        let mut line = Said { from: shown(first.before.as_ref(), how), to: shown(first.after.as_ref(), how), what };
        if area == "camera-settings.json" && first.path.len() == 4 {
            (line.from, line.to) = (camera_value(first.before.as_ref()), camera_value(first.after.as_ref()));
        }
        if area == "mouse.json" && matches!(first.path.first(), Some(Step::Key(key)) if key == "rate") {
            let rate = |value: &Option<Value>| value.as_ref().and_then(Value::as_u64).map(|rate| crate::mouse::rate_label(rate as u8)).unwrap_or_default();
            (line.from, line.to) = (rate(&first.before), rate(&first.after));
        }
        if area == "cooling.json" && matches!(first.path.first(), Some(Step::Key(key)) if key == "assigned") {
            let preset = |value: &Option<Value>, root: &Value| match value {
                Some(id) => root["presets"].as_array().and_then(|all| all.iter().find(|preset| preset["id"] == *id)).and_then(|preset| preset["name"].as_str()).unwrap_or_default().to_string(),
                None => "Steady".to_string(),
            };
            (line.from, line.to) = (preset(&first.before, before), preset(&first.after, after));
        }
        return Some(line);
    }
    // Several at once: one name for them all, if they share one.
    let mut names: Vec<String> = others.iter().map(|op| said(op).0).chain([what.clone()]).collect();
    names.sort();
    names.dedup();
    let what = if names.len() == 1 {
        what
    } else if area == "cooling.json" && ops.iter().all(|op| matches!(op.path.first(), Some(Step::Key(key)) if key == "lighting")) {
        // An effect picked changes its speed or colors along with it.
        names.into_iter().find(|name| name == "Lighting effect").unwrap_or_else(|| "Lights".into())
    } else {
        // Several settings of one thing in a list go by its name.
        let shared = match (first.path.get(..2), &first.path[..]) {
            (Some(start @ [_, Step::Item(..)]), [_, _, _, ..]) if others.iter().all(|op| op.path.starts_with(start)) => at(after, start).and_then(|thing| thing["name"].as_str()).map(str::to_string),
            _ => None,
        };
        shared.map_or_else(|| format!("{}: {} settings", area_name(area), ops.len()), |name| format!("{name} settings"))
    };
    Some(Said { what, ..Said::default() })
}

#[cfg(test)]
mod tests {
    use super::super::patch::between;
    use super::*;
    use serde_json::json;

    fn line(area: &str, before: Value, after: Value) -> String {
        let said = describe(area, &between(&before, &after), &before, &after).unwrap_or_default();
        if said.from.is_empty() && said.to.is_empty() { said.what } else { format!("{}: {} → {}", said.what, said.from, said.to) }
    }

    #[test]
    fn changes_are_called_what_the_user_calls_them() {
        let sound = |level: u8, name: &str, muted: bool| json!({"listen_alone": muted, "channels": [{"serial": "A", "name": name, "level": level, "muted": muted}]});
        assert_eq!(line("micout.json", sound(60, "Game", false), sound(40, "Game", false)), "Game volume: 60% → 40%");
        assert_eq!(line("micout.json", sound(60, "Game", false), sound(60, "Game", true)), "Game mute: Off → On");
        assert_eq!(line("micout.json", sound(60, "Game", false), sound(60, "Games", false)), "Channel name: Game → Games");
        assert_eq!(line("micout.json", sound(60, "Game", false), sound(50, "Game", true)), "Game settings");
        assert_eq!(line("micout.json", sound(60, "Game", false), json!({"listen_alone": false, "channels": []})), "Channel Game removed");
        assert_eq!(line("micout.json", json!({"listen_alone": false}), json!({"listen_alone": true})), "", "it only follows from something else");
        let fans = |preset: u8, all: [u8; 3]| json!({"names": {"F": "Back"}, "seen": [], "presets": [{"id": 1, "name": "Quiet"}, {"id": 2, "name": "Balanced"}], "assigned": {"F": preset}, "lighting": {"all": all, "effect": "Steady", "off": false}});
        assert_eq!(line("cooling.json", fans(1, [255, 200, 0]), fans(2, [255, 200, 0])), "Back fan preset: Quiet → Balanced");
        assert_eq!(line("cooling.json", fans(1, [255, 200, 0]), fans(1, [0, 0, 255])), "Color for everything: #FFC800 → #0000FF");
        assert_eq!(line("scenes.json", json!({"all": [{"name": "Red", "lighting": 1}]}), json!({"all": [{"name": "Night", "lighting": 1}]})), "Lighting scene name: Red → Night");
        assert_eq!(line("scenes.json", json!({"all": []}), json!({"all": [{"name": "Night", "lighting": 1}]})), "Lighting scene Night added");
        assert_eq!(line("mouse.json", json!({"dpi": 800, "rate": 1}), json!({"dpi": 1600, "rate": 1})), "Pointer speed: 800 DPI → 1600 DPI");
        assert_eq!(line("mouse.json", json!({"rate": 1}), json!({"rate": 2})), "Report rate: 1000 Hz → 500 Hz");
        assert_eq!(line("camera-settings.json", json!({"cameras": {"x": {"settings": {"WhiteBalance": [5000, true]}}}}), json!({"cameras": {"x": {"settings": {"WhiteBalance": [4200, false]}}}})), "Camera white balance: Auto → 4200");
        assert_eq!(line("micout.json", json!({"effects": [{"on": false, "what": {"VoiceCleanup": {"strength": 60}}}]}), json!({"effects": [{"on": true, "what": {"VoiceCleanup": {"strength": 60}}}]})), "Voice cleanup on your microphone: Off → On");
        let profiles = |name: Option<&str>| json!({"active": name, "all": name.map(|name| json!({"name": name})).into_iter().collect::<Vec<_>>()});
        assert_eq!(line("profiles.json", profiles(None), profiles(Some("Gaming"))), "Profile Gaming added");
        assert_eq!(line("profiles.json", profiles(Some("Gaming")), profiles(Some("Games"))), "Profile name: Gaming → Games");
        assert_eq!(line("volumes", json!({"ears": 50}), json!({"ears": 65})), "Main volume: 50% → 65%");
    }
}
