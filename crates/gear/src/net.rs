//! Lights on the home network: WLED strips, Govee lights with their
//! "LAN Control" switched on, and Philips Hue rooms through their bridge.
//!
//! Only what is said to them and what their answers mean is here; the
//! sending is the app's. Every address is checked by `at_home` before
//! anything is sent to it: Breakerbox speaks to lights on the home
//! network only, by their numbers, and never looks a name up or goes
//! through to the internet.
//!
//! How each is spoken to is from its maker's own papers: WLED's (its
//! "UDP Realtime" page), Govee's "LAN API" guide, and Philips' Hue API
//! (rooms as "groups"; since 2026 a bridge only answers over HTTPS).
//! None was tried on a real light.

use std::net::IpAddr;

/// Whether an address is one of a home network's: the ranges kept for
/// private networks, and the ones a device gives itself when nothing
/// hands them out. Anything else is the internet, or this PC itself.
pub fn at_home(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(four) => four.is_private() || four.is_link_local(),
        IpAddr::V6(six) => {
            let first = six.segments()[0];
            // fc00::/7 (a network's own) and fe80::/10 (one cable's own).
            (first & 0xFE00) == 0xFC00 || (first & 0xFFC0) == 0xFE80
        }
    }
}

/// An address as the user typed it: numbers only, and on the home network.
pub fn home_address(typed: &str) -> Result<IpAddr, String> {
    let address: IpAddr = typed.trim().parse().map_err(|_| "Type the light's address in numbers, like 192.168.1.50.".to_string())?;
    if at_home(address) { Ok(address) } else { Err("That address isn't on a home network. Breakerbox only talks to lights on your home network.".to_string()) }
}

/// Where WLED takes colors.
pub const WLED_PORT: u16 = 21324;
/// The most lights one message holds.
pub const WLED_MOST: usize = 490;

/// A color for each of a WLED strip's lights. `seconds`: how long it
/// keeps them once nothing more comes; it goes back to its own effect then.
pub fn wled_colors(colors: &[[u8; 3]], seconds: u8) -> Vec<u8> {
    // 2: red, green and blue for each light, from the first.
    let mut bytes = vec![2, seconds.max(1)];
    bytes.extend(colors.iter().take(WLED_MOST).flatten());
    bytes
}

/// What a WLED strip says of itself (`/json/info`): its name and how many lights it has.
pub fn wled_info(json: &str) -> Option<(String, usize)> {
    let said: serde_json::Value = serde_json::from_str(json).ok()?;
    let count = said["leds"]["count"].as_u64().filter(|count| *count > 0)? as usize;
    Some((said["name"].as_str().filter(|name| !name.trim().is_empty()).unwrap_or("WLED").trim().chars().take(40).collect(), count.min(WLED_MOST)))
}

/// Where a Govee light takes what it is told.
pub const GOVEE_PORT: u16 = 4003;

/// One color for a whole Govee light; black switches it off.
pub fn govee_color(color: [u8; 3], was_off: bool) -> Vec<String> {
    let told = |command: &str, data: serde_json::Value| serde_json::json!({"msg": {"cmd": command, "data": data}}).to_string();
    if color == [0, 0, 0] {
        return vec![told("turn", serde_json::json!({"value": 0}))];
    }
    let [red, green, blue] = color;
    let colored = told("colorwc", serde_json::json!({"color": {"r": red, "g": green, "b": blue}, "colorTemInKelvin": 0}));
    if was_off { vec![told("turn", serde_json::json!({"value": 1})), colored] } else { vec![colored] }
}

/// What a Hue bridge is asked for a key of Breakerbox's own. The round button on the bridge has to be pressed first.
pub fn hue_pair() -> String {
    serde_json::json!({"devicetype": "breakerbox#pc"}).to_string()
}

/// The bridge's answer to that: the key, or why not, in words for the user.
pub fn hue_paired(json: &str) -> Result<String, String> {
    let said: serde_json::Value = serde_json::from_str(json).map_err(|_| "The bridge's answer couldn't be read.".to_string())?;
    if let Some(key) = said[0]["success"]["username"].as_str().filter(|key| !key.is_empty() && key.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-')) {
        return Ok(key.to_string());
    }
    Err(match said[0]["error"]["type"].as_u64() {
        Some(101) => "Press the round button on top of the bridge first, then click Pair within half a minute.".to_string(),
        _ => "The bridge said no.".to_string(),
    })
}

