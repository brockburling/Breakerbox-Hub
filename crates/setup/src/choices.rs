//! What Setup was asked to do, and the folder it installs in.

use std::path::{Path, PathBuf};

/// The drivers whose own installers are to be run as well.
#[derive(Debug, PartialEq, Eq, Clone, Copy, Default)]
pub struct Drivers {
    /// PawnIO: memory lights, and the processor's temperature.
    pub pawnio: bool,
    /// usbip-win2: the microphone and the sound channels.
    pub usbip: bool,
}

/// What Setup was started to do.
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// Show the window.
    Window,
    /// Install without a window. The window does this itself through a
    /// copy of Setup started with Windows' permission, when the folder
    /// needs it; `error_file` is where that copy writes what went wrong.
    Install { dir: PathBuf, desktop: bool, drivers: Drivers, error_file: Option<PathBuf> },
}

/// Reads the words Setup was started with.
pub fn asked(arguments: &[String]) -> Result<Asked, String> {
    if arguments.is_empty() {
        return Ok(Asked::Window);
    }
    let (mut dir, mut desktop, mut drivers, mut error_file) = (None, false, Drivers::default(), None);
    let mut words = arguments.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--install" => dir = Some(usable(words.next().ok_or("--install needs a folder after it.")?)?),
            "--desktop" => desktop = true,
            "--pawnio" => drivers.pawnio = true,
            "--usbip" => drivers.usbip = true,
            "--error-file" => error_file = Some(PathBuf::from(words.next().ok_or("--error-file needs a file after it.")?)),
            other => return Err(format!("Setup doesn't know \"{other}\".")),
        }
    }
    match dir {
        Some(dir) => Ok(Asked::Install { dir, desktop, drivers, error_file }),
        None => Err("Setup was given options but no folder to install in.".to_string()),
    }
}

/// The words for a copy of Setup that is to install without a window.
pub fn elevated_arguments(dir: &Path, desktop: bool, drivers: Drivers, error_file: &Path) -> String {
    let desktop = if desktop { " --desktop" } else { "" };
    let pawnio = if drivers.pawnio { " --pawnio" } else { "" };
    let usbip = if drivers.usbip { " --usbip" } else { "" };
    format!("--install \"{}\"{desktop}{pawnio}{usbip} --error-file \"{}\"", dir.display(), error_file.display())
}

/// The folder to install in when the user picks a folder in Windows' box:
/// a Breakerbox folder inside it, unless it is one already.
pub fn folder_for(picked: &Path) -> PathBuf {
    let already = picked.file_name().is_some_and(|name| name.eq_ignore_ascii_case("Breakerbox Hub"));
    if already { picked.to_path_buf() } else { picked.join("Breakerbox Hub") }
}

/// The folder Setup offers first: where Breakerbox already is, or
/// `Program Files`.
pub fn first_folder(installed: Option<&Path>, program_files: Option<&Path>) -> PathBuf {
    match (installed, program_files) {
        (Some(installed), _) => installed.to_path_buf(),
        (None, Some(program_files)) => program_files.join("Breakerbox Hub"),
        (None, None) => PathBuf::from(r"C:\Breakerbox Hub"),
    }
}

