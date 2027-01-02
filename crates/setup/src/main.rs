//! Breakerbox Setup: one program with Breakerbox inside it.
//!
//! Started plainly it shows its window. `--install <folder> [--desktop]`
//! installs without one; the window uses that itself, through a copy of
//! Setup started with Windows' permission, when the folder needs it.
#![windows_subsystem = "windows"]

mod choices;
mod window;

use breakerbox_install::{
    Hive, Key, PAWNIO_LICENSE_FILE, PAWNIO_SETUP_FILE, Payload, Places, Scope, USBIP_LICENSE_FILE, USBIP_SETUP_FILE, can_write_in, install, installed_at, is_elevated, pawnio_is_there, pick_folder, program_files, replace_old_install,
    run_elevated, usbip_is_there,
};
use choices::{Asked, Drivers};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

/// Breakerbox and its uninstaller, put in by the build (see `build.rs`).
const APP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.bin"));
const UNINSTALLER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/uninstall.bin"));

/// A driver Setup can add, by its own installer, which is carried
/// unchanged when the build was given it. Its license goes with it.
struct Driver {
    installer: &'static [u8],
    /// The installer's name while it runs, and how it is told to ask nothing.
    file: &'static str,
    arguments: &'static [&'static str],
    license: &'static str,
    license_file: &'static str,
    there: fn() -> bool,
    /// Said when it couldn't be added.
    trouble: &'static str,
    /// The note a test leaves in place of running it.
    test_note: &'static str,
}

/// The signed driver the memory's lights and the processor's temperature need.
const PAWNIO: Driver = Driver {
    installer: include_bytes!(concat!(env!("OUT_DIR"), "/pawnio.bin")),
    file: PAWNIO_SETUP_FILE,
    arguments: breakerbox_install::PAWNIO_ARGUMENTS,
    license: include_str!("../../../third_party/pawnio/LICENSE.txt"),
    license_file: PAWNIO_LICENSE_FILE,
    there: pawnio_is_there,
    trouble: "PawnIO (for memory lights, processor temperature and motherboard fans) couldn't be. You can install it later from pawnio.eu.",
    test_note: "pawnio-asked.txt",
};

/// The signed drivers the microphone and the sound channels need. Only
/// its working parts are asked for, not its window or its developer's kit.
/// It says it wants a restart; that is left to the user, who is told.
const USBIP: Driver = Driver {
    installer: include_bytes!(concat!(env!("OUT_DIR"), "/usbip.bin")),
    file: USBIP_SETUP_FILE,
    arguments: breakerbox_install::USBIP_ARGUMENTS,
    license: include_str!("../../../third_party/usbip/LICENSE.txt"),
    license_file: USBIP_LICENSE_FILE,
    there: usbip_is_there,
    trouble: "usbip-win2 (for the microphone and sound channels) couldn't be. You can install it later from github.com/vadimgrn/usbip-win2.",
    test_note: "usbip-asked.txt",
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match choices::asked(&arguments) {
        Ok(Asked::Window) => {
            show_window();
            ExitCode::SUCCESS
        }
        Ok(Asked::Install { dir, desktop, drivers, error_file }) => match install_now(&dir, desktop, drivers) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                if let Some(file) = error_file {
                    let _ = std::fs::write(file, why);
                }
                ExitCode::FAILURE
            }
        },
        Err(_) => ExitCode::FAILURE,
    }
}

/// Where an install into `dir` goes. Run with Windows' permission, it is
/// for every user of the PC; otherwise for this user.
fn places_for(dir: &Path, desktop: bool) -> Result<Places, String> {
    // A test names a folder of its own: everything goes under it, and
    // nothing of Windows' own is touched.
    if let Some(root) = std::env::var_os("BREAKERBOX_SETUP_TEST_ROOT").filter(|root| !root.is_empty()).map(PathBuf::from) {
        let keys = format!(r"Software\Breakerbox\Test\{}", root.file_name().unwrap_or_default().to_string_lossy());
        return Ok(Places {
            dir: dir.to_path_buf(),
            scope: Scope::ThisUser,
            uninstall_key: Key { hive: Hive::CurrentUser, path: format!(r"{keys}\Uninstall\Breakerbox Hub") },
            start_menu: root.join("start menu"),
            desktop: desktop.then(|| root.join("desktop")),
            run: Key { hive: Hive::CurrentUser, path: format!(r"{keys}\Run") },
            settings_dir: root.join("appdata").join("Breakerbox Hub"),
            instance: "test-setup-program".to_string(),
        });
    }
    let scope = if is_elevated() { Scope::AllUsers } else { Scope::ThisUser };
    Places::real(dir, scope, desktop).map_err(|err| format!("Couldn't find Windows' own folders: {err}"))
}