/// The rooms and zones a bridge has (`/groups`): each one's number and name.
pub fn hue_rooms(json: &str) -> Vec<(String, String)> {
    let said: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let mut rooms: Vec<(String, String)> = said
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(number, room)| number.chars().all(|digit| digit.is_ascii_digit()) && matches!(room["type"].as_str(), Some("Room" | "Zone" | "LightGroup")))
        .filter_map(|(number, room)| Some((number.clone(), room["name"].as_str()?.trim().chars().take(40).collect())))
        .collect();
    rooms.sort_by_key(|(number, _)| number.parse::<u32>().unwrap_or(u32::MAX));
    rooms
}

/// One color for a room: as Hue takes it, a place in its own map of
/// colors and how bright. Black switches the room's lights off.
pub fn hue_color(color: [u8; 3]) -> String {
    if color == [0, 0, 0] {
        return serde_json::json!({"on": false}).to_string();
    }
    // Each part as light, not as a screen's number; then into the map Hue goes by.
    let light = |part: u8| {
        let part = f64::from(part) / 255.0;
        if part > 0.04045 { ((part + 0.055) / 1.055).powf(2.4) } else { part / 12.92 }
    };
    let (red, green, blue) = (light(color[0]), light(color[1]), light(color[2]));
    let x = red * 0.4124 + green * 0.3576 + blue * 0.1805;
    let y = red * 0.2126 + green * 0.7152 + blue * 0.0722;
    let z = red * 0.0193 + green * 0.1192 + blue * 0.9505;
    let sum = (x + y + z).max(1e-9);
    let round = |number: f64| (number * 10_000.0).round() / 10_000.0;
    // As bright as its brightest part, which is how a color reads on a strip.
    let bright = (f64::from(color.iter().copied().max().unwrap_or(0)) / 255.0 * 254.0).round().clamp(1.0, 254.0) as u8;
    serde_json::json!({"on": true, "bri": bright, "xy": [round(x / sum), round(y / sum)], "transitiontime": 4}).to_string()
}

/// Where devices on a network are asked who they are, and the question
/// for one kind of them ("_wled._tcp.local"). Asked from this PC, only
/// the home network hears it: it doesn't pass a router.
pub const MDNS: (&str, u16) = ("224.0.0.251", 5353);

pub fn mdns_question(service: &str) -> Vec<u8> {
    // No number of its own, one question: who offers this service (12), on any network (1).
    let mut bytes = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for part in service.split('.').filter(|part| !part.is_empty()) {
        bytes.push(part.len().min(63) as u8);
        bytes.extend(part.bytes().take(63));
    }
    bytes.extend([0, 0, 12, 0, 1]);
    bytes
}