/// The folder as typed, tidied: a whole path (a drive and at least one
/// folder), with nothing in it Windows won't have in a folder's name.
pub fn usable(typed: &str) -> Result<PathBuf, String> {
    let tidy = typed.trim().trim_matches('"').trim().trim_end_matches(['\\', '/']);
    if tidy.is_empty() {
        return Err("Choose a folder to install Breakerbox Hub in.".to_string());
    }
    let path = Path::new(tidy);
    let after_the_drive = tidy.get(2..).unwrap_or("");
    if !path.is_absolute() || path.parent().is_none() || after_the_drive.contains(['<', '>', '"', '|', '?', '*', ':']) {
        return Err(format!("\"{tidy}\" isn't a folder Breakerbox Hub can be installed in. It needs a drive and a folder, like D:\\Apps\\Breakerbox Hub."));
    }
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &[&str]) -> Vec<String> {
        line.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn started_plainly_it_shows_its_window() {
        assert_eq!(asked(&[]), Ok(Asked::Window));
    }

    #[test]
    fn it_can_be_told_to_install_without_a_window() {
        let told = asked(&words(&["--install", r"D:\Apps\Breakerbox Hub", "--desktop", "--pawnio", "--usbip", "--error-file", r"C:\Temp\why.txt"]));
        let wanted = Asked::Install { dir: PathBuf::from(r"D:\Apps\Breakerbox Hub"), desktop: true, drivers: Drivers { pawnio: true, usbip: true }, error_file: Some(PathBuf::from(r"C:\Temp\why.txt")) };
        assert_eq!(told, Ok(wanted));
        let plain = asked(&words(&["--install", r"D:\Apps\Breakerbox Hub"]));
        assert_eq!(plain, Ok(Asked::Install { dir: PathBuf::from(r"D:\Apps\Breakerbox Hub"), desktop: false, drivers: Drivers::default(), error_file: None }));
    }

    #[test]
    fn words_it_doesnt_know_are_refused_not_guessed_at() {
        assert!(asked(&words(&["--install"])).is_err(), "no folder given");
        assert!(asked(&words(&["--instal", r"D:\Apps"])).is_err());
        assert!(asked(&words(&["--install", "Breakerbox Hub"])).is_err(), "not a whole path");
    }

    #[test]
    fn what_it_tells_its_permitted_self_reads_back_the_same() {
        let line = elevated_arguments(Path::new(r"C:\Program Files\Breakerbox Hub"), true, Drivers { pawnio: true, usbip: true }, Path::new(r"C:\Users\Someone\Temp\why.txt"));
        assert_eq!(line, r#"--install "C:\Program Files\Breakerbox Hub" --desktop --pawnio --usbip --error-file "C:\Users\Someone\Temp\why.txt""#);
        let line = elevated_arguments(Path::new(r"D:\Apps\Breakerbox Hub"), false, Drivers { usbip: true, ..Drivers::default() }, Path::new(r"C:\Temp\why.txt"));
        assert_eq!(line, r#"--install "D:\Apps\Breakerbox Hub" --usbip --error-file "C:\Temp\why.txt""#);
    }

    #[test]
    fn a_picked_folder_gets_a_breakerbox_folder_inside_it() {
        assert_eq!(folder_for(Path::new(r"D:\Apps")), PathBuf::from(r"D:\Apps\Breakerbox Hub"));
        assert_eq!(folder_for(Path::new(r"D:\")), PathBuf::from(r"D:\Breakerbox Hub"));
        assert_eq!(folder_for(Path::new(r"D:\Apps\breakerbox hub")), PathBuf::from(r"D:\Apps\breakerbox hub"), "already one");
    }

    #[test]
    fn it_offers_the_folder_breakerbox_is_already_in_or_program_files() {
        let there = Path::new(r"D:\Apps\Breakerbox Hub");
        let program_files = Path::new(r"C:\Program Files");
        assert_eq!(first_folder(Some(there), Some(program_files)), there);
        assert_eq!(first_folder(None, Some(program_files)), PathBuf::from(r"C:\Program Files\Breakerbox Hub"));
        assert_eq!(first_folder(None, None), PathBuf::from(r"C:\Breakerbox Hub"));
    }

    #[test]
    fn the_typed_folder_is_tidied_and_checked() {
        assert_eq!(usable(r"  D:\Apps\Breakerbox Hub\ "), Ok(PathBuf::from(r"D:\Apps\Breakerbox Hub")));
        assert_eq!(usable(r#""D:\Apps\Breakerbox Hub""#), Ok(PathBuf::from(r"D:\Apps\Breakerbox Hub")), "pasted with its quotes");
        for bad in ["", "   ", "Breakerbox Hub", r"Apps\Breakerbox Hub", r"D:\", "D:", r"D:\Apps\Break*box"] {
            assert!(usable(bad).is_err(), "{bad:?} was taken as a folder to install in");
        }
    }
}
