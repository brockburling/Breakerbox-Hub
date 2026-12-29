//! Apps' own icons, for the Sound page. Where an app's file is comes
//! from Windows' own list of who plays sound: no app is opened or asked.
//! Its icon is read from that file once, the way Explorer does, and kept
//! as a small picture (`app-icons` beside the settings), so it is there
//! while the app is closed too.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Where the pictures are kept: told once, as the program starts.
pub fn keep_in(dir: &Path) {
    let _ = FOLDER.set(dir.join("app-icons"));
}

/// The picture kept for an app, by its file's name, whether it is there yet or not.
pub fn file(program: &str) -> Option<PathBuf> {
    Some(FOLDER.get()?.join(kept_as(program)?))
}

/// The name a picture is kept under: nothing in it a file's name can't have.
fn kept_as(program: &str) -> Option<String> {
    let name: String = program.to_lowercase().chars().map(|letter| if letter.is_alphanumeric() || " .-_".contains(letter) { letter } else { '_' }).collect();
    (!name.trim().is_empty()).then(|| format!("{}.png", name.trim()))
}

/// Keeps the icon of an app that has none yet. `device_path` is its file
/// as Windows' sound list gives it (`\Device\HarddiskVolume3\...`).
#[cfg(windows)]
pub fn learn(program: &str, device_path: &str) {
    let Some(kept) = file(program) else { return };
    if kept.is_file() {
        return;
    }
    let Some((side, rgba)) = real::on_a_drive(device_path).and_then(|path| real::icon_of(&path)) else { return };
    if let Some(folder) = kept.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let Ok(out) = std::fs::File::create(&kept) else { return };
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), side, side);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let written = encoder.write_header().and_then(|mut writer| writer.write_image_data(&rgba));
    if written.is_err() {
        let _ = std::fs::remove_file(&kept);
    }
}

#[cfg(windows)]
mod real {
    use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, ReleaseDC};
    use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
    use windows_sys::Win32::UI::Shell::SHDefExtractIconW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    const SIDE: u32 = 48;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// The same file by its drive's letter.
    pub fn on_a_drive(device_path: &str) -> Option<String> {
        if !device_path.starts_with(r"\Device\") {
            return Some(device_path.to_string());
        }
        ('A'..='Z').find_map(|letter| {
            let mut name = [0u16; 512];
            // SAFETY: a zero-ended name, and a buffer passed with its length.
            let length = unsafe { QueryDosDeviceW(wide(&format!("{letter}:")).as_ptr(), name.as_mut_ptr(), name.len() as u32) };
            let end = name.iter().position(|unit| *unit == 0).filter(|_| length > 0)?;
            let device = String::from_utf16_lossy(&name[..end]);
            let rest = device_path.strip_prefix(&device).filter(|rest| rest.starts_with('\\') && !device.is_empty())?;
            Some(format!("{letter}:{rest}"))
        })
    }

    /// A program file's own icon as red, green, blue and see-through for each dot.
    pub fn icon_of(path: &str) -> Option<(u32, Vec<u8>)> {
        // SAFETY: a zero-ended path; every handle Windows gives is let go
        // of again; the buffer is as large as the size asked for needs.
        unsafe {
            let mut icon: HICON = std::ptr::null_mut();
            if SHDefExtractIconW(wide(path).as_ptr(), 0, 0, &mut icon, std::ptr::null_mut(), SIDE) != 0 || icon.is_null() {
                return None;
            }
            let mut parts: ICONINFO = std::mem::zeroed();
            let known = GetIconInfo(icon, &mut parts) != 0;
            DestroyIcon(icon);
            if !known {
                return None;
            }
            let mut bytes = vec![0u8; (SIDE * SIDE * 4) as usize];
            let mut shape: BITMAPINFO = std::mem::zeroed();
            shape.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: SIDE as i32, biHeight: -(SIDE as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let screen = GetDC(std::ptr::null_mut());
            let rows = if parts.hbmColor.is_null() { 0 } else { GetDIBits(screen, parts.hbmColor, 0, SIDE, bytes.as_mut_ptr().cast(), &mut shape, DIB_RGB_COLORS) };
            ReleaseDC(std::ptr::null_mut(), screen);
            for part in [parts.hbmColor, parts.hbmMask] {
                if !part.is_null() {
                    DeleteObject(part);
                }
            }
            if rows == 0 {
                return None;
            }
            // An old icon says nothing about what is see-through: all of it is shown.
            let plain = bytes.as_chunks::<4>().0.iter().all(|dot| dot[3] == 0);
            for dot in bytes.as_chunks_mut::<4>().0 {
                dot.swap(0, 2);
                if plain {
                    dot[3] = 255;
                }
            }
            Some((SIDE, bytes))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_kept_under_a_name_a_file_can_have() {
        assert_eq!(kept_as("League of Legends.exe").as_deref(), Some("league of legends.exe.png"));
        assert_eq!(kept_as(r"..\odd:name.exe").as_deref(), Some(".._odd_name.exe.png"));
        assert_eq!(kept_as("  "), None);
    }

    /// On the user's PC only: the icons of what has sound open now, kept
    /// in the test's own settings folder. No app is opened.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn icons_of_what_plays_on_this_pc() {
        keep_in(&breakerbox_core::settings_dir());
        let running = breakerbox_audio::programs_running().unwrap();
        for output in breakerbox_audio::endpoints().unwrap().iter().filter(|endpoint| endpoint.flow == breakerbox_audio::Flow::Plays) {
            for session in output.sessions().unwrap_or_default() {
                let Some((_, name)) = running.iter().find(|(number, _)| *number == session.process) else { continue };
                if let Some(file) = &session.file {
                    learn(name, file);
                }
                println!("APP {} on {} | loud {:.4} | file {} | icon {}", crate::micout::app_name(name), output.name, session.loud(), session.file.is_some(), super::file(name).is_some_and(|file| file.is_file()));
            }
        }
    }

    /// Reads one icon every Windows has.
    #[cfg(windows)]
    #[test]
    fn a_programs_own_icon_is_read_from_its_file() {
        let windows = std::env::var("WINDIR").unwrap();
        let (side, dots) = real::icon_of(&format!(r"{windows}\explorer.exe")).expect("Explorer's icon");
        assert_eq!(dots.len(), (side * side * 4) as usize);
        assert!(dots.as_chunks::<4>().0.iter().any(|dot| dot[3] > 200) && dots.as_chunks::<4>().0.iter().any(|dot| dot[3] < 50), "a shape on nothing");
        assert_eq!(real::icon_of(r"C:\no such program.exe"), None);
        // The way Windows' sound list writes a path, and back.
        assert_eq!(real::on_a_drive(r"C:\as it is.exe").as_deref(), Some(r"C:\as it is.exe"));
        assert_eq!(real::on_a_drive(r"\Device\NoSuchDrive\a.exe"), None);
    }
}
