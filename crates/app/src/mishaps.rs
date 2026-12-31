//! What goes wrong is written down, so it can be found out why.
//!
//! A part of Breakerbox that stops with an error leaves a line in
//! `problems.txt` in the settings folder: when, which part, and where in
//! the code. "Copy PC details" shows the latest few. Nothing is sent
//! anywhere.

use std::path::{Path, PathBuf};

const FILE: &str = "problems.txt";
/// How many are kept.
const KEPT: usize = 20;

/// From now on every such error in this program is noted in `dir`.
pub fn watch(dir: PathBuf) {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |what| {
        let part = std::thread::current().name().unwrap_or("a part without a name").to_string();
        let said = what.payload().downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| what.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let place = what.location().map(|at| format!("{}:{}", short(at.file()), at.line())).unwrap_or_default();
        note(&dir, &format!("{part}: {} ({place})", one_line(&said)));
        before(what);
    }));
}

/// The last two steps of a file's path: enough to find it by, and none of
/// the folders above it.
fn short(file: &str) -> String {
    let steps: Vec<&str> = file.split(['/', '\\']).collect();
    steps[steps.len().saturating_sub(2)..].join("/")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// Adds a line, with the time and version, and lets the oldest go.
pub fn note(dir: &Path, what: &str) {
    crate::log::say("problem", what);
    let mut lines = latest(dir, KEPT - 1);
    lines.push(format!("{}  {}  {what}", crate::backup::clock(), breakerbox_core::VERSION));
    let _ = std::fs::create_dir_all(dir).and_then(|()| breakerbox_core::write_whole(&dir.join(FILE), (lines.join("\r\n") + "\r\n").as_bytes()));
}

/// The latest ones, the newest last.
pub fn latest(dir: &Path, most: usize) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(FILE)).unwrap_or_default();
    let lines: Vec<String> = text.lines().filter(|line| !line.trim().is_empty()).map(str::to_string).collect();
    lines[lines.len().saturating_sub(most)..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_problems_are_kept_without_whole_paths() {
        let dir = std::env::temp_dir().join(format!("breakerbox-mishaps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(latest(&dir, 5).is_empty());
        for number in 0..KEPT + 3 {
            note(&dir, &format!("part: thing {number}"));
        }
        let all = latest(&dir, 100);
        assert_eq!(all.len(), KEPT);
        assert!(all[KEPT - 1].ends_with(&format!("thing {}", KEPT + 2)) && all[0].ends_with("thing 3"), "{all:?}");
        assert_eq!(short(r"C:\Users\someone\.cargo\registry\eframe\src\run.rs"), "src/run.rs");
        assert_eq!(one_line("two\n  lines"), "two lines");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
