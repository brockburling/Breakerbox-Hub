//! Breakerbox Camera, from the Hub's side: registering its library with
//! Windows (once, with Windows' permission), and offering the camera to
//! other programs while the user has it switched on.

use breakerbox_install::{Hive, Key};
use breakerbox_vcam::feed::{Offered, windows_makes_cameras};
use breakerbox_vcam::shared::{CAMERA_NAME, CLASS_ID_TEXT};
use breakerbox_vcam::show::SHOW_ID_TEXT;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};

/// The library as the build makes it, and as it is kept beside the
/// program for Windows to load (so a new build never fights Windows for
/// the file).
const BUILT: &str = "breakerbox_vcam.dll";
const KEPT: &str = "Breakerbox Camera.dll";

/// The class this Windows needs to know: its own camera service's on
/// Windows 11, and the one programs load on Windows 10.
fn class_here() -> &'static str {
    if windows_makes_cameras() { CLASS_ID_TEXT } else { SHOW_ID_TEXT }
}

/// Where Windows is told about a class, and where its library is.
fn keys(class: &str) -> (Key, Key) {
    let class = format!("Software\\Classes\\CLSID\\{class}");
    (Key { hive: Hive::LocalMachine, path: class.clone() }, Key { hive: Hive::LocalMachine, path: format!("{class}\\InprocServer32") })
}

/// The library Windows has been told of, if it has and the file is
/// there. Only looks.
pub fn registered() -> Option<PathBuf> {
    let file = PathBuf::from(keys(class_here()).1.text("")?);
    file.is_file().then_some(file)
}

/// Breakerbox Camera's library as built into a release; empty in a
/// development build, which has the freshly built file beside it.
const INSIDE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/camera.bin"));

/// The library to register: the one beside the program, brought up to
/// date from the one inside the program (a release) or from a fresh
/// build beside it (a development build), where it can be replaced.
fn library(beside: &Path) -> io::Result<PathBuf> {
    let kept = beside.join(KEPT);
    let fresh: Option<Vec<u8>> = if INSIDE.is_empty() { std::fs::read(beside.join(BUILT)).ok() } else { Some(INSIDE.to_vec()) };
    if let Some(fresh) = fresh
        && std::fs::read(&kept).ok().as_deref() != Some(fresh.as_slice())
        && std::fs::write(&kept, &fresh).is_err()
        && kept.is_file()
    {
        // In use by Windows, which lets a file it holds be renamed but
        // not replaced: the old one is moved aside (Windows keeps using
        // it until it next starts the camera afresh) and the new one put
        // in its place.
        let aside = (0..50).map(|number| beside.join(format!("Breakerbox Camera.old{number}.dll"))).find(|aside| std::fs::remove_file(aside).is_ok() || !aside.exists());
        if let Some(aside) = aside
            && std::fs::rename(&kept, &aside).is_ok()
            && std::fs::write(&kept, &fresh).is_err()
        {
            // Put back, rather than leave nothing where Windows looks.
            let _ = std::fs::rename(&aside, &kept);
        }
    }
    if kept.is_file() { Ok(kept) } else { Err(io::Error::new(io::ErrorKind::NotFound, "Breakerbox Camera's file isn't beside the program")) }
}

/// At start: where the library is registered, the copy Windows loads
/// is brought up to date with a fresh build. No permission needed: the
/// key stays as it is.
pub fn keep_library_fresh() {
    if registered().is_some()
        && let Ok(exe) = std::env::current_exe()
        && let Some(beside) = exe.parent()
    {
        let _ = library(beside);
    }
}

/// Tells Windows where Breakerbox Camera's library is. Needs Windows'
/// permission. This one key is all that is written, until the camera is
/// switched on in Windows 10 (which puts it in the list of cameras).
pub fn register() -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let file = library(exe.parent().ok_or_else(|| io::Error::other("no folder"))?)?;
    let (class, library) = keys(class_here());
    class.set_text("", CAMERA_NAME)?;
    library.set_text("", &file.to_string_lossy())?;
    library.set_text("ThreadingModel", "Both")
}

/// Takes the key away again. Needs Windows' permission.
pub fn unregister() -> io::Result<()> {
    forget_windows_10()?;
    forget(CLASS_ID_TEXT)
}

fn forget(class: &str) -> io::Result<()> {
    let (class, library) = keys(class);
    if library.exists() {
        library.remove()?;
    }
    if class.exists() {
        class.remove()?;
    }
    Ok(())
}

/// The camera as Windows 10 has it, out of the list of cameras and
/// forgotten. Nothing to do where it never was there.
fn forget_windows_10() -> io::Result<()> {
    if keys(SHOW_ID_TEXT).0.exists() {
        let _ = breakerbox_vcam::show::unlist();
        forget(SHOW_ID_TEXT)?;
    }
    Ok(())
}

