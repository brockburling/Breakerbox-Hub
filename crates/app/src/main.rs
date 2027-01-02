//! Breakerbox: one program for the hardware on this PC. One process: the
//! engine on its own thread, the tray icon, and a window that is built when
//! it opens and released when it closes.
#![allow(non_snake_case)] // the program file is named Breakerbox
// A windowed program in every build, so it never holds a command prompt
// open behind it.
#![windows_subsystem = "windows"]

mod actions;
mod appicons;
mod autostart;
mod backup;
mod behind;
mod boardfans;
mod boardlights;
mod camera;
mod engine;
mod faces;
mod guard;
mod hotkeys;
mod icue;
mod imports;
mod permission;
mod placement;
mod plugins;
mod profiles;
mod remaps;
mod scenes;
mod screenlight;
mod startup;
mod keypad;
#[cfg(all(test, windows))]
mod whose_key;
mod platform;
mod card;
mod closing;
mod cardfans;
mod case;
mod changes;
mod keylight;
mod keys;
mod lightlog;
mod log;
mod mat;
mod micout;
mod memory;
mod mishaps;
mod more_mice;
mod mouse;
mod netlights;
mod notices;
mod nzxtfans;
mod pads;
mod phone;
mod mouse_live;
mod other_lights;
mod vcam;
mod strips;
mod desk;
mod details;
mod hands;
mod headset;
mod soundlight;
mod made;
mod tray;
mod window;

use breakerbox_cooling::Keeper;
use breakerbox_devices::WindowsLister;
use breakerbox_hid::{HidDevice, find};
use breakerbox_sensors::{Cpu, Gpu, Source};
use std::rc::Rc;
use std::sync::Arc;

fn main() {
    let began = std::time::Instant::now();
    if std::panic::catch_unwind(run).is_ok() {
        return;
    }
    // It stopped with an error. Everything has been handed back on the way
    // out; the everyday program starts again in the tray, so fans, lights
    // and sound come back. One that fails within a minute stays down
    // rather than failing over and over.
    let everyday = std::env::var_os("BREAKERBOX_INSTANCE").is_none() && std::env::var_os("BREAKERBOX_SHOTS").is_none();
    if everyday && began.elapsed() > std::time::Duration::from_secs(60) && let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--tray").arg("--after").arg(std::process::id().to_string()).spawn();
    }
    std::process::exit(101);
}