fn install_now(dir: &Path, desktop: bool, drivers: Drivers) -> Result<(), String> {
    let places = places_for(dir, desktop)?;
    install(&Payload { app: APP, uninstaller: UNINSTALLER, version: VERSION }, &places).map(|_| ()).map_err(|err| err.to_string())?;
    // An install from when the program was plain "Breakerbox" goes, now
    // that this one is in. Never in a test: that would be the real one.
    if std::env::var_os("BREAKERBOX_SETUP_TEST_ROOT").is_none_or(|root| root.is_empty()) {
        replace_old_install(&places).map_err(|err| format!("Breakerbox Hub is installed, but the older Breakerbox couldn't be removed: {err} You can remove it from Windows' list of installed apps."))?;
    }
    let wanted = [(drivers.pawnio, &PAWNIO), (drivers.usbip, &USBIP)];
    // Each driver's own installer stays beside Breakerbox, so that it can
    // be added later from inside the program (the sound driver is offered
    // on the Sound page, when the microphone is first wanted) and taken
    // off again from About.
    for (_, driver) in wanted {
        keep(driver, dir);
    }
    let trouble: Vec<&str> = wanted.into_iter().filter(|(wanted, driver)| *wanted && add(driver, dir).is_err()).map(|(_, driver)| driver.trouble).collect();
    if trouble.is_empty() { Ok(()) } else { Err(format!("Breakerbox Hub is installed, but {}", trouble.join(" Also, "))) }
}

/// Whether Setup has this driver's installer inside, and the PC doesn't have the driver.
fn can_add(driver: &Driver) -> bool {
    !driver.installer.is_empty() && !(driver.there)()
}

/// Runs a driver's own installer, quietly, and leaves its license beside
/// Breakerbox. A test never runs it: it leaves a note of having been
/// asked instead.
/// Leaves a driver's installer and license in Breakerbox's folder. Never the installer in a test.
fn keep(driver: &Driver, dir: &Path) {
    if driver.installer.is_empty() {
        return;
    }
    let _ = std::fs::write(dir.join(driver.license_file), driver.license);
    if std::env::var_os("BREAKERBOX_SETUP_TEST_ROOT").is_none_or(|root| root.is_empty()) {
        let _ = std::fs::write(dir.join(driver.file), driver.installer);
    }
}

fn add(driver: &Driver, dir: &Path) -> Result<(), ()> {
    if driver.installer.is_empty() {
        return Ok(());
    }
    let _ = std::fs::write(dir.join(driver.license_file), driver.license);
    if let Some(root) = std::env::var_os("BREAKERBOX_SETUP_TEST_ROOT").filter(|root| !root.is_empty()).map(PathBuf::from) {
        return std::fs::write(root.join(driver.test_note), "Its installer would have been run here.").map_err(|_| ());
    }
    if (driver.there)() {
        return Ok(());
    }
    // It runs with Windows' permission, so it is put where that takes
    // permission too (the temp folder is anyone's to change).
    let installer = dir.join(driver.file);
    std::fs::write(&installer, driver.installer).map_err(|_| ())?;
    let ran = if is_elevated() {
        std::process::Command::new(&installer).args(driver.arguments).status().map(|status| status.code().unwrap_or(1) as u32)
    } else {
        run_elevated(&installer, &driver.arguments.join(" "))
    };
    match ran {
        // 3010: done, and Windows wants a restart for it.
        Ok(0 | 3010) => Ok(()),
        _ => Err(()),
    }
}

