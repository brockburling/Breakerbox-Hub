//! Fan curves made in other programs, read from the settings file the
//! user points at, to be brought over as presets. Only ever a read.
//! iCUE's own file has a reader of its own (`icue`).

use crate::icue::Curve;
use breakerbox_core::{FanRule, Follows};
use serde_json::Value;

/// What a curve goes by, as near as the other program's name for its
/// sensor says.
fn follows_of(sensor: &str) -> Follows {
    let sensor = sensor.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| sensor.contains(part));
    if has(&["gpu", "nvidia", "radeon"]) {
        Follows::Gpu
    } else if has(&["liquid", "coolant", "water"]) {
        Follows::Coolant
    } else {
        Follows::Cpu
    }
}

/// One point, however it was written: "40,35", [40, 35], or an object
/// with a temperature and a speed under some name.
fn point_of(point: &Value) -> Option<(f32, u8)> {
    let (at, speed) = match point {
        Value::String(text) => {
            let (at, speed) = text.split_once([',', ';'])?;
            (at.trim().parse::<f32>().ok()?, speed.trim().parse::<f32>().ok()?)
        }
        Value::Array(pair) => (pair.first()?.as_f64()? as f32, pair.get(1)?.as_f64()? as f32),
        Value::Object(named) => {
            let read = |names: &[&str]| names.iter().find_map(|name| named.get(*name)?.as_f64());
            (read(&["X", "x", "Temperature", "temperature", "Temp", "temp"])? as f32, read(&["Y", "y", "Speed", "speed", "Percent", "percent", "Command", "command"])? as f32)
        }
        _ => return None,
    };
    ((-50.0..=150.0).contains(&at) && (0.0..=100.0).contains(&speed)).then_some((at, speed.round() as u8))
}

/// The curves in a Fan Control settings file (the program by Rem0o, which
/// keeps its settings as JSON): anything in it with a name and a list of
/// points, wherever it sits, and anything with a name and a lowest and
/// highest temperature and speed, as a line between the two. The same
/// curve is brought once.
pub fn read_fan_control(text: &str) -> Vec<Curve> {
    let Ok(whole) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) else { return Vec::new() };
    let mut curves: Vec<Curve> = Vec::new();
    let mut left = vec![&whole];
    while let Some(value) = left.pop() {
        match value {
            Value::Array(values) => left.extend(values.iter().rev()),
            Value::Object(named) => {
                left.extend(named.values().rev());
                let Some(name) = named.get("Name").or(named.get("name")).and_then(Value::as_str).filter(|name| !name.trim().is_empty()) else { continue };
                let sensor = named.get("SelectedTempSource").or(named.get("TemperatureSource")).map(Value::to_string).unwrap_or_default();
                let number = |name: &str| named.get(name).and_then(Value::as_f64).map(|value| value as f32);
                let mut points: Vec<(f32, u8)> = match named.get("Points").or(named.get("points")) {
                    Some(Value::Array(points)) => points.iter().filter_map(point_of).collect(),
                    _ => match (number("MinimumTemperature"), number("MaximumTemperature"), number("MinimumCommand"), number("MaximumCommand")) {
                        (Some(low), Some(high), Some(slow), Some(fast)) if high > low => vec![(low, slow.clamp(0.0, 100.0).round() as u8), (high, fast.clamp(0.0, 100.0).round() as u8)],
                        _ => continue,
                    },
                };
                points.sort_by(|a, b| a.0.total_cmp(&b.0));
                points.dedup_by(|a, b| a.0 == b.0);
                if points.len() < 2 {
                    continue;
                }
                let rule = FanRule { follows: follows_of(&sensor), points, steps: false };
                if !curves.iter().any(|curve| curve.rule == rule) {
                    curves.push(Curve { name: name.trim().to_string(), rule });
                }
            }
            _ => {}
        }
    }
    curves
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_found_wherever_they_sit_and_however_their_points_are_written() {
        let text = r#"{"__VERSION__":"1","Main":{"Controls":[{"Name":"Fan 1","Enable":true}],"FanCurves":[
            {"Name":"Case","SelectedTempSource":{"Identifier":"/gpu-nvidia/0/temperature/0"},"Points":["60,50","30,20","80,100"]},
            {"Name":"Pump","SelectedTempSource":{"Identifier":"/lpc/liquid/temperature/1"},"Points":[[25,40],[45,100]]},
            {"Name":"Line","SelectedTempSource":{"Identifier":"/amdcpu/0/temperature/2"},"MinimumTemperature":40,"MaximumTemperature":75,"MinimumCommand":20,"MaximumCommand":90},
            {"Name":"Again","SelectedTempSource":{"Identifier":"/amdcpu/0/temperature/2"},"Points":[{"X":40,"Y":20},{"X":75,"Y":90}]},
            {"Name":"Flat","SelectedTempSource":null,"SelectedCommand":50},
            {"Name":"Broken","Points":["60,500","x"]}]}}"#;
        let curves = read_fan_control(text);
        let names: Vec<&str> = curves.iter().map(|curve| curve.name.as_str()).collect();
        assert_eq!(names, ["Case", "Pump", "Line"], "the same line twice comes once; a fan, a flat speed and a broken one are left out");
        assert_eq!(curves[0].rule, FanRule { follows: Follows::Gpu, points: vec![(30.0, 20), (60.0, 50), (80.0, 100)], steps: false });
        assert_eq!((curves[1].rule.follows, curves[2].rule.follows), (Follows::Coolant, Follows::Cpu));
        assert_eq!(curves[2].rule.points, vec![(40.0, 20), (75.0, 90)]);
        assert!(read_fan_control("not json").is_empty() && read_fan_control("{}").is_empty());
    }
}
