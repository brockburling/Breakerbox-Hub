//! A short record of what goes wrong with the lights (`lights-log.txt` in
//! the settings folder), so a flicker seen now and then can be looked
//! into afterwards. Stays on this PC. A line is only written when
//! something changes, and the file never gets long.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Past this many bytes the older half goes.
const MOST: usize = 64 * 1024;
/// The hub is sent its lights many times a second: a longer wait than
/// this is worth a line, since that is when a fan may flash.
const PAUSE: Duration = Duration::from_secs(1);
/// Lights left without word for this long are worth a line: some go back
/// to an effect of their own after about five seconds.
const LATE: Duration = Duration::from_secs(3);

pub struct LightLog {
    file: Option<PathBuf>,
    said: BTreeMap<&'static str, String>,
    turn: Option<Instant>,
    painted: Option<Instant>,
}

impl LightLog {
    /// Without a folder nothing is written.
    pub fn new(dir: Option<PathBuf>) -> LightLog {
        LightLog { file: dir.map(|dir| dir.join("lights-log.txt")), said: BTreeMap::new(), turn: None, painted: None }
    }

    /// How something stands now. Written down when that has changed.
    pub fn stands(&mut self, what: &'static str, how: String) {
        if self.said.get(what) != Some(&how) {
            self.write(&format!("{what}: {how}"));
            self.said.insert(what, how);
        }
    }

    /// The lights off the hub had their turn; none is due any more when `more` is false.
    pub fn turn(&mut self, more: bool) {
        if let Some(late) = self.turn.map(|turn| turn.elapsed()).filter(|late| *late > LATE) {
            self.write(&format!("the lights waited {:.1} seconds for their turn", late.as_secs_f32()));
        }
        self.turn = more.then(Instant::now);
    }

    /// The hub was sent its lights again, or there was nothing to send (`sent` false).
    pub fn painted(&mut self, sent: bool) {
        if let Some(pause) = self.painted.map(|last| last.elapsed()).filter(|pause| sent && *pause > PAUSE) {
            self.write(&format!("the hub went {:.1} seconds without its lights being sent", pause.as_secs_f32()));
        }
        if sent || self.painted.is_none_or(|last| last.elapsed() > PAUSE * 60) {
            self.painted = sent.then(Instant::now);
        }
    }

    fn write(&self, line: &str) {
        let Some(file) = &self.file else { return };
        crate::log::say("lights", line);
        let mut text = std::fs::read_to_string(file).unwrap_or_default();
        if text.len() > MOST {
            let half = text.len() / 2;
            let from = text.bytes().skip(half).position(|byte| byte == b'\n').map_or(text.len(), |at| half + at + 1);
            text = text.split_off(from);
        }
        text += &format!("{}  {line}\n", crate::backup::clock());
        let _ = std::fs::write(file, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_are_written_and_the_file_stays_short() {
        let dir = std::env::temp_dir().join(format!("breakerbox-lightlog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut log = LightLog::new(Some(dir.clone()));
        for how in ["InCharge", "InCharge", "Problem", "InCharge"] {
            log.stands("strips", how.into());
        }
        log.turn(true);
        log.turn(true);
        let text = std::fs::read_to_string(dir.join("lights-log.txt")).unwrap();
        assert_eq!(text.lines().count(), 3, "{text}");
        assert!(text.lines().nth(1).unwrap().ends_with("  strips: Problem"));
        std::fs::write(dir.join("lights-log.txt"), "an old line é\n".repeat(6000)).unwrap();
        log.stands("strips", "Off".into());
        let text = std::fs::read_to_string(dir.join("lights-log.txt")).unwrap();
        assert!(text.len() < MOST && text.ends_with("strips: Off\n") && text.starts_with("an old line"));
        let _ = std::fs::remove_dir_all(&dir);
        LightLog::new(None).stands("strips", "Off".into());
    }
}