/// What the window's Install button does: installs here if the folder
/// lets it, and otherwise through a copy of Setup that Windows is asked to
/// give permission to.
fn install_from_window(dir: PathBuf, desktop: bool, drivers: Drivers) -> Result<(), String> {
    if is_elevated() || can_write_in(&dir) {
        return install_now(&dir, desktop, drivers);
    }
    let me = std::env::current_exe().map_err(|err| format!("Couldn't find Setup's own file: {err}"))?;
    let why = std::env::temp_dir().join(format!("breakerbox-setup-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&why);
    let done = match run_elevated(&me, &choices::elevated_arguments(&dir, desktop, drivers, &why)) {
        Ok(0) => Ok(()),
        Ok(_) => Err(std::fs::read_to_string(&why).unwrap_or_else(|_| "Breakerbox Hub couldn't be installed.".to_string())),
        Err(_) => Err("Windows' permission wasn't given, so nothing was installed. Choose another folder, or try again and allow it.".to_string()),
    };
    let _ = std::fs::remove_file(&why);
    done
}

fn browse() -> Option<PathBuf> {
    pick_folder("Choose where to install Breakerbox Hub")
}

fn start(program: &Path) {
    let _ = std::process::Command::new(program).spawn();
}

/// Picture-taking, for checking the window without anyone at the PC:
/// `BREAKERBOX_SHOTS=<folder>` saves `setup.png` there and closes;
/// `BREAKERBOX_SHOTS_AT=x,y` says where on the desktop to open (off the
/// main monitor); `BREAKERBOX_SHOTS_STAGE` picks what is shown: `update`
/// (an older Breakerbox is in the folder), `problem` (an install that
/// failed) or `done`; `drivers`, `drivers-problem` and `drivers-done` are
/// the same on a PC that has neither driver. Nothing is installed for a picture.
struct Shots {
    dir: PathBuf,
    at: Option<(f32, f32)>,
    stage: String,
}

impl Shots {
    fn from_env() -> Option<Shots> {
        let dir = PathBuf::from(std::env::var_os("BREAKERBOX_SHOTS").filter(|dir| !dir.is_empty())?);
        let at = std::env::var("BREAKERBOX_SHOTS_AT").ok().and_then(|at| {
            let (x, y) = at.split_once(',')?;
            Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
        });
        let stage = std::env::var("BREAKERBOX_SHOTS_STAGE").unwrap_or_default();
        Some(Shots { dir, at, stage })
    }
}

struct Program {
    window: window::SetupWindow,
    shots: Option<Shots>,
    frames: u32,
    asked: bool,
}

fn save_png(file: &Path, picture: &egui::ColorImage) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::io::BufWriter::new(std::fs::File::create(file)?);
    let mut encoder = png::Encoder::new(out, picture.size[0] as u32, picture.size[1] as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(picture.as_raw())?;
    Ok(())
}

impl eframe::App for Program {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frames += 1;
        self.window.draw(ctx);
        let Some(shots) = &self.shots else { return };
        ctx.request_repaint();
        if !self.asked && self.frames >= 8 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.asked = true;
        }
        let picture = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(picture) = picture {
            let _ = save_png(&shots.dir.join("setup.png"), &picture);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

fn show_window() {
    let shots = Shots::from_env();
    let mut installed = installed_at();
    let folder = choices::first_folder(installed.as_ref().map(|(dir, _)| dir.as_path()), program_files().ok().as_deref());
    if shots.as_ref().is_some_and(|shots| shots.stage == "update") {
        installed = Some((folder.clone(), "0.1.0".to_string()));
    }
    let mut setup = window::SetupWindow::new(VERSION, folder, installed)
        // The sound driver isn't offered here any more: the Sound page offers
        // it when the microphone is first wanted, from the installer left
        // beside Breakerbox.
        .offering(can_add(&PAWNIO), false);
    // For a picture, both are offered whatever is on this PC.
    if shots.as_ref().is_some_and(|shots| shots.stage.starts_with("drivers")) {
        setup = setup.offering(true, true);
    }
    match &shots {
        // Taking a picture, the buttons do nothing.
        Some(shots) => match shots.stage.as_str() {
            "done" => setup.finish(Ok(())),
            "drivers-done" => {
                setup.added_usbip();
                setup.finish(Ok(()));
            }
            "problem" | "drivers-problem" => setup.finish(Err(r"Couldn't write C:\Program Files\Breakerbox Hub\Breakerbox Hub.exe: Access is denied. (os error 5)".to_string())),
            _ => {}
        },
        None => setup = setup.with_doing(window::Doing { install: install_from_window, browse, start }),
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Breakerbox Hub Setup")
        .with_inner_size([window::WIDTH, window::HEIGHT])
        .with_resizable(false)
        .with_maximize_button(false)
        .with_active(shots.is_none());
    if let Some((x, y)) = shots.as_ref().and_then(|shots| shots.at) {
        viewport = viewport.with_position([x, y]);
    }
    if let Some((rgba, width, height)) = breakerbox_look::logo_rgba() {
        viewport = viewport.with_icon(Arc::new(egui::IconData { rgba, width, height }));
    }
    let options = eframe::NativeOptions { viewport, centered: shots.is_none(), ..Default::default() };
    let program = Program { window: setup, shots, frames: 0, asked: false };
    let _ = eframe::run_native(
        "Breakerbox Hub Setup",
        options,
        Box::new(move |creation| {
            breakerbox_look::install_fonts(&creation.egui_ctx);
            Ok(Box::new(program))
        }),
    );
}