fn run() {
    let began = std::time::Instant::now();
    // `--icue-service stop` or `start`: started by Breakerbox itself with
    // Windows' permission, to do that one thing and end.
    let arguments: Vec<String> = std::env::args().collect();
    if let Some(at) = arguments.iter().position(|arg| arg == "--icue-service") {
        std::process::exit(icue_service(arguments.get(at + 1).map(String::as_str)));
    }
    // `--lighting-services stop|start "A|B"`: the same, for other makers'
    // lighting services. Only ones this PC lists as such are touched.
    if let Some(at) = arguments.iter().position(|arg| arg == "--lighting-services") {
        let names: Vec<String> = arguments.get(at + 2).map(|names| names.split('|').map(str::to_string).collect()).unwrap_or_default();
        let done = match arguments.get(at + 1).map(String::as_str) {
            Some("stop") => other_lights::act(true, &names),
            Some("start") => other_lights::act(false, &names),
            _ => Err(std::io::Error::other("stop or start?")),
        };
        std::process::exit(if done.is_ok() { 0 } else { 1 });
    }
    // `--startup-app on|off "run|Name"`: started by Breakerbox itself with
    // Windows' permission, to let an app that is there for everyone on
    // this PC start with Windows or not. Only one Windows lists is touched.
    if let Some(at) = arguments.iter().position(|arg| arg == "--startup-app") {
        let done = match (arguments.get(at + 1).map(String::as_str), arguments.get(at + 2)) {
            (Some(on @ ("on" | "off")), Some(which)) => startup::act(on == "on", which).is_ok(),
            _ => false,
        };
        std::process::exit(if done { 0 } else { 1 });
    }
    // `--close-vendor "OpenRGB"`: started by Breakerbox itself with Windows'
    // permission, to close a maker's app and stop the services it leaves
    // running. Only names Breakerbox knows are acted on.
    if let Some(at) = arguments.iter().position(|arg| arg == "--close-vendor") {
        let done = arguments.get(at + 1).is_some_and(|name| closing::act(name).is_ok());
        std::process::exit(if done { 0 } else { 1 });
    }
    // `--key-remaps 003A>001D,…` (or `none`): started by Breakerbox itself
    // with Windows' permission, to store the key remaps the user applied
    // in Windows' own table. Text that isn't such a list writes nothing.
    if let Some(at) = arguments.iter().position(|arg| arg == "--key-remaps") {
        let done = arguments.get(at + 1).and_then(|text| remaps::heard(text)).is_some_and(|wanted| remaps::store(&wanted).is_ok());
        std::process::exit(if done { 0 } else { 1 });
    }
    // `--register-camera` / `--unregister-camera`: started by Breakerbox
    // itself with Windows' permission, to tell Windows where Breakerbox
    // Camera's library is, or to take that back.
    if arguments.iter().any(|arg| arg == "--register-camera") {
        std::process::exit(if vcam::register().is_ok() { 0 } else { 1 });
    }
    if arguments.iter().any(|arg| arg == "--unregister-camera") {
        std::process::exit(if vcam::unregister().is_ok() { 0 } else { 1 });
    }
    // `--before-uninstall`: started by the uninstaller, once the running
    // Breakerbox has stopped and before its files go, to undo what this
    // copy left in Windows: the raw devices' names, Breakerbox Camera's
    // registration, and key remaps Breakerbox made.
    if arguments.iter().any(|arg| arg == "--before-uninstall") {
        let dir = breakerbox_core::settings_dir();
        guard::end(&dir);
        micout::give_names_back(&dir);
        vcam::take_away();
        remaps::take_away(&dir);
        return;
    }
    // `--after 1234`: started again by a Breakerbox that is stopping (see
    // the end of `main`), which has to be gone first.
    if let Some(at) = arguments.iter().position(|arg| arg == "--after") {
        platform::wait_for_end_of(arguments.get(at + 1).and_then(|id| id.parse().ok()));
    }
    platform::see_real_pixels();
    // Test runs use an instance name of their own, so they never get in
    // the way of a Breakerbox that is really running.
    let instance = std::env::var("BREAKERBOX_INSTANCE").unwrap_or_else(|_| "main".to_string());
    // `--quit` asks the Breakerbox that is running to stop (the start and
    // release commands use it, so the program file is free to be replaced).
    let quit = std::env::args().any(|arg| arg == "--quit");
    let ask = if quit { platform::Ask::Quit } else { platform::Ask::Show };
    // Already running? That one was told what this start was for: done here.
    let Some(only) = platform::only_instance(&instance, ask) else { return };
    if quit {
        // Nothing was running, so there is nothing to stop.
        return;
    }
    let shots = window::Shots::from_env();
    let test_run = placement::is_test_run(&instance, shots.is_some());
    // Up to 0.22 the program was plain "Breakerbox": its settings and
    // its place in Windows' start-up list come along to the new name.
    if !test_run {
        breakerbox_core::bring_settings_over();
        if let Ok(exe) = std::env::current_exe() {
            autostart::Autostart::for_instance("main").bring_over(&autostart::Autostart::at(autostart::RUN_KEY, breakerbox_core::OLD_NAME), &exe);
        }
    }
    if !test_run {
        log::start(breakerbox_core::settings_dir());
        mishaps::watch(breakerbox_core::settings_dir());
    }
    // Started the ordinary way, Breakerbox starts itself again with
    // Windows' permission and steps aside (see `permission`).
    let Some(only) = with_permission(only, &instance, test_run, &arguments) else { return };
    let only = Rc::new(only);
    platform::quit_when_windows_ends(&instance);
    // Before anything reads its settings.
    if !test_run {
        let dir = breakerbox_core::settings_dir();
        backup::mend(&dir).iter().for_each(|line| mishaps::note(&dir, line));
    }

    // The hub the fans and the pump are on is only looked for, and only
    // opened, once cooling is switched on. A test run gets no way to
    // reach it at all.
    let mut sources: Vec<Box<dyn Source>> = Gpu::open().map(|gpu| Box::new(gpu) as Box<dyn Source>).into_iter().collect();
    if sources.is_empty() && !test_run {
        sources.push(Box::new(AmdCards));
    }
    // The processor's temperature, through AMD's own kit or PawnIO where
    // the user has installed one. Nothing is loaded until it is first read.
    if !test_run {
        sources.push(Box::new(Cpu::new()));
    }
    let cooler: Option<Box<dyn engine::Cooler>> =
        (!test_run).then(|| Box::new(boardfans::beside(Box::new(either_cooler(Box::new(Keeper::new(|| HidDevice::open(&find(0x1B1C, 0x0C3F, 0)?).ok())))))) as Box<dyn engine::Cooler>);
    // The graphics card's lights: like the hub, out of a test run's reach.
    let card = if test_run { None } else { card::open() };
    let memory = (!test_run).then(memory::open);
    let strips = if test_run { None } else { strips::open() };
    let keys = if test_run { None } else { keys::open() };
    let mat = if test_run { None } else { mat::open() };
    let engine = Arc::new(engine::spawn_with_card(Arc::new(WindowsLister), sources, cooler, (card, memory, strips, keys, mat), Some(breakerbox_core::settings_dir())));
    let tray = tray::Tray::new().map(Rc::new);
    platform::this_is_main();
    log::say("start", &format!("engine and tray icon up after {} ms{}", began.elapsed().as_millis(), if tray.is_none() { " (no tray icon)" } else { "" }));
    // Only the everyday program: Windows would bring a crashed test run
    // back as the everyday one, with the real settings.
    if !test_run {
        platform::restart_after_a_crash();
        platform::never_slowed_down();
        platform::ahead_of_others();
        backup::start(breakerbox_core::settings_dir());
        changes::start(breakerbox_core::settings_dir());
        let profiles = profiles::Profiles::load(&breakerbox_core::settings_dir());
        profiles::shortcuts(&profiles);
        profiles::keep_time(breakerbox_core::settings_dir());
        if let Some(tray) = &tray {
            notices::start(engine.clone(), breakerbox_core::settings_dir(), tray.window());
            tray.profiles(&profiles);
        }
    } else if std::env::var_os("BREAKERBOX_SHOTS_CHANGES").is_some() {
        changes::pretend();
    }

    // The mouse is looked after for as long as the program runs, so what
    // was chosen for it is set again when it wakes with the window shut.
    // Other makers' lighting services, stopped at start where the user
    // has asked for that. Off to one side: a service can take seconds.
    if !test_run {
        std::thread::spawn(|| other_lights::at_start(&breakerbox_core::settings_dir()));
    }
    // Breakerbox Camera is offered from the start where the user left
    // it switched on.
    // The cameras are looked after for as long as the program runs: for
    // the Camera page, and for Breakerbox Camera while a program uses it.
    // Mic out runs for as long as the program does, window or no window.
    appicons::keep_in(&breakerbox_core::settings_dir());
    let micout: Rc<dyn micout::MicOut> = if test_run { Rc::new(micout::NoMicOut) } else { Rc::from(micout::open(breakerbox_core::settings_dir())) };
    let cams: Rc<std::cell::RefCell<Box<dyn camera::Cameras>>> =
        Rc::new(std::cell::RefCell::new(if test_run { Box::new(camera::NoCameras) } else { camera::open(breakerbox_core::settings_dir()) }));
    if !test_run {
        vcam::keep_library_fresh();
        let effects = camera::Effects::load(&breakerbox_core::settings_dir());
        let _ = breakerbox_vcam::feed::leave_format(effects.format());
        if effects.offered {
            let _ = vcam::offer(true);
        }
    }
    let mice: std::rc::Rc<dyn mouse::Mice> = if test_run { std::rc::Rc::new(mouse::NoMice) } else { mouse::open(breakerbox_core::settings_dir()) };
    // The graphics card's own fans: looked after, and handed back when the program ends.
    // The motherboard's own lights, where this PC has a board Breakerbox can light.
    if !test_run {
        boardlights::start();
    }
    // Other makers' lit gear; for a film, pretend ones.
    if !test_run {
        netlights::start(breakerbox_core::settings_dir());
        more_mice::start();
        keypad::start(breakerbox_core::settings_dir());
        startup::start(breakerbox_core::settings_dir());
        desk::start(false);
        headset::start(breakerbox_core::settings_dir());
        pads::start(engine.clone(), breakerbox_core::settings_dir());
    } else if std::env::var_os("BREAKERBOX_PRETEND").is_some() {
        desk::start(true);
        headset::pretend();
        pads::pretend();
        phone::pretend();
    }
    let card_fans = std::rc::Rc::new(if test_run { cardfans::CardFans::none() } else { cardfans::CardFans::open(breakerbox_core::settings_dir()) });
    // `--tray` (used when starting with Windows) keeps the window shut.
    let lasting = window::Lasting { mice: mice.clone(), cams: cams.clone(), micout: micout.clone(), card_fans: card_fans.clone() };
    let mut open = shots.is_some() || !std::env::args().any(|arg| arg == "--tray");
    log::say("start", &format!("everything started after {} ms{}", began.elapsed().as_millis(), if open { "" } else { ", in the tray" }));
    if !test_run {
        // What this PC has, once the parts that look for devices have had their first look.
        let _ = std::thread::Builder::new().name("pc details".into()).spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(12));
            log::pc(&details::all_but_the_log());
        });
    }
    loop {
        if open {
            let after = window::run(engine.clone(), tray.clone(), only.clone(), &instance, shots.clone(), test_run, lasting.clone());
            log::say("window", match after {
                window::After::Quit => "closed, quitting",
                window::After::Restart => "closed, starting again",
                _ => "closed to the tray",
            });
            if shots.is_some() || matches!(after, window::After::Quit | window::After::Restart) {
                break;
            }
        }
        // Without a tray icon there would be no way back in: stop instead.
        let Some(tray) = &tray else { break };
        // Going quiet: keep only the RAM the engine really uses.
        platform::hand_back_memory();
        let mut woken = || {
            tray.say(&notices::lines());
            if profiles::waiting() {
                lasting.tend_profiles(&engine);
                tray.profiles(&profiles::Profiles::load(&breakerbox_core::settings_dir()));
            }
        };
        match platform::wait(&only, tray, &mut woken) {
            platform::Wake::Open => open = true,
            platform::Wake::Quit => break,
        }
    }
    log::say("end", "stopping: handing everything back");
    drop(lasting);
    // The mouse first: it takes a moment, and when Windows is shutting down there are only seconds.
    drop(mice);
    // The plain camera has its own name again (a line or two in Windows' registry).
    if !test_run {
        guard::end(&breakerbox_core::settings_dir());
    }
    // A keypad's keys go back to the keypad before its lights are let go of.
    keypad::end();
    desk::end();
    pads::end();
    // Programs playing into a channel get their usual output back, and
    // Breakerbox's own sound devices are taken away properly, before the
    // program is gone.
    micout.shut();
    log::say("end", "stopped");
    // Nothing writes settings any more: a backup asked for can take their
    // place, and Breakerbox starts again with it.
    if backup::restore_wanted(&breakerbox_core::settings_dir()) && let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).env_remove("BREAKERBOX_FILM").arg("--after").arg(std::process::id().to_string()).spawn();
    }
}