/// Whether what came back is an answer about that kind of device.
pub fn mdns_answers(packet: &[u8], service: &str) -> bool {
    let first = service.split('.').find(|part| !part.is_empty()).unwrap_or(service).to_ascii_lowercase();
    // An answer (the top bit of the third byte) with at least one record, naming the service.
    packet.len() > 12 && packet[2] & 0x80 != 0 && (packet[6..8] != [0, 0] || packet[10..12] != [0, 0]) && packet.to_ascii_lowercase().windows(first.len()).any(|window| window == first.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_of_a_home_network_are_spoken_to() {
        for home in ["192.168.1.50", "10.0.0.7", "172.16.4.4", "172.31.255.1", "169.254.10.10", "fd12:3456::1", "fe80::1"] {
            assert!(at_home(home.parse().unwrap()), "{home}");
            assert!(home_address(&format!(" {home} ")).is_ok());
        }
        for away in ["8.8.8.8", "172.32.0.1", "192.169.1.1", "100.64.0.1", "127.0.0.1", "0.0.0.0", "255.255.255.255", "224.0.0.251", "2001:4860:4860::8888", "::1"] {
            assert!(!at_home(away.parse().unwrap()), "{away}");
            assert!(home_address(away).is_err());
        }
        // A name is never looked up.
        assert!(home_address("wled.local").is_err() && home_address("example.com").is_err() && home_address("").is_err());
    }

    #[test]
    fn a_wled_strip_gets_a_color_for_each_light_and_says_how_many_it_has() {
        assert_eq!(wled_colors(&[[1, 2, 3], [4, 5, 6]], 3), [2, 3, 1, 2, 3, 4, 5, 6]);
        assert_eq!(wled_colors(&vec![[9; 3]; 600], 0).len(), 2 + WLED_MOST * 3);
        assert_eq!(wled_info(r#"{"ver":"0.15.0","leds":{"count":120,"rgbw":false},"name":"Desk strip"}"#), Some(("Desk strip".to_string(), 120)));
        assert_eq!(wled_info(r#"{"leds":{"count":900},"name":" "}"#), Some(("WLED".to_string(), WLED_MOST)));
        assert_eq!((wled_info(r#"{"leds":{"count":0}}"#), wled_info("not json")), (None, None));
    }

    #[test]
    fn a_govee_light_is_given_one_color_and_switched_off_for_black() {
        let said = govee_color([255, 10, 0], false);
        assert_eq!(said.len(), 1);
        let told: serde_json::Value = serde_json::from_str(&said[0]).unwrap();
        assert_eq!((told["msg"]["cmd"].as_str(), told["msg"]["data"]["color"]["r"].as_u64(), told["msg"]["data"]["color"]["g"].as_u64()), (Some("colorwc"), Some(255), Some(10)));
        let on_again = govee_color([1, 1, 1], true);
        assert!(on_again.len() == 2 && on_again[0].contains(r#""cmd":"turn""#) && on_again[0].contains(r#""value":1"#));
        assert_eq!(govee_color([0, 0, 0], false), [r#"{"msg":{"cmd":"turn","data":{"value":0}}}"#]);
    }

    #[test]
    fn a_hue_bridge_gives_a_key_once_its_button_was_pressed_and_lists_its_rooms() {
        assert_eq!(hue_pair(), r#"{"devicetype":"breakerbox#pc"}"#);
        assert_eq!(hue_paired(r#"[{"success":{"username":"abcDEF123-x"}}]"#), Ok("abcDEF123-x".to_string()));
        assert!(hue_paired(r#"[{"error":{"type":101,"address":"","description":"link button not pressed"}}]"#).unwrap_err().contains("round button"));
        assert!(hue_paired(r#"[{"success":{"username":"../x"}}]"#).is_err() && hue_paired("oops").is_err());
        let rooms = hue_rooms(r#"{"10":{"name":"Bedroom","type":"Room"},"2":{"name":"Office","type":"Room"},"3":{"name":"TV","type":"Entertainment"},"x":{"name":"Odd","type":"Room"}}"#);
        assert_eq!(rooms, [("2".to_string(), "Office".to_string()), ("10".to_string(), "Bedroom".to_string())]);
        assert!(hue_rooms("[]").is_empty());
        // Red is in the red corner of Hue's map; white in the middle; black is off.
        let color = |color| serde_json::from_str::<serde_json::Value>(&hue_color(color)).unwrap();
        let red = color([255, 0, 0]);
        assert_eq!((red["on"].as_bool(), red["bri"].as_u64()), (Some(true), Some(254)));
        assert!((red["xy"][0].as_f64().unwrap() - 0.64).abs() < 0.001 && (red["xy"][1].as_f64().unwrap() - 0.33).abs() < 0.001);
        let white = color([128, 128, 128]);
        assert!((white["xy"][0].as_f64().unwrap() - 0.3127).abs() < 0.001 && white["bri"].as_u64() == Some(127));
        assert_eq!(hue_color([0, 0, 0]), r#"{"on":false}"#);
    }

    #[test]
    fn devices_are_asked_who_they_are_and_only_an_answer_about_them_counts() {
        let asked = mdns_question("_wled._tcp.local");
        assert_eq!(&asked[..12], &[0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&asked[12..], b"\x05_wled\x04_tcp\x05local\x00\x00\x0c\x00\x01");
        let mut answer = vec![0, 0, 0x84, 0, 0, 0, 0, 1, 0, 0, 0, 0];
        answer.extend(b"\x05_WLED\x04_tcp\x05local\x00");
        assert!(mdns_answers(&answer, "_wled._tcp.local"));
        assert!(!mdns_answers(&answer, "_hue._tcp.local"), "about another kind of device");
        assert!(!mdns_answers(&asked, "_wled._tcp.local"), "a question isn't an answer");
    }
}
