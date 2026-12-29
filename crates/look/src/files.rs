//! Where looks are kept: `look.json` for the one in use, and a `looks`
//! folder of named ones.

use crate::ThemeSettings;
use std::io;
use std::path::{Path, PathBuf};

fn look_file(dir: &Path) -> PathBuf {
    dir.join("look.json")
}

/// The look in use. A missing file gives the default. A file that can't be
/// understood is set aside as `look.json.bad` (never overwritten in place)
/// and the default is used.
pub fn load(dir: &Path) -> ThemeSettings {
    let file = look_file(dir);
    let Ok(text) = std::fs::read_to_string(&file) else { return ThemeSettings::default() };
    match serde_json::from_str(&text) {
        // The first look, never changed, isn't a choice to keep: the
        // look that replaced it is used.
        Ok(look) if look == ThemeSettings::BLOCKS => ThemeSettings::default(),
        Ok(look) => look,
        Err(_) => {
            let _ = std::fs::rename(&file, dir.join("look.json.bad"));
            ThemeSettings::default()
        }
    }
}

/// Saves the look in use: written beside the old file first, then swapped
/// in, so a crash mid-save can't leave half a file.
pub fn save(dir: &Path, look: &ThemeSettings) -> io::Result<()> {
    write_swapped(&look_file(dir), look)
}

fn write_swapped(file: &Path, look: &ThemeSettings) -> io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, serde_json::to_string_pretty(look).map_err(io::Error::other)?)?;
    std::fs::rename(&part, file)
}

fn named_file(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let plain = !name.is_empty()
        && name.len() <= 64
        && name == name.trim()
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.chars().any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c));
    if !plain {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "a look's name can't hold that"));
    }
    Ok(dir.join("looks").join(format!("{name}.json")))
}

/// Saves a look under a name of the user's choosing.
pub fn save_named(dir: &Path, name: &str, look: &ThemeSettings) -> io::Result<()> {
    write_swapped(&named_file(dir, name)?, look)
}

/// Forgets a saved look. One that isn't there is no trouble.
pub fn remove_named(dir: &Path, name: &str) -> io::Result<()> {
    match std::fs::remove_file(named_file(dir, name)?) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

/// The saved looks' names, in order.
pub fn list_named(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir.join("looks")) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub fn load_named(dir: &Path, name: &str) -> Option<ThemeSettings> {
    let text = std::fs::read_to_string(named_file(dir, name).ok()?).ok()?;
    serde_json::from_str(&text).ok()
}