/// Stops every service of iCUE's that can reach the hub, or starts its
/// main one again (iCUE starts the other itself). 0 when done.
fn icue_service(what: Option<&str>) -> i32 {
    use breakerbox_devices::services;
    let limit = std::time::Duration::from_secs(30);
    let done = match what {
        Some("stop") => services::find(&services::ICUE_HOLDING).and_then(|found| found.iter().filter(|service| service.running).try_for_each(|service| services::stop(&service.name, limit))),
        Some("start") => services::find(&["corsair.service"]).and_then(|found| found.iter().try_for_each(|service| services::start(&service.name, limit))),
        _ => Err(std::io::Error::other("stop or start?")),
    };
    if done.is_ok() { 0 } else { 1 }
}

/// Sees to it that the Breakerbox that goes on running has Windows'
/// permission. Gives back this start's claim to be the only Breakerbox if
/// this one is to carry on, and `None` if another was started in its
/// place.
fn with_permission(only: platform::Only, instance: &str, test_run: bool, arguments: &[String]) -> Option<platform::Only> {
    use permission::{Start, Step, step, windows};
    let Ok(exe) = std::env::current_exe() else { return Some(only) };
    let tray = arguments.iter().any(|arg| arg == "--tray");
    let elevated = breakerbox_install::is_elevated();
    if elevated {
        // Asked to by the start that got Windows' yes: make the tasks,
        // so Windows needn't ask again.
        if arguments.iter().any(|arg| arg == "--make-task") {
            windows::make_tasks(&exe);
        } else if !test_run {
            // Tasks from before they had a folder of their own are moved into it.
            // (On a thread of its own: asking Windows about tasks takes a moment, and nothing waits on it.)
            let exe = exe.clone();
            std::thread::spawn(move || windows::bring_tasks_over(&exe));
        }
        return Some(only);
    }
    // Whether ordinary programs can write beside the program file: asked
    // only here, where this start is an ordinary program itself.
    let protected = !test_run && exe.parent().is_some_and(|folder| !breakerbox_install::can_write_in(folder));
    let task = protected && windows::task_exists(&exe, tray);
    // A task under its old name is used once more; the Breakerbox it starts moves it.
    let old_task = protected && !task && windows::old_task_exists(&exe, tray);
    let task = task || old_task;
    let how = step(Start { elevated, test_run, protected, task });
    if how == Step::Stay {
        return Some(only);
    }
    // The other Breakerbox has to find the place free.
    drop(only);
    let started = (how == Step::RunTask && if old_task { windows::run_old_task(&exe, tray) } else { windows::run_task(&exe, tray) }) || {
        let flags = format!("{}{}", if tray { "--tray " } else { "" }, if protected { "--make-task" } else { "" });
        breakerbox_install::start_elevated(&exe, flags.trim()).is_ok()
    };
    if started {
        return None;
    }
    // The user said no: carry on without permission, if no other
    // Breakerbox took the place meanwhile.
    platform::only_instance(instance, platform::Ask::Show)
}

/// The temperatures of AMD's graphics cards. Nothing is loaded until
/// they are first read; empty on a PC without one.
struct AmdCards;

impl Source for AmdCards {
    fn read(&mut self) -> Vec<breakerbox_core::Reading> {
        let Some(cards) = breakerbox_amd::shared() else { return Vec::new() };
        let named = cards.names().into_iter().enumerate();
        named.filter_map(|(at, name)| Some(breakerbox_core::Reading { id: format!("gpu{at}"), label: name.to_string(), celsius: cards.now(at).celsius? })).collect()
    }
}

/// Corsair's iCUE LINK hub, or where there is no such hub another box
/// of fans: NZXT's cooler or fan controller, or one of Corsair's Commanders.
#[cfg(windows)]
fn either_cooler(hub: Box<dyn engine::Cooler>) -> nzxtfans::Either {
    use breakerbox_devices::Lister;
    let cam = || breakerbox_devices::WindowsLister.running().iter().any(|name| name.to_lowercase().starts_with("nzxt cam"));
    nzxtfans::Either::new(hub, Box::new(breakerbox_gear::open_fan_box), cam, breakerbox_gear::fan_box_here)
}