/// As Breakerbox is uninstalled: the key goes, where it is this copy's.
/// Another copy's (a development build's, say) stays.
pub fn take_away() {
    let here = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let ours = |class: &str| keys(class).1.text("").is_some_and(|file| here.as_ref().is_some_and(|here| in_folder(&file, here)));
    if ours(CLASS_ID_TEXT) || ours(SHOW_ID_TEXT) {
        let _ = unregister();
        breakerbox_vcam::feed::forget_format();
    }
}

fn in_folder(file: &str, folder: &Path) -> bool {
    let tidy = |path: &Path| path.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
    Path::new(file).parent().is_some_and(|parent| tidy(parent) == tidy(folder))
}

/// Registers from a Breakerbox that may not have Windows' permission:
/// done here if it has, and otherwise by a second start of the program
/// that Windows asks the user about.
pub fn ask_register() -> Result<(), String> {
    if breakerbox_install::is_elevated() {
        return register().map_err(|err| format!("Breakerbox Camera couldn't be registered: {err}."));
    }
    let code = std::env::current_exe().and_then(|exe| breakerbox_install::run_elevated(&exe, "--register-camera")).map_err(|err| format!("Windows didn't allow this: {err}."))?;
    if code == 0 { Ok(()) } else { Err("Breakerbox Camera couldn't be registered.".to_string()) }
}

/// The thread that keeps the camera offered, and the way to end it.
/// A thread of its own: the camera has to be made and let go of in one
/// place, apart from the window's own thread.
static OFFERED: Mutex<Option<(Sender<()>, std::thread::JoinHandle<()>)>> = Mutex::new(None);

pub fn is_offered() -> bool {
    OFFERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_some()
}

/// Offers Breakerbox Camera to other programs, or takes it away.
pub fn offer(on: bool) -> Result<(), String> {
    let mut offered = OFFERED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !on {
        if let Some((stop, thread)) = offered.take() {
            let _ = stop.send(());
            let _ = thread.join();
        }
        return Ok(());
    }
    if offered.is_some() {
        return Ok(());
    }
    if registered().is_none() {
        return Err("Breakerbox Camera isn't registered with Windows yet.".to_string());
    }
    // Windows 10 made into Windows 11 since: the old way out of the list,
    // or programs would show two.
    if windows_makes_cameras() {
        let _ = forget_windows_10();
    }
    let (stop, stopped) = channel::<()>();
    let (tell, told) = channel::<Result<(), String>>();
    let thread = std::thread::Builder::new()
        .name("breakerbox camera".into())
        .spawn(move || match Offered::start() {
            Ok(camera) => {
                let _ = tell.send(Ok(()));
                // Kept until told to stop, or until the program ends.
                let _ = stopped.recv();
                drop(camera);
            }
            Err(why) => {
                let _ = tell.send(Err(why));
            }
        })
        .map_err(|err| format!("Breakerbox Camera couldn't be started: {err}."))?;
    match told.recv().unwrap_or_else(|_| Err("Breakerbox Camera couldn't be started.".to_string())) {
        Ok(()) => {
            *offered = Some((stop, thread));
            Ok(())
        }
        Err(why) => {
            let _ = thread.join();
            Err(why)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_told_of_one_class_and_nothing_else() {
        let (class, library) = keys(CLASS_ID_TEXT);
        assert_eq!(class.path, "Software\\Classes\\CLSID\\{7B0E5F2A-4C1D-4E86-9A37-B2D6C8E1F043}");
        assert_eq!(library.path, format!("{}\\InprocServer32", class.path));
        assert_eq!(keys(SHOW_ID_TEXT).0.path, "Software\\Classes\\CLSID\\{2C9E4B17-6A53-4F0D-8B1E-5D7A90C3F264}");
        assert_eq!((class.hive, library.hive), (Hive::LocalMachine, Hive::LocalMachine));
    }

    #[test]
    fn only_the_copy_being_uninstalled_loses_its_camera() {
        let folder = Path::new(r"C:\Program Files\Breakerbox Hub");
        assert!(in_folder(r"c:\program files\breakerbox hub\Breakerbox Camera.dll", folder));
        assert!(!in_folder(r"D:\Breakerbox\target\shared\dev-run\debug\Breakerbox Camera.dll", folder));
        assert!(!in_folder(r"C:\Program Files\Breakerbox Hub\inside\Breakerbox Camera.dll", folder));
    }

    #[test]
    fn the_library_registered_is_the_copy_kept_beside_the_program() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-vcam-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(library(&dir).is_err(), "a library that isn't there was found");
        std::fs::write(dir.join(BUILT), b"new").unwrap();
        assert_eq!(library(&dir).unwrap(), dir.join(KEPT));
        assert_eq!(std::fs::read(dir.join(KEPT)).unwrap(), b"new");
        // A newer build replaces the copy; the same build leaves it.
        std::fs::write(dir.join(BUILT), b"newer").unwrap();
        library(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join(KEPT)).unwrap(), b"newer");
        // Installed: only the kept copy is there.
        std::fs::remove_file(dir.join(BUILT)).unwrap();
        assert_eq!(library(&dir).unwrap(), dir.join(KEPT));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
