//! Temperature warnings: a threshold for something the PC reads, and
//! whether crossing it sends the fans to full.

/// A warning trips at its threshold and clears once the reading is this
/// many degrees below it, so one hovering at the line doesn't flicker.
pub const CLEARS_BELOW: f32 = 3.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    /// What is watched: a reading's id, or "coolant".
    pub sensor: String,
    /// In degrees Celsius.
    pub at: f32,
    pub fans_full: bool,
}

/// Which things are over their warning now. `before` is which were over
/// last time. A thing with no reading right now is not over.
pub fn over(warnings: &[Warning], readings: &[(String, f32)], before: &[String]) -> Vec<String> {
    let mut now: Vec<String> = Vec::new();
    for warning in warnings {
        let Some((_, celsius)) = readings.iter().find(|(sensor, _)| *sensor == warning.sensor) else { continue };
        let was = before.contains(&warning.sensor);
        if (*celsius >= warning.at || (was && *celsius > warning.at - CLEARS_BELOW)) && !now.contains(&warning.sensor) {
            now.push(warning.sensor.clone());
        }
    }
    now
}

/// Whether the fans are to run at full: some warning that asks for it is
/// over.
pub fn fans_full(warnings: &[Warning], over: &[String]) -> bool {
    warnings.iter().any(|warning| warning.fans_full && over.contains(&warning.sensor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn warning(sensor: &str, at: f32, fans_full: bool) -> Warning {
        Warning { sensor: sensor.into(), at, fans_full }
    }

    fn reads(readings: &[(&str, f32)]) -> Vec<(String, f32)> {
        readings.iter().map(|(sensor, celsius)| (sensor.to_string(), *celsius)).collect()
    }

    #[test]
    fn a_warning_trips_at_its_threshold_and_clears_a_few_degrees_below() {
        let warnings = [warning("gpu0", 85.0, false)];
        assert!(over(&warnings, &reads(&[("gpu0", 84.9)]), &[]).is_empty());
        let tripped = over(&warnings, &reads(&[("gpu0", 85.0)]), &[]);
        assert_eq!(tripped, ["gpu0"]);
        assert_eq!(over(&warnings, &reads(&[("gpu0", 83.0)]), &tripped), ["gpu0"], "cleared while still close to the line");
        assert!(over(&warnings, &reads(&[("gpu0", 82.0)]), &tripped).is_empty());
    }

    #[test]
    fn each_thing_has_its_own_and_one_that_cant_be_read_isnt_over() {
        let warnings = [warning("gpu0", 85.0, false), warning("cpu", 90.0, true), warning("coolant", 45.0, true)];
        let now = over(&warnings, &reads(&[("gpu0", 86.0), ("cpu", 70.0)]), &[]);
        assert_eq!(now, ["gpu0"]);
        assert!(!fans_full(&warnings, &now), "the one that is over doesn't ask for full fans");
        let now = over(&warnings, &reads(&[("gpu0", 60.0), ("cpu", 91.0), ("coolant", 30.0)]), &[]);
        assert_eq!(now, ["cpu"]);
        assert!(fans_full(&warnings, &now));
    }
}
