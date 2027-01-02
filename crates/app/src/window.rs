//! The window. It is built when it opens and released when it closes; the
//! engine and the tray icon carry on without it.

use crate::autostart::Autostart;
use crate::case;
use crate::engine::Engine;
use crate::placement::{self, Monitor, Saved};
use crate::platform::{self, Only, Wake};
use crate::tray::{Tray, TrayAction};
use breakerbox_core::{CardLights, CardState, LightEffect, MemoryLights, MemoryState, StripLights, Mix, Cooling, CoolingState, DeviceInfo, FanInfo, FanRule, Follows, Kind, Lighting, Maker, Preset, Reading, Reply, Request, Support, VERSION};
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::Receiver;
use breakerbox_look::{self as look, Look, ThemeMode, ThemeSettings};
use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Vec2};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

mod apps;
#[cfg(debug_assertions)]
mod film;
mod controller;
mod gallery;
mod headset;
mod keypad;
mod maker;
mod outputs;
mod backups;
mod drivers;
mod changes;
mod netlights;
mod mice;
mod profiles;
mod startup;
mod quiet;
mod phones;
mod voice;
mod welcome;

/// What the program does once the window has closed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum After {
    /// Stay in the tray.
    Tray,
    Quit,
    /// Quit, go back to a backup of the settings, and start again.
    Restart,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section {
    Home,
    Cooling,
    Lighting,
    Mouse,
    Keyboard,
    Headset,
    Controller,
    Camera,
    Sound,
    Startup,
    Look,
    About,
}

/// Picture-taking mode, for checking the window without anyone at the PC:
/// open on a section, save a picture of the window, close.
#[derive(Clone, Debug)]
pub struct Shots {
    dir: PathBuf,
    after_frames: u32,
    section: Section,
    /// How far down the page is scrolled for the picture, in points.
    scroll: f32,
    /// The microphone's panel open over the Sound page, and which
    /// effect's own settings are showing in it, if any.
    voice: bool,
    effect: Option<usize>,
}

impl Shots {
    pub fn from_env() -> Option<Shots> {
        let dir = PathBuf::from(std::env::var_os("BREAKERBOX_SHOTS").filter(|dir| !dir.is_empty())?);
        let after_frames = std::env::var("BREAKERBOX_SHOTS_AFTER").ok().and_then(|n| n.parse().ok()).unwrap_or(8);
        let section = match std::env::var("BREAKERBOX_SECTION").unwrap_or_default().to_lowercase().as_str() {
            "cooling" => Section::Cooling,
            "lighting" => Section::Lighting,
            "headset" => Section::Headset,
            "startup" => Section::Startup,
            "controller" => Section::Controller,
            "mouse" => Section::Mouse,
            "keyboard" => Section::Keyboard,
            "camera" => Section::Camera,
            "sound" | "sound-effects" => Section::Sound,
            "look" => Section::Look,
            "about" => Section::About,
            _ => Section::Home,
        };
        let scroll = std::env::var("BREAKERBOX_SHOTS_SCROLL").ok().and_then(|n| n.parse().ok()).unwrap_or(0.0);
        let voice = std::env::var("BREAKERBOX_SECTION").is_ok_and(|section| section.eq_ignore_ascii_case("sound-effects"));
        let effect = std::env::var("BREAKERBOX_SHOTS_EFFECT").ok().and_then(|n| n.parse().ok());
        Some(Shots { dir, after_frames, section, scroll, voice, effect })
    }
}

/// How often the window asks the engine for fresh lists.
const REFRESH: Duration = Duration::from_secs(1);
/// How often the window wakes to notice the tray icon.
const TICK: Duration = Duration::from_millis(500);

pub fn support_label(support: Support) -> &'static str {
    match support {
        Support::Ready => "Ready",
        Support::Planned => "Coming",
        Support::Untested => "Untested",
        Support::Unknown => "Not known yet",
    }
}

fn maker_label(maker: Maker) -> &'static str {
    match maker {
        Maker::Corsair => "Corsair",
        Maker::Logitech => "Logitech",
        Maker::Elgato => "Elgato",
        Maker::Asus => "ASUS",
        Maker::Razer => "Razer",
        Maker::Nzxt => "NZXT",
        Maker::Other => "Other",
    }
}

fn kind_label(kind: Kind) -> &'static str {
    match kind {
        Kind::Hub => "Hub",
        Kind::Cooler => "Cooler",
        Kind::Fan => "Fan",
        Kind::Lights => "Lights",
        Kind::Keyboard => "Keyboard",
        Kind::Mouse => "Mouse",
        Kind::Mat => "Charging mat",
        Kind::Microphone => "Microphone",
        Kind::Camera => "Camera",
        Kind::Memory => "Memory",
        Kind::Graphics => "Graphics card",
        Kind::Audio => "Sound",
        Kind::Headset => "Headset",
        Kind::Controller => "Controller",
        Kind::Deck => "Button deck",
        Kind::Other => "Device",
    }
}

/// How long a window asked to close is given before the program stops
/// without it. Windows gives a minimized or hidden window no frames, and a
/// window only closes in a frame.
const QUIT_PATIENCE: Duration = Duration::from_millis(600);

/// What the pulse does about what was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pulse {
    Nothing,
    /// Bring the window up.
    Show,
    /// Ask the window to close, in its own time.
    AskToClose,
    /// The window never answered: stop the program now.
    Force,
}

/// One beat of the pulse. `closing_since` is when the window was first
/// asked to close.
fn pulse_step(asked: Option<Wake>, closing_since: &mut Option<Instant>, now: Instant) -> Pulse {
    match asked {
        Some(Wake::Quit) => {
            closing_since.get_or_insert(now);
            Pulse::AskToClose
        }
        Some(Wake::Open) => Pulse::Show,
        None if closing_since.is_some_and(|since| now.duration_since(since) >= QUIT_PATIENCE) => Pulse::Force,
        None => Pulse::Nothing,
    }
}

/// What was asked of the program since the last look, by the tray icon or
/// by a later start. Stopping comes before showing.
fn asked_of(tray: Option<TrayAction>, later_start: Option<Wake>) -> Option<Wake> {
    if tray == Some(TrayAction::Quit) || later_start == Some(Wake::Quit) {
        Some(Wake::Quit)
    } else if tray == Some(TrayAction::Open) || later_start == Some(Wake::Open) {
        Some(Wake::Open)
    } else {
        None
    }
}

/// Opens the window and returns when it has closed. A test run's window
/// keeps off the main monitor and doesn't take the keyboard.
/// What is looked after for as long as the program runs, and lent to
/// each window in turn.
#[derive(Clone)]
pub struct Lasting {
    pub mice: Rc<dyn crate::mouse::Mice>,
    pub cams: Rc<std::cell::RefCell<Box<dyn crate::camera::Cameras>>>,
    pub micout: Rc<dyn crate::micout::MicOut>,
    pub card_fans: Rc<crate::cardfans::CardFans>,
}

impl Lasting {
    /// Switches to a profile asked for by the tray icon, a shortcut or a controller.
    pub fn tend_profiles(&self, engine: &Engine) {
        // With the cameras being spoken to this very moment, it is done at the next beat.
        let Ok(mut cams) = self.cams.try_borrow_mut() else { return };
        crate::profiles::tend(&mut crate::hands::Hands { engine, mice: &*self.mice, cams: &mut **cams, micout: &*self.micout, card_fans: &self.card_fans, dir: &breakerbox_core::settings_dir(), autostart: None, real: true });
    }
}

pub fn run(engine: Arc<Engine>, tray: Option<Rc<Tray>>, only: Rc<Only>, instance: &str, shots: Option<Shots>, test_run: bool, lasting: Lasting) -> After {
    let dir = breakerbox_core::settings_dir();
    let monitors = platform::monitors();
    let saved: Option<Saved> =
        std::fs::read_to_string(dir.join("window.json")).ok().and_then(|text| serde_json::from_str(&text).ok());
    let (x, y, w, h) = placement::to_points(placement::open_at(test_run, saved.as_ref(), &monitors), &monitors);
    // For a picture at another size: `BREAKERBOX_SHOTS_SIZE`, as in "1700x900".
    let (w, h) = shots
        .as_ref()
        .and_then(|_| std::env::var("BREAKERBOX_SHOTS_SIZE").ok())
        .and_then(|size| {
            let (w, h) = size.split_once('x')?;
            Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?))
        })
        .unwrap_or((w, h));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(breakerbox_core::NAME)
        .with_inner_size([w, h])
        .with_position([x, y])
        .with_min_inner_size([780.0, 520.0])
        // No bar of Windows' own: the bar of tabs is the window's top, with
        // its own buttons, and is what the window is dragged by.
        .with_decorations(false)
        .with_active(!test_run);
    if let Some((rgba, width, height)) = look::logo_rgba() {
        viewport = viewport.with_icon(Arc::new(egui::IconData { rgba, width, height }));
    }
    let options = eframe::NativeOptions { viewport, run_and_return: true, ..Default::default() };

    let after = Rc::new(Cell::new(After::Tray));
    engine.watch(true);
    let ties = Ties { tray, only, autostart: Autostart::for_instance(instance) };
    // The pulse: called the moment the tray icon is used, and a few times
    // a second for what a later start asks, whether or not the window is
    // being drawn. Windows gives a window that is minimized or behind
    // others no frames, so a Quit seen only in a frame would wait until
    // the window was brought back.
    let window: Rc<RefCell<Option<egui::Context>>> = Rc::new(RefCell::new(None));
    let pulse = {
        let (engine, tray, only, after, window) = (engine.clone(), ties.tray.clone(), ties.only.clone(), after.clone(), window.clone());
        let mut closing_since = None;
        let mut beats = 0u32;
        let lent = lasting.clone();
        platform::beat(
            Duration::from_millis(250),
            Box::new(move || {
                // Once a second the tray icon is told what to say when it is pointed at.
                beats = beats.wrapping_add(1);
                if beats.is_multiple_of(4)
                    && let Some(tray) = tray.as_ref()
                {
                    tray.say(&crate::notices::lines());
                }
                let asked = asked_of(tray.as_ref().and_then(|tray| tray.poll()), only.asked());
                if crate::profiles::waiting() {
                    lent.tend_profiles(&engine);
                    if let Some(ctx) = window.borrow().as_ref() {
                        ctx.request_repaint();
                    }
                }
                let ctx = window.borrow().clone();
                match pulse_step(asked, &mut closing_since, Instant::now()) {
                    Pulse::Nothing => {}
                    Pulse::Show => {
                        if !test_run {
                            platform::bring_up(breakerbox_core::NAME);
                        }
                        if let Some(ctx) = ctx {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                            ctx.request_repaint();
                        }
                    }
                    Pulse::AskToClose => {
                        after.set(After::Quit);
                        if let Some(ctx) = ctx {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            ctx.request_repaint();
                        }
                    }
                    Pulse::Force => {
                        // Let go of the devices first: nothing after this
                        // line gets to tidy up.
                        engine.stop();
                        if let Some(tray) = &tray {
                            tray.hide();
                        }
                        std::process::exit(0);
                    }
                }
            }),
        )
    };
    crate::changes::window(None);
    #[allow(unused_mut)]
    let mut panel = Panel::new(engine.clone(), ties, after.clone(), dir, shots, monitors);
    panel.asks_behind = true;
    // The real cameras, except in a test run.
    #[cfg(windows)]
    if !test_run && panel.shots.is_none() {
        panel.mice = lasting.mice;
        panel.card_fans = lasting.card_fans;
        panel.cams = Box::new(crate::camera::Lent(lasting.cams));
        panel.micout = lasting.micout;
        // The first time, a short walk through what to set up.
        if welcome::wanted(&breakerbox_core::settings_dir()) {
            panel.welcome = Some(welcome::Step::default());
        }
        // The mouse is asked as the window opens, so its page has it by the time it is shown.
        panel.mouse_now = panel.mice.look();
        // And the cameras: which there are and how each is set. No picture
        // is asked for, so no camera's light comes on until its page is shown.
        panel.cameras = panel.cams.look();
    }
    let shown = Rc::new(Cell::new(false));
    let is_shown = shown.clone();
    let opened = quiet::run(
        breakerbox_core::NAME,
        options,
        Box::new(move |creation| {
            is_shown.set(true);
            look::install_fonts(&creation.egui_ctx);
            *window.borrow_mut() = Some(creation.egui_ctx.clone());
            crate::changes::window(Some(creation.egui_ctx.clone()));
            Ok(Box::new(panel))
        }),
    );
    drop(pulse);
    crate::changes::window(None);
    engine.watch(false);
    if let Err(err) = opened.and_then(|()| if shown.get() { Ok(()) } else { Err("Windows gave no picture to draw in".to_string()) }) {
        eprintln!("Breakerbox: the window couldn't open: {err}");
    }
    after.get()
}

/// The parts of the running program the window talks to, beside the
/// engine.
struct Ties {
    tray: Option<Rc<Tray>>,
    only: Rc<Only>,
    /// Breakerbox's entry in the list of programs Windows starts.
    autostart: Autostart,
}

struct Panel {
    engine: Arc<Engine>,
    tray: Option<Rc<Tray>>,
    only: Rc<Only>,
    /// Breakerbox's entry in the list of programs Windows starts.
    autostart: Autostart,
    starts_with_windows: bool,
    /// What went wrong with that switch, if anything did.
    start_note: String,
    after: Rc<Cell<After>>,
    dir: PathBuf,
    monitors: Vec<Monitor>,
    theme: ThemeSettings,
    /// The look as last applied to egui, and as last saved.
    applied: Option<ThemeSettings>,
    stored: ThemeSettings,
    /// The interface size while its slider is being dragged.
    scale_edit: f32,
    section: Section,
    devices: Vec<DeviceInfo>,
    readings: Vec<Reading>,
    /// Where each temperature has been lately, by the reading's id.
    past: BTreeMap<String, VecDeque<f32>>,
    /// When the fans' speeds were last added to `past`.
    speeds_noted: Instant,
    /// The same for the graphics card's own fans.
    card_speeds_noted: Instant,
    /// The card fans' steady speed as being dragged, until the card has it.
    card_steady: Option<(u8, Instant)>,
    /// How many seconds back the fans' speed lines go.
    speed_span: usize,
    /// How cooling stands, as the engine last said.
    cooling: Cooling,
    /// Names being typed for fans, by serial, until they are given to the
    /// engine.
    name_edits: BTreeMap<String, String>,
    /// The preset being changed: as it is being changed, and as the
    /// engine last had it.
    edit: Option<Preset>,
    edit_sent: Option<Preset>,
    /// Whether a preset has been opened in the editor yet: the first time, one opens by itself.
    preset_opened: bool,
    /// The lights as they are being chosen, until the engine has them.
    lights: Option<Lighting>,
    /// Where each fan sits in the picture of the case.
    layout: case::Layout,
    /// The cameras' settings: who is asked, what was last said, and
    /// what was just set by hand here (shown until the camera says so
    /// itself).
    /// The mouse, looked after for as long as the program runs.
    mice: Rc<dyn crate::mouse::Mice>,
    /// The graphics card's own fans.
    card_fans: Rc<crate::cardfans::CardFans>,
    mouse_now: crate::mouse::MouseNow,
    /// A pointer speed chosen here a moment ago, shown until the mouse
    /// has had time to say so itself.
    mouse_dpi: Option<(u16, Instant)>,
    /// Jobs chosen for the mouse's buttons and not yet saved to it, and
    /// when the last save was asked for.
    mouse_jobs: std::collections::BTreeMap<usize, breakerbox_mouse::buttons::Job>,
    mouse_jobs_note: Option<Instant>,
    /// The mouse's five stored speeds as being changed here, until saved.
    mouse_speeds: Option<breakerbox_mouse::buttons::Speeds>,
    /// The keys picked on the Keyboard page, each by its light.
    keys_picked: std::collections::BTreeSet<u8>,
    /// Which of the Sound page's own tabs is showing.
    sound_tab: SoundTab,
    /// What closing another maker's app last came to, or that it is under way.
    closing: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// The keyboard's lighting as changed on its page and not yet taken
    /// in by the engine.
    keys_lights: Option<Lighting>,
    /// The key remaps Windows has (or why they can't be read), the
    /// user's changes not yet applied, and what the last Apply said.
    remaps_saved: Result<Vec<breakerbox_keyboard::remap::Remap>, String>,
    remaps_wanted: Option<Vec<breakerbox_keyboard::remap::Remap>>,
    remaps_note: Option<String>,
    remaps_read: bool,
    /// A box being dragged over the keys: where it began, and the keys
    /// picked before it that it adds to.
    keys_drag: Option<(egui::Pos2, std::collections::BTreeSet<u8>)>,
    cams: Box<dyn crate::camera::Cameras>,
    micout: Rc<dyn crate::micout::MicOut>,
    /// The microphone's own panel, while it is open.
    /// Which of the voice's effects is open on the Effects card, and what is being typed there.
    voice_open: voice::Open,
    /// The name being typed for a new channel.
    channel_name: String,
    /// The first-run walk-through, while it is showing: the step it is on.
    welcome: Option<welcome::Step>,
    /// Whether the case's picture says each fan's speed in place of
    /// its name: so on the Cooling page.
    case_speeds: bool,
    /// The page last drawn, and when it was switched to (`None`: it
    /// was there from the start): a page fades in when its tab is picked.
    section_shown: Option<(Section, Option<Instant>)>,
    /// The channel being renamed, with the name being typed.
    channel_renaming: Option<(usize, String)>,
    /// The preset being renamed in the list, and its name as typed so far.
    preset_renaming: Option<(u32, String)>,
    /// The channel whose effects are open in a panel, if one is.
    channel_panel: Option<(usize, voice::Open)>,
    /// The fan control card opened by hand while it would be a pill.
    cooling_card_open: bool,
    /// The other makers' lighting services opened by hand while they would be a pill.
    others_open: bool,
    /// The temperature warnings opened by hand while they would be a pill.
    warnings_open: bool,
    /// The lighting layer whose own settings are showing, by its place in the stack.
    layer_picked: Option<usize>,
    /// What came of the last import of layers.
    layers_note: Option<String>,
    /// A fan was just picked in the case picture: its tile is to be scrolled to.
    picked_moved: bool,
    /// Asks the engine for the fans' speeds several times a second while the Cooling page is open.
    speeds_behind: Option<SpeedsBehind>,
    /// iCUE's curves as last read for the "From iCUE" list, or why there were none.
    icue_curves: Option<Result<Vec<crate::icue::Curve>, String>>,
    /// What came of the last import from a file.
    import_note: Option<String>,
    /// The camera whose picture is being shown, and the picture: its
    /// number, and why there is none when there isn't.
    camera_preview: Option<String>,
    camera_picture: Option<(u64, egui::TextureHandle)>,
    camera_picture_problem: Option<String>,
    /// "Take a picture" was pressed: the next picture shown is saved.
    camera_take: bool,
    /// Lines in thirds over the preview, for framing. Never in the picture itself.
    camera_grid: bool,
    /// The settings beside the preview put away, so the picture has the whole window.
    camera_side_hidden: bool,
    /// When the cameras were last told again that a picture is wanted.
    camera_reasked: Option<std::time::Instant>,
    /// What came of the last picture taken: where it went, or why not.
    camera_took: Option<Result<PathBuf, String>>,
    /// What is done to the picture on the PC, and why a look couldn't
    /// be used.
    camera_effects: crate::camera::Effects,
    camera_effects_note: String,
    camera_blur_trouble: Option<String>,
    details_copied: Option<Instant>,
    /// Whether the cameras have been told how to wake this page.
    camera_wakes: bool,
    camera_smooth: crate::camera::Smoothness,
    /// Breakerbox Camera being registered with Windows (Windows asks
    /// the user), and why it couldn't be offered.
    camera_offer_job: Option<Receiver<Result<(), String>>>,
    camera_offer_note: String,
    /// Whether the preview was started by itself on this visit to the
    /// page (once: the user's Off then stands).
    camera_auto_shown: bool,
    cameras: crate::camera::CamerasNow,
    camera_set: BTreeMap<(String, breakerbox_camera::Setting), (i32, bool, Instant)>,
    /// The sound devices: who is asked, and what was last said.
    /// The lighting scenes kept, and the name being typed for a new one.
    scenes: crate::scenes::Scenes,
    /// The lighting effects the user made, and the one being made.
    made: crate::made::Made,
    making: Option<maker::Making>,
    scene_name: String,
    /// What is picked in that picture: a fan's or the pump's serial, or
    /// the graphics card. Nothing picked means everything.
    picked: Option<String>,
    /// Whether the picture is being arranged, not coloured.
    arranging: bool,
    /// The fan being dragged, and where it was picked up.
    dragging: Option<(String, (f32, f32))>,
    /// Whether iCUE's own service is stopped right now.
    icue_service_stopped: bool,
    /// Stopping or starting it, while Windows is asking the user.
    service_job: Option<Receiver<Result<(), String>>>,
    /// Other makers' lighting services on this PC, whether they are kept
    /// stopped, and a stop or start under way.
    others: Vec<crate::other_lights::Other>,
    others_kept: crate::other_lights::Kept,
    others_job: Option<Receiver<Result<(), String>>>,
    others_note: String,
    drivers: drivers::Drivers,
    slowly: Option<Slowly>,
    /// A test's or a picture's keypad, in place of the real one.
    keypad_sample: Option<(crate::keypad::Set, crate::keypad::Status, bool)>,
    keypad_note: String,
    /// A test's other makers' gear, in place of the PC's own.
    gear_sample: Option<Vec<crate::desk::Gear>>,
    /// A mouse that isn't Logitech's or Razer's: as last heard, what is
    /// held on its page, and how many of its changes were done by then.
    more_mice: crate::more_mice::View,
    more_mice_sample: Option<crate::more_mice::View>,
    m908_wanted: Option<breakerbox_gear::redragon::Settings>,
    m908_done: u32,
    /// Trying the ways a mouse's lights can be set: which mouse, which
    /// way, and how its on-board memory stood; then how that ended.
    light_test: Option<(String, usize, Option<bool>)>,
    light_tested: Option<(String, Option<usize>)>,
    /// Which mouse the Mouse page shows, once one was picked.
    mouse_picked: Option<mice::Which>,
    /// A test's or a picture's startup apps, in place of the PC's own.
    startup_sample: Option<crate::startup::View>,
    /// The key of the keypad whose job is being changed.
    keypad_picked: Option<u8>,
    /// Pictures and tests: every device counts as plugged in.
    everything_plugged: bool,
    /// A camera is plugged in or built in.
    camera_plugged: bool,
    /// Adding a phone as a camera.
    phone: phones::Adding,
    /// An NZXT cooler or fan controller is plugged in.
    nzxt_plugged: bool,
    service_note: String,
    refreshed: Option<Instant>,
    /// Whether the once-a-second look asks the engine on a thread of its
    /// own (the real window does; a test takes each answer at once).
    asks_behind: bool,
    behind: Option<Behind>,
    look_name: String,
    note: String,
    backups: backups::Backups,
    changes: changes::Changes,
    profiles: profiles::Shown,
    network: netlights::Shown,
    /// How often something had been set from elsewhere when this last read it all again.
    turned: u64,
    logo: Option<egui::TextureHandle>,
    #[cfg(debug_assertions)]
    film: Option<film::Film>,
    shots: Option<Shots>,
    frames: u32,
    shot_asked: bool,
}

impl Panel {
    fn new(
        engine: Arc<Engine>,
        ties: Ties,
        after: Rc<Cell<After>>,
        dir: PathBuf,
        shots: Option<Shots>,
        monitors: Vec<Monitor>,
    ) -> Self {
        let Ties { tray, only, autostart } = ties;
        let theme = look::load(&dir);
        let starts_with_windows = std::env::current_exe().is_ok_and(|exe| autostart.is_on(&exe));
        // A picture of the speed editor: `BREAKERBOX_SHOTS_EDIT` set.
        let pictured_editor = shots.is_some() && std::env::var_os("BREAKERBOX_SHOTS_EDIT").is_some();
        let mut panel = Self {
            engine,
            tray,
            only,
            autostart,
            starts_with_windows,
            start_note: String::new(),
            after,
            monitors,
            theme,
            applied: None,
            backups: backups::Backups::default(),
            changes: changes::Changes::default(),
            profiles: profiles::Shown::load(&dir),
            network: netlights::Shown::default(),
            turned: crate::hands::TURNED.load(std::sync::atomic::Ordering::Relaxed),
            stored: theme,
            scale_edit: theme.ui_scale,
            section: shots.as_ref().map_or(Section::Home, |shots| shots.section),
            devices: Vec::new(),
            readings: Vec::new(),
            past: BTreeMap::new(),
            speeds_noted: Instant::now(),
            card_speeds_noted: Instant::now(),
            card_steady: None,
            speed_span: 60,
            // A picture of the Cooling page is taken with made-up fans:
            // a test run can't reach the real ones.
            cooling: if shots.as_ref().is_some_and(|shots| matches!(shots.section, Section::Cooling | Section::Lighting)) { sample_cooling() } else { Cooling::only(CoolingState::Off) },
            name_edits: BTreeMap::new(),
            edit: None,
            edit_sent: None,
            preset_opened: false,
            lights: None,
            mice: if shots.is_some() { Rc::new(crate::mouse::Sample::default()) } else { Rc::new(crate::mouse::NoMice) },
            card_fans: Rc::new(if shots.is_some() { crate::cardfans::CardFans::sample() } else { crate::cardfans::CardFans::none() }),
            mouse_now: crate::mouse::MouseNow::default(),
            mouse_dpi: None,
            mouse_jobs: Default::default(),
            mouse_jobs_note: None,
            mouse_speeds: None,
            keys_picked: Default::default(),
            sound_tab: match std::env::var("BREAKERBOX_SOUND_TAB").as_deref() {
                Ok("soundboard") => SoundTab::Soundboard,
                _ => SoundTab::Microphone,
            },
            closing: Default::default(),
            camera_reasked: None,
            keys_lights: None,
            remaps_saved: Ok(Vec::new()),
            remaps_wanted: None,
            remaps_note: None,
            remaps_read: false,
            keys_drag: None,
            cams: if shots.is_some() { Box::new(crate::camera::Sample::default()) } else { Box::new(crate::camera::NoCameras) },
            micout: if shots.is_some() { Rc::new(crate::micout::Sample::default()) } else { Rc::new(crate::micout::NoMicOut) },
            voice_open: shots.as_ref().filter(|shots| shots.voice).map(|shots| voice::Open { customizing: shots.effect, ..Default::default() }).unwrap_or_default(),
            cooling_card_open: false,
            others_open: false,
            warnings_open: false,
            layer_picked: None,
            layers_note: None,
            picked_moved: false,
            speeds_behind: None,
            icue_curves: None,
            import_note: None,
            channel_name: String::new(),
            // For a picture of it: `BREAKERBOX_WELCOME` names the step.
            welcome: shots.as_ref().and_then(|_| std::env::var("BREAKERBOX_WELCOME").ok()).map(|step| match step.as_str() {
                "cooling" => welcome::Step::Cooling,
                "sound" => welcome::Step::Sound,
                "start" => welcome::Step::Start,
                "done" => welcome::Step::Done,
                _ => welcome::Step::Hello,
            }),
            channel_panel: None,
            channel_renaming: None,
            preset_renaming: None,
            section_shown: None,
            case_speeds: false,
            camera_preview: None,
            camera_picture: None,
            camera_picture_problem: None,
            camera_take: false,
            camera_grid: false,
            camera_side_hidden: false,
            camera_took: None,
            camera_effects: crate::camera::Effects::default(),
            camera_effects_note: String::new(),
            camera_blur_trouble: None,
            details_copied: None,
            camera_wakes: false,
            camera_smooth: Default::default(),
            camera_offer_job: None,
            camera_offer_note: String::new(),
            camera_auto_shown: false,
            cameras: crate::camera::CamerasNow::Looking,
            camera_set: BTreeMap::new(),
            scenes: crate::scenes::Scenes::load(&dir),
            made: crate::made::Made::load(&dir),
            making: None,
            scene_name: String::new(),
            layout: case::Layout::load(&dir),
            picked: None,
            arranging: false,
            dragging: None,
            icue_service_stopped: false,
            service_job: None,
            others: Vec::new(),
            others_kept: crate::other_lights::Kept::default(),
            others_job: None,
            others_note: String::new(),
            drivers: if shots.is_some() || cfg!(test) { drivers::Drivers::made_up() } else { drivers::Drivers::default() },
            slowly: None,
            // For a picture of the keypad's card.
            keypad_sample: std::env::var_os("BREAKERBOX_SHOTS_KEYPAD").filter(|_| shots.is_some()).map(|_| {
                let out = |scan, ctrl| crate::keypad::Out { scan, ctrl, ..Default::default() };
                let keys = [(1, out(2, true)), (2, out(3, true)), (6, out(0x1D, false)), (7, out(0x22, false)), (11, out(0x10, false)), (12, out(5, false)), (16, out(0x12, false)), (breakerbox_gear::razer_keys::THUMB, out(0x29, false)), (breakerbox_gear::razer_keys::UP, out(0x11, false))];
                let layouts = vec![crate::keypad::Layout { name: "Keymap 1".into(), keys: Default::default() }, crate::keypad::Layout { name: "Keymap 2".into(), keys: keys.into() }];
                (crate::keypad::Set { on: true, layout: 1, layouts }, crate::keypad::Status::Running, true)
            }),
            keypad_note: String::new(),
            gear_sample: std::env::var_os("BREAKERBOX_LIGHT_TEST").filter(|_| shots.is_some()).map(|_| vec![crate::desk::Gear { key: "gear:046d:c08b".into(), name: "G502 X LIGHTSPEED".into(), kind: breakerbox_gear::Kind::Mouse, says: None, held_by: None, moves: true, can_try: true }]),
            more_mice: Default::default(),
            // (A picture shows a made-up one beside the pretend mouse; a test, the one it puts there.)
            more_mice_sample: (shots.is_some() || cfg!(test)).then(|| if std::env::var_os("BREAKERBOX_PRETEND").is_some() && !cfg!(test) { mice::made_up() } else { Default::default() }),
            m908_wanted: None,
            m908_done: 0,
            light_test: std::env::var_os("BREAKERBOX_LIGHT_TEST").filter(|_| shots.is_some()).map(|_| ("gear:046d:c08b".to_string(), 0, None)),
            light_tested: None,
            mouse_picked: std::env::var_os("BREAKERBOX_OTHER_MOUSE").filter(|_| shots.is_some()).map(|_| mice::Which::M908),
            startup_sample: (shots.is_some() || cfg!(test)).then(startup::made_up),
            keypad_picked: std::env::var_os("BREAKERBOX_SHOTS_KEYPAD").map(|_| 1),
            everything_plugged: shots.is_some(),
            camera_plugged: true,
            phone: phones::Adding::default(),
            nzxt_plugged: false,
            service_note: String::new(),
            refreshed: None,
            asks_behind: false,
            behind: None,
            look_name: String::new(),
            note: String::new(),
            logo: None,
            shots,
            frames: 0,
            shot_asked: false,
            #[cfg(debug_assertions)]
            film: None,
            dir,
        };
        if pictured_editor {
            panel.edit_preset(3);
        }
        #[cfg(debug_assertions)]
        if let Some(film) = panel.shots.as_ref().and_then(|shots| film::Film::from_env(&shots.dir)) {
            panel.film = Some(film);
            panel.cooling = film::Film::cooling(sample_cooling());
            panel.micout = Rc::new(crate::micout::Sample::filmed());
        }
        // Pictures show a PC with ASUS's lighting service running.
        if panel.shots.is_some() && std::env::var_os("BREAKERBOX_FILM").is_none() {
            panel.others = vec![crate::other_lights::Other { name: "LightingService".into(), title: "LightingService".into(), maker: "ASUS and others", running: true }];
        }
        // A picture with the camera's preview on: `BREAKERBOX_SHOTS_PREVIEW` set.
        if panel.shots.is_some() && std::env::var_os("BREAKERBOX_SHOTS_PREVIEW").is_some() {
            panel.show_camera(Some("sample".into()));
        }
        // A picture with something over its warning: `BREAKERBOX_SHOTS_HOT` set.
        if panel.shots.is_some() && std::env::var_os("BREAKERBOX_SHOTS_HOT").is_some() {
            panel.cooling.over = vec![breakerbox_core::Over { sensor: "gpu0".into(), name: "GPU".into(), celsius: 86.0, at: 85.0, fans_full: true }];
        }
        panel
    }

    /// Takes in what the engine said.
    fn heard(&mut self, said: Heard) {
        // A film has temperatures of its own.
        #[cfg(debug_assertions)]
        let said = Heard { sensors: if self.film.is_some() { Reply::Error { message: String::new() } } else { said.sensors }, ..said };
        // (`BREAKERBOX_SHOTS_OTHERS`: a picture of a PC with only other brands' gear.)
        let bare = self.shots.is_some() && std::env::var_os("BREAKERBOX_SHOTS_OTHERS").is_some();
        if bare {
            self.everything_plugged = false;
            (self.cooling, self.devices) = (Cooling::only(CoolingState::Off), Vec::new());
            self.cooling.lighting.effect = LightEffect::Rainbow;
            self.picked = crate::desk::look().first().map(|gear| gear.key.clone());
        }
        if let Reply::Devices(devices) = said.devices
            && !bare
        {
            self.devices = devices;
        }
        if let Reply::Sensors(readings) = said.sensors {
            remember(&mut self.past, &readings);
            self.readings = readings;
        }
        if let Some(Reply::Cooling(cooling)) = said.cooling {
            // Each fan's speed once a second, for its last minute.
            if self.speeds_noted.elapsed() >= Duration::from_secs(1) {
                self.speeds_noted = Instant::now();
                note_speeds(&mut self.past, &cooling.fans);
            }
            self.cooling = cooling;
        }
    }

    fn refresh(&mut self) {
        // On every page: a temperature warning shows wherever you are.
        let said = Heard::ask(&self.engine, self.shots.is_none());
        self.heard(said);
        self.refresh_the_rest();
    }

    /// The once-a-second look while the window is being drawn. The engine
    /// can take a while to answer (it may be in the middle of talking to
    /// a device), and a window that waits for it can't draw meanwhile: a
    /// camera's picture then stutters. So the engine is asked on a thread
    /// of its own, and its answer taken in at a later draw.
    fn refresh_behind(&mut self, ctx: &egui::Context) {
        let with_cooling = self.shots.is_none();
        let behind = self.behind.get_or_insert_with(|| Behind::start(self.engine.clone(), ctx.clone()));
        behind.ask(with_cooling);
        self.refresh_the_rest();
    }

    fn refresh_the_rest(&mut self) {
        if self.shots.is_none() {
            // What Windows takes a while to say is asked on a thread of its
            // own and taken in a second later. Asked here, on the thread
            // that draws, it held the window up: on a friend's PC with many
            // devices a drawing took up to two seconds, every few minutes,
            // and this thread used more of the processor than the lights did.
            let slowly = self.slowly.get_or_insert_with(Slowly::start);
            slowly.ask(matches!(self.section, Section::Home | Section::Cooling | Section::Lighting), self.section == Section::Lighting);
            if let Some(found) = slowly.take() {
                (self.camera_plugged, self.nzxt_plugged) = (found.camera, found.nzxt);
                if let Some(stopped) = found.icue_stopped {
                    self.icue_service_stopped = stopped;
                }
                if let Some(others) = found.others.filter(|_| self.others_job.is_none()) {
                    self.others = others;
                }
            }
            if matches!(self.section, Section::Cooling | Section::Lighting) {
                self.others_kept = crate::other_lights::Kept::load(&self.dir);
            }
        }
        if self.section == Section::Mouse {
            self.mouse_now = self.mice.look();
        }
        // Windows' key remaps: read once, when the Keyboard page is first
        // opened (only Apply here changes them afterwards). The real
        // window only: a test sets what it wants shown.
        if self.section == Section::Keyboard && self.asks_behind && !std::mem::replace(&mut self.remaps_read, true) {
            self.remaps_saved = crate::remaps::stored();
        }
        if self.section == Section::Camera {
            self.cameras = self.cams.look();
        }
        self.refreshed = Some(Instant::now());
    }

    /// Takes what the engine answered about cooling.
    fn ask_cooling(&mut self, request: Request) {
        #[cfg(debug_assertions)]
        if self.film.is_some() {
            film::Film::answers(&mut self.cooling, request);
            return;
        }
        if let Reply::Cooling(cooling) = self.engine.ask(request) {
            self.cooling = cooling;
        }
    }

    /// Lends out what sets things live, for an undo or a profile.
    fn with_hands<R>(&mut self, act: impl FnOnce(&mut crate::hands::Hands) -> R) -> R {
        let mut hands = crate::hands::Hands { engine: &self.engine, mice: &*self.mice, cams: &mut *self.cams, micout: &*self.micout, card_fans: &self.card_fans, dir: &self.dir, autostart: Some(&self.autostart), real: self.shots.is_none() && self.asks_behind };
        act(&mut hands)
    }

    /// Takes in again what this window keeps a copy of, after an undo or
    /// a switch of profile, whoever asked for it.
    fn read_again(&mut self) {
        let turned = crate::hands::TURNED.load(std::sync::atomic::Ordering::Relaxed);
        if std::mem::replace(&mut self.turned, turned) == turned {
            return;
        }
        self.theme = look::load(&self.dir);
        (self.stored, self.scale_edit) = (self.theme, self.theme.ui_scale);
        self.layout = case::Layout::load(&self.dir);
        self.scenes = crate::scenes::Scenes::load(&self.dir);
        self.made = crate::made::Made::load(&self.dir);
        self.profiles.all = crate::profiles::Profiles::load(&self.dir);
        self.profiles_changed();
        self.camera_effects = self.cams.effects();
        // What is being worked on and isn't saved yet is only let go of where it was what changed.
        let areas = crate::hands::turned_areas();
        let changed = |area: &str| areas.iter().any(|has| has == area);
        if changed("cooling.json") {
            (self.lights, self.keys_lights) = (None, None);
            self.name_edits.clear();
        }
        if changed("card-fans.json") {
            self.card_steady = None;
        }
        if changed("mouse.json") {
            self.mouse_dpi = None;
        }
        if changed("mouse-memory") {
            self.mouse_speeds = None;
            self.mouse_jobs.clear();
        }
        if changed("camera-settings.json") {
            self.camera_set.clear();
        }
        if changed("key-remaps") {
            self.remaps_wanted = None;
            self.remaps_read = false;
        }
        self.starts_with_windows = std::env::current_exe().is_ok_and(|exe| self.autostart.is_on(&exe));
        self.backups = backups::Backups::default();
        if let Reply::Cooling(cooling) = self.engine.ask(Request::Cooling)
            && self.asks_behind
        {
            self.cooling = cooling;
        }
        self.editor_goes_on();
        self.refreshed = None;
    }

    /// The preset open in the editor stays open after an undo: as it is
    /// now, if it was what changed. Closed only when it isn't there any more.
    fn editor_goes_on(&mut self) {
        let Some(id) = self.edit.as_ref().map(|preset| preset.id) else { return };
        let now = self.cooling.presets.iter().find(|preset| preset.id == id);
        if now != self.edit_sent.as_ref() {
            self.edit_preset(id);
        }
    }

    /// Stops or starts iCUE's service. Windows asks the user first, so
    /// it is done off to one side and the window stays alive meanwhile.
    fn icue_service(&mut self, stop: bool) {
        // Noted with the other makers' services, for stopping at start.
        if self.shots.is_none() {
            self.others_kept.note(stop, &icue_service_names());
            self.others_kept.save(&self.dir);
        }
        let (done, job) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let asked = std::env::current_exe()
                .and_then(|exe| breakerbox_install::run_elevated(&exe, if stop { "--icue-service stop" } else { "--icue-service start" }))
                .map_err(|err| format!("Windows didn't allow this: {err}."))
                .and_then(|code| if code == 0 { Ok(()) } else { Err(format!("iCUE's service couldn't be {}.", if stop { "stopped" } else { "started" })) });
            let _ = done.send(asked);
        });
        self.service_job = Some(job);
        self.service_note.clear();
    }

    /// Things outside the case are shown only where they are plugged in
    /// (or already switched on): the strips, the keyboard, the mat.
    fn strips_here(&self, lights: &Lighting) -> bool {
        self.cooling.strips.is_some() && (lights.strips || self.plugged(0x1B1C, 0x0C1E))
    }

    fn keyboard_here(&self, lights: &Lighting) -> bool {
        self.cooling.keyboard.is_some() && (lights.keyboard || self.plugged(0x1B1C, 0x1BD4))
    }

    fn mat_here(&self, lights: &Lighting) -> bool {
        self.cooling.mat.is_some() && (lights.mat || self.plugged(0x046D, 0xC53A))
    }

    /// Whether a page has anything to show on this PC: a tab for hardware
    /// that isn't there is only in the way. Until the first look around is
    /// done everything counts as there.
    fn has_page(&self, section: Section) -> bool {
        // Pages for gear few people have: only ever while it is plugged in.
        if section == Section::Headset {
            return crate::headset::look().is_some();
        }
        if section == Section::Controller {
            return !crate::pads::look().is_empty();
        }
        if self.everything_plugged || self.devices.is_empty() && self.refreshed.is_none() {
            return true;
        }
        let hub = self.plugged(0x1B1C, 0x0C3F) || self.nzxt_plugged || !self.cooling.fans.is_empty();
        match section {
            Section::Cooling => hub || !self.card_fans.look().fans.is_empty(),
            Section::Lighting => {
                let lit = |state: &MemoryState| !matches!(state, MemoryState::NotFound | MemoryState::Problem(_));
                hub || self.plugged(0x1B1C, 0x0C1E)
                    || self.plugged(0x1B1C, 0x1BD4)
                    || self.plugged(0x046D, 0xC53A)
                    || self.cooling.card.as_ref().is_some_and(|card| !matches!(card.state, CardState::NotFound | CardState::Problem(_)))
                    || self.cooling.memory.as_ref().is_some_and(|memory| lit(&memory.state))
                    || crate::boardlights::here()
                    || !crate::desk::look().is_empty()
            }
            Section::Camera => self.camera_plugged || self.phone.open || !crate::phone::all().is_empty(),
            _ => true,
        }
    }

    /// Whether a device with these numbers is plugged in.
    fn plugged(&self, vid: u16, pid: u16) -> bool {
        self.everything_plugged || self.devices.iter().any(|device| device.vid == vid && device.pid == pid)
    }

    /// Takes in how stopping or starting a lighting service went, once it
    /// is over. Asked wherever the card is drawn: it sits on Home as well
    /// as on the Lighting page, and on Home it used to say "Working…" for
    /// good, since only the Lighting page ever looked.
    fn other_lights_heard(&mut self) {
        // One that ended without a word (its thread is gone) is over too.
        let done = match self.others_job.as_ref().map(|job| job.try_recv()) {
            Some(Ok(done)) => done,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Err("That didn't finish.".to_string()),
            _ => return,
        };
        self.others_job = None;
        if let Err(why) = done {
            self.others_note = why;
        }
        self.others = if self.shots.is_some() { std::mem::take(&mut self.others) } else { crate::other_lights::look() };
    }

    /// Stops or starts other makers' lighting services. Windows may ask
    /// the user first, so it is done off to one side.
    fn other_lights(&mut self, stop: bool, names: Vec<String>) {
        // Windows doesn't always heed its own switch at once.
        let windows = names.iter().any(|name| name == crate::other_lights::DYNAMIC);
        let (done, job) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(crate::other_lights::ask(stop, &names));
        });
        self.others_job = Some(job);
        self.others_note = if windows { "If your lights don't follow, sign out of Windows and back in.".to_string() } else { String::new() };
    }

    /// Opens the editor on one preset.
    fn edit_preset(&mut self, id: u32) {
        self.edit = self.cooling.presets.iter().find(|preset| preset.id == id).cloned();
        self.edit_sent = self.edit.clone();
    }

    /// What the thing a rule goes by reads right now. A fan's own probe
    /// differs from fan to fan, so a preset has no one reading for it.
    fn reading_now(&self, follows: Follows) -> Option<f32> {
        match follows {
            Follows::Gpu => self.readings.iter().find(|reading| reading.id.starts_with("gpu")).map(|reading| reading.celsius),
            Follows::Cpu => self.readings.iter().find(|reading| reading.id == "cpu").map(|reading| reading.celsius),
            Follows::Coolant => self.cooling.coolant,
            Follows::OwnProbe | Follows::Load | Follows::Fixed(_) => None,
        }
    }

    /// The list of presets: choose one to change, or make a new one.
    fn preset_list(&mut self, ui: &mut egui::Ui, l: &Look) {
        ui.label(RichText::new("Presets").font(look::heading(l.text_size * 1.25)));
        ui.label(RichText::new("A preset is a fan speed or curve you can use on any number of fans.").color(l.dim));
        ui.add_space(4.0);
        let presets = self.cooling.presets.clone();
        let chosen = self.edit.as_ref().map(|preset| preset.id);
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            if primary(ui, l, "New preset").clicked() {
                let before: Vec<u32> = presets.iter().map(|preset| preset.id).collect();
                let rules = vec![FanRule { follows: Follows::Coolant, points: default_points(Follows::Coolant), steps: false }];
                self.ask_cooling(Request::CoolingPreset { preset: Preset { id: 0, name: "New preset".to_string(), rules, tuning: Default::default() } });
                if let Some(made) = self.cooling.presets.iter().find(|preset| !before.contains(&preset.id)).map(|preset| preset.id) {
                    self.edit_preset(made);
                }
            }
            // Curves made in other programs. iCUE's are read from its own
            // settings when the list is opened; Fan Control's from the
            // settings file the user points at.
            let mut bring: Vec<crate::icue::Curve> = Vec::new();
            let mut from_file = false;
            let opened = ui.menu_button("Import", |ui| {
                ui.label(RichText::new("FROM iCUE").size(l.text_size * 0.82).color(l.dim));
                match self.icue_curves.get_or_insert_with(crate::icue::look) {
                    Ok(curves) => {
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for curve in curves.iter() {
                                let goes_by = match curve.rule.follows {
                                    Follows::Cpu => "processor".to_string(),
                                    Follows::Gpu => "graphics card".to_string(),
                                    Follows::Fixed(percent) => format!("steady {percent} %"),
                                    _ => "coolant".to_string(),
                                };
                                if ui.button(format!("{} · {goes_by}", curve.name)).clicked() {
                                    bring.push(curve.clone());
                                    ui.close();
                                }
                            }
                        });
                    }
                    Err(why) => {
                        ui.label(RichText::new(why.as_str()).color(l.dim));
                    }
                }
                ui.separator();
                ui.label(RichText::new("FROM FAN CONTROL").size(l.text_size * 0.82).color(l.dim));
                if ui.button("Choose settings file…").on_hover_text("Pick the .json file in Fan Control's Configurations folder. All of its curves are imported.").clicked() {
                    from_file = true;
                    ui.close();
                }
            });
            // Read afresh the next time it is opened.
            if opened.inner.is_none() {
                self.icue_curves = None;
            }
            if from_file && let Some(file) = crate::platform::pick_file("Fan Control settings", "json") {
                bring = std::fs::read_to_string(&file).map(|text| crate::imports::read_fan_control(&text)).unwrap_or_default();
                self.import_note = Some(if bring.is_empty() { "No fan curves were found in that file.".to_string() } else { format!("Imported {} from Fan Control.", if bring.len() == 1 { "1 curve".to_string() } else { format!("{} curves", bring.len()) }) });
            } else if !bring.is_empty() {
                self.import_note = None;
            }
            let mut last_made = None;
            for curve in bring {
                let has: Vec<(u32, String)> = self.cooling.presets.iter().map(|preset| (preset.id, preset.name.clone())).collect();
                let name = if has.iter().any(|(_, name)| *name == curve.name) { format!("{} (imported)", curve.name) } else { curve.name.clone() };
                self.ask_cooling(Request::CoolingPreset { preset: Preset { id: 0, name, rules: vec![curve.rule], tuning: Default::default() } });
                last_made = self.cooling.presets.iter().find(|preset| !has.iter().any(|(id, _)| *id == preset.id)).map(|preset| preset.id).or(last_made);
            }
            if let Some(made) = last_made {
                self.edit_preset(made);
            }
            if let Some(note) = &self.import_note {
                ui.label(RichText::new(note).color(l.dim));
            }
            for preset in &presets {
                // Being renamed: its name in a box, kept with Enter or a click elsewhere, dropped with Escape.
                if let Some((_, typed)) = self.preset_renaming.as_mut().filter(|(id, _)| *id == preset.id) {
                    let edit = type_box(ui, egui::TextEdit::singleline(typed).char_limit(32));
                    if !edit.has_focus() && !edit.lost_focus() {
                        edit.request_focus();
                    }
                    if edit.lost_focus() {
                        let name = typed.trim().to_string();
                        let dropped = ui.input(|input| input.key_pressed(egui::Key::Escape));
                        self.preset_renaming = None;
                        if !dropped && !name.is_empty() && name != preset.name {
                            // Open in the editor too: its copy takes the new name, or it would send the old one back.
                            if let Some(open) = self.edit.as_mut().filter(|open| open.id == preset.id) {
                                open.name = name.clone();
                            }
                            self.ask_cooling(Request::CoolingPreset { preset: Preset { name, ..preset.clone() } });
                        }
                    }
                    continue;
                }
                let is_chosen = chosen == Some(preset.id);
                let text = RichText::new(&preset.name).color(if is_chosen { l.text } else { l.dim });
                // Lit under the pointer; a right-click gives its menu.
                let row = ui.selectable_label(is_chosen, text);
                if row.clicked() {
                    self.edit_preset(preset.id);
                }
                let mut menu = |ui: &mut egui::Ui| {
                    if ui.button("Rename").clicked() {
                        self.preset_renaming = Some((preset.id, preset.name.clone()));
                        ui.close();
                    }
                    if ui.button("Remove").clicked() {
                        if chosen == Some(preset.id) {
                            (self.edit, self.edit_sent) = (None, None);
                        }
                        self.ask_cooling(Request::CoolingPresetRemove { id: preset.id });
                        ui.close();
                    }
                };
                row.context_menu(&mut menu);
            }
            if !presets.is_empty() {
                // (Not stretched to the edges, as the buttons are.)
                ui.with_layout(Layout::top_down(Align::LEFT), |ui| ui.label(RichText::new("Right-click a preset to rename or remove it.").color(l.dim)));
            }
        });
    }

    /// The editor for the chosen preset: its name, what it goes by, and
    /// the curves.
    fn preset_editor(&mut self, ui: &mut egui::Ui, l: &Look) {
        // The first time, a preset is open already (Balanced, where there is one), so there is a curve to look at.
        if !self.preset_opened && !self.cooling.presets.is_empty() {
            self.preset_opened = true;
            let first = self.cooling.presets.iter().find(|preset| preset.name == "Balanced").or(self.cooling.presets.first()).map(|preset| preset.id);
            if let (None, Some(id)) = (&self.edit, first) {
                self.edit_preset(id);
            }
        }
        let Some(mut preset) = self.edit.take() else {
            ui.label(RichText::new("Pick a preset to edit, or make a new one. Then choose the preset on any fan above.").color(l.dim));
            return;
        };
        let mut deleted = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Name").color(l.dim));
            type_box(ui, egui::TextEdit::singleline(&mut preset.name).desired_width(220.0));
        });
        let several = preset.rules.len() > 1;
        let mut remove = None;
        for (place, rule) in preset.rules.iter_mut().enumerate() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(if place == 0 { "Follows" } else { "and" }).color(l.dim));
                let mut chosen = kind_of(rule.follows);
                egui::ComboBox::from_id_salt(("goes by", place)).selected_text(choice_label(chosen)).show_ui(ui, |ui| {
                    for choice in CHOICES {
                        ui.selectable_value(&mut chosen, choice, choice_label(choice));
                    }
                });
                if chosen != kind_of(rule.follows) {
                    *rule = new_rule(chosen);
                }
                if several && ui.button("Remove").clicked() {
                    remove = Some(place);
                }
                if let Some(now) = self.reading_now(rule.follows) {
                    ui.label(RichText::new(format!("now {now:.0} °C")).color(l.second));
                }
            });
            match &mut rule.follows {
                Follows::Fixed(percent) => {
                    ui.add(egui::Slider::new(percent, 0..=100).suffix(" %"));
                }
                follows => {
                    let now = self.reading_now(*follows);
                    if now.is_none() && *follows == Follows::Cpu {
                        let why = "The processor's temperature can't be read, so fans on this preset run at 70 % for now. To fix this, open Breakerbox Setup again and turn on \"Processor temperature and memory lights\".";
                        ui.label(RichText::new(why).color(l.second));
                    }
                    graph(ui, l, ("graph", preset.id, place), range_of(*follows), &mut rule.points, rule.steps, now);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Add a point").clicked() {
                            add_point(&mut rule.points);
                        }
                        if rule.points.len() > 2 && ui.button("Remove a point").clicked() {
                            rule.points.remove(rule.points.len() / 2);
                        }
                        tick_box(ui, &mut rule.steps, "Steps");
                        // A curve can be carried to another preset, or
                        // to another thing this one goes by.
                        let kept = egui::Id::new("curve copied");
                        if ui.button("Copy").clicked() {
                            ui.data_mut(|data| data.insert_temp(kept, (rule.points.clone(), rule.steps)));
                        }
                        let copied: Option<(Vec<(f32, u8)>, bool)> = ui.data(|data| data.get_temp(kept));
                        if let Some((points, steps)) = copied
                            && ui.button("Paste").clicked()
                        {
                            (rule.points, rule.steps) = (pasted(&points, range_of(*follows)), steps);
                        }
                    });
                    ui.label(RichText::new("Drag the points. Right is hotter, up is faster.").color(l.dim));
                }
            }
        }
        if let Some(place) = remove {
            preset.rules.remove(place);
        }
        ui.add_space(6.0);
        if preset.rules.len() < 3 && ui.button("Follow a second sensor").clicked() {
            let other = CHOICES.into_iter().find(|choice| !preset.rules.iter().any(|rule| kind_of(rule.follows) == *choice)).unwrap_or(Follows::Coolant);
            preset.rules.push(new_rule(other));
        }
        ui.add_space(6.0);
        caption(ui, l, "RESPONSE");
        if preset.rules.len() > 1 {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Use the").color(l.dim));
                for (mix, name) in [(Mix::Highest, "Highest"), (Mix::Lowest, "Lowest"), (Mix::Average, "Average")] {
                    ui.selectable_value(&mut preset.tuning.mix, mix, name);
                }
                ui.label(RichText::new("speed").color(l.dim));
            });
        }
        let no_limit = |points: f64, _: std::ops::RangeInclusive<usize>| if points < 1.0 { "No limit".to_string() } else { format!("{points:.0} % per second") };
        egui::Grid::new("response").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Ignore changes under");
            ui.add(egui::DragValue::new(&mut preset.tuning.ignore_under).range(0..=30).suffix(" %"));
            ui.end_row();
            ui.label("Speed up");
            ui.add(egui::DragValue::new(&mut preset.tuning.step_up).range(0..=50).custom_formatter(no_limit));
            ui.end_row();
            ui.label("Slow down");
            ui.add(egui::DragValue::new(&mut preset.tuning.step_down).range(0..=50).custom_formatter(no_limit));
            ui.end_row();
        });
        ui.label(RichText::new("Fans never go below 20 %, the pump never below 50 %, and everything runs at full speed if the coolant reaches 50 °C.").color(l.dim));
        ui.add_space(6.0);
        let users = self.cooling.fans.iter().filter(|fan| fan.preset == Some(preset.id)).count();
        ui.horizontal(|ui| {
            if ui.button("Delete this preset").clicked() {
                deleted = true;
            }
            let has_it = match users {
                0 => "No fan uses this preset yet.".to_string(),
                1 => "1 fan uses this preset. That fan would go back to a steady speed.".to_string(),
                more => format!("{more} fans use this preset. They would go back to a steady speed."),
            };
            ui.label(RichText::new(has_it).color(l.dim));
        });
        if deleted {
            self.edit_sent = None;
            self.ask_cooling(Request::CoolingPresetRemove { id: preset.id });
            return;
        }
        // Handed to the engine once the pointer is let go and the name
        // isn't being typed, not on every step.
        let busy = ui.input(|input| input.pointer.any_down()) || ui.memory(|memory| memory.focused().is_some());
        if self.edit_sent.as_ref() != Some(&preset) && !busy && !preset.name.trim().is_empty() {
            self.edit_sent = Some(preset.clone());
            self.ask_cooling(Request::CoolingPreset { preset: preset.clone() });
        }
        self.edit = Some(preset);
    }

    /// The apps that have any of the lights right now, each once.
    fn light_holders(&self) -> Vec<String> {
        let desk = [&self.cooling.strips, &self.cooling.keyboard, &self.cooling.mat].into_iter().flatten().map(|light| &light.state);
        let memory = self.cooling.memory.as_ref().map(|memory| &memory.state);
        let mut apps: Vec<String> = desk.chain(memory).filter_map(|state| if let MemoryState::HeldBy(app) = state { Some(app.clone()) } else { None }).collect();
        if let Some(CardState::HeldBy(app)) = self.cooling.card.as_ref().map(|card| &card.state) {
            apps.push(app.clone());
        }
        if let CoolingState::HeldBy(app) = &self.cooling.state {
            apps.push(app.clone());
        }
        apps.extend(crate::desk::look().into_iter().filter_map(|gear| gear.held_by.map(str::to_string)));
        apps.retain(|app| crate::closing::words_of(app).is_some());
        apps.sort_unstable();
        apps.dedup();
        apps
    }

    /// Lighting: the case with everything that lights up where it sits,
    /// and beside it the color of whatever is picked.
    fn lighting_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        let mut lights = self.lights.take().unwrap_or_else(|| self.cooling.lighting.clone());
        // Another maker's app that has any of the lights: a button to close it.
        for app in self.light_holders() {
            close_offer(ui, l, &app, &self.closing);
        }
        // NZXT's lights are gear of their own, not one fan's, and those of a fan on the motherboard are the board's.
        let fans: Vec<FanInfo> = self.cooling.fans.iter().filter(|fan| !crate::nzxtfans::on_box(&fan.serial) && !fan.serial.starts_with(crate::boardfans::BOARD)).cloned().collect();
        let serials: Vec<String> = fans.iter().filter(|fan| !fan.pump).map(|fan| fan.serial.clone()).collect();
        // Where each fan sits across the case goes with the lights, for
        // effects that move across it.
        let place = in_the_case(&self.layout, &fans);
        let no_pump = !fans.iter().any(|fan| fan.pump);
        if self.layout.settle(&serials, no_pump) {
            self.layout.save(&self.dir);
        }
        // Something picked that is no longer there is let go of.
        let device = self.picked.as_ref().is_some_and(|picked| self.device_there(picked, &lights));
        let gone = |picked: &String| if device { false } else if picked == CARD { self.cooling.card.is_none() } else if picked == MEMORY { self.cooling.memory.is_none() } else if picked == STRIPS { self.cooling.strips.is_none() } else if picked == BOARD { crate::boardlights::look().is_none() } else { !fans.iter().any(|fan| &fan.serial == picked) && !self.layout.places.contains_key(picked) };
        if self.picked.as_ref().is_some_and(gone) {
            self.picked = None;
        }
        // The page's own tabs, at the left like the Sound page's.
        // With nothing in the case to light, the devices that do light up are shown instead of an empty case.
        let in_case = self.lit_in_case(fans.len(), &lights);
        self.arranging &= in_case;
        if in_case {
        ui.horizontal(|ui| {
            for (arranging, name) in [(false, "Colors"), (true, "Arrange")] {
                ui.selectable_value(&mut self.arranging, arranging, name);
            }
            // (Only where there are fans with lights of their own: those on Corsair's hub.)
            if self.cooling.state != CoolingState::InCharge && (self.plugged(0x1B1C, 0x0C3F) || !fans.is_empty()) {
                ui.label(RichText::new("Turn on Fan control on the Cooling page to see fan colors.").color(l.second));
            }
        });
        ui.add_space(8.0);
        }
        let room = ui.available_size();
        let beside = room.x >= 860.0;
        let wide = if beside { room.x - SIDE - 14.0 } else { room.x }.floor();
        let high = (wide * case::HIGH / case::WIDE).min(if beside { room.y.max(360.0) } else { 520.0 }).floor();
        // Above the settings, the devices take the room they need and no more.
        let high = if in_case || beside { high } else { self.gallery_height(&lights, wide) };
        let draw = |panel: &mut Self, ui: &mut egui::Ui, lights: &mut Lighting| {
            if in_case {
                panel.case_view(ui, l, &fans, lights, Vec2::new(wide, high));
            } else {
                panel.gallery(ui, l, lights, Vec2::new(wide, high));
            }
        };
        if beside {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                draw(self, ui, &mut lights);
                // The panel can be taller than the window: it scrolls.
                ui.vertical(|ui| {
                    egui::ScrollArea::vertical().id_salt("lighting side").show(ui, |ui| self.lighting_side(ui, l, &fans, &mut lights, SIDE));
                });
            });
        } else {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                draw(self, ui, &mut lights);
                ui.add_space(14.0);
                let width = ui.available_width().floor();
                self.lighting_side(ui, l, &fans, &mut lights, width);
            });
        }
        if !fans.is_empty() && self.dragging.is_none() {
            (lights.place, lights.place_down) = place;
        }
        // Handed to the engine once the pointer is let go.
        if lights != self.cooling.lighting && !ui.input(|input| input.pointer.any_down()) {
            self.ask_cooling(Request::CoolingLights { lighting: lights.clone() });
        }
        // Kept only while it differs from what the engine has.
        self.lights = (lights != self.cooling.lighting).then_some(lights);
    }

    /// The picture of the case. A click picks what is under it; while
    /// arranging, a fan follows the pointer.
    fn case_view(&mut self, ui: &mut egui::Ui, l: &Look, fans: &[FanInfo], lights: &Lighting, size: Vec2) {
        let (area, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let painter = ui.painter_at(area);
        painter.rect_filled(area, look::radius(l.panel_radius), l.surface);
        painter.rect_stroke(area, look::radius(l.panel_radius), egui::Stroke::new(1.0_f32, l.raised), egui::StrokeKind::Inside);
        // The picture keeps its shape, as big as fits, in the middle.
        let scale = (area.width() / case::WIDE).min(area.height() / case::HIGH);
        let origin = area.center() - Vec2::new(case::WIDE, case::HIGH) * scale / 2.0;
        let on_screen = |x: f32, y: f32| origin + Vec2::new(x, y) * scale;
        let in_case = |at: egui::Pos2| ((at.x - origin.x) / scale, (at.y - origin.y) / scale);
        let block = |x: f32, y: f32, w: f32, h: f32| egui::Rect::from_min_size(on_screen(x, y), Vec2::new(w, h) * scale);
        let edge = egui::Stroke::new(1.5_f32, l.raised);
        let small = egui::FontId::proportional((l.text_size * 0.86).max(9.0));
        // The layers as they are this moment, so the picture shows what the lights will.
        let layers = crate::engine::layers_of(lights);
        let moment = ui.input(|input| input.time) as f32;
        // An effect that moves is drawn moving.
        if lights.effect != LightEffect::Steady && !lights.off {
            lively(ui.ctx(), Duration::from_millis(33));
        }
        if breakerbox_cooling::layers::moving(&layers) {
            lively(ui.ctx(), Duration::from_millis(33));
        }
        if crate::engine::by_sound(lights) && self.shots.is_none() {
            crate::soundlight::heed();
        }
        if self.shots.is_some() {
            // For a picture or a film: a beat to go by, and a card warming up.
            let beat = (1.0 - (moment * 2.0).fract()).powf(1.6);
            breakerbox_cooling::own::set_sound(Some((0.25 + 0.6 * beat + 0.15 * (moment * 5.3).sin()).clamp(0.0, 1.0)));
            breakerbox_cooling::own::set_heat(Some(57.0 - 24.0 * (moment * 0.7).cos()), Some(62.0), Some(33.0));
        }
        // A made effect can differ round a fan: its ring is then drawn in pieces.
        let made = !lights.off && lights.made().next().is_some();
        let shown_at = |own: Option<&[u8; 3]>, serial: &str, round: Option<f32>| -> Color32 {
            // One fan lit alone leaves the rest dark, as on the hub.
            if self.cooling.showing.as_deref().is_some_and(|showing| showing != serial) {
                return l.raised;
            }
            // Where each thing sits across the case, as the engine has it.
            let (across, down) = match serial {
                CARD | STRIPS | MEMORY | BOARD => crate::engine::light_place(serial),
                _ => (lights.place.get(serial).map_or(0.0, |percent| f32::from(*percent) / 100.0), lights.place_down.get(serial).map_or(0.5, |percent| f32::from(*percent) / 100.0)),
            };
            let spot = match round {
                Some(round) => breakerbox_cooling::own::Spot::on_fan(across, down, round),
                None => (across, down).into(),
            };
            // A thing on the hub is also covered by a layer on the hub as a whole.
            let names: &[&str] = if matches!(serial, CARD | STRIPS | MEMORY | BOARD) { &[serial] } else { &[serial, breakerbox_core::LIGHT_HUB] };
            // Under the layers, the effect chosen for everything, moving as it does on the lights themselves.
            let base = *own.unwrap_or(&lights.all);
            let [r, g, b] = breakerbox_cooling::layers::stack_any(&layers, names, moment, spot).unwrap_or_else(|| breakerbox_cooling::effects::color_on(crate::engine::effect_of(lights.effect), base, moment, spot, lights.speed));
            Color32::from_rgb(r, g, b)
        };
        let shown = |own: Option<&[u8; 3]>, serial: &str| shown_at(own, serial, None);
        let halo = egui::Stroke::new(2.0_f32, l.accent);
        painter.rect_stroke(block(40.0, 10.0, 560.0, 470.0), look::radius(24.0 * scale), edge, egui::StrokeKind::Inside);
        // The motherboard: its outline in its lights' color where Breakerbox lights it.
        let board_at = block(200.0, 150.0, 240.0, 190.0);
        let board = crate::boardlights::look();
        let board_edge = match &board {
            Some(_) => egui::Stroke::new(2.0 * scale, shown(lights.each.get(BOARD), BOARD)),
            _ => edge,
        };
        painter.rect_stroke(board_at, look::radius(12.0 * scale), board_edge, egui::StrokeKind::Inside);
        if board.is_some() {
            painter.text(board_at.left_top() + Vec2::new(10.0, 6.0) * scale, egui::Align2::LEFT_TOP, "Motherboard", small.clone(), l.dim);
            if self.picked.as_deref() == Some(BOARD) {
                painter.rect_stroke(board_at.expand(4.0), look::radius(14.0 * scale), halo, egui::StrokeKind::Outside);
            }
        }
        // The cooler's pump, on the processor.
        let pump_at = block(275.0, 172.0, 90.0, 90.0);
        if let Some(pump) = fans.iter().find(|fan| fan.pump) {
            painter.add(look::halo(pump_at.center(), pump_at.width() * 0.88, shown(lights.each.get(&pump.serial), &pump.serial).gamma_multiply(0.30)));
            painter.rect_filled(pump_at, look::radius(20.0 * scale), l.background);
            painter.rect_stroke(pump_at, look::radius(20.0 * scale), egui::Stroke::new(4.0 * scale, shown(lights.each.get(&pump.serial), &pump.serial)), egui::StrokeKind::Inside);
            if self.picked.as_deref() == Some(pump.serial.as_str()) {
                painter.rect_stroke(pump_at.expand(5.0), look::radius(22.0 * scale), halo, egui::StrokeKind::Outside);
            }
            painter.text(pump_at.center(), egui::Align2::CENTER_CENTER, fan_title(pump), small.clone(), l.dim);
        }
        if !fans.iter().any(|fan| fan.pump) {
            // No cooler with a pump: the processor, for a fan to sit on.
            painter.rect_stroke(pump_at, look::radius(12.0 * scale), edge, egui::StrokeKind::Inside);
            painter.text(pump_at.center_top() + Vec2::new(0.0, 6.0), egui::Align2::CENTER_TOP, "Processor", small.clone(), l.dim);
        }
        // The graphics card, where its lights can be reached.
        let card_at = block(215.0, 290.0, 210.0, 34.0);
        if self.cooling.card.is_some() {
            let lit = if lights.card { shown(lights.each.get(CARD), CARD) } else { l.raised };
            painter.add(look::soft_light(card_at.center(), Vec2::new(card_at.width() * 0.66, card_at.height() * 1.25), lit.gamma_multiply(0.30)));
            painter.rect_filled(card_at, look::radius(6.0 * scale), l.background);
            painter.rect_stroke(card_at, look::radius(6.0 * scale), egui::Stroke::new(3.0 * scale, lit), egui::StrokeKind::Inside);
            if self.picked.as_deref() == Some(CARD) {
                painter.rect_stroke(card_at.expand(5.0), look::radius(8.0 * scale), halo, egui::StrokeKind::Outside);
            }
            painter.text(card_at.center(), egui::Align2::CENTER_CENTER, "Graphics card", small.clone(), l.dim);
        }
        // The memory, beside the processor, where its lights can be set.
        let memory_at = block(378.0, 164.0, 50.0, 106.0);
        if self.cooling.memory.is_some() {
            let lit = if lights.memory { shown(lights.each.get(MEMORY), MEMORY) } else { l.raised };
            for stick in 0..4 {
                let at = block(380.0 + stick as f32 * 12.0, 166.0, 8.0, 102.0);
                painter.rect_filled(at, look::radius(2.0 * scale), l.background);
                painter.rect_stroke(at, look::radius(2.0 * scale), egui::Stroke::new(2.0 * scale, if stick % 2 == 1 { lit } else { l.raised }), egui::StrokeKind::Inside);
            }
            if self.picked.as_deref() == Some(MEMORY) {
                painter.rect_stroke(memory_at.expand(4.0), look::radius(6.0 * scale), halo, egui::StrokeKind::Outside);
            }
        }
        // The light strips, under the case: they sit outside it.
        let strips_at = block(120.0, 486.0, 400.0, 8.0);
        if self.strips_here(lights) {
            let lit = if lights.strips { shown(lights.each.get(STRIPS), STRIPS) } else { l.raised };
            if lights.strips {
                painter.add(look::soft_light(strips_at.center(), Vec2::new(strips_at.width() * 0.62, 26.0 * scale), lit.gamma_multiply(0.35)));
            }
            painter.rect_filled(strips_at, look::radius(4.0 * scale), lit);
            if self.picked.as_deref() == Some(STRIPS) {
                painter.rect_stroke(strips_at.expand(4.0), look::radius(7.0 * scale), halo, egui::StrokeKind::Outside);
            }
        }
        if self.case_speeds {
            painter.text(area.left_top() + Vec2::new(38.0, 24.0), egui::Align2::LEFT_TOP, "RPM", small.clone(), l.dim);
        }
        for fan in fans.iter().filter(|fan| !fan.pump) {
            let Some(place) = self.layout.places.get(&fan.serial) else { continue };
            let (at, r) = (on_screen(place.x, place.y), place.radius() * scale);
            // Its light falls on the case around it.
            let falls = shown_at(lights.each.get(&fan.serial), &fan.serial, Some(0.25));
            painter.add(look::halo(at, r * 1.75, falls.gamma_multiply(0.30)));
            painter.circle_filled(at, r, l.background);
            painter.circle_stroke(at, r, edge);
            for blade in 0..7 {
                let turn = blade as f32 * std::f32::consts::TAU / 7.0;
                painter.line_segment([at, at + Vec2::new(turn.cos(), turn.sin()) * (r * 0.62)], egui::Stroke::new(5.0 * scale, l.raised));
            }
            if made {
                const PIECES: usize = 34;
                let on_ring = |piece: usize| {
                    let (sine, cosine) = (piece as f32 / PIECES as f32 * std::f32::consts::TAU).sin_cos();
                    at + Vec2::new(sine, -cosine) * (r - 5.0 * scale)
                };
                for piece in 0..PIECES {
                    let color = shown_at(lights.each.get(&fan.serial), &fan.serial, Some((piece as f32 + 0.5) / PIECES as f32));
                    painter.line_segment([on_ring(piece), on_ring(piece + 1)], egui::Stroke::new(5.0 * scale, color));
                }
            } else {
                painter.circle_stroke(at, r - 5.0 * scale, egui::Stroke::new(5.0 * scale, shown(lights.each.get(&fan.serial), &fan.serial)));
            }
            painter.circle_filled(at, 9.0 * scale, l.raised);
            if self.picked.as_deref() == Some(fan.serial.as_str()) {
                painter.circle_stroke(at, r + 6.0, halo);
            }
            // Its name under it; or, on the Cooling page, how fast it is
            // turning, on its own hub where nothing else can be in the way.
            match fan.rpm.filter(|_| self.case_speeds) {
                Some(rpm) => {
                    painter.circle_filled(at, (r * 0.62).max(15.0), l.background);
                    painter.text(at, egui::Align2::CENTER_CENTER, rpm.to_string(), small.clone(), l.second);
                    // A dot going round its ring, faster the faster the fan turns
                    // (far slower than the fan itself, so the eye can follow it).
                    if rpm > 0 {
                        // How far round it is, carried on from where it was: worked
                        // out from the clock alone it would leap whenever the speed changed.
                        let turning = ui.id().with(("fan turning", &fan.serial));
                        let time = ui.input(|input| input.time);
                        let (was, at_time): (f64, f64) = ui.data(|data| data.get_temp(turning)).unwrap_or((0.0, time));
                        // A long gap (the page was away) isn't caught up on.
                        let along = (was + (time - at_time).clamp(0.0, 0.1) * f64::from(rpm) / 1200.0).fract();
                        ui.data_mut(|data| data.insert_temp(turning, (along, time)));
                        let turned = along as f32 * std::f32::consts::TAU;
                        painter.circle_filled(at + Vec2::new(turned.cos(), turned.sin()) * (r - 5.0 * scale), (3.0 * scale).max(2.0), l.text);
                        lively(ui.ctx(), Duration::from_millis(33));
                    }
                }
                None => {
                    painter.text(at + Vec2::new(0.0, r + 4.0), egui::Align2::CENTER_TOP, fan_title(fan), small.clone(), l.dim);
                }
            }
        }
        // Fans added by hand: drawn, but not Breakerbox's to light.
        for (serial, place) in self.layout.own() {
            let (at, r) = (on_screen(place.x, place.y), place.radius() * scale);
            painter.circle_filled(at, r, l.background);
            painter.circle_stroke(at, r, edge);
            for blade in 0..7 {
                let turn = blade as f32 * std::f32::consts::TAU / 7.0;
                painter.line_segment([at, at + Vec2::new(turn.cos(), turn.sin()) * (r * 0.62)], egui::Stroke::new(5.0 * scale, l.raised));
            }
            painter.circle_filled(at, 9.0 * scale, l.raised);
            if self.picked.as_deref() == Some(serial.as_str()) {
                painter.circle_stroke(at, r + 6.0, halo);
            }
            painter.text(at + Vec2::new(0.0, r + 4.0), egui::Align2::CENTER_TOP, OWN_FAN, small.clone(), l.dim);
        }
        // What the pointer is over: a fan first, then the pump, then the
        // card.
        let under = |at: egui::Pos2, layout: &case::Layout| -> Option<String> {
            let (x, y) = in_case(at);
            layout
                .at(x, y)
                .map(str::to_string)
                .or_else(|| fans.iter().find(|fan| fan.pump && pump_at.contains(at)).map(|fan| fan.serial.clone()))
                .or_else(|| (self.cooling.card.is_some() && card_at.contains(at)).then(|| CARD.to_string()))
                .or_else(|| (self.cooling.memory.is_some() && memory_at.contains(at)).then(|| MEMORY.to_string()))
                .or_else(|| (self.strips_here(lights) && strips_at.expand(6.0).contains(at)).then(|| STRIPS.to_string()))
                // Last: whatever sits on the board is picked before the board itself.
                .or_else(|| (board.is_some() && board_at.contains(at)).then(|| BOARD.to_string()))
        };
        if let Some(at) = response.interact_pointer_pos() {
            if response.drag_started() || response.clicked() {
                let hit = under(at, &self.layout);
                if self.arranging && response.drag_started() {
                    self.dragging = hit.as_ref().and_then(|serial| self.layout.places.get(serial).map(|place| (serial.clone(), (place.x, place.y))));
                }
                self.picked = hit;
            }
            if let Some((serial, _)) = &self.dragging {
                let (x, y) = in_case(at);
                self.layout.move_to(serial, x, y);
            }
        }
        if response.drag_stopped()
            && let Some((serial, from)) = self.dragging.take()
        {
            self.layout.drop_from(&serial, from);
            self.layout.save(&self.dir);
        }
    }

    /// Beside the case: the colour and brightness of everything, or what
    /// can be set for the one thing picked.
    /// Lighting in layers: the stack, the top one first, and the chosen
    /// layer's own effect, colors, pace and what it covers.
    fn layers_part(&mut self, ui: &mut egui::Ui, l: &Look, fans: &[FanInfo], lights: &mut Lighting) {
        use breakerbox_core::{LayerMotion, LightLayer};
        const MOTIONS: [(LayerMotion, &str); 9] = [(LayerMotion::Steady, "Steady"), (LayerMotion::Gradient, "Gradient"), (LayerMotion::Wave, "Wave"), (LayerMotion::Shift, "Color shift"), (LayerMotion::Rainbow, "Rainbow"), (LayerMotion::Breathing, "Breathing"), (LayerMotion::Rain, "Rain"), (LayerMotion::Screen, "Screen colors"), (LayerMotion::Keys, "Key presses")];
        const MOST: usize = 24;
        caption(ui, l, "LAYERS");
        let mut act: Option<(usize, i8)> = None;
        for (place, layer) in lights.layers.iter_mut().enumerate() {
            ui.push_id(("layer", place), |ui| {
                ui.horizontal(|ui| {
                    tick_box(ui, &mut layer.on, "");
                    let row = ui.add(egui::Button::selectable(self.layer_picked == Some(place), layer.name.as_str())).on_hover_text("Click to edit this layer. Right-click to move or remove it.");
                    if row.clicked() {
                        self.layer_picked = (self.layer_picked != Some(place)).then_some(place);
                    }
                    // A right-click: its name, its place in the stack, and taking it out.
                    staying_context(&row, |ui| {
                        type_box(ui, egui::TextEdit::singleline(&mut layer.name).desired_width(180.0).char_limit(32));
                        for (says, way) in [("Move up", -1), ("Move down", 1), ("Remove", 0)] {
                            if ui.button(says).clicked() {
                                act = Some((place, way));
                                ui.close();
                            }
                        }
                    });
                });
            });
        }
        match act {
            Some((place, 0)) => {
                lights.layers.remove(place);
                self.layer_picked = None;
            }
            Some((place, way)) => {
                let to = place as i64 + i64::from(way);
                if (0..lights.layers.len() as i64).contains(&to) {
                    lights.layers.swap(place, to as usize);
                    self.layer_picked = Some(to as usize);
                }
            }
            None => {}
        }
        let mut from_file = false;
        // Wrapped: the three don't fit side by side in the panel.
        ui.horizontal_wrapped(|ui| {
            if lights.layers.len() >= MOST {
                ui.disable();
            }
            {
                ui.menu_button("Add layer", |ui| {
                    ui.label(RichText::new("Adds an effect for all your lights, or just some. The top layer covers the ones below.").color(l.dim));
                    for (motion, name) in MOTIONS {
                        if ui.button(name).clicked() {
                            let colors = match motion {
                                LayerMotion::Steady | LayerMotion::Breathing | LayerMotion::Rain | LayerMotion::Screen => vec![(0, [lights.all[0], lights.all[1], lights.all[2], 255])],
                                LayerMotion::Keys => vec![(0, [255, 255, 255, 255])],
                                _ => vec![(0, [0, 120, 255, 255]), (500, [255, 0, 200, 255]), (1000, [0, 120, 255, 255])],
                            };
                            lights.layers.insert(0, LightLayer { name: name.to_string(), on: true, covers: Vec::new(), motion, colors, millis: if motion == LayerMotion::Keys { 700 } else { 4000 }, brightness: 100, reverse: false, width: 100, down: false, own: None });
                            self.layer_picked = Some(0);
                            ui.close();
                        }
                    }
                    // The user's own, copied into the layer.
                    for made in &self.made.all {
                        if ui.button(&made.name).clicked() {
                            lights.layers.insert(0, made.clone());
                            self.layer_picked = Some(0);
                            ui.close();
                        }
                    }
                });
                if ui.button("Import iCUE profile…").on_hover_text("Imports the lighting from a profile you saved in iCUE (.cueprofile).").clicked() {
                    from_file = true;
                }
                // Ready-made lighting to bring in: Corsair's own free profiles, opened in the browser.
                if ui.button("Find free profiles").on_hover_text("Opens Corsair's page of free iCUE profiles in your browser. Download one, then use Import iCUE profile.").clicked() {
                    crate::platform::open_link(FREE_PROFILES);
                }
            }
        });
        if from_file && let Some(file) = crate::platform::pick_file("iCUE profiles", "cueprofile") {
            let brought = std::fs::read_to_string(&file).map(|text| crate::icue::read_layers(&text, MOST.saturating_sub(lights.layers.len()))).unwrap_or_default();
            self.layers_note = Some(if brought.is_empty() { "That file has no lighting Breakerbox can use.".to_string() } else { format!("Imported {} layers.", brought.len()) });
            lights.layers.splice(0..0, brought);
            self.layer_picked = None;
        }
        if let Some(note) = &self.layers_note {
            ui.label(RichText::new(note).color(l.dim));
        }
        // The chosen layer's own settings.
        let lights_first_ring = if lights.second.is_some() { lights.first_ring } else { 0 };
        let Some(layer) = self.layer_picked.and_then(|place| lights.layers.get_mut(place)) else { return };
        ui.add_space(4.0);
        type_box(ui, egui::TextEdit::singleline(&mut layer.name).desired_width(f32::INFINITY).hint_text(RichText::new("Name").weak()).char_limit(32));
        let made = layer.own.is_some();
        if made {
            maker::own_parts(ui, l, layer, true);
        } else {
            ui.horizontal_wrapped(|ui| {
                for (motion, name) in MOTIONS {
                    ui.selectable_value(&mut layer.motion, motion, name);
                }
            });
            match layer.motion {
                LayerMotion::Screen => {
                    ui.label(RichText::new("Each light takes the color of the part of your main screen it sits in front of.").color(l.dim));
                }
                LayerMotion::Keys => {
                    ui.label(RichText::new("Lights up where you press a key, and fades. Lights that aren't on a keyboard flash with every key press. Breakerbox only learns where a key sits, never which key was pressed.").color(l.dim));
                }
                _ => {}
            }
            if layer.motion == LayerMotion::Keys {
                // One color: what a pressed key lights up in.
                if let Some((_, color)) = layer.colors.first_mut() {
                    ui.color_edit_button_srgba_unmultiplied(color);
                }
                layer.colors.truncate(1);
            } else if !matches!(layer.motion, LayerMotion::Rainbow | LayerMotion::Screen) {
                // Its colors, in order; each can be made see-through.
                let mut gone = None;
                let count = layer.colors.len();
                ui.horizontal_wrapped(|ui| {
                    for (place, (_, color)) in layer.colors.iter_mut().enumerate() {
                        ui.push_id(("layer color", place), |ui| {
                            ui.color_edit_button_srgba_unmultiplied(color);
                            if count > 1 && ui.small_button("×").on_hover_text("Remove this color.").clicked() {
                                gone = Some(place);
                            }
                        });
                    }
                    if count < 6 && ui.button("Add color").clicked() {
                        let last = layer.colors.last().map_or([255, 255, 255, 255], |(_, color)| *color);
                        layer.colors.push((1000, last));
                    }
                });
                let changed = gone.is_some() || layer.colors.len() != count;
                if let Some(place) = gone {
                    layer.colors.remove(place);
                }
                // Spread evenly along the layer whenever one is added or taken out.
                if changed {
                    let most = layer.colors.len().saturating_sub(1).max(1) as u32;
                    for (place, (at, _)) in layer.colors.iter_mut().enumerate() {
                        *at = (place as u32 * 1000 / most) as u16;
                    }
                }
        }
        if layer.motion == LayerMotion::Keys {
            let mut seconds = (layer.millis as f32 / 1000.0).clamp(0.2, 3.0);
            if ui.add(egui::Slider::new(&mut seconds, 0.2..=3.0).fixed_decimals(1).suffix(" s").text("fade")).changed() {
                layer.millis = (seconds * 1000.0).round() as u32;
            }
        } else if !matches!(layer.motion, LayerMotion::Steady | LayerMotion::Screen) {
            let mut seconds = layer.millis as f32 / 1000.0;
            if ui.add(egui::Slider::new(&mut seconds, 0.5..=30.0).logarithmic(true).fixed_decimals(1).suffix(" s").text("a turn")).changed() {
                layer.millis = (seconds * 1000.0).round() as u32;
            }
        }
        ui.add(egui::Slider::new(&mut layer.brightness, 0..=100).suffix(" %").text("bright"));
        if matches!(layer.motion, LayerMotion::Wave | LayerMotion::Rainbow) {
            tick_box(ui, &mut layer.reverse, "Reverse");
            tick_box(ui, &mut layer.down, "Up and down").on_hover_text("Moves from top to bottom instead of side to side.");
        }
        if layer.motion == LayerMotion::Wave {
            ui.add(egui::Slider::new(&mut layer.width, 5..=100).suffix(" %").text("wave length")).on_hover_text("How wide the band of color is. Below 100 %, the layers underneath show in the gaps.");
        }
        }
        // What it covers: everything, or the things ticked.
        let mut all = layer.covers.is_empty();
        let mut things: Vec<(String, String)> = Vec::new();
        if !fans.is_empty() {
            things.push((breakerbox_core::LIGHT_HUB.to_string(), "Everything on the hub".to_string()));
        }
        // One ring of every fan, where the rings are told apart (a second color is on).
        if lights_first_ring > 0 {
            things.extend([(breakerbox_core::LIGHT_RING_FIRST, "Fans' first ring"), (breakerbox_core::LIGHT_RING_OTHER, "Fans' other ring")].map(|(key, name)| (key.to_string(), name.to_string())));
        }
        things.extend(fans.iter().map(|fan| (fan.serial.clone(), fan_title(fan))));
        // What this PC has; and what isn't there now but is covered already, so it can still be unticked.
        let rest = [
            (breakerbox_core::LIGHT_BOARD, "Motherboard", crate::boardlights::here()),
            (breakerbox_core::LIGHT_CARD, "Graphics card", self.cooling.card.is_some()),
            (breakerbox_core::LIGHT_MEMORY, "Memory", self.cooling.memory.is_some()),
            (breakerbox_core::LIGHT_STRIPS, "Light strips", self.cooling.strips.is_some()),
            (breakerbox_core::LIGHT_KEYBOARD, "Keyboard", self.cooling.keyboard.is_some()),
            (breakerbox_core::LIGHT_MAT, "Mouse mat", self.cooling.mat.is_some()),
        ];
        things.extend(rest.into_iter().filter(|(key, _, here)| *here || layer.covers.iter().any(|has| has == key)).map(|(key, name, _)| (key.to_string(), name.to_string())));
        things.extend(crate::desk::look().into_iter().map(|one| (one.key, one.name)));
        if tick_box(ui, &mut all, "Covers everything").changed() {
            layer.covers = if all { Vec::new() } else { things.iter().map(|(key, _)| key.clone()).collect() };
        }
        if !all {
            ui.horizontal_wrapped(|ui| {
                for (key, name) in &things {
                    let mut covered = layer.covers.contains(key);
                    if tick_box(ui, &mut covered, name.as_str()).changed() {
                        if covered {
                            layer.covers.push(key.clone());
                        } else {
                            layer.covers.retain(|has| has != key);
                        }
                    }
                }
            });
            // Single keys, where the whole keyboard isn't covered: those picked on the Keyboard page.
            if !layer.covers.iter().any(|has| has == breakerbox_core::LIGHT_KEYBOARD) {
                let keys = layer.covers.iter().filter(|has| has.starts_with("key:")).count();
                let picked = &self.keys_picked;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(keys_say(keys)).color(l.dim));
                    if ui.add_enabled(!picked.is_empty(), egui::Button::new(format!("Use the {} picked on the Keyboard page", picked.len()))).on_disabled_hover_text("Pick keys on the Keyboard page first.").clicked() {
                        layer.covers.retain(|has| !has.starts_with("key:"));
                        layer.covers.extend(picked.iter().map(|light| crate::engine::key_light(*light)));
                    }
                    if keys > 0 && ui.button("Clear keys").clicked() {
                        layer.covers.retain(|has| !has.starts_with("key:"));
                    }
                });
            }
        }
        ui.add_space(6.0);
    }

    /// Beside the case or the devices: the lighting's settings, and under them the lights on the home network.
    fn lighting_side(&mut self, ui: &mut egui::Ui, l: &Look, fans: &[FanInfo], lights: &mut Lighting, width: f32) {
        self.lighting_settings(ui, l, fans, lights, width);
        if self.making.is_none() {
            self.network_tile(ui, l, width);
        }
    }

    fn lighting_settings(&mut self, ui: &mut egui::Ui, l: &Look, fans: &[FanInfo], lights: &mut Lighting, width: f32) {
        let in_case = self.lit_in_case(fans.len(), lights);
        let device = self.picked.as_deref().and_then(|picked| self.device_name(picked, lights));
        let picked = self.picked.clone();
        let fan = picked.as_ref().and_then(|picked| fans.iter().find(|fan| &fan.serial == picked)).cloned();
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(width - 38.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                let own = picked.as_deref().filter(|picked| case::is_own(picked)).map(str::to_string);
                let name = match (&fan, picked.as_deref()) {
                    _ if device.is_some() => device.clone().unwrap_or_default(),
                    (Some(fan), _) => fan_title(fan),
                    (None, Some(CARD)) => "Graphics card".to_string(),
                    (None, Some(MEMORY)) => "Memory".to_string(),
                    (None, Some(STRIPS)) => "Light strips".to_string(),
                    (None, Some(BOARD)) => "Motherboard".to_string(),
                    _ if own.is_some() => OWN_FAN.to_string(),
                    _ if self.making.is_some() && !self.arranging => "Make an effect".to_string(),
                    _ => "Everything".to_string(),
                };
                let no_pump = !fans.iter().any(|fan| fan.pump);
                let sizes = |panel: &mut Self, ui: &mut egui::Ui, serial: &str| {
                    caption(ui, l, "SIZE");
                    ui.horizontal(|ui| {
                        for size in [120u16, 140] {
                            let on = panel.layout.places.get(serial).is_some_and(|place| place.size == size);
                            let text = RichText::new(format!("{size} mm")).color(if on { l.on_accent } else { l.text });
                            if ui.add(egui::Button::new(text).fill(if on { l.accent } else { l.raised })).clicked()
                                && let Some(place) = panel.layout.places.get_mut(serial)
                            {
                                place.size = size;
                                panel.layout.save(&panel.dir);
                            }
                        }
                    });
                };
                ui.label(RichText::new(name).font(look::heading(l.text_size * 1.25)));
                match (&fan, picked.as_deref()) {
                    (_, Some(key)) if device.is_some() => {
                        self.device_part(ui, l, lights, key, "Control with Breakerbox");
                        ui.label(RichText::new("Click the device again to go back to everything.").color(l.dim));
                    }
                    (Some(fan), _) if self.arranging && !fan.pump => {
                        sizes(self, ui, &fan.serial);
                        caption(ui, l, "IDENTIFY");
                        let in_charge = self.cooling.state == CoolingState::InCharge;
                        ui.horizontal(|ui| {
                            let lit = self.cooling.showing.as_deref() == Some(fan.serial.as_str());
                            let by_light = ui.add_enabled(in_charge, egui::Button::new(if lit { "Stop" } else { "Flash lights" }));
                            if by_light.on_hover_text("Lights only this fan, so you can see where the fan is.").clicked() {
                                self.ask_cooling(Request::CoolingShow { serial: (!lit).then(|| fan.serial.clone()) });
                            }
                            let spun = self.cooling.spinning.as_deref() == Some(fan.serial.as_str());
                            let by_speed = ui.add_enabled(in_charge, egui::Button::new(if spun { "Stop" } else { "Spin up" }));
                            if by_speed.on_hover_text("Runs this fan at full speed and slows the others, so you can hear where the fan is. Stops after 45 seconds.").clicked() {
                                self.ask_cooling(Request::CoolingSpin { serial: (!spun).then(|| fan.serial.clone()) });
                            }
                        });
                        ui.label(RichText::new("Drag a fan to where it sits. Drop a fan on another to swap the two.").color(l.dim));
                    }
                    _ if own.is_some() => {
                        let serial = own.clone().unwrap_or_default();
                        if self.arranging {
                            sizes(self, ui, &serial);
                            if ui.button("Remove").clicked() {
                                self.layout.remove_own(&serial);
                                self.layout.save(&self.dir);
                                self.picked = None;
                            }
                        } else {
                            ui.label(RichText::new("Not controlled by Breakerbox yet.").color(l.dim));
                        }
                    }
                    (Some(fan), _) => {
                        let mut own = lights.each.contains_key(&fan.serial);
                        if tick_box(ui, &mut own, "Custom color").changed() {
                            if own {
                                lights.each.insert(fan.serial.clone(), lights.all);
                            } else {
                                lights.each.remove(&fan.serial);
                            }
                        }
                        if let Some(colour) = lights.each.get_mut(&fan.serial) {
                            swatches(ui, l, colour);
                        }
                    }
                    (None, Some(CARD)) => {
                        tick_box(ui, &mut lights.card, "Control with Breakerbox");
                        if lights.card {
                            custom_color(ui, l, lights, CARD);
                        }
                        if let Some(card) = &self.cooling.card {
                            let trouble = matches!(card.state, CardState::NotFound | CardState::Problem(_));
                            ui.label(RichText::new(card_says(card, lights.card)).color(if trouble { l.second } else { l.dim }));
                        }
                    }
                    (None, Some(MEMORY)) => {
                        tick_box(ui, &mut lights.memory, "Control with Breakerbox");
                        if lights.memory {
                            custom_color(ui, l, lights, MEMORY);
                        }
                        if let Some(memory) = &self.cooling.memory {
                            let trouble = matches!(memory.state, MemoryState::NotFound | MemoryState::Problem(_));
                            ui.label(RichText::new(memory_says(memory, lights.memory)).color(if trouble { l.second } else { l.dim }));
                        }
                    }
                    (None, Some(BOARD)) => {
                        if let Some(board) = crate::boardlights::look() {
                            custom_color(ui, l, lights, BOARD);
                            if let Some(says) = crate::boardlights::says(&board) {
                                ui.label(RichText::new(says).color(l.second));
                            }
                        }
                    }
                    (None, Some(STRIPS)) => {
                        tick_box(ui, &mut lights.strips, "Control with Breakerbox");
                        if lights.strips {
                            custom_color(ui, l, lights, STRIPS);
                        }
                        if let Some(strips) = &self.cooling.strips {
                            let trouble = matches!(strips.state, MemoryState::NotFound | MemoryState::Problem(_));
                            ui.label(RichText::new(strips_say(strips, lights.strips)).color(if trouble { l.second } else { l.dim }));
                        }
                    }
                    _ if self.making.is_some() && !self.arranging => self.maker(ui, l, lights),
                    _ => {
                        caption(ui, l, if lights.layers.is_empty() { "EFFECT" } else { "UNDER THE LAYERS" });
                        self.effect_choice(ui, l, lights);
                        match lights.effect {
                            LightEffect::Screen if lights.own.is_none() => {
                                ui.label(RichText::new("Each light takes the color of the part of your main screen it sits in front of.").color(l.dim));
                            }
                            LightEffect::Keys if lights.own.is_none() => {
                                ui.label(RichText::new("Lights up where you press a key, and fades. Lights that aren't on a keyboard flash with every key press. Breakerbox only learns where a key sits, never which key was pressed.").color(l.dim));
                            }
                            _ => {}
                        }
                        if !matches!(lights.effect, LightEffect::Steady | LightEffect::Screen) {
                            if lights.speed == 0 {
                                lights.speed = 3;
                            }
                            ui.add(egui::Slider::new(&mut lights.speed, 1..=5).text("Speed"));
                        }
                        // A made effect has its own colors.
                        let plain = lights.own.is_none();
                        if plain {
                            caption(ui, l, "COLOR");
                            swatches(ui, l, &mut lights.all);
                        }
                        // A color of its own for the fans' other ring.
                        let mut two = lights.second.is_some();
                        if plain && (two || !fans.is_empty()) && tick_box(ui, &mut two, "Second color on the fans' other ring").changed() {
                            lights.second = two.then_some([0, 120, 255]);
                            if lights.first_ring == 0 {
                                lights.first_ring = 17;
                            }
                        }
                        if let Some(second) = lights.second.as_mut().filter(|_| plain) {
                            ui.push_id("second ring", |ui| swatches(ui, l, second));
                            ui.add(egui::Slider::new(&mut lights.first_ring, 1..=33).text("lights in the first ring"));
                            ui.label(RichText::new("Slide until each color sits on its own ring.").color(l.dim));
                        }
                        caption(ui, l, "BRIGHTNESS");
                        ui.horizontal(|ui| {
                            // Everything dark at once, with all that is set here kept for when it comes back on.
                            let mut lit = !lights.off;
                            voice::switch(ui, l, &mut lit).on_hover_text("Turns all lights on or off. Your colors and effects are kept.");
                            lights.off = !lit;
                            ui.spacing_mut().slider_width = (ui.available_width() - 80.0).clamp(80.0, 360.0);
                            ui.add_enabled(!lights.off, egui::Slider::new(&mut lights.brightness, 0..=100).suffix(" %"));
                        });
                        if self.cooling.brightest < 100 {
                            ui.label(RichText::new(format!("Fans are limited to {}%. The hub can't power this many LEDs at full brightness.", self.cooling.brightest)).color(l.dim));
                        }
                        caption(ui, l, "SCENES");
                        let mut gone = None;
                        // No row, and no gap, while there are none.
                        if !self.scenes.all.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for scene in &self.scenes.all {
                                    let on = crate::scenes::is_on(&scene.lighting, lights);
                                    let text = RichText::new(&scene.name).color(if on { l.on_accent } else { l.text });
                                    let button = ui.add(egui::Button::new(text).fill(if on { l.accent } else { l.raised }));
                                    if button.clicked() {
                                        *lights = crate::scenes::applied(&scene.lighting, lights);
                                    }
                                    button.context_menu(|ui| {
                                        if ui.button("Delete scene").clicked() {
                                            gone = Some(scene.name.clone());
                                            ui.close();
                                        }
                                    });
                                }
                            });
                        }
                        if let Some(name) = gone {
                            self.scenes.remove(&name);
                            self.scenes.save(&self.dir);
                        }
                        ui.horizontal(|ui| {
                            type_box(ui, egui::TextEdit::singleline(&mut self.scene_name).hint_text(RichText::new("Name").weak()).desired_width(120.0));
                            let full = self.scenes.all.len() >= crate::scenes::MOST;
                            if ui.add_enabled(!self.scene_name.trim().is_empty() && !full, egui::Button::new("Save scene")).clicked() && self.scenes.keep(&self.scene_name, lights) {
                                self.scenes.save(&self.dir);
                                self.scene_name.clear();
                            }
                        });
                        if !self.scenes.all.is_empty() {
                            ui.label(RichText::new("Right-click a scene to delete it.").color(l.dim));
                        }
                        // (With no case to show, the devices are the picture.)
                        if in_case {
                            self.device_list(ui, l, lights);
                        }
                        self.other_software(ui, l);
                        if self.arranging {
                            caption(ui, l, "ADD A FAN");
                            ui.horizontal(|ui| {
                                for size in [120u16, 140] {
                                    if ui.button(format!("{size} mm")).clicked() {
                                        self.picked = Some(self.layout.add_own(size, no_pump));
                                        self.layout.save(&self.dir);
                                    }
                                }
                            });
                        }
                        ui.label(RichText::new(if self.arranging { "Click a fan to move, resize, or identify it." } else if !in_case { "Click a device to give that device its own color." } else { "Click any part to give it a color or effect of its own." }).color(l.dim));
                        if !self.arranging {
                            self.layers_part(ui, l, fans, lights);
                        }
                    }
                }
            });
        });
    }

    /// Other makers' services that can hold this PC's lights and devices,
    /// each with its Stop or Start; a pill once every one is stopped.
    fn other_software(&mut self, ui: &mut egui::Ui, l: &Look) {
        let mut others_asked: Option<(bool, Vec<String>)> = None;
        let mut keep_asked = None;
        // Other makers' lighting services, where this PC
        // has any.
        if !self.others.is_empty() {
            self.other_lights_heard();
            let busy = self.others_job.is_some();
            // With every one stopped and nothing to say, a pill; opened again with a click.
            let settled = !busy && self.others_note.is_empty() && !self.others.iter().any(|other| other.running);
            let id = ui.id().with("other lighting software");
            let how = ui.ctx().animate_bool_with_time(id, !settled || self.others_open, 0.22);
            if how <= 0.0 {
                ui.add_space(8.0);
                let pill = egui::Button::new(RichText::new("Other lighting software  ·  Stopped").color(l.text)).fill(l.surface).stroke(egui::Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(99.0)).min_size(PILL);
                if ui.add(pill).on_hover_text("Lighting services from other brands are stopped. Click to see them.").clicked() {
                    self.others_open = true;
                }
            } else {
                let wide = ui.available_width().floor();
                let full: f32 = ui.ctx().data(|data| data.get_temp(id)).unwrap_or(260.0);
                let eased = how * how * (3.0 - 2.0 * how);
                let (area, _) = ui.allocate_exact_size(Vec2::new(wide, (PILL.y + (full - PILL.y) * eased).round()), egui::Sense::hover());
                let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min)));
                if how < 1.0 {
                    inside.set_clip_rect(area.intersect(ui.clip_rect()));
                }
                let mut minimize = false;
                let drawn = inside.scope(|ui| {
                    caption(ui, l, "OTHER LIGHTING SOFTWARE");
                    for other in &self.others {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(&other.title);
                                ui.label(RichText::new(format!("{} · {}", other.maker, match (other.maker, other.running) {
                                    ("Windows", true) => "On",
                                    ("Windows", false) => "Off",
                                    (_, true) => "Running",
                                    (_, false) => "Stopped",
                                })).color(l.dim));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.add_enabled(!busy, egui::Button::new(match (other.maker, other.running) {
                                    ("Windows", true) => "Turn off",
                                    ("Windows", false) => "Turn on",
                                    (_, true) => "Stop",
                                    (_, false) => "Start",
                                })).clicked() {
                                    others_asked = Some((other.running, vec![other.name.clone()]));
                                }
                            });
                        });
                    }
                    let mut keep = self.others_kept.keep_stopped;
                    if tick_box(ui, &mut keep, if self.others.iter().any(|other| other.maker == "Windows") { "Keep these stopped" } else { "Keep these services stopped" }).changed() {
                        keep_asked = Some(keep);
                    }
                    let note = if busy {
                        "Working…"
                    } else if self.others.iter().any(|other| other.running) {
                        // (Razer's and Logitech's also run their apps' key bindings and macros: said before one is stopped.)
                        if self.others.iter().any(|other| other.running && matches!(other.maker, "Razer" | "Logitech")) { "These can change your lights while they run. Stopping one also stops the key bindings and macros set up in its maker's app." } else { "These can change your lights while they run." }
                    } else if keep {
                        "Stops them every time Breakerbox starts."
                    } else {
                        "Their own apps can't change lights while these are stopped."
                    };
                    ui.label(RichText::new(note).color(l.dim));
                    if !self.others_note.is_empty() {
                        ui.label(RichText::new(&self.others_note).color(l.second));
                    }
                    if settled && ui.button("Minimize").clicked() {
                        minimize = true;
                    }
                });
                if minimize {
                    self.others_open = false;
                }
                let tall = drawn.response.rect.height().ceil();
                if tall != full {
                    ui.ctx().data_mut(|data| data.insert_temp(id, tall));
                    ui.ctx().request_repaint();
                }
            }
        }
        if let Some((stop, names)) = others_asked {
            self.others_kept.note(stop, &names);
            if self.shots.is_some() {
                for other in self.others.iter_mut().filter(|other| names.contains(&other.name)) {
                    other.running = !stop;
                }
            } else {
                self.others_kept.save(&self.dir);
                self.other_lights(stop, names);
            }
        }
        if let Some(keep) = keep_asked {
            self.others_kept.keep_stopped = keep;
            // Ones found stopped already count as stopped here.
            let stopped: Vec<String> = self.others.iter().filter(|other| !other.running).map(|other| other.name.clone()).collect();
            if keep {
                self.others_kept.note(true, &stopped);
            }
            if self.shots.is_none() {
                self.others_kept.save(&self.dir);
            }
        }
    }

    /// Who runs the fans, and the switch. Once Breakerbox is running
    /// them and there is nothing to say, the card shrinks to a pill,
    /// and opens again when clicked.
    fn cooling_switch(&mut self, ui: &mut egui::Ui, l: &Look) {
        let by_service = self.cooling.state == CoolingState::HeldBy(breakerbox_devices::ICUE_SERVICE.to_string());
        let wanted = self.cooling.state != CoolingState::Off;
        let settled = self.cooling.state == CoolingState::InCharge && self.service_note.is_empty() && self.service_job.is_none();
        // (Not the place's own id: it moves between two rows.)
        let id = egui::Id::new("fan control card");
        let how = ui.ctx().animate_bool_with_time(id, !settled || self.cooling_card_open, 0.22);
        if how <= 0.0 {
            if status_pill_as(ui, l, Some(true), "Fan control  ·  On", PILL, 99.0).on_hover_text("Breakerbox is controlling your fans and pump. Click to change.").clicked() {
                self.cooling_card_open = true;
            }
            return;
        }
        // Growing or shrinking between the pill and the whole card (its
        // size as it was last drawn), gently at both ends.
        let wide = ui.available_width().round();
        let full: Vec2 = ui.ctx().data(|data| data.get_temp(id)).unwrap_or(Vec2::new(wide, 120.0));
        let eased = how * how * (3.0 - 2.0 * how);
        let size = Vec2::new((PILL.x + (wide - PILL.x) * eased).round(), (PILL.y + (full.y - PILL.y) * eased).round());
        let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min)));
        if how < 1.0 {
            inside.set_clip_rect(area.intersect(ui.clip_rect()));
        }
        let drawn = tile(l).show(&mut inside, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("Control fans and pump");
                ui.add_space(8.0);
                let mut on = wanted;
                voice::switch(ui, l, &mut on);
                if on != wanted {
                    self.ask_cooling(Request::CoolingOn { on });
                }
                if settled {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Minimize").clicked() {
                            self.cooling_card_open = false;
                        }
                    });
                }
            });
            let says = match &self.cooling.state {
                CoolingState::Off => "Your fans are running on the hub's own settings.".to_string(),
                CoolingState::InCharge => "Breakerbox is controlling your fans and pump.".to_string(),
                CoolingState::HeldBy(holder) if holder == breakerbox_devices::ICUE_SERVICE => {
                    "iCUE's background service is controlling your fans. Stop the service to let Breakerbox take over.".to_string()
                }
                CoolingState::HeldBy(holder) => format!("{holder} is controlling your fans. Close {holder} to let Breakerbox take over."),
                CoolingState::NoHub => "No supported fan hub was found.".to_string(),
                CoolingState::NotAnswering => "The hub isn't responding. Retrying.".to_string(),
            };
            ui.label(RichText::new(says).color(l.dim));
            if let CoolingState::HeldBy(holder) = &self.cooling.state
                && !by_service
            {
                close_offer(ui, l, holder, &self.closing);
            }
            let busy = self.service_job.is_some();
            if by_service {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Stop iCUE's service")).clicked() {
                        self.icue_service(true);
                    }
                });
            } else if self.icue_service_stopped && !matches!(self.cooling.state, CoolingState::HeldBy(_)) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy, egui::Button::new("Start iCUE's service again")).clicked() {
                        if wanted {
                            self.ask_cooling(Request::CoolingOn { on: false });
                        }
                        self.icue_service(false);
                    }
                    ui.label(RichText::new("iCUE can't see your devices while its service is stopped.").color(l.dim));
                });
            }
            // The same standing choice as on Lighting, where iCUE's
            // services are listed with the other makers'.
            if by_service || self.icue_service_stopped {
                let mut keep = self.others_kept.keep_stopped;
                if tick_box(ui, &mut keep, "Keep this service stopped").changed() {
                    self.others_kept.keep_stopped = keep;
                    if keep && self.icue_service_stopped {
                        let names = icue_service_names();
                        self.others_kept.note(true, &names);
                    }
                    if self.shots.is_none() {
                        self.others_kept.save(&self.dir);
                    }
                }
            }
            if !self.service_note.is_empty() {
                ui.label(&self.service_note);
            }
        });
        let now = drawn.response.rect.size();
        if (now.y - full.y).abs() > 0.5 {
            ui.ctx().data_mut(|data| data.insert_temp(id, now));
            ui.ctx().request_repaint();
        }
    }

    fn cooling_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        if let Some(done) = self.service_job.as_ref().and_then(|job| job.try_recv().ok()) {
            self.service_job = None;
            self.service_note = done.err().unwrap_or_default();
            self.refreshed = None;
        }
        // Two pills side by side once both are settled, on one line with the
        // temperatures where there is room; whichever is open has the row to itself.
        let fans_settled = self.cooling.state == CoolingState::InCharge && self.service_note.is_empty() && self.service_job.is_none() && !self.cooling_card_open;
        let settled = fans_settled && !self.warnings_open && self.cooling.over.is_empty();
        let one_line = settled && ui.available_width() >= 860.0;
        ui.horizontal(|ui| {
            if one_line {
                ui.spacing_mut().item_spacing.x = 10.0;
                self.cooling_switch(ui, l);
                self.warnings_pill(ui, l);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let gpu = self.readings.iter().find(|reading| reading.id.starts_with("gpu")).map(|reading| reading.celsius);
                let cpu = self.readings.iter().find(|reading| reading.id == "cpu").map(|reading| reading.celsius);
                for (place, (name, celsius)) in [("GPU", gpu), ("CPU", cpu), ("Coolant", self.cooling.coolant)].into_iter().filter_map(|(name, celsius)| Some((name, celsius?))).enumerate() {
                    if place > 0 {
                        ui.add_space(14.0);
                    }
                    ui.label(RichText::new(format!("{:.0} °C", glide(ui, ("cooling top", name), celsius))).font(look::heading(l.text_size * 1.7)).color(l.second));
                    ui.label(RichText::new(name).color(l.dim));
                }
            });
        });
        ui.add_space(10.0);

        let fans = self.cooling.fans.clone();
        let showing = self.cooling.showing.clone();
        let mut page = egui::ScrollArea::vertical().auto_shrink([false, false]);
        // (A film scrolls by itself.)
        if let Some(shots) = self.shots.as_ref().filter(|_| std::env::var_os("BREAKERBOX_FILM").is_none()) {
            page = page.vertical_scroll_offset(shots.scroll);
        }
        page.show(ui, |ui| {
            if one_line {
                // They are above, beside the temperatures.
            } else if settled {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    self.cooling_switch(ui, l);
                    self.warnings_pill(ui, l);
                });
            } else {
                self.cooling_switch(ui, l);
                ui.add_space(10.0);
                self.warnings_pill(ui, l);
            }
            if !one_line {
                ui.add_space(14.0);
            }
            let presets = self.cooling.presets.clone();
            let in_charge = self.cooling.state == CoolingState::InCharge;
            if fans.is_empty() {
                ui.label(RichText::new("Turn on Fan control to see your fans here.").color(l.dim));
                ui.add_space(14.0);
            } else if !in_charge {
                ui.label(RichText::new("These are the last known speeds. Turn on Fan control to see live ones.").color(l.dim));
                ui.add_space(14.0);
            }
            // The case, with each fan's speed where the fan sits, and
            // beside it the numbers that matter most.
            // The case and the numbers down the left, the fans' tiles
            // beside them; in a narrow window, the tiles alone.
            let beside = !fans.is_empty() && ui.available_width() >= 980.0;
            let gap = 14.0;
            ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if beside {
                ui.vertical(|ui| {
                    ui.set_width(420.0);
                    ui.spacing_mut().item_spacing.y = gap;
                    let lights = self.cooling.lighting.clone();
                    // Nothing is moved from here: arranging belongs to the Lighting page.
                    let arranging = std::mem::replace(&mut self.arranging, false);
                    self.case_speeds = true;
                    // A fan picked here picks its tile, which is brought into view.
                    let before = self.picked.clone();
                    // (Where a fan on the motherboard sits isn't known.)
                    let placed: Vec<FanInfo> = fans.iter().filter(|fan| !fan.serial.starts_with(crate::boardfans::BOARD)).cloned().collect();
                    if !placed.is_empty() {
                        self.case_view(ui, l, &placed, &lights, Vec2::new(420.0, 340.0));
                    }
                    self.picked_moved |= self.picked != before;
                    self.case_speeds = false;
                    self.arranging = arranging;
                    // How far back each fan's speed line goes.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new("Speed lines show").color(l.dim));
                        for (seconds, says) in [(60, "1 min"), (300, "5 min"), (900, "15 min")] {
                            ui.selectable_value(&mut self.speed_span, seconds, says);
                        }
                    });
                    // The graphics card's own fans, in the room under the case.
                    self.card_fans_tile(ui, l);
                });
            }
            ui.vertical(|ui| {
            let room = ui.available_width().floor();
            let columns = ((room + gap) / (if beside { 250.0 } else { 270.0 } + gap)).floor().max(1.0);
            let width = ((room + gap) / columns - gap).floor();
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            for row in fans.chunks(columns as usize) {
              ui.horizontal(|ui| {
                for fan in row {
                    let shown = tile(l).show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(width - 36.0);
                            ui.set_min_height(170.0);
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                            // Its name is changed where it stands.
                            {
                                let font = look::heading(l.text_size * 1.25);
                                let typed = self.name_edits.entry(fan.serial.clone()).or_insert_with(|| fan.name.clone().unwrap_or_default());
                                let usual = fan_title(&FanInfo { name: None, ..fan.clone() });
                                let field = ui.add(egui::TextEdit::singleline(typed).id_salt(("fan name", &fan.serial)).font(font.clone()).frame(false).margin(Margin::ZERO).desired_width(f32::INFINITY).hint_text(RichText::new(usual).font(font).color(l.text)));
                                let near = ui.ctx().animate_bool_with_time(field.id.with("near"), field.hovered() || field.has_focus(), 0.12);
                                if near > 0.0 {
                                    ui.painter().hline(field.rect.x_range(), field.rect.bottom() + 1.0, egui::Stroke::new(1.0_f32, l.accent.gamma_multiply(0.7 * near)));
                                }
                                let done = field.lost_focus();
                                field.on_hover_text("Click to rename.");
                                if done && typed.trim() != fan.name.as_deref().unwrap_or_default() {
                                    let name = typed.clone();
                                    self.ask_cooling(Request::CoolingName { serial: fan.serial.clone(), name });
                                }
                            }
                            let board = fan.serial.starts_with(crate::boardfans::BOARD);
                            let connector = ui.label(RichText::new(if board { format!("Motherboard · header {}", fan.channel) } else { format!("{} · port {}", if fan.pump { "Pump" } else { "Fan" }, fan.channel) }).color(l.dim));
                            if board {
                                connector.on_hover_text("Fans joined by a splitter or a fan hub show up as one fan, with one speed.");
                            }
                            // NZXT's lights are gear of their own, not one fan's.
                            let nzxt = crate::nzxtfans::on_box(&fan.serial);
                            let speed = fan.rpm.map_or("No reading".to_string(), |rpm| format!("{rpm} RPM"));
                            // Its speed, and beside it where that has been over the last minute.
                            let past = self.past.get(&speed_key(&fan.serial)).filter(|past| past.len() >= 2);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(speed).font(look::heading(l.text_size * 1.7)).color(l.second));
                                if let Some(past) = past {
                                    let (area, _) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 2.0).max(10.0).floor(), 28.0), egui::Sense::hover());
                                    ui.painter().add(past_line_over(area.shrink2(Vec2::new(0.0, 4.0)), past, self.speed_span, l.second.gamma_multiply(0.7)));
                                }
                            });
                            if let Some(past) = past {
                                let (low, high) = past.iter().skip(past.len().saturating_sub(self.speed_span)).fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), rpm| (low.min(*rpm), high.max(*rpm)));
                                ui.label(RichText::new(format!("{low:.0} to {high:.0} RPM in {}", span_says(self.speed_span))).color(l.dim));
                            }
                            ui.horizontal(|ui| {
                                if let Some(percent) = fan.percent {
                                    tag(ui, l, &format!("{:.0} %", glide(ui, ("percent", &fan.serial), f32::from(percent))), l.raised, l.text);
                                }
                                if let Some(celsius) = fan.celsius {
                                    tag(ui, l, &format!("{celsius:.0} °C"), l.raised, l.text);
                                }
                            });
                            // Its preset: chosen here, made and changed below.
                            let mut chosen = fan.preset;
                            let none = if board { "The motherboard decides" } else { "Steady speed" };
                            let name = presets.iter().find(|preset| Some(preset.id) == chosen).map_or(none, |preset| preset.name.as_str());
                            egui::ComboBox::from_id_salt(("preset", &fan.serial)).selected_text(name).width(width - 36.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut chosen, None, none);
                                for preset in &presets {
                                    ui.selectable_value(&mut chosen, Some(preset.id), &preset.name);
                                }
                            });
                            if chosen != fan.preset {
                                self.ask_cooling(Request::CoolingAssign { serial: fan.serial.clone(), preset: chosen });
                            }
                            let says = if !fan.rules.is_empty() { goes_by(&fan.rules) } else if board { "The motherboard controls this fan.".to_string() } else { format!("Steady at {} %", if fan.pump { 70 } else { 40 }) };
                            ui.label(RichText::new(says).color(l.dim));
                            if let Some(note) = &fan.note {
                                ui.label(RichText::new(note).color(l.second));
                            }
                            ui.add_space(4.0);
                            // Which one is this: by its lights, or by ear.
                            ui.horizontal(|ui| {
                                let lit = showing.as_deref() == Some(fan.serial.as_str());
                                if !nzxt && !board {
                                    let by_light = ui.add_enabled(in_charge, egui::Button::new(if lit { "Stop" } else { "Flash lights" }));
                                    if by_light.on_hover_text("Lights only the pump, so you can see where the pump is.").clicked() {
                                        self.ask_cooling(Request::CoolingShow { serial: (!lit).then(|| fan.serial.clone()) });
                                    }
                                }
                                if !fan.pump {
                                    let spun = self.cooling.spinning.as_deref() == Some(fan.serial.as_str());
                                    let by_speed = ui.add_enabled(in_charge, egui::Button::new(if spun { "Stop" } else { "Spin up" }));
                                    if by_speed.on_hover_text("Runs this fan at full speed and slows the others, so you can hear where the fan is. Stops after 45 seconds.").clicked() {
                                        self.ask_cooling(Request::CoolingSpin { serial: (!spun).then(|| fan.serial.clone()) });
                                    }
                                }
                            });
                            if showing.as_deref() == Some(fan.serial.as_str()) {
                                ui.label(RichText::new("Only this one is lit right now.").color(l.dim));
                            }
                        });
                    });
                    lift(ui, l, ("fan tile", &fan.serial), shown.response.rect);
                    // Picked with the case picture: a click on either picks both.
                    let place = shown.response.rect;
                    if ui.rect_contains_pointer(place) && ui.input(|input| input.pointer.primary_clicked()) {
                        self.picked = Some(fan.serial.clone());
                    }
                    if self.picked.as_deref() == Some(fan.serial.as_str()) {
                        ui.painter().rect_stroke(place, look::radius(l.panel_radius), egui::Stroke::new(2.0_f32, l.accent), egui::StrokeKind::Inside);
                        if std::mem::take(&mut self.picked_moved) {
                            ui.scroll_to_rect(place, Some(Align::Center));
                        }
                    }
                }
              });
            }
            });
            });
            self.picked_moved = false;
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            if !beside {
                self.card_fans_tile(ui, l);
            }
            let (quiet, listed) = if self.shots.is_some() { (0, false) } else { crate::boardfans::quiet() };
            if quiet > 0 {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if quiet == 1 { "1 more motherboard header shows no fan speed.".to_string() } else { format!("{quiet} more motherboard headers show no fan speed.") }).color(l.dim)).on_hover_text("Usually nothing is plugged in there. Fans that share one header through a splitter or a fan hub show up as one fan.");
                    if ui.button(if listed { "Hide them" } else { "Show them" }).clicked() {
                        crate::boardfans::list_quiet(!listed);
                    }
                });
            }
            // Without PawnIO the motherboard can't be asked about its fans.
            #[cfg(windows)]
            if self.shots.is_none() && !cfg!(test) && !breakerbox_install::pawnio_is_there() {
                ui.label(RichText::new("To see and control fans plugged into your motherboard, run Breakerbox Setup again and tick PawnIO.").color(l.dim));
            }
            // Presets: the list beside the editor, or above it when the
            // window is narrow.
            let room = ui.available_width();
            if room >= 760.0 {
                ui.horizontal_top(|ui| {
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(230.0);
                            self.preset_list(ui, l);
                        });
                    });
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((room - 230.0 - 36.0 - gap - 36.0).floor());
                            self.preset_editor(ui, l);
                        });
                    });
                });
            } else {
                for part in 0..2 {
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width((room - 36.0).floor());
                            if part == 0 { self.preset_list(ui, l) } else { self.preset_editor(ui, l) }
                        });
                    });
                }
            }
        });
    }

    /// Temperature warnings: one per thing the PC reads, each with its
    /// own threshold and whether it sends the fans to full.
    /// The graphics card's own fans: how fast they turn, and the preset
    /// they follow, by the card's own temperature. Not shown on a PC
    /// whose card's fans can't be read.
    fn card_fans_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        let now = self.card_fans.look();
        if now.fans.is_empty() {
            return;
        }
        let presets = self.cooling.presets.clone();
        // A preset's curve, as the card's fans use it: by the card's own temperature.
        let points_of = |preset: &Preset| -> Vec<(f32, u8)> {
            match preset.rules.first() {
                Some(FanRule { follows: Follows::Fixed(percent), .. }) => vec![(0.0, *percent), (100.0, *percent)],
                Some(rule) => rule.points.clone(),
                None => Vec::new(),
            }
        };
        // A preset changed or removed since it was given: given again, or taken away.
        if let Some(id) = now.preset {
            match presets.iter().find(|preset| preset.id == id) {
                Some(preset) if points_of(preset) != now.points => self.card_fans.set(Some((id, points_of(preset)))),
                Some(_) => {}
                None if !presets.is_empty() => self.card_fans.set(None),
                None => {}
            }
        }
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(420.0).floor());
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                ui.label(RichText::new("Graphics card fans").font(look::heading(l.text_size * 1.25)));
                ui.label(RichText::new(format!("Built into the card · {}", if now.fans.len() == 1 { "1 fan".to_string() } else { format!("{} fans", now.fans.len()) })).color(l.dim));
                // Each fan's own speed, with where it has been, as on the case fans' tiles.
                if self.card_speeds_noted.elapsed() >= Duration::from_secs(1) {
                    self.card_speeds_noted = Instant::now();
                    for fan in &now.fans {
                        let line = self.past.entry(speed_key(&format!("card-{}", fan.id))).or_default();
                        line.push_back(fan.rpm as f32);
                        while line.len() > SPEEDS_KEPT {
                            line.pop_front();
                        }
                    }
                }
                for (place, fan) in now.fans.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(if fan.rpm == 0 { "Stopped".to_string() } else { format!("{} RPM", fan.rpm) }).font(look::heading(l.text_size * 1.5)).color(l.second));
                        ui.label(RichText::new(format!("Fan {}", place + 1)).color(l.dim));
                        if let Some(past) = self.past.get(&speed_key(&format!("card-{}", fan.id))).filter(|past| past.len() >= 2) {
                            let (area, _) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 2.0).max(10.0).floor(), 26.0), egui::Sense::hover());
                            ui.painter().add(past_line_over(area.shrink2(Vec2::new(0.0, 4.0)), past, self.speed_span, l.second.gamma_multiply(0.7)));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    tag(ui, l, &format!("{} %", now.fans.iter().map(|fan| fan.percent).max().unwrap_or(0)), l.raised, l.text);
                    if let Some(celsius) = now.celsius {
                        tag(ui, l, &format!("{celsius:.0} °C"), l.raised, l.text);
                    }
                });
                let lowest = now.fans.iter().map(|fan| fan.lowest).max().unwrap_or(30);
                // Who decides: the card, one speed by hand, or a preset.
                #[derive(PartialEq, Clone, Copy)]
                enum Way {
                    Card,
                    Steady,
                    Preset(u32),
                }
                let way = match (now.steady, now.preset) {
                    (Some(_), _) => Way::Steady,
                    (None, Some(id)) => Way::Preset(id),
                    (None, None) => Way::Card,
                };
                let mut chosen = way;
                let name = match way {
                    Way::Card => "The card decides",
                    Way::Steady => "Steady speed",
                    Way::Preset(id) => presets.iter().find(|preset| preset.id == id).map_or("The card decides", |preset| preset.name.as_str()),
                };
                egui::ComboBox::from_id_salt("card fans preset").selected_text(name).width(ui.available_width()).show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, Way::Card, "The card decides");
                    ui.selectable_value(&mut chosen, Way::Steady, "Steady speed");
                    for preset in &presets {
                        ui.selectable_value(&mut chosen, Way::Preset(preset.id), &preset.name);
                    }
                });
                if chosen != way {
                    match chosen {
                        Way::Card => self.card_fans.set(None),
                        Way::Steady => self.card_fans.set_steady(now.fans.iter().map(|fan| fan.percent).max().unwrap_or(0).max(lowest).max(50)),
                        Way::Preset(id) => self.card_fans.set(presets.iter().find(|preset| preset.id == id).map(|preset| (preset.id, points_of(preset)))),
                    }
                }
                // One speed by hand: from the least the card allows to full.
                if let Some(steady) = now.steady {
                    let mut percent = self.card_steady.map_or(steady.max(lowest), |(percent, _)| percent);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().slider_width = (ui.available_width() - 150.0).max(80.0).floor();
                        let slider = ui.add(egui::Slider::new(&mut percent, lowest..=100).suffix(" %"));
                        if slider.changed() {
                            self.card_steady = Some((percent, Instant::now()));
                        }
                        if (slider.drag_stopped() || slider.lost_focus()) && percent != steady {
                            self.card_fans.set_steady(percent);
                        }
                        if ui.button("Full").clicked() {
                            self.card_steady = Some((100, Instant::now()));
                            self.card_fans.set_steady(100);
                        }
                    });
                    self.card_steady = self.card_steady.filter(|(_, at)| at.elapsed() < Duration::from_millis(2500));
                }
                let says = match way {
                    Way::Card => "The card controls its own fans.".to_string(),
                    Way::Steady => format!("Steady speed. This card can't go below {lowest} %."),
                    Way::Preset(_) => match now.held_at {
                        Some(percent) => format!("At {percent} %, going by the card's temperature."),
                        None => format!("Follows the card's temperature. Below {lowest} %, the card takes over and may stop its fans."),
                    },
                };
                ui.label(RichText::new(says).color(l.dim));
                if let Some(problem) = &now.problem {
                    ui.label(RichText::new(problem).color(l.second));
                }
            });
        });
    }

    /// The temperature warnings as a pill saying what is watched; clicked,
    /// the list itself. Open by itself while anything is over its warning.
    fn warnings_pill(&mut self, ui: &mut egui::Ui, l: &Look) {
        let over = !self.cooling.over.is_empty();
        if !self.warnings_open && !over {
            let watched: Vec<String> = self.cooling.warnings.iter().map(|warning| format!("{} {:.0} °C", watched_name(&warning.sensor, &self.readings), warning.at)).collect();
            let says = if watched.is_empty() { "Warnings  ·  None".to_string() } else { format!("Warnings  ·  {}", watched.join(", ")) };
            let pill = egui::Button::new(RichText::new(says).color(l.text)).fill(l.surface).stroke(egui::Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(99.0)).min_size(PILL);
            if ui.add(pill).on_hover_text("Get a warning when something runs hot. Click to change.").clicked() {
                self.warnings_open = true;
            }
            return;
        }
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(420.0).floor());
                self.warnings(ui, l);
                if !over && ui.button("Minimize").clicked() {
                    self.warnings_open = false;
                }
            });
        });
    }

    fn warnings(&mut self, ui: &mut egui::Ui, l: &Look) {
        ui.label(RichText::new("TEMPERATURE WARNINGS").color(l.dim).size(l.text_size * 0.85));
        let mut warnings = self.cooling.warnings.clone();
        let mut remove = None;
        for (place, warning) in warnings.iter_mut().enumerate() {
            let now = watched_now(&warning.sensor, &self.readings, self.cooling.coolant);
            let over = self.cooling.over.iter().any(|over| over.sensor == warning.sensor);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let name = watched_name(&warning.sensor, &self.readings);
                ui.allocate_ui_with_layout(Vec2::new(90.0, ui.spacing().interact_size.y), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(90.0);
                    ui.label(RichText::new(name).color(if over { HOT } else { l.text }));
                });
                ui.label(RichText::new("above").color(l.dim));
                ui.add(egui::DragValue::new(&mut warning.at).range(20.0..=120.0).speed(0.25).fixed_decimals(0).suffix(" °C"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Remove").clicked() {
                        remove = Some(place);
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.push_id(("warning", place), |ui| tick_box(ui, &mut warning.fans_full, "Fans to full"));
                ui.label(RichText::new(match now {
                    Some(celsius) => format!("Now {celsius:.0} °C"),
                    None => "No reading right now".to_string(),
                }).color(if over { HOT } else { l.dim }));
            });
            ui.add_space(4.0);
        }
        if let Some(place) = remove {
            warnings.remove(place);
        }
        let free = can_watch(&self.readings, self.cooling.coolant, &warnings);
        if warnings.is_empty() {
            ui.label(RichText::new("Get a warning when something runs hot, and run the fans at full speed if you like.").color(l.dim));
        }
        if !free.is_empty() {
            ui.menu_button("Add warning", |ui| {
                for (sensor, name) in &free {
                    if ui.button(name).clicked() {
                        warnings.push(breakerbox_core::Warning { sensor: sensor.clone(), at: usual_limit(sensor), fans_full: false });
                        ui.close();
                    }
                }
            });
        }
        if warnings != self.cooling.warnings {
            if self.shots.is_some() {
                self.cooling.warnings = warnings;
            } else {
                self.ask_cooling(Request::CoolingWarnings { warnings });
            }
        }
    }

    /// Remembers where the window is, for next time.
    fn remember_place(&self, ctx: &egui::Context) {
        let (outside, inside) = ctx.input(|input| (input.viewport().outer_rect, input.viewport().inner_rect));
        let (Some(outside), Some(inside)) = (outside, inside) else { return };
        let corner = (outside.min.x, outside.min.y);
        let size = (inside.width(), inside.height());
        let Some(saved) = placement::saved_from_points(corner, size, ctx.pixels_per_point(), &self.monitors) else { return };
        if let Ok(text) = serde_json::to_string_pretty(&saved) {
            let _ = std::fs::create_dir_all(&self.dir);
            let _ = breakerbox_core::write_whole(&self.dir.join("window.json"), text.as_bytes());
        }
    }

    /// Puts this program in, or takes it out of, the list of programs
    /// Windows starts when the user signs in.
    fn set_start_with_windows(&mut self, on: bool) {
        let done = std::env::current_exe().and_then(|exe| {
            self.autostart.set(on, &exe)?;
            Ok(self.autostart.is_on(&exe))
        });
        match done {
            Ok(now) => {
                crate::changes::said("start-with-windows", serde_json::json!({"on": self.starts_with_windows}), serde_json::json!({"on": now}));
                self.starts_with_windows = now;
                self.start_note.clear();
            }
            Err(err) => self.start_note = format!("Windows wouldn't take the change: {err}."),
        }
    }

    /// The bar along the top: the name, a tab for each page, and the
    /// pages about Breakerbox itself at the far end.
    fn nav(&mut self, ui: &mut egui::Ui, l: &Look) {
        if self.logo.is_none()
            && let Some((rgba, width, height)) = look::logo_rgba()
        {
            let picture = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            self.logo = Some(ui.ctx().load_texture("logo", picture, egui::TextureOptions::LINEAR));
        }
        let bar = ui.max_rect();
        // The bar is the window's top: dragged, it moves the window, and a
        // double click fills the screen or goes back. Added before the
        // tabs and buttons, so those are on top of it.
        let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(ui.ctx().viewport_rect().right(), bar.bottom()));
        let grab = ui.interact(whole, ui.id().with("window-bar"), egui::Sense::click_and_drag());
        let maximized = ui.ctx().input(|input| input.viewport().maximized.unwrap_or(false));
        if grab.double_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        } else if grab.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, egui::Stroke::new(1.0_f32, l.raised));
        const FAR: [(Section, &str); 2] = [(Section::About, "About"), (Section::Look, "Look")];
        // A page whose hardware has gone gives way to Home.
        if !self.has_page(self.section) {
            self.section = Section::Home;
        }
        let near: Vec<(Section, &str)> = [(Section::Home, "Home"), (Section::Cooling, "Cooling"), (Section::Lighting, "Lighting"), (Section::Mouse, "Mouse"), (Section::Keyboard, "Keyboard"), (Section::Headset, "Headset"), (Section::Controller, "Controller"), (Section::Camera, "Camera"), (Section::Sound, "Sound"), (Section::Startup, "Startup")].into_iter().filter(|(section, _)| self.has_page(*section)).collect();
        // Every tab there is has to fit: first the name goes (the logo
        // stands for it), then the tabs sit closer, then their words shrink.
        let long = |ui: &egui::Ui, text: &str, font: egui::FontId| ui.painter().layout_no_wrap(text.to_string(), font, l.text).size().x;
        let words: f32 = near.iter().chain(&FAR).map(|(_, name)| long(ui, name, egui::FontId::proportional(l.text_size * 1.03))).sum();
        let count = (near.len() + FAR.len()) as f32;
        let usual = ui.spacing().button_padding.x;
        // The logo at one end, the window's own buttons at the other.
        let room = bar.width() - 36.0 - 174.0;
        let full_name = long(ui, breakerbox_core::NAME, look::heading(l.text_size * 1.2)) + 26.0;
        // The profiles' button has its words where they fit beside everything else.
        let needed = words + count * (usual * 2.0 + 4.0);
        let spelled = profiles::button_width(ui, l, &self.profiles.all, true) + 14.0;
        // A profile's name comes before Breakerbox's own; the plain word "Profiles" after it.
        let first = if self.profiles.all.active.is_some() { 0.0 } else { full_name };
        let worded = room - spelled - first >= needed;
        let room = room - if worded { spelled } else { profiles::button_width(ui, l, &self.profiles.all, false) + 10.0 };
        let named = room - full_name >= needed;
        let spare = (room - words) / count;
        let (apart, padding) = if spare >= usual * 2.0 + 4.0 { (4.0, usual) } else { (0.0, (spare / 2.0).clamp(4.0, usual)) };
        let smaller = ((room - count * (padding * 2.0 + apart)) / words).clamp(0.6, 1.0);
        let tab = |ui: &mut egui::Ui, section: Section, name: &str, chosen: &mut Section, under: &mut Option<egui::Rect>| {
            let on = *chosen == section;
            let text = RichText::new(name).size(l.text_size * 1.03 * smaller).color(if on { l.text } else { l.dim });
            let button = ui.add(egui::Button::new(text).fill(Color32::TRANSPARENT).corner_radius(look::radius(0.0)).min_size(Vec2::new(0.0, BAR - 8.0)));
            if on {
                *under = Some(button.rect);
            }
            if button.clicked() {
                *chosen = section;
            }
        };
        let mut chosen = self.section;
        let mut under = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = apart;
            ui.spacing_mut().button_padding.x = padding;
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(26.0)));
                ui.add_space(6.0);
            }
            if named {
                ui.label(RichText::new(breakerbox_core::NAME).font(look::heading(l.text_size * 1.2)));
                ui.add_space(22.0);
            }
            for (section, name) in near {
                tab(ui, section, name, &mut chosen, &mut under);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for button in [WindowButton::Close, WindowButton::Fill, WindowButton::Minimize] {
                    if window_button(ui, l, button, maximized) {
                        ui.ctx().send_viewport_cmd(match button {
                            WindowButton::Close => egui::ViewportCommand::Close,
                            WindowButton::Fill => egui::ViewportCommand::Maximized(!maximized),
                            WindowButton::Minimize => egui::ViewportCommand::Minimized(true),
                        });
                    }
                }
                ui.add_space(10.0);
                for (section, name) in FAR {
                    tab(ui, section, name, &mut chosen, &mut under);
                }
                ui.add_space(8.0);
                self.profiles_button(ui, l, worded);
            });
        });
        // The line under the chosen tab slides along to the next one.
        if let Some(tab) = under {
            ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new("light over"), tab.center().x));
            let left = ui.ctx().animate_value_with_time(ui.id().with("tab left"), tab.left(), 0.16);
            let right = ui.ctx().animate_value_with_time(ui.id().with("tab right"), tab.right(), 0.16);
            // Whole dots of the screen, so it is as strong at any interface size.
            let dots = ui.ctx().pixels_per_point();
            let (bottom, thick) = ((bar.bottom() * dots).round() / dots, (2.0 * dots).round().max(2.0) / dots);
            let shine = look::soft_light(egui::pos2((left + right) / 2.0, bottom), Vec2::new((right - left) * 0.62, 26.0), l.accent.gamma_multiply(0.30));
            ui.painter().with_clip_rect(egui::Rect::from_min_max(egui::pos2(left - 30.0, bar.top()), egui::pos2(right + 30.0, bottom))).add(shine);
            ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(left, bottom - thick), egui::pos2(right, bottom)), 0.0_f32, l.accent);
        }
        self.section = chosen;
    }

    /// Sound: what plays and what records, how loud each is set.
    /// Mic out: the microphone other programs pick, with its loudness,
    /// what it sounds like to the user, and the soundboard.
    /// `beside` is the column next to this one, where there is one: the
    /// channels go there, so both columns are used.
    fn mic_out_tile(&mut self, ui: &mut egui::Ui, mut beside: Option<&mut egui::Ui>, l: &Look) {
        let (now, was) = (self.micout.look(), self.micout.set());
        let mut set = was.clone();
        // Every chain of effects by name, so one's can be brought into another.
        voice::know(std::iter::once(("Your voice".to_string(), set.effects.clone())).chain(set.channels.iter().map(|channel| (channel.name.clone(), channel.effects.clone()))).collect());
        let tab = self.sound_tab;
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().floor());
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(120.0, 360.0);
                if tab == SoundTab::Microphone {
                ui.horizontal(|ui| {
                    heading_icon(ui, l, HeadingIcon::Microphone);
                    ui.label(RichText::new("Your microphone").font(look::heading(l.text_size * 1.2)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(now.usbip, |ui| {
                            voice::switch(ui, l, &mut set.on);
                        });
                    });
                });
                if !now.usbip {
                    // The driver is added from here, the first time the microphone is wanted, with its own installer that Setup left beside Breakerbox.
                    self.drivers_now();
                    let (carried, busy) = (self.drivers.known.iter().any(|one| one.key == "usbip" && one.can_add), self.drivers.job.is_some());
                    let installed = self.drivers.known.iter().any(|one| one.key == "usbip" && one.there);
                    if installed {
                        ui.label(RichText::new("The sound driver is installed. Restart your PC to finish, then switch your microphone on here.").color(l.second));
                    } else if carried {
                        ui.label(RichText::new("Microphone effects and channels need usbip-win2, a free, open-source signed driver. USB devices may stop for a moment while it installs, and your PC needs a restart afterward.").color(l.second));
                        if ui.add_enabled(!busy, egui::Button::new("Install the sound driver")).on_hover_text("Installs usbip-win2. Windows asks first.").clicked() {
                            self.driver_asked("usbip", true);
                        }
                    } else {
                        ui.label(RichText::new("Microphone effects and channels need usbip-win2, a free, open-source driver. Get it from its own page.").color(l.second));
                        if ui.button("Get usbip-win2").clicked() {
                            crate::platform::open_link(crate::micout::USBIP_SITE);
                        }
                    }
                    if busy {
                        ui.label(RichText::new("Working…").color(l.dim));
                    } else if !self.drivers.note.is_empty() {
                        ui.label(RichText::new(&self.drivers.note).color(l.second));
                    }
                    ui.label(RichText::new("If you play games with anti-cheat, open each one after installing to make sure it still starts. You can take the driver off again on the About page.").color(l.dim));
                    return;
                }
                if let Some(why) = &now.problem {
                    ui.label(RichText::new(why).color(l.second));
                }
                // The way your voice goes, drawn: three stops, with dots moving along while sound flows.
                {
                    let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().floor(), 34.0), egui::Sense::hover());
                    let strip = egui::Rect::from_min_size(strip.min.round(), strip.size());
                    let on = set.effects.iter().filter(|effect| effect.on).count();
                    let stops = ["Microphone".to_string(), if set.effects_on && on > 0 { format!("{on} effect{}", if on == 1 { "" } else { "s" }) } else { "No effects".to_string() }, "Other apps".to_string()];
                    let (wide, high) = (112.0, 28.0);
                    let lefts = [strip.left(), (strip.center().x - wide / 2.0).round(), strip.right() - wide];
                    let small = egui::TextStyle::Small.resolve(ui.style());
                    let time = ui.input(|input| input.time) as f32;
                    // What flows on each stretch: into the effects, and out of them.
                    let flowing = [if now.running && !set.muted { now.mic_loud } else { 0.0 }, if now.running { now.out_loud } else { 0.0 }];
                    for (stretch, loud) in flowing.iter().enumerate() {
                        let (from, to) = (lefts[stretch] + wide + 6.0, lefts[stretch + 1] - 6.0);
                        let y = strip.center().y.round();
                        ui.painter().line_segment([egui::pos2(from, y), egui::pos2(to, y)], egui::Stroke::new(2.0_f32, l.raised));
                        if *loud > 0.01 && to > from {
                            for dot in 0..3 {
                                let along = (time * 0.9 + dot as f32 / 3.0).fract();
                                ui.painter().circle_filled(egui::pos2(from + (to - from) * along, y), 3.0, l.accent.gamma_multiply(0.4 + 0.6 * loud.sqrt().min(1.0)));
                            }
                            lively(ui.ctx(), Duration::from_millis(33));
                        }
                    }
                    for (stop, left) in stops.iter().zip(lefts) {
                        let stop_at = egui::Rect::from_min_size(egui::pos2(left, (strip.center().y - high / 2.0).round()), Vec2::new(wide, high));
                        ui.painter().rect_filled(stop_at, look::radius(l.control_radius), l.background);
                        ui.painter().text(stop_at.center().round(), egui::Align2::CENTER_CENTER, stop, small.clone(), l.dim);
                    }
                }
                // How loud the microphone is, and what goes out, as bars.
                // The microphone's loudness, with how loud it is right now
                // moving inside the slider itself.
                ui.horizontal(|ui| {
                    ui.add_sized([78.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new("Your voice").color(l.dim)).halign(Align::LEFT));
                    let wide = (ui.available_width() - 130.0).max(80.0);
                    level_slider(ui, l, wide, &mut set.level, if now.running && !set.muted { now.mic_loud } else { 0.0 });
                    ui.label(RichText::new(format!("{} %", set.level)).color(l.dim));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        tick_box(ui, &mut set.muted, "Mute");
                    });
                });
                {
                    let (name, loud) = ("Going out", now.out_loud);
                    ui.horizontal(|ui| {
                        // Both bars start at the same place.
                        ui.add_sized([78.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(name).color(l.dim)).halign(Align::LEFT));
                        let (bar, _) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 4.0).max(40.0), 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar, look::radius(4.0), l.raised);
                        // Shown the way loudness is heard: quiet sound still moves the bar.
                        let part = if now.running { loud.clamp(0.0, 1.0).sqrt() } else { 0.0 };
                        let lit = egui::Rect::from_min_size(bar.min, Vec2::new((bar.width() * part).round(), bar.height()));
                        ui.painter().rect_filled(lit, look::radius(4.0), if loud > 0.95 { HOT } else { l.accent });
                    });
                }
                if now.mic_away {
                    ui.label(RichText::new("Your microphone isn't connected, so Breakerbox is using another one until it's back. Your effects stay the same.").color(l.second));
                }
                if now.mic_breaks > 0 {
                    ui.label(RichText::new(format!("Your microphone has skipped {} time{} since Breakerbox started.", now.mic_breaks, if now.mic_breaks == 1 { "" } else { "s" })).color(l.dim)).on_hover_text("This happens when the PC is too busy to keep up. A few skips when an app starts or stops using the microphone are normal.");
                }
                tick_box(ui, &mut set.hear_self, "Hear yourself");
                tick_box(ui, &mut set.guard, "Use as Windows' default microphone").on_hover_text("Apps that use Windows' default microphone get this one. Your real microphone shows as \"Unfiltered mic\" in other apps, so you don't pick the wrong one by mistake. Both go back to normal when you turn this or Breakerbox off.");
                match crate::guard::says(&now.on_raw, "unfiltered mic", &set.mic_shown()) {
                    Some(says) => ui.label(RichText::new(says).color(l.second)),
                    None => ui.label(RichText::new(format!("In Discord, OBS and games, pick \"{}\" as the microphone.", set.mic_shown())).color(l.dim)),
                };
                // Its name in Windows, the user's to choose, as a channel's is.
                ui.horizontal(|ui| {
                    let typing = ui.id().with("microphone's name");
                    let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_else(|| set.mic_name.clone());
                    ui.label("Name in Windows");
                    type_box(ui, egui::TextEdit::singleline(&mut typed).desired_width(160.0).char_limit(24));
                    let wanted = crate::micout::mic_name_from(&typed);
                    if ui.add_enabled(wanted != set.mic_name, egui::Button::new("Rename")).on_hover_text("Apps already using your microphone keep it. The sound stops for a moment while the name changes.").clicked() {
                        set.mic_name = wanted.clone();
                        typed = wanted;
                    }
                    ui.data_mut(|data| data.insert_temp(typing, typed));
                });
                }
                if tab == SoundTab::Soundboard {
                let did = outputs::soundboard(ui, l, &mut set, &now);
                if let Some(place) = did.play {
                    self.micout.play(place);
                }
                if did.stop {
                    self.micout.stop_clips();
                }
                }
            });
        });
        // The effects on the user's voice, on a card of their own under the microphone.
        if tab == SoundTab::Microphone && now.usbip {
            let mut checks = Vec::new();
            ui.add_space(CARD_GAP - ui.spacing().item_spacing.y);
            {
                show_tile(ui, l, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().floor());
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Microphone effects").font(look::heading(l.text_size * 1.2)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                voice::switch(ui, l, &mut set.effects_on).on_hover_text("Turns all microphone effects on or off.");
                            });
                        });
                        if !set.effects_on {
                            ui.label(RichText::new("All effects are off.").color(l.second));
                        }
                        // The chain and each effect's own settings, changed right here.
                        checks = voice::inline(ui, l, &mut set, &now, &mut self.voice_open);
                        ui.label(RichText::new("Windows' Voice Clarity is turned off for your microphone, so only these effects change your voice.").color(l.dim));
                    });
                });
            }
            for ask in checks {
                self.micout.check(ask);
            }
        }
        let mut effects_of = None;
        // Volumes in Windows asked for from the card.
        let mut volumes: Vec<outputs::Asked> = Vec::new();
        // The channels and, under them, where each one goes: beside the microphone where there is room, below it otherwise.
        if tab == SoundTab::Microphone && now.usbip {
            let ui = match beside.as_mut() {
                Some(beside) => &mut **beside,
                None => {
                    ui.add_space(CARD_GAP - ui.spacing().item_spacing.y);
                    &mut *ui
                }
            };
            outputs::card(ui, l, &mut set, &now, &mut self.channel_name, &mut effects_of, &mut self.channel_renaming, &mut volumes);
            ui.add_space(CARD_GAP - ui.spacing().item_spacing.y);
            outputs::mixer(ui, l, &mut set, &now);
        }
        if let Some(place) = effects_of {
            self.channel_panel = Some((place, voice::Open::default()));
        }
        for volume in volumes {
            match volume {
                outputs::Asked::Program(program, level) => {
                    if let Some((_, was)) = now.program_levels.iter().find(|(name, _)| *name == program) {
                        crate::changes::said("volumes", serde_json::json!({ &program: (was * 100.0).round() }), serde_json::json!({ &program: (level * 100.0).round() }));
                    }
                    self.micout.program_level(&program, level);
                }
            }
        }
        // A channel's effects, over the page while they are open.
        if let Some((place, open)) = self.channel_panel.as_mut() {
            let place = *place;
            let closed = match set.channels.get_mut(place) {
                Some(channel) => {
                    let reduced = now.channel_reduced.get(place).cloned().unwrap_or_default();
                    let live = voice::Live { running: now.own_running, in_loud: now.channel_loud.get(place).copied().unwrap_or(0.0), reduced: &reduced, problem: None, bands: &[] };
                    voice::show_channel(ui.ctx(), l, &channel.name, &mut channel.effects, &mut set.eq_saved, &live, open)
                }
                None => true,
            };
            if closed {
                self.channel_panel = None;
            }
        }
        // Handed on at once, so a change is heard while it is being made.
        if set != was {
            self.micout.change(set);
        }
        // The bars move while sound flows.
        if now.running {
            lively(ui.ctx(), Duration::from_millis(33));
        }
    }

    /// The microphone, the output listened on and its volume in
    /// Windows: one row, at the top of every Sound tab. `from_right`:
    /// laid out from the right edge, so they are added last first.
    fn sound_choices(&mut self, ui: &mut egui::Ui, l: &Look, from_right: bool) {
        let (now, was) = (self.micout.look(), self.micout.set());
        if !now.usbip {
            return;
        }
        let mut set = was.clone();
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut asked = None;
        let mut parts: [&mut dyn FnMut(&mut egui::Ui); 3] = [
            &mut |ui: &mut egui::Ui| {
                let chosen = set.mic.as_ref().and_then(|id| now.mics.iter().find(|(has, _)| has == id)).map_or("Windows' default microphone".to_string(), |(_, name)| name.clone());
                let pick = |ui: &mut egui::Ui| {
                    egui::ComboBox::from_id_salt("mic out microphone").selected_text(chosen.clone()).width(200.0).show_ui(ui, |ui| {
                        ui.selectable_value(&mut set.mic, None, "Windows' default microphone");
                        for (id, name) in &now.mics {
                            ui.selectable_value(&mut set.mic, Some(id.clone()), name);
                        }
                    })
                    .response
                    .on_hover_text("The microphone Breakerbox listens to.");
                };
                paired(ui, l, HeadingIcon::Microphone, from_right, pick);
            },
            &mut |ui: &mut egui::Ui| {
                let chosen = set.listen_on.as_ref().and_then(|id| now.outs.iter().find(|(has, _)| has == id)).map_or("Windows' default output".to_string(), |(_, name)| name.clone());
                // On a stand-in: that one is named, since it is what plays.
                let shown = now.ears_on.as_ref().map_or(chosen.clone(), |standing| format!("{standing} (stand-in)"));
                let pick = |ui: &mut egui::Ui| {
                    egui::ComboBox::from_id_salt("listen on").selected_text(shown.clone()).width(200.0).height(420.0).show_ui(ui, |ui| {
                        if ui.selectable_value(&mut set.listen_on, None, "Windows' default output").clicked() {
                            set.listen_second = None;
                        }
                        for (id, name) in &now.outs {
                            if ui.selectable_value(&mut set.listen_on, Some(id.clone()), name).clicked() && set.listen_second.as_ref() == Some(id) {
                                set.listen_second = None;
                            }
                        }
                        // A second choice, for while the first isn't there.
                        if let Some(first) = set.listen_on.clone() {
                            ui.separator();
                            ui.label(RichText::new("When that output is disconnected, use").color(l.dim));
                            ui.selectable_value(&mut set.listen_second, None, "Whatever Windows picks");
                            for (id, name) in now.outs.iter().filter(|(id, _)| *id != first) {
                                ui.selectable_value(&mut set.listen_second, Some(id.clone()), name);
                            }
                            if set.listen_second.is_some() {
                                tick_box(ui, &mut set.second_when_off, "Also when my wireless headset is switched off").on_hover_text("A wireless headset's receiver stays plugged in, so Windows can't tell the headset is off. Breakerbox asks the headset itself, where it is one Breakerbox knows.");
                            }
                        }
                    })
                    .response
                    .on_hover_text(match &now.ears_on {
                        Some(standing) => format!("{chosen} isn't there right now, so you're listening on {standing}. Breakerbox goes back when {chosen} returns."),
                        None => "Where you listen. Your channels and soundboard play here. Open the list to pick a second output for when this one is disconnected.".to_string(),
                    });
                };
                paired(ui, l, HeadingIcon::Speaker, from_right, pick);
            },
            // How loud that output is in Windows itself, so the volume keys and Windows' own slider move it too.
            &mut |ui: &mut egui::Ui| {
                let moving = ui.id().with("ears level");
                let level = outputs::settling(ui, moving, now.ears_level);
                let mut percent = (level * 200.0).round() as u8;
                let says = RichText::new(if now.ears_muted { "Muted".to_string() } else { format!("{} %", (level * 100.0).round()) }).color(l.dim);
                let mut slide = |ui: &mut egui::Ui| {
                    if level_slider(ui, l, 150.0, &mut percent, if now.running && !now.ears_muted { now.ears_loud } else { 0.0 }) {
                        let level = f32::from(percent.min(200)) / 200.0;
                        ui.data_mut(|data| data.insert_temp(moving, (level, Instant::now())));
                        asked = Some(level);
                    }
                };
                if from_right {
                    ui.add_sized([44.0, ui.spacing().interact_size.y], egui::Label::new(says));
                    slide(ui);
                } else {
                    slide(ui);
                    ui.add_sized([44.0, ui.spacing().interact_size.y], egui::Label::new(says));
                }
            },
        ];
        if from_right {
            parts.reverse();
        }
        for part in parts {
            part(ui);
        }
        if let Some(level) = asked {
            crate::changes::said("volumes", serde_json::json!({"ears": (now.ears_level * 100.0).round()}), serde_json::json!({"ears": (level * 100.0).round()}));
            self.micout.ears_level(level);
        }
        if set != was {
            self.micout.change(set);
        }
    }

    fn sound_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // The page's own tabs.
            ui.horizontal(|ui| {
                for (tab, name) in [(SoundTab::Microphone, "Microphone & channels"), (SoundTab::Soundboard, "Soundboard")] {
                    ui.selectable_value(&mut self.sound_tab, tab, name);
                }
                let wide = ui.available_width() >= 700.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The microphone, what you listen on and how loud: on every tab, at the right.
                    if wide {
                        self.sound_choices(ui, l, true);
                    }
                });
            });
            // In a narrow window they take a row of their own.
            if ui.available_width() < 1040.0 {
                ui.horizontal_wrapped(|ui| self.sound_choices(ui, l, false));
            }
            ui.add_space(8.0);
            match self.sound_tab {
                // The microphone on the left and the channels on the right, where there is room.
                SoundTab::Microphone if ui.available_width() >= 1000.0 => {
                    let within = ui.spacing().item_spacing;
                    ui.spacing_mut().item_spacing.x = CARD_GAP;
                    ui.columns(2, |columns| {
                        for column in columns.iter_mut() {
                            column.spacing_mut().item_spacing = within;
                        }
                        let (left, right) = columns.split_at_mut(1);
                        self.mic_out_tile(&mut left[0], Some(&mut right[0]), l);
                    });
                }
                _ => self.mic_out_tile(ui, None, l),
            }
        });
    }

    /// Camera: each camera's own settings, set on the camera itself.
    /// What a key does: the picked key made to act as another, the list
    /// of keys that do, and Apply. `remaps` is what the page shows: the
    /// user's changes not yet applied, or else what Windows has.
    fn key_jobs(&mut self, ui: &mut egui::Ui, l: &Look, remaps: &[breakerbox_keyboard::remap::Remap]) {
        use breakerbox_keyboard::layout::K70_PRO as KEYS;
        use breakerbox_keyboard::remap::{choices, code, full_name, name_of, with};
        ui.add_space(4.0);
        caption(ui, l, "WHAT A KEY DOES");
        let saved = match &self.remaps_saved {
            Ok(saved) => saved.clone(),
            Err(why) => {
                ui.label(RichText::new(why).color(l.second));
                return;
            }
        };
        let mut wanted = remaps.to_vec();
        let job = |to: u16| if to == 0 { "Nothing".to_string() } else { name_of(to) };
        let one = (self.keys_picked.len() == 1).then(|| self.keys_picked.iter().next().and_then(|light| KEYS.iter().find(|key| key.light == *light))).flatten();
        match one.map(|key| (key, code(key.light))) {
            Some((key, Some(from))) => {
                ui.horizontal(|ui| {
                    ui.label(format!("{} acts as", full_name(key)));
                    let now = wanted.iter().find(|remap| remap.from == from).map(|remap| remap.to);
                    egui::ComboBox::from_id_salt("key job").selected_text(now.map_or("Its usual key".to_string(), job)).height(320.0).show_ui(ui, |ui| {
                        if ui.selectable_label(now.is_none(), "Its usual key").clicked() {
                            wanted = with(&wanted, from, None);
                        }
                        if ui.selectable_label(now == Some(0), "Nothing").clicked() {
                            wanted = with(&wanted, from, Some(0));
                        }
                        for (to, name) in choices() {
                            if to != from && ui.selectable_label(now == Some(to), name).clicked() {
                                wanted = with(&wanted, from, Some(to));
                            }
                        }
                    });
                });
            }
            Some((key, None)) => {
                ui.label(RichText::new(format!("{} is built into the keyboard and can't be changed.", full_name(key))).color(l.dim));
            }
            None => {
                ui.label(RichText::new("Click a key to change what it does.").color(l.dim));
            }
        }
        for remap in wanted.clone() {
            ui.horizontal(|ui| {
                ui.label(format!("{} → {}", name_of(remap.from), job(remap.to)));
                if ui.push_id(remap.from, |ui| ui.button("Remove")).inner.clicked() {
                    wanted = with(&wanted, remap.from, None);
                }
            });
        }
        if wanted != saved {
            ui.horizontal(|ui| {
                if ui.button("Apply").clicked() {
                    match crate::remaps::ask(&wanted) {
                        Ok(()) => {
                            crate::remaps::note(&self.dir, &wanted);
                            crate::changes::said("key-remaps", serde_json::json!({"all": crate::remaps::told(&saved)}), serde_json::json!({"all": crate::remaps::told(&wanted)}));
                            self.remaps_saved = Ok(wanted.clone());
                            self.remaps_note = Some("Saved. Sign out or restart Windows to use the change.".to_string());
                        }
                        Err(why) => self.remaps_note = Some(why),
                    }
                }
                if ui.button("Cancel").clicked() {
                    wanted = saved.clone();
                }
            });
        }
        if let Some(note) = &self.remaps_note {
            ui.label(RichText::new(note).color(l.second));
        }
        ui.label(RichText::new("Works on every keyboard, even when Breakerbox is closed. Changes start after you sign out or restart.").color(l.dim));
        self.remaps_wanted = (wanted != *self.remaps_saved.as_ref().unwrap_or(&saved)).then_some(wanted);
    }

    /// The keyboard: its lights' switch, a picture of it to pick keys
    /// on, and the color of the picked keys (or of the whole keyboard).
    fn keyboard_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        use breakerbox_keyboard::layout::{K70_PRO as KEYS, SIZE, key_at, keys_touched};
        use breakerbox_keyboard::remap::code;
        // The K70 has its lights here; any other keyboard has the keys alone.
        let own_page = self.keyboard_here(&self.cooling.lighting);
        // Another keyboard is drawn with the keys every keyboard has.
        let there = |key: &&breakerbox_keyboard::layout::Key| own_page || code(key.light).is_some();
        let key_at = |x: f32, y: f32| key_at(x, y).filter(there);
        let keyboard = self.cooling.keyboard.clone().filter(|_| own_page).unwrap_or(StripLights { state: MemoryState::Off });
        if let MemoryState::HeldBy(app) = &keyboard.state {
            close_offer(ui, l, app, &self.closing);
        }
        let mut lights = self.keys_lights.clone().unwrap_or_else(|| self.cooling.lighting.clone());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.keypad_tile(ui, l) {
                ui.add_space(14.0);
            }
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().floor());
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.label(RichText::new(if own_page { "K70 RGB PRO" } else { "Your keyboard" }).font(look::heading(l.text_size * 1.2)));
                    if own_page {
                        tick_box(ui, &mut lights.keyboard, "Lights");
                        let trouble = matches!(keyboard.state, MemoryState::NotFound | MemoryState::Problem(_));
                        ui.label(RichText::new(keyboard_says(&keyboard, lights.keyboard)).color(if trouble { l.second } else { l.dim }));
                    }
                    let lit = own_page && lights.keyboard;
                    let remaps = self.remaps_wanted.clone().or_else(|| self.remaps_saved.clone().ok()).unwrap_or_default();
                    // The picture: as wide as there is room for.
                    let unit = (ui.available_width() / SIZE.0).clamp(18.0, 62.0).floor();
                    let (frame, response) = ui.allocate_exact_size(Vec2::new(unit * SIZE.0, unit * SIZE.1), egui::Sense::click_and_drag());
                    let place = |at: egui::Pos2| ((at.x - frame.min.x) / unit, (at.y - frame.min.y) / unit);
                    let pointer = response.interact_pointer_pos();
                    // A click picks a key or lets it go. A drag picks every
                    // key its box touches: in place of what was picked, or
                    // on top of it with Ctrl or Shift held.
                    if response.clicked()
                        && let Some(key) = pointer.and_then(|at| key_at(place(at).0, place(at).1))
                        && !self.keys_picked.remove(&key.light)
                    {
                        self.keys_picked.insert(key.light);
                    }
                    if response.drag_started() {
                        let adding = ui.input(|input| input.modifiers.ctrl || input.modifiers.shift || input.modifiers.command);
                        let from = ui.input(|input| input.pointer.press_origin()).or(pointer);
                        self.keys_drag = from.map(|from| (from, if adding { self.keys_picked.clone() } else { Default::default() }));
                    }
                    let mut dragged_box = None;
                    if response.dragged()
                        && let (Some((from, before)), Some(to)) = (&self.keys_drag, pointer)
                    {
                        self.keys_picked = before.iter().copied().chain(keys_touched(place(*from), place(to))).collect();
                        dragged_box = Some(egui::Rect::from_two_pos(*from, to));
                    }
                    if response.drag_stopped() {
                        self.keys_drag = None;
                    }
                    let hovered = response.hover_pos().filter(|_| dragged_box.is_none()).and_then(|at| key_at(place(at).0, place(at).1));
                    // The layers as they are this moment, so the picture shows what the keys will.
                    let layers = crate::engine::layers_of(&lights);
                    let moment = ui.input(|input| input.time) as f32;
                    if lit && breakerbox_cooling::layers::moving(&layers) {
                        lively(ui.ctx(), Duration::from_millis(33));
                    }
                    for key in KEYS.iter().filter(there) {
                        let at = egui::Rect::from_min_size(frame.min + Vec2::new(key.x, key.y) * unit, Vec2::new(key.wide, key.high) * unit).shrink(2.0);
                        // Unlit, the keys are plain.
                        let [r, g, b] = if lit { key_shown(&lights, &layers, key, moment) } else { [l.raised.r(), l.raised.g(), l.raised.b()] };
                        ui.painter().rect_filled(at, look::radius(5.0), Color32::from_rgb(r, g, b));
                        // A key that does another key's job is marked.
                        if code(key.light).is_some_and(|code| remaps.iter().any(|remap| remap.from == code)) {
                            ui.painter().circle_filled(at.right_top() + Vec2::new(-6.0, 6.0), 3.0, l.accent);
                        }
                        if self.keys_picked.contains(&key.light) {
                            ui.painter().rect_stroke(at.expand(1.0), look::radius(6.0), egui::Stroke::new(2.5_f32, l.accent), egui::StrokeKind::Outside);
                        } else if hovered.is_some_and(|hovered| hovered.light == key.light) {
                            ui.painter().rect_stroke(at, look::radius(5.0), egui::Stroke::new(1.5_f32, l.dim), egui::StrokeKind::Inside);
                        }
                        // The legend, dark on a light key and light on a dark
                        // one, smaller on a small key.
                        if unit >= 26.0 {
                            let ink = if u32::from(r) * 3 + u32::from(g) * 6 + u32::from(b) > 1300 { Color32::from_gray(20) } else { Color32::from_gray(235) };
                            let size = (unit * if key.wide < 1.0 { 0.24 } else { 0.3 }).max(8.0);
                            ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, key.legend(), egui::FontId::proportional(size), ink);
                        }
                    }
                    if let Some(dragged) = dragged_box {
                        ui.painter().rect_filled(dragged, look::radius(3.0), l.accent.gamma_multiply(0.12));
                        ui.painter().rect_stroke(dragged, look::radius(3.0), egui::Stroke::new(1.0_f32, l.accent), egui::StrokeKind::Inside);
                    }
                    if let Some(key) = hovered {
                        response.on_hover_text_at_pointer(key.name);
                    }
                    if !own_page && self.keys_picked.len() > 1 {
                        // Only one key at a time has anything to choose here.
                        self.keys_picked = self.keys_picked.iter().copied().take(1).collect();
                    }
                    let several = |ui: &mut egui::Ui| {
                        if ui.button("Pick all").clicked() {
                            self.keys_picked = KEYS.iter().map(|key| key.light).collect();
                        }
                        if ui.add_enabled(!self.keys_picked.is_empty(), egui::Button::new("Pick none")).clicked() {
                            self.keys_picked.clear();
                        }
                    };
                    if own_page {
                        ui.horizontal(several);
                    }
                    self.key_jobs(ui, l, &remaps);
                    if !own_page {
                        self.gear_lights_in(ui, l, breakerbox_gear::Kind::Keyboard, None, &mut lights);
                    }
                    if !lit {
                        return;
                    }
                    ui.add_space(4.0);
                    if self.keys_picked.is_empty() {
                        // As on the Lighting page: the keyboard goes with
                        // everything's color unless it is given its own.
                        caption(ui, l, "WHOLE KEYBOARD");
                        custom_color(ui, l, &mut lights, breakerbox_core::LIGHT_KEYBOARD);
                        if !lights.each.contains_key(breakerbox_core::LIGHT_KEYBOARD) {
                            ui.label(RichText::new("Follows the color on the Lighting page.").color(l.dim));
                        }
                        ui.label(RichText::new("Click keys, or drag over several, to give them their own color.").color(l.dim));
                    } else {
                        let count = self.keys_picked.len();
                        caption(ui, l, &if count == 1 { "1 KEY PICKED".to_string() } else { format!("{count} KEYS PICKED") });
                        let first = self.keys_picked.iter().next().copied().unwrap_or(0);
                        let mut color = key_color(&lights, first);
                        let before = color;
                        swatches(ui, l, &mut color);
                        if color != before {
                            paint_keys(&mut lights, &self.keys_picked, Some(color));
                        }
                        let any_own = self.keys_picked.iter().any(|light| lights.each.contains_key(&crate::engine::key_light(*light)));
                        if ui.add_enabled(any_own, egui::Button::new("Same as the keyboard")).clicked() {
                            paint_keys(&mut lights, &self.keys_picked, None);
                        }
                    }
                    ui.label(RichText::new("Brightness and effects are set on the Lighting page.").color(l.dim));
                });
            });
        });
        // Handed to the engine once the pointer is let go.
        if lights != self.cooling.lighting && !ui.input(|input| input.pointer.any_down()) {
            self.ask_cooling(Request::CoolingLights { lighting: lights.clone() });
        }
        self.keys_lights = (lights != self.cooling.lighting).then_some(lights);
    }

    /// What each of the mouse's buttons does, as kept in the mouse, and
    /// changing it: choices are held on the page until "Save to the
    /// mouse" writes them into the mouse's own memory.
    /// One button's setting beside the mouse's picture: its name, and a
    /// chooser for what it does.
    fn mouse_button_choice(&mut self, ui: &mut egui::Ui, l: &Look, (button, name): (usize, &str), stored: breakerbox_mouse::buttons::Job, offered: &[breakerbox_mouse::buttons::Job], open: bool) -> bool {
        let job = self.mouse_jobs.get(&button).copied().unwrap_or(stored);
        ui.spacing_mut().item_spacing.y = 4.0;
        // Its name opens the list too.
        let by_name = ui
            .horizontal(|ui| {
                let name = ui.add(egui::Label::new(RichText::new(name).size(l.text_size * 0.86).color(l.dim)).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
                // A change not yet in the mouse is marked.
                if self.mouse_jobs.contains_key(&button) {
                    ui.label(RichText::new("Not saved").size(l.text_size * 0.86).color(l.second));
                }
                name.clicked()
            })
            .inner;
        let open = open || by_name;
        // (The list's own name for itself in egui 0.33.3, which this project is held to.)
        let list = ui.make_persistent_id(("mouse button", button)).with("popup");
        let mut picked = None;
        // Its place on the drawing was clicked: the list opens as if it had been.
        // Opened on the frame after the click: a list opened during the
        // click itself takes that click for one outside it and shuts.
        let asked = ui.id().with(("open mouse button", button));
        if open {
            ui.data_mut(|data| data.insert_temp(asked, true));
            ui.ctx().request_repaint();
        } else if ui.data_mut(|data| data.remove_temp::<bool>(asked)).is_some() {
            egui::Popup::open_id(ui.ctx(), list);
        }
        egui::ComboBox::from_id_salt(("mouse button", button)).selected_text(job.says()).width(170.0).height(320.0).show_ui(ui, |ui| {
            for choice in offered {
                if ui.selectable_label(job == *choice, choice.says()).clicked() {
                    picked = Some(*choice);
                }
            }
        });
        if let Some(picked) = picked {
            if picked == stored {
                self.mouse_jobs.remove(&button);
            } else {
                self.mouse_jobs.insert(button, picked);
            }
            self.mouse_jobs_note = None;
        }
        egui::Popup::is_id_open(ui.ctx(), list)
    }

    fn mouse_buttons(&mut self, ui: &mut egui::Ui, l: &Look, now: &crate::mouse::MouseNow, asleep: bool) {
        use breakerbox_mouse::buttons::{G502_X, Job, choices, names_of};
        if now.buttons.is_empty() {
            return;
        }
        // Choices for a mouse that has since changed are let go.
        self.mouse_jobs.retain(|button, _| *button < now.buttons.len());
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(1200.0).floor());
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(RichText::new("Buttons").font(look::heading(l.text_size * 1.2)));
                // Only where Breakerbox can't do the buttons' jobs is there something to say.
                if let Some(why) = &now.live_note {
                    ui.label(RichText::new(why).color(l.second));
                }
                // The picture lights each button as it is pressed, whoever does its job.
                let down = if now.own_memory.is_some() && ui.input(|input| input.focused) {
                    lively(ui.ctx(), Duration::from_millis(40));
                    crate::mouse_live::pressed()
                } else {
                    0
                };
                let names = names_of(&now.name, now.buttons.len());
                let offered = choices();
                // Where there is room, the mouse itself, with each button
                // on a line out to its setting: the left side's to the
                // left, the rest to the right.
                let pictured = names.filter(|_| ui.available_width() >= 716.0);
                let picture = pictured.is_some();
                if let Some(names) = pictured {
                    // The drawing's places are in the G502 X's order: which button of this mouse is at each.
                    let button_at = |place: usize| names.iter().position(|name| *name == G502_X[place]).unwrap_or(place);
                    const LEFT: [usize; 6] = [9, 0, 10, 5, 4, 3];
                    const RIGHT: [usize; 5] = [1, 2, 6, 7, 8];
                    // Where each button's line ends on the drawing, as parts of its width and height.
                    const SPOTS: [(f32, f32); 11] = [(0.36, 0.22), (0.64, 0.22), (0.5, 0.15), (0.13, 0.565), (0.055, 0.505), (0.13, 0.445), (0.47, 0.24), (0.53, 0.24), (0.5, 0.365), (0.235, 0.15), (0.235, 0.25)];
                    // The part of the drawing that is each button, corner to corner: a click anywhere on it opens its setting.
                    const PARTS: [[f32; 4]; 11] = [[0.18, 0.02, 0.5, 0.43], [0.5, 0.02, 0.82, 0.43], [0.455, 0.08, 0.545, 0.2], [0.09, 0.535, 0.17, 0.595], [0.025, 0.475, 0.085, 0.535], [0.09, 0.415, 0.17, 0.475], [0.455, 0.2, 0.5, 0.28], [0.5, 0.2, 0.545, 0.28], [0.46, 0.335, 0.54, 0.395], [0.2, 0.115, 0.27, 0.185], [0.2, 0.215, 0.27, 0.285]];
                    let room = ui.available_width().round();
                    // The settings stand closer to the mouse where the card is narrow.
                    let gap = ((room - 264.0 - 380.0) / 2.0).clamp(36.0, 64.0).floor();
                    // Rows far enough apart that each name plainly belongs to the list under it.
                    let (whole, _) = ui.allocate_exact_size(Vec2::new(room, 468.0), egui::Sense::hover());
                    let mouse = egui::Rect::from_center_size(egui::pos2(whole.center().x.round(), whole.center().y.round()), Vec2::new(264.0, 388.0));
                    ui.painter().extend(mouse_drawing(mouse, l));
                    let at = |x: f32, y: f32| egui::pos2((mouse.left() + mouse.width() * x).round(), (mouse.top() + mouse.height() * y).round());
                    let part_of = |button: usize| egui::Rect::from_two_pos(at(PARTS[button][0], PARTS[button][1]), at(PARTS[button][2], PARTS[button][3]));
                    // The buttons on the drawing: the two big ones first, so the small ones lying on them win the click.
                    let mut over_part = [false; 11];
                    let mut opened = [false; 11];
                    for (button, name) in G502_X.iter().enumerate() {
                        let hit = ui.interact(part_of(button), ui.id().with(("mouse part", button)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(*name);
                        (over_part[button], opened[button]) = (hit.hovered(), hit.clicked());
                    }
                    // Where each setting sits, and the line from it to its button: the left side's to the left, the rest to the right.
                    let mut rows: Vec<(usize, egui::Rect, egui::Pos2, egui::Pos2)> = Vec::new();
                    for (right, side) in [(false, &LEFT[..]), (true, &RIGHT[..])] {
                        for (row, button) in side.iter().copied().enumerate() {
                            let left = if right { mouse.right() + gap } else { mouse.left() - gap - 190.0 };
                            let area = egui::Rect::from_min_size(egui::pos2(left.round(), (whole.top() + 2.0 + row as f32 * 78.0).round()), Vec2::new(190.0, 62.0));
                            let from = egui::pos2(if right { area.left() - 8.0 } else { area.right() + 8.0 }, area.top() + 44.0);
                            rows.push((button, area, from, at(SPOTS[button].0, SPOTS[button].1)));
                        }
                    }
                    // A line can be clicked as well, where no button of the drawing is under the pointer: the nearest one within reach.
                    let pointer = ui.input(|input| input.pointer.hover_pos()).filter(|at| whole.contains(*at) && !over_part.iter().any(|over| *over));
                    let near = pointer.and_then(|at| {
                        rows.iter()
                            .map(|(button, _, from, spot)| {
                                let along = *spot - *from;
                                let part = ((at - *from).dot(along) / along.length_sq().max(1.0)).clamp(0.0, 1.0);
                                (*button, (*from + along * part).distance(at))
                            })
                            .filter(|(_, far)| *far <= 6.0)
                            .min_by(|one, other| one.1.total_cmp(&other.1))
                            .map(|(button, _)| button)
                    });
                    if let Some(button) = near {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        if ui.input(|input| input.pointer.primary_clicked()) {
                            opened[button] = true;
                        }
                    }
                    for (button, area, from, spot) in rows {
                        // Lit while the pointer is on its button, its line or its setting, and while its list is open.
                        let listed = egui::Id::new(("mouse setting open", button));
                        let held = ui.data(|data| data.get_temp::<bool>(listed)).unwrap_or(false);
                        let lit = ui.ctx().animate_bool_with_time(ui.id().with(("mouse spot", button)), held || down & (1 << button_at(button)) != 0 || over_part[button] || near == Some(button) || ui.rect_contains_pointer(area.expand(4.0)), 0.12);
                        let colour = l.dim.gamma_multiply(0.45).lerp_to_gamma(l.accent, lit);
                        if lit > 0.0 {
                            // The button itself lights up on the drawing.
                            let round = match button {
                                0 => egui::CornerRadius { nw: 80, ne: 0, sw: 0, se: 0 },
                                1 => egui::CornerRadius { nw: 0, ne: 80, sw: 0, se: 0 },
                                _ => egui::CornerRadius::same(4),
                            };
                            ui.painter().rect_filled(part_of(button), round, l.accent.gamma_multiply(0.24 * lit));
                        }
                        ui.painter().line_segment([from, spot], egui::Stroke::new(1.0 + lit, colour));
                        ui.painter().circle_filled(spot, 4.0 + 2.0 * lit, colour);
                        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area).layout(Layout::top_down(Align::Min)));
                        let open = self.mouse_button_choice(&mut inside, l, (button_at(button), G502_X[button]), now.buttons[button_at(button)], &offered, opened[button]);
                        ui.data_mut(|data| data.insert_temp(listed, open));
                    }
                }
                for (button, stored) in now.buttons.iter().enumerate().filter(|_| !picture) {
                    let job = self.mouse_jobs.get(&button).copied().unwrap_or(*stored);
                    ui.horizontal(|ui| {
                        let name = names.map_or_else(|| format!("Button {}", button + 1), |names| names[button].to_string());
                        ui.label(name);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut picked = None;
                            egui::ComboBox::from_id_salt(("mouse button", button)).selected_text(job.says()).width(170.0).height(320.0).show_ui(ui, |ui| {
                                for choice in &offered {
                                    if ui.selectable_label(job == *choice, choice.says()).clicked() {
                                        picked = Some(*choice);
                                    }
                                }
                            });
                            if let Some(picked) = picked {
                                if picked == *stored {
                                    self.mouse_jobs.remove(&button);
                                } else {
                                    self.mouse_jobs.insert(button, picked);
                                }
                                self.mouse_jobs_note = None;
                            }
                            // A change not yet in the mouse is marked.
                            if self.mouse_jobs.contains_key(&button) {
                                ui.label(RichText::new("Not saved").color(l.second));
                            }
                        });
                    });
                }
                if !self.mouse_jobs.is_empty() {
                    let left_click_stays = now.buttons.iter().enumerate().any(|(button, stored)| self.mouse_jobs.get(&button).copied().unwrap_or(*stored) == Job::Click(1));
                    ui.horizontal(|ui| {
                        if ui.add_enabled(left_click_stays && !asleep, egui::Button::new("Save to the mouse")).clicked() {
                            let told = |job: &dyn Fn(usize, Job) -> Job| serde_json::Value::Object(self.mouse_jobs.iter().filter(|(button, _)| **button < now.buttons.len()).map(|(button, new)| (format!("button {}", button + 1), serde_json::json!(job(*button, *new).bytes()))).collect());
                            crate::changes::said("mouse-memory", told(&|button, _| now.buttons[button]), told(&|_, new| new));
                            self.mice.set_buttons(self.mouse_jobs.iter().map(|(button, job)| (*button, *job)).collect());
                            self.mouse_jobs.clear();
                            self.mouse_jobs_note = Some(Instant::now());
                        }
                        if ui.button("Cancel").clicked() {
                            self.mouse_jobs.clear();
                        }
                    });
                    if !left_click_stays {
                        ui.label(RichText::new("One button has to stay Left click.").color(l.second));
                    }
                }
                // What the mouse said to the last save, once it has answered.
                if let (Some(note), Some(_)) = (&now.buttons_note, self.mouse_jobs_note) {
                    ui.label(RichText::new(note).color(if note == crate::mouse::SAVED { l.dim } else { l.second }));
                }
                ui.label(RichText::new(if now.own_memory == Some(false) { "These work while Breakerbox is running. When Breakerbox closes, the mouse goes back to what is saved in its memory." } else { "Saved in the mouse, so they work on any PC, even without Breakerbox." }).color(l.dim));
            });
        });
    }

    /// For a mouse Breakerbox has no way into: what Windows itself can set for it.
    fn any_mouse(&mut self, ui: &mut egui::Ui, l: &Look) {
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(560.0).floor());
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.label(RichText::new("Your mouse").font(look::heading(l.text_size * 1.2)));
                let was = crate::platform::pointer();
                let held = ui.id().with("pointer being set");
                // A slider being dragged is set once it is let go of.
                let mut now = ui.data(|data| data.get_temp(held)).unwrap_or(was);
                ui.spacing_mut().slider_width = 260.0;
                ui.add(egui::Slider::new(&mut now.speed, 1..=20).text("Pointer speed"));
                ui.add(egui::Slider::new(&mut now.lines, 1..=20).text("Lines per scroll"));
                tick_box(ui, &mut now.precision, "Enhance pointer precision").on_hover_text("The pointer goes further the faster you move. Most people turn this off for games.");
                tick_box(ui, &mut now.swapped, "Swap left and right buttons");
                if ui.input(|input| input.pointer.any_down()) {
                    ui.data_mut(|data| data.insert_temp(held, now));
                } else {
                    ui.data_mut(|data| data.remove_temp::<crate::platform::Pointer>(held));
                    if now != was && self.shots.is_none() {
                        crate::platform::set_pointer(was, now);
                    }
                }
                ui.label(RichText::new("These are Windows settings and work with any mouse. Supported mice also get speeds, profiles and button remapping here.").color(l.dim));
            });
        });
    }

    fn lit_gear(&self, kind: breakerbox_gear::Kind) -> Vec<crate::desk::Gear> {
        self.gear_sample.clone().unwrap_or_else(crate::desk::look).into_iter().filter(|one| one.kind == kind).collect()
    }

    /// The lights of a mouse or keyboard of another maker, on its own
    /// page: the same choice as on the Lighting page, which each follows
    /// unless it is given a color of its own.
    fn gear_lights(&mut self, ui: &mut egui::Ui, l: &Look, kind: breakerbox_gear::Kind, only: Option<&str>) {
        let mut lights = self.keys_lights.clone().unwrap_or_else(|| self.cooling.lighting.clone());
        self.gear_lights_in(ui, l, kind, only, &mut lights);
        // Handed to the engine once the pointer is let go.
        if lights != self.cooling.lighting && !ui.input(|input| input.pointer.any_down()) {
            self.ask_cooling(Request::CoolingLights { lighting: lights.clone() });
        }
        self.keys_lights = (lights != self.cooling.lighting).then_some(lights);
        if let Some(one) = self.lit_gear(kind).into_iter().find(|one| one.can_try && one.held_by.is_none() && only.is_none_or(|only| one.key == only || one.name == only)) {
            self.light_test(ui, l, &one);
        }
    }

    /// For a mouse that takes colors and doesn't show them: each known way
    /// in a color of its own, until the user sees one.
    fn light_test(&mut self, ui: &mut egui::Ui, l: &Look, one: &crate::desk::Gear) {
        use breakerbox_gear::logitech::ZONE_WAYS;
        let live = self.shots.is_none() && self.gear_sample.is_none();
        let testing = self.light_test.clone().filter(|(key, ..)| *key == one.key);
        // The page's own mouse: some ways need its on-board memory on, or off.
        let main = one.name == self.mouse_now.name;
        let memory = self.mouse_now.own_memory.filter(|_| main);
        let begin = |panel: &mut Panel, way: usize, was: Option<bool>| {
            if memory.is_some_and(|on| on != ZONE_WAYS[way].own_memory) {
                panel.mice.set_own_memory(ZONE_WAYS[way].own_memory);
                panel.mouse_now.own_memory = Some(ZONE_WAYS[way].own_memory);
            }
            if live {
                crate::desk::try_way(&one.key, Some(way));
            }
            panel.light_test = Some((one.key.clone(), way, was));
            panel.light_tested = None;
        };
        let Some((_, way, was)) = testing else {
            if ui.button("Color not showing?").on_hover_text("Tries other ways to light this mouse, one color at a time.").clicked() {
                begin(self, 0, memory);
            }
            match &self.light_tested {
                Some((key, Some(way))) if *key == one.key => {
                    ui.label(RichText::new(if ZONE_WAYS[*way].own_memory { "Found one that works. Your color is set that way from now on. Keep On-board memory on for it." } else { "Found one that works. Your color is set that way from now on." }).color(l.dim));
                }
                Some((key, None)) if *key == one.key => {
                    ui.label(RichText::new("None of the colors showed. The results are in Copy PC details on the About page.").color(l.second));
                }
                _ => {}
            }
            return;
        };
        if live {
            crate::desk::still_trying(&one.key, way);
            ui.ctx().request_repaint_after(Duration::from_secs(2));
        }
        let how = &ZONE_WAYS[way];
        ui.label(RichText::new(format!("Test {} of {}. Give each color about 5 seconds.", way + 1, ZONE_WAYS.len())).color(l.dim));
        ui.label(if how.fades { format!("Is the light on the mouse {}, fading in and out?", how.named) } else { format!("Is the light on the mouse {}?", how.named) });
        let (mut ended, mut seen) = (false, None);
        ui.horizontal(|ui| {
            if ui.button("Yes").clicked() {
                (ended, seen) = (true, Some(way));
            }
            if ui.button("No").clicked() {
                if way + 1 < ZONE_WAYS.len() {
                    begin(self, way + 1, was);
                } else {
                    ended = true;
                }
            }
            if ui.button("Stop").clicked() {
                ended = true;
                self.light_test = None;
            }
        });
        if !ended {
            return;
        }
        // (Stopped early says nothing about the ways.)
        self.light_tested = self.light_test.take().map(|_| (one.key.clone(), seen));
        if live {
            match seen {
                Some(way) => crate::desk::use_way(&one.key, way),
                None => crate::desk::try_way(&one.key, None),
            }
        }
        if seen.is_none()
            && let (Some(was), Some(on)) = (was, memory)
            && was != on
        {
            self.mice.set_own_memory(was);
            self.mouse_now.own_memory = Some(was);
        }
    }

    fn gear_lights_in(&self, ui: &mut egui::Ui, l: &Look, kind: breakerbox_gear::Kind, only: Option<&str>, lights: &mut Lighting) {
        // (One alone, by its key or its name.)
        let gear: Vec<crate::desk::Gear> = self.lit_gear(kind).into_iter().filter(|one| only.is_none_or(|only| one.key == only || one.name == only)).collect();
        if gear.is_empty() {
            return;
        }
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.add_space(4.0);
        caption(ui, l, "LIGHTS");
        for one in &gear {
            if gear.len() > 1 {
                ui.label(&one.name);
            }
            if let Some(trouble) = &one.says {
                ui.label(RichText::new(trouble).color(l.second));
            }
            custom_color(ui, l, lights, &one.key);
            if !lights.each.contains_key(&one.key) {
                ui.label(RichText::new(if one.moves { "Follows the color and effect on the Lighting page." } else { "Follows the color on the Lighting page." }).color(l.dim));
            }
        }
        // (Said already by every one that follows.)
        if gear.iter().all(|one| lights.each.contains_key(&one.key)) {
            ui.label(RichText::new("Brightness and effects are set on the Lighting page.").color(l.dim));
        }
    }

    fn mouse_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        use crate::mouse::{MouseState, rate_label};
        let now = self.mouse_now.clone();
        // A mouse seen before stays on the page while it sleeps.
        let asleep = now.state == MouseState::Asleep;
        let says = match &now.state {
            MouseState::Here => None,
            MouseState::Asleep if !now.name.is_empty() => None,
            MouseState::Looking => Some("Looking for a mouse…".to_string()),
            MouseState::NotFound => Some(String::new()),
            MouseState::Asleep => Some("The mouse isn't responding. Move the mouse or turn it on.".to_string()),
            MouseState::HeldBy(app) => Some(format!("Paused while {app} is running.")),
        };
        if let Some(says) = says {
            if now.state == MouseState::NotFound {
                self.any_mouse(ui, l);
                return;
            }
            empty_picture(ui, l, Kind::Mouse);
            ui.label(RichText::new(says).color(l.dim));
            if let MouseState::HeldBy(app) = &now.state {
                close_offer(ui, l, app, &self.closing);
            }
            return;
        }
        self.mouse_dpi = self.mouse_dpi.filter(|(_, at)| at.elapsed() < Duration::from_millis(1500));
        let mut dpi_asked = None;
        let mut speeds_asked = None;
        let mut profile_asked = None;
        let mut profiles_asked: Option<crate::mouse::ProfileChange> = None;
        // What would undo it, where it can be undone.
        let mut rate_asked = None;
        let mut memory_asked = None;
        // With room for both, the buttons sit to the right of the
        // settings and take the rest of the window; without, under them.
        // A mouse with a picture needs more room for it: under that, its buttons go below with the picture.
        let pictured = breakerbox_mouse::buttons::names_of(&now.name, now.buttons.len()).is_some();
        let beside = !now.buttons.is_empty() && ui.available_width() >= if pictured { 1410.0 } else { 1100.0 };
        // The settings take what they need; narrower where the window is.
        let settings_wide = if ui.available_width() >= 1440.0 { 560.0 } else { 600.0 };
        let layout = if beside { Layout::left_to_right(Align::Min) } else { Layout::top_down(Align::Min) };
        ui.with_layout(layout, |ui| {
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(if beside { settings_wide } else { ui.available_width().min(1200.0).floor() });
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&now.name).font(look::heading(l.text_size * 1.2)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if asleep {
                            ui.label(RichText::new("Asleep").color(l.dim));
                        } else if let Some((percent, charging)) = now.battery {
                            let battery = if charging { format!("Battery {percent} % · charging") } else { format!("Battery {percent} %") };
                            ui.label(RichText::new(battery).color(l.dim));
                        }
                    });
                });
                if let (Some(read), Some((lowest, highest, step))) = (now.dpi, now.range) {
                    let mut dpi = self.mouse_dpi.map_or(read, |(dpi, _)| dpi);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        row_name(ui, "Pointer speed");
                        ui.spacing_mut().slider_width = (ui.available_width() - 420.0).clamp(140.0, 360.0).round();
                        let field = ui.add(egui::Slider::new(&mut dpi, lowest..=highest).step_by(f64::from(step.max(1))).logarithmic(true).suffix(" DPI"));
                        // Sent when let go of, not at every value on the way.
                        if field.changed() {
                            self.mouse_dpi = Some((dpi, Instant::now()));
                        }
                        if (field.drag_stopped() || field.lost_focus()) && dpi != read {
                            dpi_asked = Some(dpi);
                        }
                        for choice in [400u16, 800, 1600, 3200] {
                            if (lowest..=highest).contains(&choice) && ui.selectable_label(dpi == choice, choice.to_string()).clicked() {
                                dpi_asked = Some(choice);
                            }
                        }
                    });
                }
                if let Some(rate) = now.rate.filter(|_| now.rates.len() > 1) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        row_name(ui, "Report rate").on_hover_text("How often the mouse tells the PC where it is. Higher feels smoother.");
                        for choice in &now.rates {
                            if ui.selectable_label(rate == *choice, rate_label(*choice)).clicked() && rate != *choice {
                                rate_asked = Some(*choice);
                            }
                        }
                    });
                }
                if let Some(own) = now.own_memory {
                    let mut on = own;
                    // What it means is said when the pointer rests on it, not in a line of its own.
                    if ui.add_enabled_ui(!asleep, |ui| tick_box(ui, &mut on, "On-board memory")).inner.on_hover_text("On: your buttons are saved in the mouse and work on any PC. Off: Breakerbox handles the buttons while it's running, which some games may ignore.").changed() {
                        memory_asked = Some(on);
                    }
                }
                if asleep {
                    ui.label(RichText::new("The mouse is asleep. Your changes apply when it wakes up.").color(l.dim));
                }
                // The profiles stored in the mouse, where it has more than one.
                if !now.profiles.is_empty() && now.own_memory.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        row_name(ui, "Profile");
                        for (sector, name) in &now.profiles {
                            let chip = ui.add_enabled(!asleep, egui::Button::selectable(now.profile == Some(*sector), name.as_str()));
                            if chip.clicked() && now.profile != Some(*sector) {
                                profile_asked = Some(*sector);
                            }
                            // A right-click: another name, or off the mouse.
                            let mut menu = |ui: &mut egui::Ui| {
                                let typing = ui.id().with(("mouse profile name", *sector));
                                let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_else(|| name.clone());
                                ui.horizontal(|ui| {
                                    type_box(ui, egui::TextEdit::singleline(&mut typed).desired_width(150.0).char_limit(24));
                                    if ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Rename")).clicked() {
                                        profiles_asked = Some(crate::mouse::ProfileChange::Rename(*sector, typed.trim().to_string()));
                                        ui.close();
                                    }
                                });
                                ui.data_mut(|data| data.insert_temp(typing, typed));
                                let in_use = now.profile == Some(*sector);
                                if ui.add_enabled(!in_use && now.profiles.len() > 1, egui::Button::new("Remove")).on_disabled_hover_text(if in_use { "This profile is in use. Switch to another one first." } else { "The mouse needs at least one profile." }).clicked() {
                                    profiles_asked = Some(crate::mouse::ProfileChange::Remove(*sector));
                                    ui.close();
                                }
                            };
                            staying_context(&chip, &mut menu);
                        }
                        // One more, where the mouse has room: a copy of the one in use under a new name.
                        // (On the next line where this one is full: on its own it would squeeze itself.)
                        if ui.available_size_before_wrap().x < 110.0 {
                            ui.end_row();
                        }
                        ui.add_enabled_ui(!asleep && now.profiles_room, |ui| {
                            staying_menu(ui, "+ Profile", |ui| {
                                let typing = ui.id().with("new mouse profile");
                                let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_default();
                                ui.horizontal(|ui| {
                                    let field = type_box(ui, egui::TextEdit::singleline(&mut typed).hint_text(RichText::new("Name").weak()).desired_width(150.0).char_limit(24));
                                    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                                    if (ui.add_enabled(!typed.trim().is_empty(), egui::Button::new("Add")).clicked() || entered) && !typed.trim().is_empty() {
                                        profiles_asked = Some(crate::mouse::ProfileChange::Make(std::mem::take(&mut typed).trim().to_string()));
                                        ui.close();
                                    }
                                });
                                ui.data_mut(|data| data.insert_temp(typing, typed));
                                ui.label(RichText::new("Starts as a copy of the current profile.").color(l.dim));
                            })
                            .on_disabled_hover_text("The mouse is full. Remove a profile first.");
                        });
                    });
                    ui.label(RichText::new("Each profile has its own buttons and speeds. Right-click a profile to rename or remove it.").color(l.dim));
                    if let Some(note) = &now.profiles_note {
                        ui.label(RichText::new(note).color(if note == crate::mouse::SAVED { l.dim } else { l.second }));
                    }
                }
                // The five speeds in the mouse's own memory, which its DPI buttons step through.
                if let (Some(stored), Some(range), Some(_)) = (now.speeds, now.range, now.own_memory) {
                    let mut speeds = self.mouse_speeds.unwrap_or(stored);
                    ui.add_space(4.0);
                    caption(ui, l, "SPEEDS STORED IN THE MOUSE");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (place, dpi) in speeds.dpi.iter_mut().enumerate() {
                            let field = egui::DragValue::new(dpi).range(0..=range.1).speed(f64::from(range.2.max(1))).custom_formatter(|value, _| if value < 1.0 { "Off".to_string() } else { format!("{value:.0}") });
                            ui.push_id(("stored speed", place), |ui| ui.add_enabled(!asleep, field));
                        }
                    });
                    for dpi in speeds.dpi.iter_mut().filter(|dpi| **dpi != 0) {
                        *dpi = breakerbox_mouse::mind::snap(*dpi, range);
                    }
                    let set: Vec<u8> = (0..5u8).filter(|place| speeds.dpi[usize::from(*place)] != 0).collect();
                    for (label, shift) in [("Normal speed", false), ("While DPI shift is held", true)] {
                        ui.push_id(("stored speed role", shift), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                row_name(ui, label);
                                let chosen = if shift { &mut speeds.shift } else { &mut speeds.usual };
                                for place in &set {
                                    if ui.selectable_label(*chosen == *place, speeds.dpi[usize::from(*place)].to_string()).clicked() {
                                        *chosen = *place;
                                    }
                                }
                            });
                        });
                    }
                    let changed = speeds != stored;
                    let fits = set.contains(&speeds.usual) && set.contains(&speeds.shift);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        if ui.add_enabled(changed && fits && !asleep, egui::Button::new("Save to mouse")).clicked() {
                            speeds_asked = Some(speeds);
                        }
                        if changed && ui.button("Undo").clicked() {
                            speeds = stored;
                        }
                        if !fits {
                            ui.label(RichText::new("Pick a normal speed and a DPI shift speed from the ones above.").color(l.second));
                        } else if let Some(said) = now.speeds_note.as_ref().filter(|said| !changed || said.as_str() != crate::mouse::SAVED) {
                            ui.label(RichText::new(said).color(l.dim));
                        }
                    });
                    ui.label(RichText::new("Buttons set to DPI up, DPI down or DPI cycle step through these speeds.").color(l.dim));
                    self.mouse_speeds = (speeds != stored).then_some(speeds);
                }
                self.gear_lights(ui, l, breakerbox_gear::Kind::Mouse, Some(&now.name));
            });
        });
        if let Some(speeds) = speeds_asked {
            let told = |speeds: &breakerbox_mouse::buttons::Speeds| serde_json::json!({"speeds": speeds.dpi.iter().copied().chain([u16::from(speeds.usual), u16::from(speeds.shift)]).collect::<Vec<_>>()});
            if let Some(was) = &now.speeds {
                crate::changes::said("mouse-memory", told(was), told(&speeds));
            }
            self.mice.set_speeds(speeds);
        }
        if let Some(sector) = profile_asked {
            // What was being changed belonged to the other profile.
            self.mouse_speeds = None;
            self.mouse_jobs.clear();
            if let Some(was) = now.profile {
                crate::changes::said("mouse-memory", serde_json::json!({"profile": was}), serde_json::json!({"profile": sector}));
            }
            self.mice.set_profile(sector);
        }
        if let Some(change) = profiles_asked {
            {
                use crate::mouse::ProfileChange::{Make, PutBack, Remove, Rename};
                let name_of = |sector: u16| now.profiles.iter().find(|(has, _)| *has == sector).map(|(_, name)| name.clone());
                let (sector, after) = match &change {
                    // A new one goes to a place only the mouse knows: removing it is on its menu.
                    Make(_) => (None, None),
                    Rename(sector, name) | PutBack(sector, name) => (Some(*sector), Some(name.clone())),
                    Remove(sector) => (Some(*sector), None),
                };
                if let Some(sector) = sector {
                    crate::changes::said("mouse-profiles", serde_json::json!({sector.to_string(): name_of(sector)}), serde_json::json!({sector.to_string(): after}));
                }
            }
            self.mouse_speeds = None;
            self.mouse_jobs.clear();
            self.mice.change_profiles(change);
        }
        if let Some(dpi) = dpi_asked {
            let dpi = now.range.map_or(dpi, |range| breakerbox_mouse::mind::snap(dpi, range));
            self.mouse_dpi = Some((dpi, Instant::now()));
            if let Some(was) = now.dpi {
                crate::changes::first_was("mouse.json", &["dpi"], was.into());
            }
            self.mice.set_dpi(dpi);
            self.mouse_now.dpi = Some(dpi);
        }
        if let Some(rate) = rate_asked {
            if let Some(was) = now.rate {
                crate::changes::first_was("mouse.json", &["rate"], was.into());
            }
            self.mice.set_rate(rate);
            self.mouse_now.rate = Some(rate);
        }
        if let Some(on) = memory_asked {
            crate::changes::first_was("mouse.json", &["live"], (now.own_memory == Some(false)).into());
            self.mice.set_own_memory(on);
            self.mouse_now.own_memory = Some(on);
        }
        if !now.buttons.is_empty() {
            ui.add_space(if beside { 6.0 } else { 14.0 });
        }
        if now.buttons.is_empty() && now.own_memory.is_some() {
            ui.label(RichText::new("Reading the mouse's buttons…").color(l.dim));
        }
        self.mouse_buttons(ui, l, &now, asleep);
        });
    }

    /// The camera's picture, as large as the width allows and no higher than `most`.
    fn camera_view(&self, ui: &mut egui::Ui, l: &Look, most: f32) {
        match &self.camera_picture {
            Some((_, texture)) => {
                let size = texture.size_vec2();
                let room = ui.available_width().floor();
                let wide = room.min(most.max(160.0) * size.x / size.y.max(1.0)).floor();
                let high = (wide * size.y / size.x.max(1.0)).round();
                // Held back by the height, it stands in the middle.
                let shown = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((room - wide) / 2.0).round());
                        ui.add(egui::Image::new(texture).fit_to_exact_size(Vec2::new(wide, high)).corner_radius(look::radius(l.control_radius)))
                    })
                    .inner;
                if self.camera_grid {
                    let (at, line) = (shown.rect, egui::Stroke::new(1.0_f32, Color32::from_white_alpha(110)));
                    for third in [1.0_f32, 2.0] {
                        let (x, y) = ((at.left() + at.width() * third / 3.0).round(), (at.top() + at.height() * third / 3.0).round());
                        ui.painter().line_segment([egui::pos2(x, at.top()), egui::pos2(x, at.bottom())], line);
                        ui.painter().line_segment([egui::pos2(at.left(), y), egui::pos2(at.right(), y)], line);
                    }
                }
                ui.label(RichText::new(self.camera_smooth.says()).color(l.dim));
            }
            None => {
                ui.label(RichText::new("Starting the camera…").color(l.dim));
            }
        }
        ui.label(RichText::new("Other apps may not be able to use this camera while the preview is on.").color(l.dim));
    }

    /// What is done to the picture on the PC, and Breakerbox Camera. Gives
    /// back the effects where one was just changed.
    fn camera_effects_part(&self, ui: &mut egui::Ui, l: &Look) -> Option<crate::camera::Effects> {
        use crate::camera::Look as ColorLook;
        use breakerbox_camera::effects::BuiltIn;
        let mut effects = self.camera_effects.clone();
        caption(ui, l, "FOR OTHER APPS");
        ui.horizontal(|ui| {
            ui.label("Breakerbox Camera");
            ui.add_space(8.0);
            ui.add_enabled_ui(self.camera_offer_job.is_none(), |ui| {
                voice::switch(ui, l, &mut effects.offered);
            });
        });
        ui.horizontal(|ui| {
            ui.selectable_value(&mut effects.high, 720, "720p");
            ui.selectable_value(&mut effects.high, 1080, "1080p");
            ui.add_space(8.0);
            ui.selectable_value(&mut effects.per_second, 30, "30 fps");
            ui.selectable_value(&mut effects.per_second, 60, "60 fps");
        });
        let says = if self.camera_offer_job.is_some() {
            "Waiting for Windows' permission…"
        } else if effects.offered {
            "Pick Breakerbox Camera in your other apps. If you change the size or fps, pick it again there."
        } else {
            "Turn on Breakerbox Camera to use this picture, with your effects, in other apps."
        };
        ui.label(RichText::new(says).color(l.dim));
        if effects.offered {
            tick_box(ui, &mut effects.guard, "Rename your real camera").on_hover_text("Your real camera shows as \"Unfiltered camera\" in other apps, so you don't pick the wrong one by mistake. The name comes back when you turn this or Breakerbox off.");
            if let Some(says) = crate::guard::says(&crate::guard::on_raw_camera(), "unfiltered camera", "Breakerbox Camera") {
                ui.label(RichText::new(says).color(l.second));
            }
        }
        if !self.camera_offer_note.is_empty() {
            ui.label(RichText::new(&self.camera_offer_note).color(l.second));
        }
        caption(ui, l, "EFFECTS");
        ui.horizontal(|ui| {
            tick_box(ui, &mut effects.mirror, "Mirror");
            ui.add_space(8.0);
            tick_box(ui, &mut effects.flip, "Flip");
        });
        caption(ui, l, "BACKGROUND");
        let picture = !effects.background.is_empty();
        ui.horizontal(|ui| {
            if ui.selectable_label(!effects.blur && !picture, "Off").clicked() {
                (effects.blur, effects.background) = (false, String::new());
            }
            if ui.selectable_label(effects.blur && !picture, "Blur").clicked() {
                (effects.blur, effects.background) = (true, String::new());
            }
            if ui.selectable_label(picture, "Picture…").on_hover_text("Replaces your background with a picture (.png).").clicked()
                && let Some(file) = crate::platform::pick_file("Pictures", "png")
            {
                effects.background = file.to_string_lossy().to_string();
            }
            if effects.blur && !picture {
                ui.add_space(8.0);
                ui.add(egui::Slider::new(&mut effects.blur_strength, 0..=100).suffix(" %"));
            }
        });
        if picture {
            let name = std::path::Path::new(&effects.background).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Background: {name}")).color(l.dim));
                if ui.button("Choose another…").clicked()
                    && let Some(file) = crate::platform::pick_file("Pictures", "png")
                {
                    effects.background = file.to_string_lossy().to_string();
                }
            });
        }
        if let Some(why) = self.camera_blur_trouble.as_ref().filter(|_| effects.blur || picture) {
            ui.label(RichText::new(why).color(l.second));
        }
        caption(ui, l, "LOOK");
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut effects.look, ColorLook::None, "Off");
            for look in BuiltIn::ALL {
                ui.selectable_value(&mut effects.look, ColorLook::BuiltIn(look), look.name());
            }
            if let ColorLook::File(path) = &self.camera_effects.look {
                let name = std::path::Path::new(path).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "Your own".to_string());
                ui.selectable_value(&mut effects.look, ColorLook::File(path.clone()), name);
            }
            // Windows' own box for choosing a file; not in a picture run.
            if ui.button("Add your own…").clicked()
                && self.shots.is_none()
                && let Some(file) = crate::platform::pick_file("Color looks", "cube")
            {
                effects.look = ColorLook::File(file.to_string_lossy().into_owned());
            }
        });
        if effects.look != ColorLook::None {
            ui.add(egui::Slider::new(&mut effects.strength, 0..=100).suffix(" %").text("Strength"));
        }
        if !self.camera_effects_note.is_empty() {
            ui.label(RichText::new(&self.camera_effects_note).color(l.second));
        }
        (effects != self.camera_effects).then_some(effects)
    }

    /// Where pictures taken with the camera go: the user's Pictures
    /// folder; in a test run, beside the test's settings.
    fn pictures_folder(&self) -> PathBuf {
        match std::env::var_os("USERPROFILE").filter(|_| self.shots.is_none() && std::env::var_os("BREAKERBOX_SETTINGS_DIR").is_none()) {
            Some(home) => PathBuf::from(home).join("Pictures").join("Breakerbox Hub"),
            None => self.dir.join("pictures"),
        }
    }

    /// Taking a picture of what the camera shows, and the folder they go to.
    fn camera_keep(&mut self, ui: &mut egui::Ui, l: &Look) {
        ui.horizontal(|ui| {
            if ui.add_enabled(self.camera_picture.is_some() && !self.camera_take, egui::Button::new("Take a picture")).clicked() {
                (self.camera_take, self.camera_took) = (true, None);
            }
            if ui.button("Open pictures folder").clicked() {
                let folder = self.pictures_folder();
                let _ = std::fs::create_dir_all(&folder);
                open_folder(&folder);
            }
            ui.add_space(8.0);
            tick_box(ui, &mut self.camera_grid, "Grid").on_hover_text("Lines for framing. Only you see them.");
            tick_box(ui, &mut self.camera_side_hidden, "Hide settings").on_hover_text("Hides the settings and effects to make the picture bigger.");
        });
        match &self.camera_took {
            Some(Ok(file)) => {
                ui.label(RichText::new(format!("Saved as {}", file.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default())).color(l.dim));
            }
            Some(Err(why)) => {
                ui.label(RichText::new(format!("The picture couldn't be saved: {why}")).color(l.second));
            }
            None => {}
        }
    }

    fn camera_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        use crate::camera::{CamerasNow, ORDER, name_of, shown};
        // No cameras to be had (another program has them, say): nothing
        // is being shown any more.
        if self.camera_preview.is_some() && !matches!(self.cameras, CamerasNow::Found(_)) {
            self.show_camera(None);
        }
        // Adding a phone has the page to itself.
        if self.phone.open {
            self.phone_tile(ui, l);
            return;
        }
        let mut cameras = match &self.cameras {
            CamerasNow::Looking => {
                ui.label(RichText::new("Looking for cameras…").color(l.dim));
                return;
            }
            CamerasNow::Paused(app) => {
                ui.label(RichText::new(format!("Paused while {app} is running.")).color(l.second));
                close_offer(ui, l, app, &self.closing);
                return;
            }
            CamerasNow::Problem(why) => {
                ui.label(RichText::new(format!("Couldn't look for cameras: {why}")).color(l.second));
                return;
            }
            CamerasNow::Found(cameras) if cameras.is_empty() => {
                ui.label(RichText::new("No camera is connected.").color(l.dim));
                ui.add_space(10.0);
                self.phone_button(ui);
                return;
            }
            CamerasNow::Found(cameras) => cameras.clone(),
        };
        // One camera at a time: the one last used, or the first.
        let used = self.cams.effects().used;
        let at = cameras.iter().position(|camera| camera.path == used).unwrap_or(0);
        let mut picked = at;
        ui.horizontal(|ui| {
            if cameras.len() > 1 {
                ui.label("Camera");
                egui::ComboBox::from_id_salt("which camera").width(260.0).selected_text(&cameras[at].name).show_ui(ui, |ui| {
                    for (number, camera) in cameras.iter().enumerate() {
                        ui.selectable_value(&mut picked, number, &camera.name);
                    }
                });
                ui.add_space(4.0);
            }
            self.phone_button(ui);
        });
        ui.add_space(10.0);
        if cameras.len() > 1 {
            if picked != at {
                self.camera_picture_problem = None;
                self.camera_used(&cameras[picked].path);
                if self.camera_preview.is_some() {
                    self.show_camera(Some(cameras[picked].path.clone()));
                }
            }
            cameras = vec![cameras.swap_remove(picked)];
        }
        // The preview starts by itself when the page is opened, unless
        // the user switched it off the last time.
        if !self.camera_auto_shown && self.camera_preview.is_none() && let Some(first) = cameras.first() {
            self.camera_auto_shown = true;
            if self.cams.effects().preview {
                self.show_camera(Some(first.path.clone()));
            }
        }
        // The newest picture of the camera being shown.
        if let Some(path) = self.camera_preview.clone() {
            match self.cams.picture() {
                Ok(Some(picture)) if picture.path == path && self.camera_picture.as_ref().is_none_or(|(number, _)| *number != picture.number) => {
                    self.camera_smooth.drew(picture.number, std::time::Instant::now());
                    let image = egui::ColorImage::from_rgba_unmultiplied([picture.frame.width as usize, picture.frame.height as usize], &picture.frame.rgba);
                    if std::mem::take(&mut self.camera_take) {
                        self.camera_took = Some(take_picture(&self.pictures_folder(), &image));
                    }
                    match self.camera_picture.as_mut() {
                        Some((number, texture)) => {
                            texture.set(image, egui::TextureOptions::LINEAR);
                            *number = picture.number;
                        }
                        None => self.camera_picture = Some((picture.number, ui.ctx().load_texture("camera picture", image, egui::TextureOptions::LINEAR))),
                    }
                }
                Err(why) => {
                    (self.camera_preview, self.camera_picture) = (None, None);
                    self.camera_picture_problem = Some(why);
                }
                _ => {}
            }
            self.camera_blur_trouble = self.cams.blur_trouble();
            // Each new picture asks for the page to be drawn (see
            // `wake_with`); this is only for a picture that stops coming.
            if !std::mem::replace(&mut self.camera_wakes, true) {
                let ctx = ui.ctx().clone();
                self.cams.wake_with(std::sync::Arc::new(move || ctx.request_repaint()));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
        let mut show_asked: Option<Option<String>> = None;
        let mut effects_asked: Option<crate::camera::Effects> = None;
        // What was set here a moment ago stands until the camera has
        // had time to say so itself.
        self.camera_set.retain(|_, (_, _, at)| at.elapsed() < Duration::from_millis(1500));
        let mut asked: Vec<(String, breakerbox_camera::Setting, i32, bool)> = Vec::new();
        let mut extras_asked: Vec<(String, crate::camera::Extra)> = Vec::new();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for camera in &cameras {
                let showing = self.camera_preview.as_deref() == Some(camera.path.as_str());
                // With room for it, the picture sits to the right of the
                // settings and takes the rest of the window.
                let room = ui.available_width();
                let beside = showing && room >= 900.0;
                // With more still, the effects have a column of their own on
                // the other side, so everything is seen without scrolling.
                let columns = beside && room >= 1500.0;
                let page = ui.clip_rect().height();
                ui.horizontal_top(|ui| {
                if !(beside && self.camera_side_hidden) {
                show_tile(ui, l, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(if beside { 400.0 } else { (room - 38.0).min(560.0) });
                        ui.spacing_mut().item_spacing.y = 10.0;
                        ui.spacing_mut().slider_width = (ui.available_width() - 190.0).clamp(120.0, 360.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&camera.name).font(look::heading(l.text_size * 1.2)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if crate::phone::is_phone(&camera.path) {
                                    if ui.button("Remove").clicked() {
                                        crate::phone::remove(&camera.path);
                                        if showing {
                                            show_asked = Some(None);
                                        }
                                    }
                                } else if !camera.settings.is_empty() && ui.button("Reset to defaults").clicked() {
                                    for (setting, range) in &camera.settings {
                                        // With exposure left to the camera (as
                                        // a reset leaves it), brightness is how
                                        // far from the camera's own judgment the
                                        // picture is made: none, not the dark
                                        // value the camera calls usual.
                                        let usual = if *setting == breakerbox_camera::Setting::Brightness { crate::camera::EXPOSURE_AS_JUDGED } else { range.usual };
                                        asked.push((camera.path.clone(), *setting, usual, range.can_auto));
                                    }
                                }
                            });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Preview");
                            ui.add_space(8.0);
                            let mut on = showing;
                            voice::switch(ui, l, &mut on);
                            if on != showing {
                                show_asked = Some(on.then(|| camera.path.clone()));
                            }
                        });
                        if showing && !beside {
                            self.camera_keep(ui, l);
                            self.camera_view(ui, l, page * 0.5);
                            effects_asked = effects_asked.take().or(self.camera_effects_part(ui, l));
                        } else if let Some(why) = &self.camera_picture_problem {
                            ui.label(RichText::new(format!("No picture: {why}")).color(l.second));
                        }
                        let exposure_is_auto = camera.settings.iter().find(|(has, _)| *has == breakerbox_camera::Setting::Exposure).is_some_and(|(setting, range)| self.camera_set.get(&(camera.path.clone(), *setting)).map_or(range.auto, |(_, auto, _)| *auto));
                        for setting in ORDER {
                            let Some((_, range)) = camera.settings.iter().find(|(has, _)| *has == setting) else { continue };
                            let (mut value, mut auto) = self.camera_set.get(&(camera.path.clone(), setting)).map_or((range.now, range.auto), |(value, auto, _)| (*value, *auto));
                            let before = (value, auto);
                            let name = &name_of(setting).to_uppercase();
                            // While the camera sets its own exposure,
                            // its brightness setting says how much lighter
                            // or darker than that the picture is made.
                            let compensates = setting == breakerbox_camera::Setting::Brightness && exposure_is_auto;
                            caption(ui, l, if compensates { "LIGHTER OR DARKER" } else { name });
                            ui.horizontal(|ui| {
                                let slider = egui::Slider::new(&mut value, range.lowest..=range.highest).step_by(range.step.max(1) as f64).show_value(false);
                                ui.add_enabled(!auto, slider);
                                // Left to the camera, there is no value to show.
                                if !auto {
                                    let says = if compensates { crate::camera::stops(value) } else { shown(setting, value) };
                                    ui.label(RichText::new(says).color(l.dim));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if range.can_auto {
                                        let tick = tick_box(ui, &mut auto, "Auto");
                                        if setting == breakerbox_camera::Setting::Exposure {
                                            tick.on_hover_text("Untick to set the shutter speed yourself.");
                                        }
                                    }
                                    // Just this one back to how the camera starts out, where it has been changed.
                                    let usual = (if setting == breakerbox_camera::Setting::Brightness { crate::camera::EXPOSURE_AS_JUDGED } else { range.usual }, range.can_auto);
                                    if camera_changed((value, auto), usual) && ui.button("Reset").on_hover_text("Puts this one setting back to the camera's default.").clicked() {
                                        (value, auto) = usual;
                                    }
                                });
                            });
                            if (value, auto) != before {
                                asked.push((camera.path.clone(), setting, value, auto));
                            }
                        }
                        use crate::camera::Extra;
                        let choices = |ui: &mut egui::Ui, now: u8, choices: &[(u8, &str)]| -> Option<u8> {
                            let mut picked = None;
                            ui.horizontal(|ui| {
                                for (value, name) in choices {
                                    let on = now == *value;
                                    if ui.selectable_label(on, *name).clicked() && !on {
                                        picked = Some(*value);
                                    }
                                }
                            });
                            picked
                        };
                        if let Some(now) = camera.extras.metering {
                            caption(ui, l, "SET EXPOSURE FROM");
                            if let Some(value) = choices(ui, now, &[(1, "Center"), (2, "Whole picture")]) {
                                extras_asked.push((camera.path.clone(), Extra::Metering(value)));
                            }
                        }
                        if let Some(now) = camera.extras.anti_flicker {
                            caption(ui, l, "ANTI-FLICKER");
                            if let Some(value) = choices(ui, now, &[(0, "Off"), (1, "50 Hz"), (2, "60 Hz")]) {
                                extras_asked.push((camera.path.clone(), Extra::AntiFlicker(value)));
                            }
                        }
                        if let Some(mut on) = camera.extras.noise_reduction
                            && tick_box(ui, &mut on, "Noise reduction").changed()
                        {
                            extras_asked.push((camera.path.clone(), Extra::NoiseReduction(on)));
                        }
                        let says = if crate::phone::is_phone(&camera.path) { "Turn on Breakerbox Camera to use this phone in other apps. Zoom, focus and light are set in the app on the phone." } else if camera.settings.is_empty() { "This camera has no settings to change here." } else { "These are set on the camera, so other apps see them too." };
                        ui.label(RichText::new(says).color(l.dim));
                    });
                });
                }
                if beside {
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            let alone = self.camera_side_hidden;
                            let effects_beside = if columns && !alone { 400.0 + 38.0 + 14.0 } else { 0.0 };
                            ui.set_width((ui.available_width() - effects_beside).floor());
                            ui.spacing_mut().item_spacing.y = 10.0;
                            self.camera_keep(ui, l);
                            // Under it there is a line or two, or the effects.
                            self.camera_view(ui, l, if columns || alone { page - 190.0 } else { page * 0.5 });
                            if !columns && !alone {
                                effects_asked = effects_asked.take().or(self.camera_effects_part(ui, l));
                            }
                        });
                    });
                    if columns && !self.camera_side_hidden {
                        show_tile(ui, l, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width().min(400.0).floor());
                                ui.spacing_mut().item_spacing.y = 10.0;
                                ui.spacing_mut().slider_width = 110.0;
                                effects_asked = effects_asked.take().or(self.camera_effects_part(ui, l));
                            });
                        });
                    }
                }
                });
                ui.add_space(14.0);
            }
        });
        for (path, setting, value, auto) in asked {
            self.cams.set(&path, setting, value, auto);
            self.camera_set.insert((path, setting), (value, auto, Instant::now()));
        }
        // Said again every second while a picture is wanted: the cameras
        // let go when the window hasn't looked for a while (a file box
        // open over it, say), and would otherwise never be asked again.
        if show_asked.is_none()
            && let Some(path) = self.camera_preview.clone()
            && self.camera_reasked.is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            self.camera_reasked = Some(std::time::Instant::now());
            self.cams.preview(Some(&path));
        }
        if let Some(path) = show_asked {
            // On or off, it is what the page opens with next time.
            let mut effects = self.cams.effects();
            effects.preview = path.is_some();
            if let Some(path) = &path {
                effects.used = path.clone();
            }
            let _ = self.cams.set_effects(effects);
            self.camera_auto_shown = true;
            self.show_camera(path);
        }
        // Registered with Windows: now the camera can be offered.
        if let Some(done) = self.camera_offer_job.as_ref().and_then(|job| job.try_recv().ok()) {
            self.camera_offer_job = None;
            self.camera_offer_note = done.and_then(|()| crate::vcam::offer(true)).err().unwrap_or_default();
            if !self.camera_offer_note.is_empty() {
                self.camera_offered(false);
            }
        }
        if let Some(effects) = effects_asked {
            let offer = (effects.offered != self.camera_effects.offered).then_some(effects.offered);
            let reshaped = (effects.high, effects.per_second) != (self.camera_effects.high, self.camera_effects.per_second);
            // A new size or smoothness is left for Breakerbox Camera,
            // which is offered afresh so programs see it.
            if reshaped && self.shots.is_none() {
                let _ = breakerbox_vcam::feed::leave_format(effects.format());
                if offer.is_none() && crate::vcam::is_offered() {
                    let _ = crate::vcam::offer(false);
                    if let Err(why) = crate::vcam::offer(true) {
                        self.camera_offer_note = why;
                    }
                }
            }
            match self.cams.set_effects(effects.clone()) {
                Ok(()) => (self.camera_effects, self.camera_effects_note) = (effects, String::new()),
                Err(why) => self.camera_effects_note = why,
            }
            if let Some(on) = offer.filter(|_| self.shots.is_none()) {
                self.camera_offer_note.clear();
                if on && crate::vcam::registered().is_none() {
                    // The first time: Windows asks the user, so it is
                    // done off to one side.
                    let (done, job) = std::sync::mpsc::channel();
                    std::thread::spawn(move || {
                        let _ = done.send(crate::vcam::ask_register());
                    });
                    self.camera_offer_job = Some(job);
                } else if let Err(why) = crate::vcam::offer(on) {
                    self.camera_offer_note = why;
                    self.camera_offered(false);
                }
            }
        }
        for (path, extra) in extras_asked {
            self.cams.set_extra(&path, extra);
            // Shown at once; the camera's own word follows.
            if let crate::camera::CamerasNow::Found(cameras) = &mut self.cameras {
                for camera in cameras.iter_mut().filter(|camera| camera.path == path) {
                    camera.extras = camera.extras.with(extra);
                }
            }
        }
    }

    /// Home: what the PC reads down one side, and a card for each device.
    fn home_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        // The sensors in a row across the top, sharing the width; the
        // devices under them.
        // The same columns as the cards, so the two rows line up.
        let gap = 14.0;
        let room = ui.available_width();
        let columns = ((room + gap) / (250.0 + gap)).floor().max(1.0);
        let width = ((room + gap) / columns - gap).floor();
        // What is on, at a glance; each takes you to its page.
        let sound = self.micout.set();
        let fans = match &self.cooling.state {
            CoolingState::InCharge => Some("Fan control  ·  On".to_string()),
            CoolingState::Off => Some("Fan control  ·  Off".to_string()),
            CoolingState::HeldBy(app) => Some(format!("Fan control  ·  {app} is in control")),
            CoolingState::NotAnswering => Some("Fan control  ·  Not answering".to_string()),
            CoolingState::NoHub => None,
        };
        let on_raw = self.micout.look().on_raw;
        let microphone = if let Some(first) = on_raw.first() {
            format!("Microphone  ·  {} is on the unfiltered mic", crate::micout::program_shown(first))
        } else {
            let channels = match sound.channels.len() {
                _ if !sound.channels_on => "channels off".to_string(),
                1 => "1 channel".to_string(),
                count => format!("{count} channels"),
            };
            format!("Microphone  ·  {}, {channels}", if sound.on { "On" } else { "Off" })
        };
        let starting = format!("Start with Windows  ·  {}", if self.starts_with_windows { "On" } else { "Off" });
        let fans_on = match &self.cooling.state {
            CoolingState::InCharge => Some(true),
            CoolingState::Off => Some(false),
            _ => None,
        };
        let mut go = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (says, on, section) in [(fans, fans_on, Section::Cooling), (Some(microphone), on_raw.is_empty().then_some(sound.on), Section::Sound), (Some(starting), Some(self.starts_with_windows), Section::About)] {
                if let Some(says) = says
                    && status_pill(ui, l, on, &says).clicked()
                {
                    go = Some(section);
                }
            }
        });
        if let Some(section) = go {
            self.section = section;
        }
        ui.add_space(8.0);
        // With few sensors, the open tile of other makers' lighting
        // software goes beside them, so the devices start higher up.
        let beside = self.others_shown_open() && (!self.devices.is_empty() || !crate::desk::look().is_empty()) && !self.readings.is_empty() && self.readings.len() + 2 <= columns as usize;
        if beside {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let count = self.readings.len();
                ui.vertical(|ui| {
                    ui.set_width(count as f32 * (width + gap) - gap);
                    self.sensors(ui, l, width, count);
                });
                ui.vertical(|ui| {
                    caption(ui, l, "LIGHTING");
                    ui.add_space(-6.0);
                    self.others_tile(ui, l);
                });
            });
        } else {
            self.sensors(ui, l, width, columns as usize);
        }
        ui.add_space(8.0);
        self.device_cards(ui, l, beside);
    }

    /// A tile for each temperature, with a line of where it has been.
    fn sensors(&self, ui: &mut egui::Ui, l: &Look, width: f32, columns: usize) {
        caption(ui, l, "SENSORS");
        if self.readings.is_empty() {
            ui.label(RichText::new("No temperatures can be read yet.").color(l.dim));
            return;
        }
        for row in self.readings.chunks(columns.max(1)) {
          // From the top: in a row that centers, a later tile's inside
          // is centered again and the tile lands lower than the first.
          ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for reading in row {
                show_tile(ui, l, |ui| {
                    // Its name and number, and beside them where it has been.
                    ui.horizontal(|ui| {
                        ui.set_width(width - 38.0);
                        ui.set_min_height(48.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 2.0);
                            ui.label(RichText::new(reading_name(reading)).color(l.dim));
                            // The number glides to a new reading.
                            let shown = glide(ui, ("reading", &reading.id), reading.celsius);
                            ui.label(RichText::new(format!("{shown:.0} °C")).font(look::heading(l.text_size * 1.6)));
                        });
                        let (area, _) = ui.allocate_exact_size(Vec2::new((ui.available_width() - 4.0).max(10.0).floor(), 44.0), egui::Sense::hover());
                        if let Some(past) = self.past.get(&reading.id) {
                            ui.painter().add(past_line(area.shrink2(Vec2::new(0.0, 8.0)), past, l.accent));
                        }
                    });
                });
            }
          });
          ui.add_space(6.0);
        }
    }

    /// Whether other makers' lighting software is shown as an open tile
    /// (something of it is running or being changed, or the user opened it).
    fn others_shown_open(&self) -> bool {
        let settled = self.others_job.is_none() && self.others_note.is_empty() && !self.others.iter().any(|other| other.running);
        !self.others.is_empty() && !(settled && !self.others_open)
    }

    /// Other makers' lighting software: a pill by itself while all of
    /// it is stopped, the open list on a tile of its own otherwise.
    fn others_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        if self.others.is_empty() {
            return;
        }
        if self.others_shown_open() {
            ui.add_space(6.0);
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(382.0).floor());
                    self.other_software(ui, l);
                });
            });
        } else {
            self.other_software(ui, l);
        }
    }

    /// `others_above`: other makers' lighting software has already been shown, beside the sensors.
    fn device_cards(&mut self, ui: &mut egui::Ui, l: &Look, others_above: bool) {
        caption(ui, l, "DEVICES");
        // What is holding devices, said plainly (a closed iCUE isn't
        // said to be running), with the way to stop it where there is one.
        let mut held: Vec<String> = Vec::new();
        if self.devices.iter().any(|device| device.held_by.as_deref() == Some(breakerbox_devices::ICUE_SERVICE)) {
            held.push("iCUE is closed, but its background service (Corsair Service) is still controlling your Corsair devices. Stop the service here to let Breakerbox take over.".to_string());
        }
        let mut apps: Vec<&str> = self.devices.iter().filter_map(|device| device.held_by.as_deref()).filter(|app| *app != breakerbox_devices::ICUE_SERVICE).collect();
        apps.sort_unstable();
        apps.dedup();
        for app in apps {
            held.push(format!("{app} is controlling some of your devices. Close {app} to let Breakerbox take over."));
            // What only the maker's app does stops with it.
            if matches!(app, "Razer Synapse" | "G HUB" | "SteelSeries GG" | "HyperX NGENUITY" | "DS4Windows") {
                held.push(format!("Key bindings and macros you set up in {app} only work while {app} is running."));
            }
        }
        let closable: Vec<String> = self.devices.iter().filter_map(|device| device.held_by.clone()).filter(|app| crate::closing::words_of(app).is_some() && app != breakerbox_devices::ICUE_SERVICE).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        let inside = [self.cooling.memory.as_ref().and_then(|memory| match &memory.state { MemoryState::HeldBy(app) => Some(app.as_str()), _ => None }), self.cooling.card.as_ref().and_then(|card| match &card.state { CardState::HeldBy(app) => Some(app.as_str()), _ => None })];
        if let Some(watcher) = inside.iter().flatten().find_map(|app| anti_cheat_title(app)) {
            held.push(format!("{watcher} (anti-cheat) is running, so the memory's lights stay as they are until {watcher} closes. Breakerbox never stops or touches anti-cheat."));
        }
        for line in &held {
            ui.label(RichText::new(line).color(l.dim));
        }
        // Other makers' gear Breakerbox lights.
        let desk = crate::desk::look();
        let theirs = desk.iter().filter_map(|gear| gear.held_by).map(str::to_string);
        let closable: std::collections::BTreeSet<String> = closable.into_iter().chain(theirs).collect();
        for app in &closable {
            close_offer(ui, l, app, &self.closing);
        }
        if !others_above {
            self.others_tile(ui, l);
        }
        if !held.is_empty() || !self.others.is_empty() {
            ui.add_space(6.0);
        }
        // Everything Breakerbox has: what is plugged in, then what hangs
        // off the hub and what is inside the PC.
        let mut cards: Vec<HomeCard> = self
            .devices
            .iter()
            .map(|device| HomeCard {
                tag: if matches!(device.support, Support::Ready) { String::new() } else { support_label(device.support).to_string() },
                held_by: device.held_by.clone(),
                ..HomeCard::new(device.kind, device.name.clone(), format!("{} · {}", maker_label(device.maker), kind_label(device.kind)))
            })
            .collect();
        // One that is in the list already says what it is; the rest are added.
        for gear in desk {
            let listed = self.devices.iter().position(|device| gear.key == format!("gear:{:04x}:{:04x}", device.vid, device.pid));
            let card = HomeCard { held_by: gear.held_by.map(str::to_string), page: Some(Section::Lighting), picks: Some(gear.key), ..HomeCard::new(gear_kind(gear.kind), gear.name, "Lighting") };
            // A keypad is drawn as the keyboard it is listed as: its card says what it is, and that only its lights are Breakerbox's.
            let card = if ["Tartarus", "Orbweaver", "Nostromo"].iter().any(|keypad| card.name.contains(keypad)) { HomeCard { line: "Keypad · Lighting only".to_string(), ..card } } else { card };
            match listed {
                Some(place) => cards[place] = card,
                None => cards.push(card),
            }
        }
        cards.extend(inside_cards(&self.cooling));
        // A headset and controllers; one whose lights are listed already takes that card's place.
        let headset = crate::headset::look().map(|now| HomeCard { now: headset::battery_says(now.battery).map(|(says, _)| says), ..HomeCard::new(Kind::Headset, now.name, "Headset") });
        let pads = crate::pads::look().into_iter().map(|pad| {
            let (kind, line) = match pad.sort {
                crate::pads::Sort::Pad => (Kind::Controller, "Controller"),
                crate::pads::Sort::Deck(_) => (Kind::Deck, "Button deck"),
                crate::pads::Sort::Midi => (Kind::Deck, "MIDI controller"),
            };
            HomeCard { now: pad.battery, ..HomeCard::new(kind, pad.name, line) }
        });
        for card in headset.into_iter().chain(pads) {
            match cards.iter().position(|has| has.name.contains(&card.name) || card.name.contains(&has.name)) {
                Some(place) => cards[place] = HomeCard { line: format!("{} · Lighting", card.line), ..card },
                None => cards.push(card),
            }
        }
        if cards.is_empty() {
            ui.label(RichText::new("No supported devices are plugged in.").color(l.dim));
            return;
        }
        let mut go: Option<(Section, Option<String>)> = None;
        // What each kind of device is doing right now, where there is a number worth showing.
        let lights = Color32::from_rgb(self.cooling.lighting.all[0], self.cooling.lighting.all[1], self.cooling.lighting.all[2]);
        let speeds: Vec<u16> = self.cooling.fans.iter().filter(|fan| !fan.pump).filter_map(|fan| fan.rpm).collect();
        let pump = self.cooling.fans.iter().find(|fan| fan.pump).and_then(|fan| fan.rpm);
        let battery = self.mouse_now.battery;
        let mic_out = self.micout.look().running;
        let live = |kind: Kind| -> Option<String> {
            match kind {
                Kind::Fan | Kind::Hub if !speeds.is_empty() => Some(format!("{} fans · {} RPM", speeds.len(), speeds.iter().map(|rpm| u32::from(*rpm)).sum::<u32>() / speeds.len() as u32)),
                Kind::Cooler => pump.map(|rpm| format!("Pump {rpm} RPM")),
                Kind::Mat | Kind::Mouse => battery.map(|(percent, charging)| if charging { format!("Mouse {percent} % · charging") } else { format!("Mouse {percent} %") }),
                Kind::Microphone if mic_out => Some("Microphone on".to_string()),
                _ => None,
            }
        };
        // (Not for another maker's mouse: the battery is the one of the mouse on the Mouse page.)
        for card in cards.iter_mut().filter(|card| card.now.is_none() && card.line != "Lighting") {
            card.now = live(card.kind);
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let gap = 14.0;
            let room = ui.available_width();
            let columns = ((room + gap) / (250.0 + gap)).floor().max(1.0);
            let width = ((room + gap) / columns - gap).floor();
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            // Rows are laid out by hand: a set number of tiles in each.
            for row in cards.chunks(columns as usize) {
                // Room for a line or a tag only in rows where one has something to say.
                let any_tags = row.iter().any(|card| !card.tag.is_empty() || card.held_by.is_some());
                let any_live = row.iter().any(|card| card.now.is_some());
                ui.horizontal(|ui| {
                    for card in row {
                        // The light behind its drawing swells a little under the pointer.
                        let card_id = ui.id().with(("device card", &card.name));
                        let near = ui.ctx().animate_bool_with_time(card_id.with("near"), ui.ctx().read_response(card_id).is_some_and(|card| card.hovered()), 0.25);
                        let shown = tile(l).show(ui, |ui| {
                            // Each tile stacks its own lines, whatever the row
                            // around it is doing.
                            ui.vertical(|ui| {
                                ui.set_width(width - 38.0);
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                let (frame, _) = ui.allocate_exact_size(Vec2::new(width - 38.0, 96.0), egui::Sense::hover());
                                ui.painter().rect_filled(frame, look::radius(10.0), l.background);
                                // A soft light behind the drawing: the lights' own color for what is lit, the accent for the rest.
                                let glow = if matches!(card.kind, Kind::Hub | Kind::Fan | Kind::Cooler | Kind::Lights | Kind::Keyboard | Kind::Mat | Kind::Memory | Kind::Graphics) { lights } else { l.accent };
                                let middle = egui::pos2(frame.center().x.round(), frame.center().y.round());
                                let inner = ui.painter().with_clip_rect(frame.intersect(ui.clip_rect()));
                                inner.add(look::soft_light(middle, Vec2::new(150.0, 70.0) * (1.0 + 0.25 * near), glow.gamma_multiply(0.20 + 0.20 * near)));
                                ui.painter().extend(device_drawing(frame, card.kind, l));
                                ui.add_space(4.0);
                                ui.label(RichText::new(&card.name).font(look::heading(l.text_size * 1.15)));
                                // Who made it and what it is; under that, what it is doing right
                                // now where there is a number worth showing.
                                ui.label(RichText::new(&card.line).color(l.dim));
                                if any_live {
                                    ui.label(RichText::new(card.now.clone().unwrap_or_default()).color(l.accent));
                                }
                                if any_tags {
                                    // The row is kept on every tile then, so they stay the same height.
                                    ui.horizontal(|ui| {
                                        ui.set_min_height(26.0);
                                        if !card.tag.is_empty() {
                                            tag(ui, l, &card.tag, l.raised, l.text);
                                        }
                                        if let Some(app) = &card.held_by {
                                            let says = anti_cheat_title(app).map_or_else(|| format!("in use by {app}"), |watcher| format!("paused for {watcher}"));
                                            tag(ui, l, &says, l.second, l.on_accent);
                                        }
                                    });
                                }
                            });
                        });
                        // A card leads to its device's page: it lights up
                        // softly under the pointer, and a click goes there.
                        if let Some(page) = card.page {
                            let response = ui.interact(shown.response.rect, card_id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                            let lit = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.15);
                            if lit > 0.0 {
                                ui.painter().rect_stroke(shown.response.rect, look::radius(l.panel_radius), egui::Stroke::new(1.5_f32, l.accent.gamma_multiply(lit)), egui::StrokeKind::Inside);
                                // And seems to lift: a soft light under its lower edge.
                                let under = egui::Rect::from_min_max(egui::pos2(shown.response.rect.left() + 24.0, shown.response.rect.bottom()), egui::pos2(shown.response.rect.right() - 24.0, shown.response.rect.bottom() + 3.0));
                                ui.painter().rect_filled(under, look::radius(3.0), l.accent.gamma_multiply(0.25 * lit));
                            }
                            if response.clicked() {
                                go = Some((page, card.picks.clone()));
                            }
                        }
                    }
                });
            }
        });
        if let Some((page, picks)) = go {
            self.section = page;
            if page == Section::Lighting {
                (self.picked, self.arranging) = (picks, false);
            }
        }
    }

    fn look_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let room = ui.available_width().floor();
            let head = |ui: &mut egui::Ui, text: &str| {
                ui.label(RichText::new(text).font(look::heading(l.text_size * 1.2)));
                ui.add_space(6.0);
            };
            if room >= 980.0 {
                // Colors, then shape and size, then a sample of it all with the saved looks under it.
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(284.0);
                            head(ui, "Colors");
                            self.look_colors(ui);
                        });
                    });
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(400.0);
                            head(ui, "Shape and size");
                            self.look_shape(ui, l);
                        });
                    });
                    ui.vertical(|ui| {
                        let wide = (room - 322.0 - 438.0 - 28.0 - 38.0).floor();
                        show_tile(ui, l, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(wide);
                                head(ui, "Sample");
                                look_sample(ui, l);
                            });
                        });
                        ui.add_space(14.0);
                        show_tile(ui, l, |ui| {
                            ui.vertical(|ui| {
                                ui.set_width(wide);
                                head(ui, "Saved looks");
                                self.look_saved(ui, l);
                            });
                        });
                    });
                });
            } else {
                show_tile(ui, l, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        self.look_colors(ui);
                        ui.add_space(12.0);
                        self.look_shape(ui, l);
                    });
                });
                ui.add_space(14.0);
                show_tile(ui, l, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        self.look_saved(ui, l);
                    });
                });
            }
        });
    }

    /// The Look page's colors: dark or light, and each color of the window.
    fn look_colors(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("look colors").num_columns(2).spacing([28.0, 12.0]).min_col_width(120.0).show(ui, |ui| {
            ui.label("Mode");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.theme.mode, ThemeMode::Dark, "Dark");
                ui.selectable_value(&mut self.theme.mode, ThemeMode::Light, "Light");
            });
            ui.end_row();
            ui.label("Accent");
            ui.color_edit_button_srgb(&mut self.theme.accent);
            ui.end_row();
            ui.label("Second color");
            ui.color_edit_button_srgb(&mut self.theme.second);
            ui.end_row();
            let palette = self.theme.palette_mut();
            ui.label("Background");
            ui.color_edit_button_srgb(&mut palette.background);
            ui.end_row();
            ui.label("Tiles");
            ui.color_edit_button_srgb(&mut palette.surface);
            ui.end_row();
            ui.label("Text");
            ui.color_edit_button_srgb(&mut palette.text);
            ui.end_row();
        });
    }

    /// The Look page's shapes and sizes.
    fn look_shape(&mut self, ui: &mut egui::Ui, l: &Look) {
        egui::Grid::new("look shape").num_columns(2).spacing([28.0, 12.0]).min_col_width(120.0).show(ui, |ui| {
            ui.label("Tile corners");
            ui.add(egui::Slider::new(&mut self.theme.panel_radius, 0.0..=32.0).max_decimals(0));
            ui.end_row();
            ui.label("Button corners");
            ui.add(egui::Slider::new(&mut self.theme.control_radius, 0.0..=24.0).max_decimals(0));
            ui.end_row();
            ui.label("Tile opacity");
            ui.add(egui::Slider::new(&mut self.theme.glass_opacity, 0.3..=1.0).max_decimals(2).custom_formatter(as_percent).custom_parser(from_percent));
            ui.end_row();
            ui.label("Glow");
            ui.add(egui::Slider::new(&mut self.theme.glow, 0.0..=1.0).max_decimals(2).custom_formatter(as_percent).custom_parser(from_percent));
            ui.end_row();
            ui.label("Spacing");
            ui.add(egui::Slider::new(&mut self.theme.density, 0.7..=1.4).max_decimals(2).custom_formatter(as_percent).custom_parser(from_percent));
            ui.end_row();
            ui.label("Text size");
            ui.add(egui::Slider::new(&mut self.theme.text_size, 11.0..=20.0).max_decimals(0));
            ui.end_row();
            ui.label("Interface size");
            let size = ui.add(egui::Slider::new(&mut self.scale_edit, 0.75..=1.75).max_decimals(2).custom_formatter(as_percent).custom_parser(from_percent));
            // Applied when the slider is let go, so the window
            // doesn't resize itself under the pointer.
            if size.drag_stopped() || size.lost_focus() {
                self.theme.ui_scale = self.scale_edit;
            }
            ui.end_row();
            ui.label("Scale with the window");
            ui.horizontal(|ui| {
                voice::switch(ui, l, &mut self.theme.scale_with_window);
            });
            ui.end_row();
        });
    }

    /// Reset to default, and the looks saved under a name.
    fn look_saved(&mut self, ui: &mut egui::Ui, l: &Look) {
        if ui.button("Reset to default").clicked() {
            self.theme = ThemeSettings::default();
            self.scale_edit = self.theme.ui_scale;
            self.note.clear();
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Save this look as");
            type_box(ui, egui::TextEdit::singleline(&mut self.look_name).desired_width(180.0).hint_text(RichText::new("Name").weak()));
            if ui.button("Save").clicked() {
                let name = self.look_name.trim().to_string();
                let before = look::load_named(&self.dir, &name);
                self.note = match look::save_named(&self.dir, &name, &self.theme) {
                    Ok(()) => {
                        crate::changes::said("saved-looks", serde_json::json!({ &name: before }), serde_json::json!({ &name: self.theme }));
                        format!("Saved as \"{name}\".")
                    }
                    Err(err) => format!("That look couldn't be saved: {err}."),
                };
            }
        });
        for name in look::list_named(&self.dir) {
            ui.horizontal(|ui| {
                if ui.button("Use").clicked()
                    && let Some(theme) = look::load_named(&self.dir, &name)
                {
                    self.theme = theme;
                    self.scale_edit = theme.ui_scale;
                    self.note = format!("\"{name}\" is in use.");
                }
                ui.label(&name);
            });
        }
        if !self.note.is_empty() {
            ui.label(RichText::new(&self.note).color(l.dim));
        }
    }

    fn about_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        if self.logo.is_none()
            && let Some((rgba, width, height)) = look::logo_rgba()
        {
            let picture = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            self.logo = Some(ui.ctx().load_texture("logo", picture, egui::TextureOptions::LINEAR));
        }
        show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(logo) = &self.logo {
                    ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(96.0)));
                    ui.add_space(10.0);
                }
                ui.vertical(|ui| {
                    ui.label(RichText::new(breakerbox_core::NAME).font(look::heading(l.text_size * 2.0)));
                    ui.label(RichText::new(format!("Version {VERSION}")).color(l.dim));
                    ui.label(RichText::new("One app for all your hardware. Everything stays on this PC.").color(l.dim));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Check for updates").on_hover_text("Opens the download page in your browser, so you can see the newest version.").clicked() {
                            crate::platform::open_link(DOWNLOADS);
                        }
                        if ui.button("Copy PC details").on_hover_text("Copies a list of your devices, motherboard and fan readings, and the latest lines of the log, to paste where you're asking for help. No files or serial numbers.").clicked() {
                            ui.ctx().copy_text(crate::details::all());
                            self.details_copied = Some(Instant::now());
                        }
                    });
                    if self.details_copied.is_some_and(|at| at.elapsed() < Duration::from_secs(4)) {
                        ui.label(RichText::new("Copied. Paste the details into a message.").color(l.dim));
                        ui.ctx().request_repaint_after(Duration::from_millis(500));
                    }
                });
            });
        });
        ui.add_space(14.0);
        show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("Start with Windows");
                ui.add_space(8.0);
                let mut on = self.starts_with_windows;
                voice::switch(ui, l, &mut on);
                if on != self.starts_with_windows {
                    self.set_start_with_windows(on);
                }
            });
            ui.label(RichText::new("Breakerbox starts in the tray, next to the clock, without opening this window.").color(l.dim));
            if !self.start_note.is_empty() {
                ui.label(&self.start_note);
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Notifications");
                ui.add_space(8.0);
                let mut on = crate::notices::on();
                if voice::switch(ui, l, &mut on).clicked() {
                    crate::notices::choose(&self.dir, on);
                }
            });
            ui.label(RichText::new("Tells you when a mouse, headset or controller runs low on battery, or a part gets hotter than a warning you set.").color(l.dim));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label("Log");
                ui.add_space(8.0);
                if ui.button("Open the log").on_hover_text("Opens the log in Notepad.").clicked() {
                    crate::platform::open_text(&self.dir.join(crate::log::FILE));
                }
                if ui.button("Show in folder").clicked() {
                    open_folder(&self.dir);
                }
            });
            ui.label(RichText::new("Breakerbox writes down which devices it finds, what goes wrong and what takes too long, so a problem can be tracked down later. The log stays on this PC.").color(l.dim));
        });
        ui.add_space(14.0);
        self.changes_tile(ui, l);
        ui.add_space(14.0);
        self.backups_tile(ui, l);
        ui.add_space(14.0);
        self.drivers_tile(ui, l);
        ui.add_space(14.0);
        // Why Windows asks when Breakerbox starts.
        show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.label("Administrator permission");
            ui.label(RichText::new(if breakerbox_install::is_elevated() { "Breakerbox has permission." } else { "Breakerbox doesn't have permission, so some features won't work. Restart Breakerbox and choose Yes when Windows asks." }).color(l.dim));
            ui.label(RichText::new("Needed to read the processor's temperature, close apps from other brands, create the sound channels and camera, and remap keys.").color(l.dim));
        });
        ui.add_space(14.0);
        show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            // The Camera page is hidden without a camera: a phone is added from here then.
            if !self.has_page(Section::Camera) {
                if ui.button("Use a phone as a camera").clicked() {
                    self.phone.open = true;
                    self.section = Section::Camera;
                }
                ui.add_space(6.0);
            }
            if ui.button("Run setup again").on_hover_text("Shows what Breakerbox found and helps you turn things on.").clicked() {
                self.welcome = Some(welcome::Step::default());
            }
            ui.add_space(6.0);
            ui.label("Closing this window keeps Breakerbox running in the tray, next to the clock.");
            if ui.button("Quit Breakerbox Hub").clicked() {
                self.after.set(After::Quit);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }

    /// Picture-taking mode: ask for a picture after a few frames, save it
    /// when it arrives, and close.
    fn shots_step(&mut self, ctx: &egui::Context) {
        #[cfg(debug_assertions)]
        if let Some(film) = &mut self.film {
            film.live(&mut self.readings, &mut self.cooling, &mut self.past);
            if film.frame(ctx) {
                self.film = None;
            } else {
                return;
            }
        }
        let Some(shots) = &self.shots else { return };
        // With a pace (milliseconds) the window is drawn as often as in real use, to measure what that costs.
        static BEGAN: std::sync::OnceLock<(Instant, f64)> = std::sync::OnceLock::new();
        let pace = std::env::var("BREAKERBOX_SHOTS_PACE").ok().and_then(|pace| pace.parse::<u64>().ok());
        match pace {
            Some(pace) => ctx.request_repaint_after(Duration::from_millis(pace)),
            None => ctx.request_repaint(),
        }
        if pace.is_some() && self.frames >= 20 {
            // Who asked for this picture, counted.
            static CAUSES: std::sync::Mutex<std::collections::BTreeMap<String, u32>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
            let mut causes = CAUSES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            for cause in ctx.repaint_causes() {
                *causes.entry(cause.to_string()).or_default() += 1;
            }
            let (began, busy) = BEGAN.get_or_init(|| (Instant::now(), crate::platform::own_thread_time()));
            if self.frames + 1 == shots.after_frames {
                let (count, drawn) = crate::log::drawings();
                let _ = std::fs::write(shots.dir.join("cost.txt"), format!("{} drawings in {:.1} s; this thread was busy {:.2} s; the page's own drawing took {drawn:.2} s over {count}; asked for by {causes:?}", self.frames - 20, began.elapsed().as_secs_f64(), crate::platform::own_thread_time() - busy));
            }
        }
        if !self.shot_asked && self.frames >= shots.after_frames {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.shot_asked = true;
        }
        let picture = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(picture) = picture {
            if let Err(err) = save_png(&shots.dir.join("window.png"), &picture) {
                eprintln!("Breakerbox: the picture couldn't be saved: {err}");
            }
            self.after.set(After::Quit);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// What a fan is called: the user's name for it, or where it is.
fn fan_title(fan: &FanInfo) -> String {
    match (&fan.name, fan.pump) {
        (Some(name), _) => name.clone(),
        (None, true) => "Pump".to_string(),
        (None, false) if fan.serial.starts_with(crate::boardfans::BOARD) => format!("Motherboard fan {}", fan.channel),
        (None, false) => format!("Fan on port {}", fan.channel),
    }
}

/// Colours to choose with one click.
const SWATCHES: [(&str, [u8; 3]); 9] = [
    ("White", [255, 255, 255]),
    ("Warm white", [255, 180, 110]),
    ("Red", [255, 0, 0]),
    ("Orange", [255, 90, 0]),
    ("Yellow", [255, 200, 0]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Blue", [0, 0, 255]),
    ("Purple", [160, 0, 255]),
];

/// A rule as it starts out when a preset is set to go by something.
fn new_rule(follows: Follows) -> FanRule {
    match follows {
        Follows::Fixed(_) => FanRule { follows: Follows::Fixed(40), points: Vec::new(), steps: false },
        other => FanRule { follows: other, points: default_points(other), steps: false },
    }
}

/// What a fan can be set to go by, in the order they are offered.
const CHOICES: [Follows; 5] = [Follows::Fixed(0), Follows::Gpu, Follows::Cpu, Follows::Coolant, Follows::OwnProbe];

/// A rule's kind, whatever its steady speed is.
fn kind_of(follows: Follows) -> Follows {
    match follows {
        Follows::Fixed(_) => Follows::Fixed(0),
        other => other,
    }
}

fn choice_label(follows: Follows) -> &'static str {
    match follows {
        Follows::Fixed(_) => "A steady speed",
        Follows::Gpu => "The graphics card",
        Follows::Cpu => "The processor",
        Follows::Coolant => "The coolant",
        Follows::OwnProbe => "This fan's built-in sensor",
        Follows::Load => "Processor load",
    }
}

/// One line saying what a fan's speed goes by.
fn goes_by(rules: &[FanRule]) -> String {
    let named: Vec<&str> = rules
        .iter()
        .filter_map(|rule| match rule.follows {
            Follows::Gpu => Some("the graphics card"),
            Follows::Cpu => Some("the processor"),
            Follows::Coolant => Some("the coolant"),
            Follows::OwnProbe => Some("its built-in sensor"),
            Follows::Load => Some("processor load"),
            Follows::Fixed(_) => None,
        })
        .collect();
    let fixed = rules.iter().filter_map(|rule| if let Follows::Fixed(percent) = rule.follows { Some(percent) } else { None }).max();
    match (named.is_empty(), fixed) {
        (true, None) => "Steady speed".to_string(),
        (true, Some(percent)) => format!("Steady at {percent} %"),
        (false, None) => format!("Follows {}", named.join(" and ")),
        (false, Some(percent)) => format!("Follows {}, or {percent} % if that is more", named.join(" and ")),
    }
}

/// The readings a graph runs between, left to right.
fn range_of(follows: Follows) -> (f32, f32) {
    match follows {
        Follows::Gpu => (30.0, 90.0),
        Follows::Cpu => (35.0, 95.0),
        Follows::Coolant => (20.0, 50.0),
        Follows::OwnProbe => (15.0, 55.0),
        Follows::Load | Follows::Fixed(_) => (0.0, 100.0),
    }
}

/// The curve a fan starts with when it is set to go by something.
fn default_points(follows: Follows) -> Vec<(f32, u8)> {
    match follows {
        Follows::Gpu => vec![(40.0, 30), (60.0, 50), (75.0, 75), (85.0, 100)],
        Follows::Cpu => vec![(50.0, 30), (65.0, 45), (78.0, 70), (88.0, 100)],
        Follows::Coolant => vec![(26.0, 30), (32.0, 45), (38.0, 70), (43.0, 100)],
        Follows::OwnProbe => vec![(25.0, 30), (35.0, 50), (45.0, 100)],
        Follows::Load => vec![(10.0, 30), (50.0, 50), (90.0, 90)],
        Follows::Fixed(_) => Vec::new(),
    }
}

/// Where a point of the curve is drawn.
fn on_screen(area: egui::Rect, range: (f32, f32), point: (f32, u8)) -> egui::Pos2 {
    let across = (point.0 - range.0) / (range.1 - range.0);
    egui::pos2(area.left() + across * area.width(), area.bottom() - point.1 as f32 / 100.0 * area.height())
}

/// The point of the curve at a place on screen: whole degrees and whole
/// percent, kept inside the graph.
fn on_graph(area: egui::Rect, range: (f32, f32), place: egui::Pos2) -> (f32, u8) {
    let across = ((place.x - area.left()) / area.width()).clamp(0.0, 1.0);
    let up = ((area.bottom() - place.y) / area.height()).clamp(0.0, 1.0);
    ((range.0 + across * (range.1 - range.0)).round(), (up * 100.0).round() as u8)
}

/// Moves one point, keeping it between the points beside it.
fn move_point(points: &mut [(f32, u8)], index: usize, to: (f32, u8)) {
    let least = if index > 0 { points[index - 1].0 + 1.0 } else { f32::MIN };
    let most = points.get(index + 1).map_or(f32::MAX, |next| next.0 - 1.0);
    if least <= most {
        points[index] = (to.0.clamp(least, most), to.1.min(100));
    }
}

/// Adds a point in the middle of the widest gap, on the line.
fn add_point(points: &mut Vec<(f32, u8)>) {
    let Some(place) = (1..points.len()).max_by(|a, b| (points[*a].0 - points[*a - 1].0).total_cmp(&(points[*b].0 - points[*b - 1].0)).then(b.cmp(a))) else { return };
    let (left, right) = (points[place - 1], points[place]);
    points.insert(place, (((left.0 + right.0) / 2.0).round(), ((left.1 as u16 + right.1 as u16) / 2) as u8));
}

/// A curve to look at and drag: readings left to right, speed bottom to
/// top, and a line where the reading is now.
/// A copied curve, fitted to what it is pasted onto: readings outside
/// the new range are brought to its ends.
fn pasted(points: &[(f32, u8)], range: (f32, f32)) -> Vec<(f32, u8)> {
    points.iter().map(|(reading, percent)| (reading.clamp(range.0, range.1), *percent)).collect()
}

/// The corners of a curve's line across the graph: flat before the first
/// point and after the last; as steps, level from each point to the next.
fn curve_line(points: &[(f32, u8)], range: (f32, f32), steps: bool) -> Vec<(f32, u8)> {
    let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) else { return Vec::new() };
    let mut line = vec![(range.0, first.1)];
    for (index, point) in points.iter().enumerate() {
        if steps && index > 0 {
            line.push((point.0, points[index - 1].1));
        }
        line.push(*point);
    }
    line.push((range.1, last.1));
    line
}

fn graph(ui: &mut egui::Ui, l: &Look, id: impl std::hash::Hash, range: (f32, f32), points: &mut [(f32, u8)], steps: bool, now: Option<f32>) {
    let (whole, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().floor(), 220.0), egui::Sense::hover());
    // Room on the left for the speeds and below for the readings.
    let area = egui::Rect::from_min_max(egui::pos2(whole.left() + 52.0, whole.top() + 10.0), egui::pos2(whole.right() - 14.0, whole.bottom() - 26.0));
    let painter = ui.painter_at(whole);
    let small = egui::FontId::proportional((l.text_size * 0.86).round());
    painter.rect_filled(area, 8.0_f32, l.raised);
    for percent in [0u8, 50, 100] {
        let y = on_screen(area, range, (range.0, percent)).y.round();
        painter.line_segment([egui::pos2(area.left(), y), egui::pos2(area.right(), y)], egui::Stroke::new(1.0_f32, l.background));
        painter.text(egui::pos2((area.left() - 8.0).round(), y), egui::Align2::RIGHT_CENTER, format!("{percent} %"), small.clone(), l.dim);
    }
    for (reading, anchor) in [(range.0, egui::Align2::LEFT_TOP), (range.1, egui::Align2::RIGHT_TOP)] {
        let x = on_screen(area, range, (reading, 0)).x.round();
        painter.text(egui::pos2(x, (area.bottom() + 6.0).round()), anchor, format!("{reading:.0} °C"), small.clone(), l.dim);
    }
    if let Some(now) = now.filter(|now| *now >= range.0 && *now <= range.1) {
        let x = on_screen(area, range, (now, 0)).x.round();
        painter.line_segment([egui::pos2(x, area.top()), egui::pos2(x, area.bottom())], egui::Stroke::new(2.0_f32, l.second));
    }
    // The line: flat before the first point and after the last.
    let line: Vec<egui::Pos2> = curve_line(points, range, steps).into_iter().map(|corner| on_screen(area, range, corner)).collect();
    if !line.is_empty() {
        painter.add(egui::Shape::line(line, egui::Stroke::new(2.5_f32, l.accent)));
    }
    let id = ui.id().with(id);
    for index in 0..points.len() {
        let centre = on_screen(area, range, points[index]);
        let handle = ui.interact(egui::Rect::from_center_size(centre, Vec2::splat(26.0)), id.with(index), egui::Sense::drag());
        if let Some(pointer) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
            move_point(points, index, on_graph(area, range, pointer));
        }
        let held = handle.dragged() || handle.hovered();
        painter.circle_filled(centre, if held { 8.0 } else { 6.0 }, l.accent);
        painter.circle_stroke(centre, if held { 8.0 } else { 6.0 }, egui::Stroke::new(2.0_f32, l.surface));
        if held {
            let (reading, percent) = points[index];
            painter.text(egui::pos2(centre.x.round(), (centre.y - 14.0).round()), egui::Align2::CENTER_BOTTOM, format!("{reading:.0} °C  {percent} %"), small.clone(), l.text);
        }
    }
}

/// What the window wants to know that Windows is slow to say: found on
/// a thread of its own, one look at a time, and kept for the window.
struct Slowly {
    asked: std::sync::mpsc::SyncSender<(bool, bool)>,
    found: Arc<std::sync::Mutex<Option<SlowFound>>>,
}

struct SlowFound {
    camera: bool,
    nzxt: bool,
    /// Only looked at where a page shows them.
    icue_stopped: Option<bool>,
    others: Option<Vec<crate::other_lights::Other>>,
}

impl Slowly {
    fn start() -> Slowly {
        let (asked, asks) = std::sync::mpsc::sync_channel::<(bool, bool)>(1);
        let found = Arc::new(std::sync::Mutex::new(None));
        let kept = found.clone();
        // Ends by itself when the window is gone and nothing asks any more.
        let _ = std::thread::Builder::new().name("window: slow looks".into()).spawn(move || {
            for (icue, others) in asks {
                let now = SlowFound { camera: breakerbox_hid::camera_plugged(), nzxt: breakerbox_gear::nzxt_here(), icue_stopped: icue.then(icue_service_is_stopped), others: others.then(crate::other_lights::look) };
                *kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(now);
            }
        });
        Slowly { asked, found }
    }

    /// Asks for one more look. One still being taken is enough: the ask is dropped then.
    fn ask(&self, icue: bool, others: bool) {
        let _ = self.asked.try_send((icue, others));
    }

    fn take(&self) -> Option<SlowFound> {
        self.found.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
    }
}

/// Windows' names for iCUE's services that can reach its devices.
fn icue_service_names() -> Vec<String> {
    crate::other_lights::look().into_iter().filter(|other| other.maker == "Corsair").map(|other| other.name).collect()
}

/// Whether iCUE's own service is stopped right now. Only looks.
fn icue_service_is_stopped() -> bool {
    breakerbox_devices::services::find(&["corsair.service"]).is_ok_and(|found| found.iter().any(|service| !service.running))
}

/// Made-up fans and a pump, for pictures and tests of the Cooling page.
fn sample_cooling() -> Cooling {
    let fan = |channel: u8, serial: &str, name: Option<&str>, rpm: u16| FanInfo {
        channel,
        pump: false,
        serial: serial.to_string(),
        name: name.map(str::to_string),
        rpm: Some(rpm),
        celsius: Some(24.4),
        percent: Some(40),
        rules: Vec::new(),
        preset: None,
        note: None,
    };
    Cooling {
        state: CoolingState::InCharge,
        fans: vec![
            FanInfo { channel: 1, pump: true, serial: "COOLER".into(), name: None, rpm: Some(2360), celsius: Some(31.2), percent: Some(70), rules: Vec::new(), preset: None, note: None },
            FanInfo { rules: vec![FanRule { follows: Follows::Gpu, points: default_points(Follows::Gpu), steps: false }], preset: Some(3), ..fan(2, "FAN-A", Some("Front top"), 860) },
            fan(3, "FAN-B", None, 855),
            fan(13, "FAN-C", Some("Rear"), 870),
        ]
        .into_iter()
        // (`BREAKERBOX_SHOTS_BOARD`: with fans on the motherboard, for a picture.)
        .chain([(1, 1180), (3, 640)].into_iter().filter(|_| std::env::var_os("BREAKERBOX_SHOTS_BOARD").is_some()).map(|(header, rpm)| FanInfo { celsius: None, preset: (header == 3).then_some(3), ..fan(header, &format!("{}1:{header}", crate::boardfans::BOARD), None, rpm) }))
        .collect(),
        coolant: Some(31.2),
        showing: None,
        spinning: None,
        presets: [(1, "Quiet", Follows::Coolant), (3, "GPU", Follows::Gpu), (4, "CPU", Follows::Cpu)]
            .into_iter()
            .map(|(id, name, follows)| Preset { id, name: name.to_string(), rules: vec![FanRule { follows, points: default_points(follows), steps: false }], tuning: Default::default() })
            .collect(),        lighting: Lighting::default(),
        brightest: 100,
        card: Some(CardLights { name: "AUMA0-E6K5-1110".into(), lights: 30, state: CardState::Off }),
        memory: Some(MemoryLights { sticks: 2, state: MemoryState::Off }),
        strips: Some(StripLights { state: MemoryState::Off }),
        keyboard: None,
        mat: None,
        warnings: vec![
            breakerbox_core::Warning { sensor: "gpu0".into(), at: 85.0, fans_full: true },
            breakerbox_core::Warning { sensor: breakerbox_core::SENSOR_COOLANT.into(), at: 45.0, fans_full: false },
        ],
        over: Vec::new(),
    }
}

/// One card on Home.
struct HomeCard {
    kind: Kind,
    name: String,
    line: String,
    tag: String,
    /// The program that has it right now, if one does.
    held_by: Option<String>,
    /// What it is doing right now, where there is a number worth showing.
    now: Option<String>,
    /// Where a click goes, and what is picked there.
    page: Option<Section>,
    picks: Option<String>,
}

impl HomeCard {
    fn new(kind: Kind, name: impl Into<String>, line: impl Into<String>) -> HomeCard {
        let page = match kind {
            Kind::Hub | Kind::Fan | Kind::Cooler => Some(Section::Cooling),
            Kind::Lights | Kind::Mat | Kind::Memory | Kind::Graphics => Some(Section::Lighting),
            Kind::Keyboard => Some(Section::Keyboard),
            Kind::Mouse => Some(Section::Mouse),
            Kind::Camera => Some(Section::Camera),
            Kind::Microphone => Some(Section::Sound),
            Kind::Headset => Some(Section::Headset),
            Kind::Controller | Kind::Deck => Some(Section::Controller),
            Kind::Audio | Kind::Other => None,
        };
        let picks = match kind {
            Kind::Memory => Some(MEMORY),
            Kind::Graphics => Some(CARD),
            _ => None,
        };
        HomeCard { kind, name: name.into(), line: line.into(), tag: String::new(), held_by: None, now: None, page, picks: picks.map(str::to_string) }
    }
}

/// Cards for what isn't plugged in by itself: the fans as one group, the
/// cooler's pump, and the graphics card's lights.
fn inside_cards(cooling: &Cooling) -> Vec<HomeCard> {
    let (tag, held_by) = match &cooling.state {
        CoolingState::InCharge => (String::new(), None),
        CoolingState::HeldBy(app) => ("Waiting".to_string(), Some(app.clone())),
        _ => ("Cooling off".to_string(), None),
    };
    let mut cards = Vec::new();
    let fans = cooling.fans.iter().filter(|fan| !fan.pump).count();
    if fans > 0 {
        let line = if cooling.fans.iter().any(|fan| fan.serial.starts_with(crate::boardfans::BOARD) || crate::nzxtfans::on_box(&fan.serial)) { format!("{fans} connected") } else { format!("{fans} connected · iCUE LINK hub") };
        cards.push(HomeCard { tag: tag.clone(), held_by: held_by.clone(), ..HomeCard::new(Kind::Fan, "Fans", line) });
    }
    if let Some(pump) = cooling.fans.iter().find(|fan| fan.pump) {
        let line = match pump.rpm {
            Some(rpm) => format!("Pump · {rpm} RPM"),
            None => "Pump · iCUE LINK hub".to_string(),
        };
        cards.push(HomeCard { tag, held_by, ..HomeCard::new(Kind::Cooler, "AIO cooler", line) });
    }
    if let Some(card) = &cooling.card {
        let (tag, held_by) = match &card.state {
            CardState::InCharge => (String::new(), None),
            CardState::HeldBy(app) => ("Waiting".to_string(), Some(app.clone())),
            CardState::Off => ("Own effect".to_string(), None),
            CardState::NotFound | CardState::Problem(_) => ("Lighting not found".to_string(), None),
        };
        let line = if card.lights > 0 { format!("Lighting · {} LEDs", card.lights) } else { "Lighting".to_string() };
        cards.push(HomeCard { tag, held_by, ..HomeCard::new(Kind::Graphics, "Graphics card", line) });
    }
    if let Some(memory) = &cooling.memory {
        let (tag, held_by) = match &memory.state {
            MemoryState::InCharge => (String::new(), None),
            MemoryState::HeldBy(app) => ("Waiting".to_string(), Some(app.clone())),
            MemoryState::Off => ("Own effect".to_string(), None),
            MemoryState::NotFound | MemoryState::Problem(_) => ("Lighting not found".to_string(), None),
        };
        let line = if memory.sticks > 0 { format!("Lighting · {} sticks", memory.sticks) } else { "Lighting".to_string() };
        cards.push(HomeCard { tag, held_by, ..HomeCard::new(Kind::Memory, "Memory", line) });
    }
    if let Some(board) = crate::boardlights::look() {
        use crate::boardlights::State;
        let (tag, held_by) = match &board {
            State::InCharge => (String::new(), None),
            State::HeldBy(app) => ("Waiting".to_string(), Some(app.clone())),
            State::Starting => (String::new(), None),
            State::Problem(_) => ("Lighting not found".to_string(), None),
        };
        cards.push(HomeCard { tag, held_by, page: Some(Section::Lighting), picks: Some(BOARD.to_string()), ..HomeCard::new(Kind::Other, "Motherboard", "Lighting") });
    }
    cards
}

/// The height of the bar along the top, in points.
const BAR: f32 = 56.0;
/// The fan control card as a pill.
const PILL: Vec2 = Vec2::new(170.0, 34.0);
/// How many past readings a sensor's line is drawn from.
const PAST_KEPT: usize = 60;

/// Adds the newest readings to each sensor's past, dropping the oldest.
fn remember(past: &mut BTreeMap<String, VecDeque<f32>>, readings: &[Reading]) {
    for reading in readings {
        let line = past.entry(reading.id.clone()).or_default();
        line.push_back(reading.celsius);
        while line.len() > PAST_KEPT {
            line.pop_front();
        }
    }
}

/// Saves a picture in the folder under the first name not taken:
/// "Picture 0001.png", "Picture 0002.png" and so on.
fn take_picture(folder: &Path, picture: &egui::ColorImage) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|err| err.to_string())?;
    let file = (1..=9999u32).map(|number| folder.join(format!("Picture {number:04}.png"))).find(|file| !file.exists()).ok_or("The folder is full.")?;
    save_png(&file, picture).map_err(|err| err.to_string())?;
    Ok(file)
}

/// Shows a folder in the file manager.
fn open_folder(folder: &Path) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(folder).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(folder).spawn();
}

/// How many seconds of each fan's speed are kept: a quarter of an hour.
const SPEEDS_KEPT: usize = 900;

/// How a stretch of the fans' past reads.
fn span_says(seconds: usize) -> String {
    if seconds <= 60 { "the last minute".to_string() } else { format!("the last {} minutes", seconds / 60) }
}

/// Where a fan's past speeds are kept in `past`.
fn speed_key(serial: &str) -> String {
    format!("rpm:{serial}")
}

/// Adds each fan's speed now to its past, dropping the oldest.
fn note_speeds(past: &mut BTreeMap<String, VecDeque<f32>>, fans: &[FanInfo]) {
    for fan in fans {
        let Some(rpm) = fan.rpm else { continue };
        let line = past.entry(speed_key(&fan.serial)).or_default();
        line.push_back(f32::from(rpm));
        while line.len() > SPEEDS_KEPT {
            line.pop_front();
        }
    }
}

/// The color of something over its warning.
const HOT: Color32 = Color32::from_rgb(236, 98, 72);

/// What a warning's sensor is called.
fn watched_name(sensor: &str, readings: &[Reading]) -> String {
    let label = readings.iter().find(|reading| reading.id == sensor).map(|reading| reading.label.as_str()).unwrap_or(sensor);
    breakerbox_core::sensor_name(sensor, label)
}

/// What a warning's sensor reads right now.
fn watched_now(sensor: &str, readings: &[Reading], coolant: Option<f32>) -> Option<f32> {
    if sensor == breakerbox_core::SENSOR_COOLANT {
        return coolant;
    }
    readings.iter().find(|reading| reading.id == sensor).map(|reading| reading.celsius)
}

/// What a warning can still be added for: everything read right now that
/// has none yet, by id and name.
fn can_watch(readings: &[Reading], coolant: Option<f32>, warnings: &[breakerbox_core::Warning]) -> Vec<(String, String)> {
    let coolant = coolant.map(|_| breakerbox_core::SENSOR_COOLANT.to_string());
    readings
        .iter()
        .map(|reading| reading.id.clone())
        .chain(coolant)
        .filter(|sensor| !warnings.iter().any(|warning| &warning.sensor == sensor))
        .map(|sensor| {
            let name = watched_name(&sensor, readings);
            (sensor, name)
        })
        .collect()
}

/// Where a new warning starts: a usual limit for the kind of thing.
fn usual_limit(sensor: &str) -> f32 {
    if sensor.starts_with("gpu") {
        85.0
    } else if sensor == "cpu" {
        90.0
    } else if sensor == breakerbox_core::SENSOR_COOLANT {
        45.0
    } else {
        80.0
    }
}

/// The short name a reading goes by.
fn reading_name(reading: &Reading) -> &str {
    if reading.id.starts_with("gpu") {
        "GPU"
    } else if reading.id == "cpu" {
        "CPU"
    } else {
        reading.label.as_str()
    }
}

/// A sensor's past as a line across `area`: newest at the right, and at
/// least four degrees from top to bottom so a steady reading stays flat.
fn past_line(area: egui::Rect, past: &VecDeque<f32>, colour: Color32) -> egui::Shape {
    past_line_over(area, past, PAST_KEPT, colour)
}

/// The same, over the newest `kept` of them.
fn past_line_over(area: egui::Rect, all: &VecDeque<f32>, kept: usize, colour: Color32) -> egui::Shape {
    let past: Vec<f32> = all.iter().skip(all.len().saturating_sub(kept)).copied().collect();
    let low = past.iter().copied().fold(f32::INFINITY, f32::min);
    let high = past.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (high - low).max(4.0);
    let middle = (high + low) / 2.0;
    let step = area.width() / (kept.max(2) - 1) as f32;
    let first = area.right() - step * past.len().saturating_sub(1) as f32;
    let points: Vec<egui::Pos2> = past
        .iter()
        .enumerate()
        .map(|(place, celsius)| egui::pos2(first + step * place as f32, area.center().y - (celsius - middle) / span * (area.height() - 4.0)))
        .collect();
    // Shaded underneath, with a dot where it is now.
    let under = look::under_line(&points, area.expand2(Vec2::new(0.0, 4.0)), colour.gamma_multiply(0.22));
    let now = points.last().map(|at| [look::halo(*at, 7.0, colour.gamma_multiply(0.6)), egui::Shape::circle_filled(*at, 2.5, colour)]);
    egui::Shape::Vec([under, egui::Shape::line(points, egui::Stroke::new(1.75_f32, colour))].into_iter().chain(now.into_iter().flatten()).collect())
}

/// What a row of choices is for, as wide on every row so the choices line up.
fn row_name(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.allocate_ui_with_layout(Vec2::new(150.0, ui.spacing().interact_size.y), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(150.0);
        ui.label(text)
    })
    .inner
}

/// A small heading over a group of tiles.
fn caption(ui: &mut egui::Ui, l: &Look, text: &str) {
    ui.label(RichText::new(text).size(l.text_size * 0.82).color(l.dim));
    ui.add_space(2.0);
}

/// The mouse from above, for the Mouse page: its body, the two main
/// buttons and the wheel, the two small buttons by the left button, the
/// thumb's wing with its buttons, and a light. Breakerbox's own shapes.
fn mouse_drawing(frame: egui::Rect, l: &Look) -> Vec<egui::Shape> {
    use egui::{Shape, Stroke, StrokeKind, pos2};
    let at = |x: f32, y: f32| pos2((frame.left() + frame.width() * x).round(), (frame.top() + frame.height() * y).round());
    let edge = Stroke::new(1.5_f32, l.dim);
    let soft = Stroke::new(1.0_f32, l.dim.gamma_multiply(0.5));
    let part = |from: (f32, f32), to: (f32, f32), round: f32, fill: Color32, stroke: Stroke| {
        let area = egui::Rect::from_two_pos(at(from.0, from.1), at(to.0, to.1));
        [Shape::rect_filled(area, look::radius(round), fill), Shape::rect_stroke(area, look::radius(round), stroke, StrokeKind::Inside)]
    };
    let mut shapes = Vec::new();
    // The thumb's wing behind the body, then the body.
    shapes.extend(part((0.0, 0.38), (0.32, 0.68), 30.0, l.raised, edge));
    shapes.extend(part((0.18, 0.02), (0.82, 0.98), 80.0, l.raised, edge));
    // Between the two main buttons, and where they end.
    shapes.push(Shape::line_segment([at(0.5, 0.02), at(0.5, 0.43)], soft));
    shapes.push(Shape::line_segment([at(0.2, 0.43), at(0.8, 0.43)], soft));
    // The wheel, and the button behind it.
    shapes.extend(part((0.455, 0.08), (0.545, 0.28), 9.0, l.background, Stroke::new(1.5_f32, l.accent)));
    shapes.extend(part((0.46, 0.335), (0.54, 0.395), 5.0, l.background, soft));
    // The two by the left button.
    shapes.extend(part((0.2, 0.115), (0.27, 0.185), 4.0, l.background, soft));
    shapes.extend(part((0.2, 0.215), (0.27, 0.285), 4.0, l.background, soft));
    // On the wing: forward, back, and the paddle at its edge.
    shapes.extend(part((0.09, 0.415), (0.17, 0.475), 4.0, l.background, soft));
    shapes.extend(part((0.09, 0.535), (0.17, 0.595), 4.0, l.background, soft));
    shapes.extend(part((0.025, 0.475), (0.085, 0.535), 4.0, l.background, soft));
    // Its light.
    shapes.push(Shape::circle_filled(at(0.5, 0.74), 16.0, l.accent.gamma_multiply(0.18)));
    shapes.push(Shape::circle_filled(at(0.5, 0.74), 8.0, l.accent));
    shapes
}

/// A plain drawing of a kind of device, centred in `frame` and kept
/// inside it. Breakerbox's own shapes: no maker's picture is used.
fn device_drawing(frame: egui::Rect, kind: Kind, l: &Look) -> Vec<egui::Shape> {
    use egui::{Shape, Stroke, StrokeKind, pos2, vec2};
    let c = pos2(frame.center().x.round(), frame.center().y.round());
    let edge = Stroke::new(1.5_f32, l.dim);
    let lit = Stroke::new(2.0_f32, l.accent);
    // A solid part: a shadow under it, the part, and a sheen along its top.
    let solid = |at: egui::Pos2, size: Vec2, round: f32| {
        let part = egui::Rect::from_center_size(at, size);
        let top = egui::Rect::from_min_max(part.min, pos2(part.right(), (part.top() + (size.y * 0.45).round()).min(part.bottom())));
        let corner = round.min(size.x / 2.0).min(size.y * 0.45) as u8;
        Shape::Vec(vec![
            Shape::rect_filled(part.translate(vec2(0.0, 3.0)), look::radius(round), Color32::from_black_alpha(110)),
            Shape::rect_filled(part, look::radius(round), l.raised),
            Shape::rect_filled(top, egui::CornerRadius { nw: corner, ne: corner, sw: 0, se: 0 }, Color32::from_white_alpha(9)),
        ])
    };
    let body = |size: Vec2, round: f32| solid(c, size, round);
    let outline = |at: egui::Pos2, size: Vec2, round: f32, stroke: Stroke| Shape::rect_stroke(egui::Rect::from_center_size(at, size), look::radius(round), stroke, StrokeKind::Inside);
    let block = |at: egui::Pos2, size: Vec2, round: f32, fill: Color32| Shape::rect_filled(egui::Rect::from_center_size(at, size), look::radius(round), fill);
    let fan = |at: egui::Pos2, r: f32| -> Vec<Shape> {
        let mut shapes = vec![Shape::circle_filled(at, r, l.raised), Shape::circle_filled(at, r - 4.0, l.background), Shape::circle_stroke(at, r - 1.0, edge), Shape::circle_stroke(at, r - 5.0, lit)];
        // Seven blades, each a little wider toward the rim.
        for turn in 0..7 {
            let angle = turn as f32 * std::f32::consts::TAU / 7.0 + 0.5;
            let (near, far) = (vec2(angle.cos(), angle.sin()), vec2((angle + 0.55).cos(), (angle + 0.55).sin()));
            shapes.push(Shape::convex_polygon(vec![at + near * (r / 5.0), at + near * (r - 8.0), at + far * (r - 8.0)], l.raised, Stroke::NONE));
        }
        shapes.push(Shape::circle_filled(at, (r / 5.0).max(2.0), l.dim));
        shapes
    };
    match kind {
        Kind::Mouse => vec![
            body(vec2(46.0, 76.0), 22.0),
            outline(c, vec2(46.0, 76.0), 22.0, edge),
            Shape::line_segment([c + vec2(0.0, -37.0), c + vec2(0.0, -6.0)], edge),
            block(c + vec2(0.0, -22.0), vec2(6.0, 16.0), 3.0, l.accent),
            block(c + vec2(-23.0, -4.0), vec2(4.0, 11.0), 2.0, l.dim),
            block(c + vec2(-23.0, 9.0), vec2(4.0, 11.0), 2.0, l.dim),
            Shape::circle_filled(c + vec2(0.0, 20.0), 4.0, l.accent.gamma_multiply(0.5)),
        ],
        Kind::Keyboard => {
            let mut shapes = vec![body(vec2(176.0, 60.0), 8.0), outline(c, vec2(176.0, 60.0), 8.0, edge)];
            for row in 0..3 {
                for key in 0..12 {
                    shapes.push(block(c + vec2(-77.0 + key as f32 * 13.0, -10.0 + row as f32 * 11.0), vec2(9.0, 7.0), 2.0, l.dim));
                }
            }
            // The bottom row, with the space bar.
            for key in [-77.0, -64.0, -51.0, 53.0, 66.0] {
                shapes.push(block(c + vec2(key, 23.0), vec2(9.0, 7.0), 2.0, l.dim));
            }
            shapes.push(block(c + vec2(1.0, 23.0), vec2(87.0, 7.0), 2.0, l.dim));
            // The media keys and the volume wheel along the top.
            shapes.push(block(c + vec2(60.0, -21.0), vec2(22.0, 5.0), 2.0, l.accent));
            shapes.push(Shape::circle_stroke(c + vec2(78.0, -21.0), 4.0, lit));
            shapes
        }
        Kind::Fan => fan(c, 38.0),
        Kind::Cooler => vec![body(vec2(70.0, 70.0), 16.0), outline(c, vec2(70.0, 70.0), 16.0, edge), Shape::circle_stroke(c, 22.0, lit), Shape::circle_filled(c, 5.0, l.dim)],
        Kind::Hub => {
            let mut shapes = vec![body(vec2(104.0, 52.0), 10.0), outline(c, vec2(104.0, 52.0), 10.0, edge)];
            for port in 0..6 {
                shapes.push(block(c + vec2(-35.0 + port as f32 * 14.0, 8.0), vec2(8.0, 10.0), 2.0, l.dim));
            }
            shapes.push(block(c + vec2(0.0, -12.0), vec2(70.0, 3.0), 1.0, l.accent));
            shapes
        }
        Kind::Lights => {
            let mut shapes = vec![body(vec2(170.0, 16.0), 8.0), outline(c, vec2(170.0, 16.0), 8.0, edge)];
            for light in 0..10 {
                shapes.push(Shape::circle_filled(c + vec2(-72.0 + light as f32 * 16.0, 0.0), 3.0, l.accent));
            }
            shapes
        }
        Kind::Mat => vec![body(vec2(170.0, 64.0), 10.0), outline(c, vec2(170.0, 64.0), 10.0, edge), block(c + vec2(-62.0, -32.0), vec2(26.0, 10.0), 3.0, l.dim), Shape::circle_stroke(c + vec2(-62.0, -14.0), 5.0, lit)],
        Kind::Microphone => vec![
            solid(c + vec2(0.0, -12.0), vec2(34.0, 54.0), 17.0),
            outline(c + vec2(0.0, -12.0), vec2(34.0, 54.0), 17.0, edge),
            // The grille, and the dial under it.
            block(c + vec2(0.0, -28.0), vec2(16.0, 2.0), 1.0, l.dim),
            block(c + vec2(0.0, -22.0), vec2(20.0, 2.0), 1.0, l.dim),
            block(c + vec2(0.0, -16.0), vec2(20.0, 2.0), 1.0, l.dim),
            Shape::circle_filled(c + vec2(0.0, 2.0), 4.0, l.accent),
            Shape::line_segment([c + vec2(0.0, 15.0), c + vec2(0.0, 36.0)], edge),
            block(c + vec2(0.0, 38.0), vec2(44.0, 4.0), 2.0, l.dim),
        ],
        Kind::Camera => vec![body(vec2(120.0, 46.0), 14.0), outline(c, vec2(120.0, 46.0), 14.0, edge), Shape::circle_filled(c, 15.0, l.background), Shape::circle_stroke(c, 15.0, edge), Shape::circle_stroke(c, 8.0, lit), Shape::circle_filled(c + vec2(-4.0, -4.0), 2.0, Color32::from_white_alpha(120)), Shape::circle_filled(c + vec2(46.0, 0.0), 2.0, l.accent)],
        Kind::Memory => {
            let mut shapes = Vec::new();
            for stick in 0..4 {
                let at = c + vec2(-33.0 + stick as f32 * 22.0, 0.0);
                shapes.push(solid(at, vec2(14.0, 70.0), 3.0));
                shapes.push(outline(at, vec2(14.0, 70.0), 3.0, edge));
                shapes.push(block(at + vec2(0.0, -30.0), vec2(10.0, 6.0), 2.0, l.accent));
            }
            shapes
        }
        Kind::Graphics => {
            let mut shapes = vec![body(vec2(176.0, 56.0), 8.0), outline(c, vec2(176.0, 56.0), 8.0, edge)];
            shapes.extend(fan(c + vec2(-44.0, 0.0), 22.0));
            shapes.extend(fan(c + vec2(44.0, 0.0), 22.0));
            shapes
        }
        Kind::Audio => vec![body(vec2(54.0, 76.0), 8.0), outline(c, vec2(54.0, 76.0), 8.0, edge), Shape::circle_stroke(c + vec2(0.0, 12.0), 16.0, edge), Shape::circle_stroke(c + vec2(0.0, -20.0), 7.0, lit)],
        Kind::Headset => {
            // The band over the top, and a cup on either side.
            let band: Vec<egui::Pos2> = (0..=24).map(|step| (std::f32::consts::PI * (1.0 + step as f32 / 24.0)).sin_cos()).map(|(sine, cosine)| c + vec2(cosine * 34.0, sine * 34.0 + 4.0)).collect();
            let mut shapes = vec![Shape::line(band.clone(), Stroke::new(8.0_f32, l.raised)), Shape::line(band, edge)];
            for side in [-1.0, 1.0] {
                let cup = c + vec2(side * 34.0, 18.0);
                shapes.extend([solid(cup, vec2(20.0, 36.0), 9.0), outline(cup, vec2(20.0, 36.0), 9.0, edge), block(cup + vec2(side * 3.0, 0.0), vec2(4.0, 16.0), 2.0, l.accent)]);
            }
            // The microphone, on its arm.
            shapes.extend([Shape::line_segment([c + vec2(-34.0, 36.0), c + vec2(-14.0, 42.0)], edge), Shape::circle_filled(c + vec2(-12.0, 42.0), 3.0, l.dim)]);
            shapes
        }
        Kind::Controller => {
            let mut shapes = Vec::new();
            // The two grips, then the body over them.
            for side in [-1.0, 1.0] {
                let grip = c + vec2(side * 40.0, 12.0);
                shapes.extend([solid(grip, vec2(34.0, 52.0), 16.0), outline(grip, vec2(34.0, 52.0), 16.0, edge)]);
            }
            shapes.extend([body(vec2(116.0, 48.0), 22.0), outline(c, vec2(116.0, 48.0), 22.0, edge)]);
            // The pad of arrows, the four buttons, and the sticks.
            shapes.extend([block(c + vec2(-38.0, -8.0), vec2(16.0, 5.0), 1.0, l.dim), block(c + vec2(-38.0, -8.0), vec2(5.0, 16.0), 1.0, l.dim)]);
            shapes.extend([(0.0, -7.0), (0.0, 7.0), (-7.0, 0.0), (7.0, 0.0)].map(|(x, y)| Shape::circle_filled(c + vec2(38.0 + x, -8.0 + y), 2.5, l.dim)));
            for side in [-1.0, 1.0] {
                shapes.extend([Shape::circle_filled(c + vec2(side * 17.0, 9.0), 8.0, l.background), Shape::circle_stroke(c + vec2(side * 17.0, 9.0), 8.0, edge)]);
            }
            shapes.push(block(c + vec2(0.0, -12.0), vec2(22.0, 4.0), 2.0, l.accent));
            shapes
        }
        Kind::Deck => {
            let mut shapes = vec![body(vec2(112.0, 72.0), 10.0), outline(c, vec2(112.0, 72.0), 10.0, edge)];
            for row in 0..3 {
                for key in 0..5 {
                    let lit = (row, key) == (0, 1) || (row, key) == (1, 3);
                    shapes.push(block(c + vec2(-40.0 + key as f32 * 20.0, -20.0 + row as f32 * 20.0), vec2(14.0, 14.0), 3.0, if lit { l.accent } else { l.background }));
                }
            }
            shapes
        }
        Kind::Other => vec![body(vec2(84.0, 56.0), 10.0), outline(c, vec2(84.0, 56.0), 10.0, edge), Shape::circle_filled(c, 4.0, l.accent)],
    }
}

/// How far across the case each of the hub's fans sits, in percent.
/// The same down it; the pump sits on the processor.
fn in_the_case(layout: &case::Layout, fans: &[FanInfo]) -> (BTreeMap<String, u8>, BTreeMap<String, u8>) {
    let percent = |at: f32, of: f32| (at / of * 100.0).clamp(0.0, 100.0) as u8;
    let mut across: BTreeMap<String, u8> = BTreeMap::new();
    let mut down: BTreeMap<String, u8> = BTreeMap::new();
    let placed = layout.places.iter().filter(|(serial, _)| !case::is_own(serial)).map(|(serial, place)| (serial, (place.x, place.y)));
    for (serial, (x, y)) in placed.chain(fans.iter().filter(|fan| fan.pump).map(|fan| (&fan.serial, case::PROCESSOR))) {
        across.insert(serial.clone(), percent(x, case::WIDE));
        down.insert(serial.clone(), percent(y, case::HIGH));
    }
    (across, down)
}

/// The width of the panel beside the case, in points.
const SIDE: f32 = 340.0;
/// A switch for a color of a light's own, and the colors to pick from
/// while it is on. Off, the light takes everything's color.
fn custom_color(ui: &mut egui::Ui, l: &Look, lights: &mut Lighting, key: &str) {
    let mut own = lights.each.contains_key(key);
    // Told apart by what it is for: there can be several on a page.
    if ui.push_id(key, |ui| tick_box(ui, &mut own, "Custom color")).inner.changed() {
        if own {
            lights.each.insert(key.to_string(), lights.all);
        } else {
            lights.each.remove(key);
        }
    }
    if let Some(color) = lights.each.get_mut(key) {
        ui.push_id((key, "colors"), |ui| swatches(ui, l, color));
    }
}

/// What the Lighting page says about the mouse mat's light.
fn mat_says(mat: &StripLights, on: bool) -> String {
    match &mat.state {
        MemoryState::Off if on => "Switching on…".to_string(),
        MemoryState::Off => "Not controlled by Breakerbox.".to_string(),
        MemoryState::InCharge => "Keeps this color until the mat is unplugged.".to_string(),
        MemoryState::HeldBy(app) => paused_says(app),
        MemoryState::NotFound => "The mat isn't connected.".to_string(),
        MemoryState::Problem(why) => format!("Couldn't reach the mat: {why}"),
    }
}

/// What the Lighting page says about the keyboard's lights.
fn keyboard_says(keyboard: &StripLights, on: bool) -> String {
    match &keyboard.state {
        MemoryState::Off if on => "Switching on…".to_string(),
        MemoryState::Off => "Using its own lighting.".to_string(),
        MemoryState::InCharge => "Nothing is saved to the keyboard.".to_string(),
        MemoryState::HeldBy(app) => paused_says(app),
        MemoryState::NotFound => "The keyboard isn't connected.".to_string(),
        MemoryState::Problem(why) => format!("Couldn't reach the keyboard: {why}"),
    }
}

/// What the light strips go by among the things that can be picked.
const STRIPS: &str = breakerbox_core::LIGHT_STRIPS;
const BOARD: &str = breakerbox_core::LIGHT_BOARD;

/// What the Lighting page says about the light strips.
fn strips_say(strips: &StripLights, on: bool) -> String {
    match &strips.state {
        MemoryState::Off if on => "Switching on…".to_string(),
        MemoryState::Off => "Using their own effect.".to_string(),
        MemoryState::InCharge => "Following the color and brightness for everything.".to_string(),
        MemoryState::HeldBy(app) => paused_says(app),
        MemoryState::NotFound => "The strip controller isn't connected.".to_string(),
        MemoryState::Problem(why) if why.starts_with("The strip controller") => why.clone(),
        MemoryState::Problem(why) => format!("Couldn't reach the strip controller: {why}"),
    }
}

/// What the memory goes by among the things that can be picked.
const MEMORY: &str = breakerbox_core::LIGHT_MEMORY;

/// What the Lighting page says about the memory's lights.
fn memory_says(memory: &MemoryLights, on: bool) -> String {
    match &memory.state {
        MemoryState::Off if on => "Switching on…".to_string(),
        MemoryState::Off => "Using its own effect.".to_string(),
        MemoryState::InCharge => format!("{} sticks. Settings aren't saved to the memory.", memory.sticks),
        MemoryState::HeldBy(app) => paused_says(app),
        MemoryState::NotFound => "No memory with lighting Breakerbox supports was found.".to_string(),
        MemoryState::Problem(why) => format!("Couldn't reach the memory: {why} Memory lighting needs PawnIO, which Breakerbox Setup can install."),
    }
}

/// What a fan added by hand is called.
const OWN_FAN: &str = "Manual fan";
/// What the graphics card goes by among the things that can be picked.
const CARD: &str = breakerbox_core::LIGHT_CARD;

/// The colours to choose from with one click, and a picker for any other.
/// A loudness slider (0 to 200 percent) with the sound's level right
/// now moving inside its track, the way a mixer shows it. `loud` is 0
/// to 1. Says whether the slider was moved.
fn level_slider(ui: &mut egui::Ui, l: &Look, wide: f32, percent: &mut u8, loud: f32) -> bool {
    let (area, response) = ui.allocate_exact_size(Vec2::new(wide, 22.0), egui::Sense::click_and_drag());
    let track = egui::Rect::from_center_size(area.center(), Vec2::new(area.width() - 16.0, 10.0));
    let before = *percent;
    if let Some(at) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        *percent = (((at.x - track.left()) / track.width()).clamp(0.0, 1.0) * 200.0).round() as u8;
    }
    // The wheel: five a notch.
    wheel_whole(ui, &response, percent, 5.0, 0, 200);
    ui.painter().rect_filled(track, look::radius(5.0), l.raised);
    // The level, shown the way loudness is heard, turning hot at the top.
    let lit = egui::Rect::from_min_size(track.min, Vec2::new((track.width() * loud.clamp(0.0, 1.0).sqrt()).round(), track.height()));
    if lit.width() >= 2.0 {
        ui.painter().add(look::bright_bar(lit, if loud > 0.95 { HOT } else { l.accent }, ui.ctx().pixels_per_point()));
    }
    // The handle: where the loudness is set.
    let at = egui::pos2((track.left() + track.width() * f32::from(*percent) / 200.0).round(), track.center().y);
    let grown = ui.ctx().animate_bool_with_time(response.id, response.hovered() || response.dragged(), 0.12);
    ui.painter().add(look::halo(at + Vec2::new(0.0, 1.5), 11.5 + grown * 1.5, Color32::from_black_alpha(80)));
    ui.painter().circle_filled(at, 7.0 + grown * 1.5, l.text);
    response.on_hover_text(format!("{percent} %"));
    *percent != before
}

/// Whether a camera setting is away from how the camera starts out.
/// One the camera is setting itself counts by that alone: its value is
/// the camera's, not the user's.
fn camera_changed(now: (i32, bool), usual: (i32, bool)) -> bool {
    if now.1 && usual.1 { false } else { now != usual }
}

/// A menu that stays open while what is inside it is used (a name
/// typed, a slider dragged): the toolkit's own closes at the first
/// click inside. It closes on a click anywhere else, or when something
/// inside says so.
fn staying_menu<R>(ui: &mut egui::Ui, title: impl Into<egui::WidgetText>, inside: impl FnOnce(&mut egui::Ui) -> R) -> egui::Response {
    use egui::containers::menu::{MenuButton, MenuConfig};
    MenuButton::new(title.into()).config(MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)).ui(ui, inside).0
}

/// A right-click menu that stays open the same way.
fn staying_context(over: &egui::Response, inside: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::context_menu(over).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(inside);
}

/// A little of everything, drawn with the look as it is set: what a
/// change on the Look page does is seen here at once.
fn look_sample(ui: &mut egui::Ui, l: &Look) {
    ui.spacing_mut().item_spacing.y = 10.0;
    ui.label("Normal text");
    ui.label(RichText::new("Softer text").color(l.dim));
    ui.horizontal(|ui| {
        let _ = ui.button("A button");
        let _ = ui.selectable_label(true, "Selected");
        let _ = ui.selectable_label(false, "Not selected");
    });
    ui.horizontal(|ui| {
        let id = ui.id().with("look sample");
        let (mut on, mut level): (bool, f32) = ui.data(|data| data.get_temp(id)).unwrap_or((true, 60.0));
        voice::switch(ui, l, &mut on);
        ui.spacing_mut().slider_width = (ui.available_width() - 70.0).clamp(60.0, 200.0);
        ui.add(egui::Slider::new(&mut level, 0.0..=100.0).show_value(false));
        ui.data_mut(|data| data.insert_temp(id, (on, level)));
    });
    egui::Frame::new().fill(l.background).corner_radius(look::radius(l.control_radius)).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("860 RPM").color(l.second).font(look::heading(l.text_size * 1.3)));
            ui.label(RichText::new("Readings use your second color").color(l.dim));
        });
    });
}

/// A small picture in front of a card's heading on the Sound page:
/// a microphone, or a speaker. Breakerbox's own shapes.
#[derive(Clone, Copy)]
enum HeadingIcon {
    Microphone,
    Speaker,
    Pads,
}

/// A small picture and the control it stands for, the picture first as read.
fn paired(ui: &mut egui::Ui, l: &Look, which: HeadingIcon, from_right: bool, mut control: impl FnMut(&mut egui::Ui)) {
    if from_right {
        control(ui);
        heading_icon(ui, l, which);
    } else {
        heading_icon(ui, l, which);
        control(ui);
    }
}

fn heading_icon(ui: &mut egui::Ui, l: &Look, which: HeadingIcon) {
    use egui::{Shape, Stroke, pos2, vec2};
    let (frame, _) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::hover());
    let c = pos2(frame.center().x.round(), frame.center().y.round());
    let line = Stroke::new(1.5_f32, l.dim);
    let shapes = match which {
        HeadingIcon::Microphone => vec![
            Shape::rect_filled(egui::Rect::from_center_size(c + vec2(0.0, -3.0), vec2(8.0, 12.0)), look::radius(4.0), l.accent),
            Shape::line(vec![c + vec2(-6.0, -1.0), c + vec2(-6.0, 2.0), c + vec2(-3.0, 5.0), c + vec2(3.0, 5.0), c + vec2(6.0, 2.0), c + vec2(6.0, -1.0)], line),
            Shape::line_segment([c + vec2(0.0, 5.0), c + vec2(0.0, 9.0)], line),
            Shape::line_segment([c + vec2(-4.0, 9.0), c + vec2(4.0, 9.0)], line),
        ],
        HeadingIcon::Pads => vec![
            Shape::rect_filled(egui::Rect::from_min_size(c + vec2(-8.0, -8.0), vec2(7.0, 7.0)), look::radius(2.0), l.accent),
            Shape::rect_filled(egui::Rect::from_min_size(c + vec2(1.0, -8.0), vec2(7.0, 7.0)), look::radius(2.0), l.dim),
            Shape::rect_filled(egui::Rect::from_min_size(c + vec2(-8.0, 1.0), vec2(7.0, 7.0)), look::radius(2.0), l.dim),
            Shape::rect_filled(egui::Rect::from_min_size(c + vec2(1.0, 1.0), vec2(7.0, 7.0)), look::radius(2.0), l.dim),
        ],
        HeadingIcon::Speaker => vec![
            Shape::convex_polygon(vec![c + vec2(-8.0, -3.0), c + vec2(-4.0, -3.0), c + vec2(1.0, -7.0), c + vec2(1.0, 7.0), c + vec2(-4.0, 3.0), c + vec2(-8.0, 3.0)], l.accent, Stroke::NONE),
            Shape::line(vec![c + vec2(4.0, -3.0), c + vec2(5.5, 0.0), c + vec2(4.0, 3.0)], line),
            Shape::line(vec![c + vec2(7.0, -6.0), c + vec2(9.5, 0.0), c + vec2(7.0, 6.0)], line),
        ],
    };
    ui.painter().extend(shapes);
}

/// A page with nothing to show yet: a faint picture of what goes
/// there, above the words that say so.
fn empty_picture(ui: &mut egui::Ui, l: &Look, kind: Kind) {
    let (frame, _) = ui.allocate_exact_size(Vec2::new(220.0, 110.0), egui::Sense::hover());
    let frame = egui::Rect::from_min_size(frame.min.round(), frame.size());
    // A shade that shows on a page and on a tile alike.
    ui.painter().rect_filled(frame, look::radius(l.panel_radius), l.raised.gamma_multiply(0.45));
    ui.painter().extend(device_drawing(frame.shrink(10.0), kind, l));
    ui.add_space(6.0);
}

/// How many notches the mouse wheel was turned over `over` this frame
/// (away from the user is more), for a volume slider to follow. While
/// the pointer is over it the page behind doesn't scroll. Nothing with
/// Ctrl held: that is for the size of the whole window.
fn wheel_over(ui: &egui::Ui, over: &egui::Response) -> f32 {
    if !over.hovered() || !over.enabled() {
        return 0.0;
    }
    ui.input_mut(|input| {
        if input.modifiers.ctrl {
            return 0.0;
        }
        let turned: f32 = input
            .events
            .iter()
            .map(|event| match event {
                egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta, .. } => delta.y,
                egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, .. } => delta.y / 50.0,
                _ => 0.0,
            })
            .sum();
        (input.smooth_scroll_delta, input.raw_scroll_delta) = (Vec2::ZERO, Vec2::ZERO);
        turned
    })
}

/// The wheel on a volume kept as a whole number: `step` a notch, between `lowest` and `highest`.
fn wheel_whole(ui: &egui::Ui, over: &egui::Response, value: &mut u8, step: f32, lowest: u8, highest: u8) -> bool {
    let before = *value;
    let turned = wheel_over(ui, over);
    if turned != 0.0 {
        *value = (f32::from(*value) + (turned * step).round()).clamp(f32::from(lowest), f32::from(highest)) as u8;
    }
    *value != before
}

/// The room between two cards, beside or above each other.
const CARD_GAP: f32 = 14.0;

/// The Sound page's own tabs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum SoundTab {
    /// The microphone and its effects, the channels, and where each one goes.
    #[default]
    Microphone,
    Soundboard,
}

/// A button that closes another maker's app and stops the services it
/// leaves running, with what came of it beside it. Nothing is drawn for
/// an app Breakerbox doesn't know how to close. The closing is done off
/// the window's own thread: stopping a service can take a while.
fn close_offer(ui: &mut egui::Ui, l: &Look, app: &str, said: &std::sync::Arc<std::sync::Mutex<Option<String>>>) {
    if crate::closing::words_of(app).is_none() {
        return;
    }
    let now = said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    let busy = now.as_deref().is_some_and(|note| note.starts_with("Closing"));
    ui.horizontal(|ui| {
        let button = ui.add_enabled(!busy, egui::Button::new(format!("Close {app}"))).on_hover_text(format!("Closes {app} and stops the services it leaves running. Anything only {app} does for your devices, like key bindings and macros, stops until you open {app} again. Windows may ask for permission."));
        if button.clicked() {
            *said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(format!("Closing {app}…"));
            let (said, app, ctx) = (said.clone(), app.to_string(), ui.ctx().clone());
            std::thread::spawn(move || {
                let done = crate::closing::ask(&app);
                *said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = done.err();
                ctx.request_repaint();
            });
        }
        if let Some(note) = now {
            ui.label(RichText::new(note).color(l.second));
        }
    });
}

/// Corsair's own collection of free iCUE profiles (found 2026-12-25): ready-made lighting that "Import iCUE profile" reads.
const FREE_PROFILES: &str = "https://www.corsair.com/de/en/explorer/icue/icue-profiles/";

/// Where new versions are put.
const DOWNLOADS: &str = "https://brockzilla.itch.io/breakerbox-hub";

/// How many single keys a layer covers, in words.
fn keys_say(keys: usize) -> String {
    match keys {
        0 => "No single keys".to_string(),
        1 => "1 single key".to_string(),
        more => format!("{more} single keys"),
    }
}

/// The color a key shows: its own, or else the keyboard's, or else
/// everything's.
fn key_color(lights: &Lighting, light: u8) -> [u8; 3] {
    let keyboards = lights.each.get(breakerbox_core::LIGHT_KEYBOARD).copied().unwrap_or(lights.all);
    lights.each.get(&crate::engine::key_light(light)).copied().unwrap_or(keyboards)
}

/// What a key shows in the picture: what the layers that cover it (by
/// itself or with the whole keyboard) come to at its place across the
/// keyboard, as the engine has it; its plain color where none does.
fn key_shown(lights: &Lighting, layers: &[breakerbox_cooling::layers::Layer], key: &breakerbox_keyboard::layout::Key, moment: f32) -> [u8; 3] {
    let size = breakerbox_keyboard::layout::SIZE;
    let at = breakerbox_cooling::own::Spot::on_keyboard(((key.x + key.wide / 2.0) / size.0, (key.y + key.high / 2.0) / size.1), breakerbox_keyboard::layout::K70_PRO.len());
    breakerbox_cooling::layers::stack_any(layers, &[breakerbox_core::LIGHT_KEYBOARD, &crate::engine::key_light(key.light)], moment, at).unwrap_or_else(|| {
        // The screen's colors and the keys pressed differ from key to key under the layers too.
        let each_key = lights.own.is_none() && matches!(lights.effect, LightEffect::Screen | LightEffect::Keys);
        let plain = key_color(lights, key.light);
        if each_key { breakerbox_cooling::effects::color_on(crate::engine::effect_of(lights.effect), plain, moment, at, lights.speed) } else { plain }
    })
}

/// Gives the picked keys a color of their own, or (`None`) takes it
/// away so they go with the keyboard again.
fn paint_keys(lights: &mut Lighting, picked: &std::collections::BTreeSet<u8>, color: Option<[u8; 3]>) {
    for light in picked {
        match color {
            Some(color) => lights.each.insert(crate::engine::key_light(*light), color),
            None => lights.each.remove(&crate::engine::key_light(*light)),
        };
    }
}

/// What kind of device a piece of other makers' gear is, for its drawing.
fn gear_kind(kind: breakerbox_gear::Kind) -> Kind {
    match kind {
        breakerbox_gear::Kind::Keyboard => Kind::Keyboard,
        breakerbox_gear::Kind::Mouse => Kind::Mouse,
        breakerbox_gear::Kind::Mat => Kind::Mat,
        breakerbox_gear::Kind::Headset => Kind::Headset,
        breakerbox_gear::Kind::Controller => Kind::Controller,
        breakerbox_gear::Kind::Hub => Kind::Hub,
        breakerbox_gear::Kind::Lights => Kind::Lights,
        breakerbox_gear::Kind::Microphone => Kind::Microphone,
        breakerbox_gear::Kind::Other => Kind::Other,
    }
}

/// A share of one as "75 %", on a slider.
fn as_percent(value: f64, _: std::ops::RangeInclusive<usize>) -> String {
    format!("{:.0} %", value * 100.0)
}

/// What was typed there, "75" or "75 %", as a share of one again.
fn from_percent(typed: &str) -> Option<f64> {
    typed.trim().trim_end_matches('%').trim().parse::<f64>().ok().map(|percent| percent / 100.0)
}

fn swatches(ui: &mut egui::Ui, l: &Look, colour: &mut [u8; 3]) {
    ui.horizontal_wrapped(|ui| {
        // Close enough for the plus to stay on the same line in the narrowest panel.
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for (name, rgb) in SWATCHES {
            let (square, response) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
            let response = response.on_hover_text(name);
            ui.painter().rect_filled(square, look::radius(7.0), Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
            if *colour == rgb {
                ui.painter().rect_stroke(square.expand(2.0), look::radius(9.0), egui::Stroke::new(2.0_f32, l.accent), egui::StrokeKind::Outside);
            }
            if response.clicked() {
                *colour = rgb;
            }
        }
        // Any other color: a square like the rest, marked with a plus.
        ui.spacing_mut().interact_size = Vec2::splat(26.0);
        let any = ui.color_edit_button_srgb(colour).on_hover_text("Any other color");
        ui.painter().rect_filled(any.rect.expand(0.5), 0.0_f32, l.surface);
        ui.painter().rect_filled(any.rect, look::radius(7.0), Color32::from_rgb(colour[0], colour[1], colour[2]));
        ui.painter().rect_stroke(any.rect, look::radius(7.0), egui::Stroke::new(1.0_f32, l.dim.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        let pale = u32::from(colour[0]) * 3 + u32::from(colour[1]) * 6 + u32::from(colour[2]) > 1280;
        ui.painter().text(any.rect.center(), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(16.0), if pale { Color32::BLACK } else { Color32::WHITE });
    });
}

/// What the Lighting page says about the graphics card's lights. `on` is
/// the switch as it stands on the page.
fn card_says(card: &CardLights, on: bool) -> String {
    const BACK: &str = "A graphics driver update may have caused this. To use ASUS software again, turn this off and start LightingService.";
    match &card.state {
        CardState::Off if on => "Switching on…".to_string(),
        CardState::Off => "Using its own effect.".to_string(),
        CardState::InCharge => format!("{} LEDs. Settings aren't saved to the card.", card.lights),
        CardState::HeldBy(app) => format!("{app} is controlling the card."),
        CardState::NotFound => format!("Lighting not found. {BACK}"),
        CardState::Problem(number) => format!("The card rejected the color (error {number}). {BACK}"),
    }
}

/// The window's own buttons, at the far end of the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WindowButton {
    Minimize,
    /// Fill the screen, or go back to the size before.
    Fill,
    Close,
}

/// Draws one of the window's buttons. True when it was clicked.
fn window_button(ui: &mut egui::Ui, l: &Look, button: WindowButton, maximized: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 32.0), egui::Sense::click());
    let (name, over) = match button {
        WindowButton::Minimize => ("Minimize", l.raised),
        WindowButton::Fill if maximized => ("Restore", l.raised),
        WindowButton::Fill => ("Maximize", l.raised),
        WindowButton::Close => ("Close", Color32::from_rgb(0xC4, 0x2B, 0x1C)),
    };
    let response = response.on_hover_text(name);
    if response.hovered() {
        ui.painter().rect_filled(rect, look::radius(8.0), over);
    }
    let line = egui::Stroke::new(1.2_f32, if response.hovered() { l.text } else { l.dim });
    let c = egui::pos2(rect.center().x.round(), rect.center().y.round());
    let painter = ui.painter();
    match button {
        WindowButton::Minimize => {
            painter.line_segment([c + Vec2::new(-5.0, 0.5), c + Vec2::new(5.0, 0.5)], line);
        }
        WindowButton::Fill if maximized => {
            painter.rect_stroke(egui::Rect::from_min_size(c + Vec2::new(-5.0, -3.0), Vec2::splat(8.0)), 1.0_f32, line, egui::StrokeKind::Middle);
            painter.line_segment([c + Vec2::new(-3.0, -5.0), c + Vec2::new(5.0, -5.0)], line);
            painter.line_segment([c + Vec2::new(5.0, -5.0), c + Vec2::new(5.0, 3.0)], line);
        }
        WindowButton::Fill => {
            painter.rect_stroke(egui::Rect::from_center_size(c, Vec2::splat(10.0)), 1.0_f32, line, egui::StrokeKind::Middle);
        }
        WindowButton::Close => {
            painter.line_segment([c + Vec2::new(-5.0, -5.0), c + Vec2::new(5.0, 5.0)], line);
            painter.line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], line);
        }
    }
    response.clicked()
}

/// Which way the window would be resized from `at`: within `grip` points
/// of an edge of `window`, corners first. Nothing further in.
fn edge_at(window: egui::Rect, at: egui::Pos2, grip: f32) -> Option<egui::viewport::ResizeDirection> {
    use egui::viewport::ResizeDirection as To;
    if !window.contains(at) {
        return None;
    }
    let (west, east) = (at.x - window.left() < grip, window.right() - at.x < grip);
    let (north, south) = (at.y - window.top() < grip, window.bottom() - at.y < grip);
    match (north, south, west, east) {
        (true, _, true, _) => Some(To::NorthWest),
        (true, _, _, true) => Some(To::NorthEast),
        (_, true, true, _) => Some(To::SouthWest),
        (_, true, _, true) => Some(To::SouthEast),
        (true, ..) => Some(To::North),
        (_, true, ..) => Some(To::South),
        (_, _, true, _) => Some(To::West),
        (_, _, _, true) => Some(To::East),
        _ => None,
    }
}

/// The anti-cheat a running program belongs to, by the name people know.
fn anti_cheat_title(app: &str) -> Option<&'static str> {
    let app = app.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| app.contains(part));
    if has(&["vgc", "vgtray"]) {
        Some("Riot Vanguard")
    } else if has(&["easyanticheat", "eac_"]) {
        Some("Easy Anti-Cheat")
    } else if has(&["beservice", "bedaisy"]) {
        Some("BattlEye")
    } else if has(&["faceit"]) {
        Some("FACEIT")
    } else {
        None
    }
}

/// Why lights are paused: for anti-cheat, by its own name.
fn paused_says(app: &str) -> String {
    match anti_cheat_title(app) {
        Some(watcher) => format!("Paused while {watcher} (anti-cheat) is running. The lights stay as they are."),
        None => format!("Paused while {app} is running."),
    }
}

/// A number that glides to its new value instead of jumping.
/// Always on its way to the latest reading, faster the further off it
/// is, so it doesn't stop and start between one reading and the next.
fn glide(ui: &egui::Ui, key: impl std::hash::Hash, to: f32) -> f32 {
    let id = egui::Id::new(("glide", key));
    let frame = ui.ctx().cumulative_frame_nr();
    let step = ui.input(|input| input.stable_dt).min(0.1);
    let shown = ui.ctx().data_mut(|data| {
        let (shown, drawn) = data.get_temp_mut_or(id, (to, frame));
        // Once a frame, however many places show the number.
        if *drawn != frame {
            *drawn = frame;
            *shown += (to - *shown) * (1.0 - (-step / 0.6).exp());
            if (to - *shown).abs() < 0.5 {
                *shown = to;
            }
        }
        *shown
    });
    if shown != to {
        ui.ctx().request_repaint();
    }
    shown
}

/// A tile seeming to lift while the pointer is over it.
fn lift(ui: &egui::Ui, l: &Look, key: impl std::hash::Hash, tile: egui::Rect) {
    let lit = ui.ctx().animate_bool_with_time(egui::Id::new(("lift", key)), ui.rect_contains_pointer(tile), 0.15);
    if lit > 0.0 {
        ui.painter().rect_stroke(tile, look::radius(l.panel_radius), egui::Stroke::new(1.0_f32, l.accent.gamma_multiply(0.55 * lit)), egui::StrokeKind::Inside);
        let under = egui::Rect::from_min_max(egui::pos2(tile.left() + 24.0, tile.bottom()), egui::pos2(tile.right() - 24.0, tile.bottom() + 3.0));
        ui.painter().rect_filled(under, look::radius(3.0), l.accent.gamma_multiply(0.25 * lit));
    }
}

/// A tile with something on it, lit softly along its edge while the
/// pointer is over it.
fn show_tile<R>(ui: &mut egui::Ui, l: &Look, inside: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let shown = tile(l).show(ui, inside);
    let place = shown.response.rect;
    let lit = ui.ctx().animate_bool_with_time(ui.id().with(("tile", place.min.x as i32, place.min.y as i32)), ui.rect_contains_pointer(place), 0.18);
    if lit > 0.0 {
        ui.painter().rect_stroke(place, look::radius(l.panel_radius), egui::Stroke::new(1.0_f32, l.accent.gamma_multiply(0.4 * lit)), egui::StrokeKind::Inside);
    }
    shown
}

/// A tile: the solid rounded block everything sits on.
fn tile(l: &Look) -> egui::Frame {
    egui::Frame::new()
        .fill(l.surface)
        .corner_radius(look::radius(l.panel_radius))
        .inner_margin(Margin::same(18))
        .stroke(egui::Stroke::new(1.0_f32, l.raised))
        .shadow(look::glow_shadow(l))
}

/// A tick box: a small square that fills with the accent and draws its
/// tick when on, its words beside it. Every yes-or-no that isn't a
/// sliding switch is one of these.
fn tick_box(ui: &mut egui::Ui, on: &mut bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let text: egui::WidgetText = text.into();
    let side = 18.0;
    let gap = if text.is_empty() { 0.0 } else { 8.0 };
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
    let size = Vec2::new((side + gap + galley.size().x).ceil(), ui.spacing().interact_size.y.max(galley.size().y.ceil()));
    let (area, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    if ui.is_rect_visible(area) {
        let (accent, ink, words, empty) = (ui.visuals().hyperlink_color, ui.visuals().panel_fill, ui.visuals().text_color(), ui.visuals().widgets.inactive.bg_fill);
        let how = ui.ctx().animate_bool_with_time(response.id, *on, 0.14);
        let over = ui.ctx().animate_bool_with_time(response.id.with("over"), response.hovered(), 0.12);
        let square = egui::Rect::from_min_size(egui::pos2(area.left().round(), (area.center().y - side / 2.0).round()), Vec2::splat(side));
        ui.painter().rect_filled(square, look::radius(5.0), empty.lerp_to_gamma(accent, how));
        ui.painter().rect_stroke(square, look::radius(5.0), egui::Stroke::new(1.0_f32, words.gamma_multiply(0.3 + 0.3 * over).lerp_to_gamma(accent, how)), egui::StrokeKind::Inside);
        if how > 0.0 {
            // The tick draws itself: down to its corner, then up.
            let (from, corner, to) = (square.min + Vec2::new(4.5, 9.5), square.min + Vec2::new(7.5, 12.5), square.min + Vec2::new(13.5, 5.5));
            let pen = egui::Stroke::new(2.0_f32, ink);
            ui.painter().line_segment([from, from + (corner - from) * (how / 0.4).min(1.0)], pen);
            if how > 0.4 {
                ui.painter().line_segment([corner, corner + (to - corner) * ((how - 0.4) / 0.6).min(1.0)], pen);
            }
        }
        ui.painter().galley(egui::pos2((square.right() + gap).round(), (area.center().y - galley.size().y / 2.0).round()), galley, words);
    }
    response
}

/// A box to type in, with a thin edge so it reads as one before it is
/// clicked (the toolkit's own is a shade barely darker than the tile).
fn type_box(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    let response = ui.add(edit.margin(egui::Margin::symmetric(8, 5)));
    if !response.has_focus() && ui.is_rect_visible(response.rect) {
        let over = ui.ctx().animate_bool_with_time(response.id.with("edge"), response.hovered(), 0.12);
        let corner = ui.visuals().widgets.inactive.corner_radius;
        ui.painter().rect_stroke(response.rect, corner, egui::Stroke::new(1.0_f32, ui.visuals().text_color().gamma_multiply(0.16 + 0.2 * over)), egui::StrokeKind::Inside);
    }
    response
}

/// The one button on a card that carries its main action: filled with
/// the accent, a touch lighter under the pointer.
fn primary(ui: &mut egui::Ui, l: &Look, says: &str) -> egui::Response {
    let button = ui.add(egui::Button::new(RichText::new(says).color(l.on_accent)).fill(l.accent));
    let over = ui.ctx().animate_bool_with_time(button.id.with("over"), button.hovered(), 0.12);
    if over > 0.0 {
        ui.painter().rect_filled(button.rect, look::radius(l.control_radius), Color32::from_white_alpha((26.0 * over) as u8));
    }
    button
}

/// A pill saying how one thing stands, with a dot before its words: lit
/// and breathing slowly while it is on, hollow while it is off, the
/// second color when it wants a look. A click goes to its page.
fn status_pill(ui: &mut egui::Ui, l: &Look, on: Option<bool>, says: &str) -> egui::Response {
    status_pill_as(ui, l, on, says, Vec2::ZERO, l.panel_radius)
}

/// The same, at least `least` in size (its dot and words in the middle) and with corners this round.
fn status_pill_as(ui: &mut egui::Ui, l: &Look, on: Option<bool>, says: &str, least: Vec2, round: f32) -> egui::Response {
    let galley = egui::WidgetText::from(says).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let pad = ui.spacing().button_padding;
    let needed = (pad.x * 2.0 + 16.0 + galley.size().x).ceil();
    let size = Vec2::new(needed.max(least.x), ui.spacing().interact_size.y.max((galley.size().y + pad.y * 2.0).ceil()).max(least.y));
    let (area, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let spare = ((size.x - needed) / 2.0).floor();
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(area) {
        let over = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        ui.painter().rect_filled(area, look::radius(round), l.surface);
        ui.painter().rect_stroke(area, look::radius(round), egui::Stroke::new(1.0_f32, l.raised.lerp_to_gamma(l.accent, over * 0.7)), egui::StrokeKind::Inside);
        let dot = egui::pos2((area.left() + spare + pad.x + 4.0).round(), area.center().y.round());
        match on {
            Some(true) => {
                // Only while the window is the one in use: nothing is redrawn for it otherwise.
                let beat = if ui.input(|input| input.focused) {
                    ui.ctx().request_repaint_after(Duration::from_millis(66));
                    (ui.input(|input| input.time) as f32 * 2.2).sin() * 0.5 + 0.5
                } else {
                    0.0
                };
                ui.painter().circle_filled(dot, 6.0 + 2.5 * beat, l.good.gamma_multiply(0.26 * (1.0 - 0.6 * beat)));
                ui.painter().circle_filled(dot, 4.0, l.good);
            }
            Some(false) => {
                ui.painter().circle_stroke(dot, 3.5, egui::Stroke::new(1.5_f32, l.dim));
            }
            None => {
                ui.painter().circle_filled(dot, 4.0, l.second);
            }
        }
        ui.painter().galley(egui::pos2((area.left() + spare + pad.x + 16.0).round(), (area.center().y - galley.size().y / 2.0).round()), galley, l.text);
    }
    response
}

/// A small rounded label.
fn tag(ui: &mut egui::Ui, l: &Look, text: &str, fill: Color32, colour: Color32) {
    egui::Frame::new().fill(fill).corner_radius(look::radius(99.0)).inner_margin(Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.label(RichText::new(text).size(l.text_size * 0.86).color(colour));
    });
}

fn save_png(file: &Path, picture: &egui::ColorImage) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let out = std::io::BufWriter::new(std::fs::File::create(file)?);
    let mut encoder = png::Encoder::new(out, picture.size[0] as u32, picture.size[1] as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(picture.as_raw())?;
    Ok(())
}

impl eframe::App for Panel {
    #[cfg(debug_assertions)]
    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        if let Some(film) = &mut self.film {
            film.input(input);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // (The first few build the fonts and read every settings file.)
        let _drawing = crate::log::doing(&format!("drawing the window ({:?})", self.section), Duration::from_millis(if ctx.cumulative_pass_nr() < 3 { 3000 } else { 700 }));
        let began = Instant::now();
        self.draw(ctx);
        crate::log::drawn(began.elapsed());
        self.camera_smooth.took(began.elapsed(), Instant::now());
    }
}

/// Asks for the next picture of something that moves. In the window the
/// user is working in, as soon as `every` says; in one that is only
/// there beside a game or another program, ten times a second: enough
/// for level bars to be followed, at a third of the work.
fn lively(ctx: &egui::Context, every: Duration) {
    let (focused, frame) = ctx.input(|input| (input.focused, input.predicted_dt));
    let every = if focused { every } else { every.max(Duration::from_millis(100)) };
    // egui takes a frame's length off whatever is asked for, so as not to
    // come late. Left at that, 33 ms came after 17: twice the pictures
    // meant (measured: 60 a second). It is added back here.
    ctx.request_repaint_after(every + Duration::try_from_secs_f32(frame).unwrap_or_default());
}

/// What the engine said at one look.
struct Heard {
    devices: Reply,
    sensors: Reply,
    cooling: Option<Reply>,
}

impl Heard {
    fn ask(engine: &Engine, with_cooling: bool) -> Heard {
        Heard { devices: engine.ask(Request::Devices), sensors: engine.ask(Request::Sensors), cooling: with_cooling.then(|| engine.ask(Request::Cooling)) }
    }
}

/// Asks the engine for the fans' speeds five times a second, away from
/// the window's own thread, while they are wanted.
struct SpeedsBehind {
    wanted: Arc<std::sync::atomic::AtomicBool>,
    said: Arc<std::sync::Mutex<Vec<(String, u16)>>>,
}

impl SpeedsBehind {
    fn start(engine: Arc<Engine>, ctx: egui::Context) -> SpeedsBehind {
        use std::sync::atomic::Ordering;
        let wanted = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let said: Arc<std::sync::Mutex<Vec<(String, u16)>>> = Arc::default();
        let (asked, into) = (wanted.clone(), said.clone());
        std::thread::spawn(move || {
            // Ends when the window (which holds the other end) is gone.
            while Arc::strong_count(&asked) > 1 {
                if asked.load(Ordering::SeqCst)
                    && let Reply::Speeds(speeds) = engine.ask(Request::Speeds)
                    && !speeds.is_empty()
                {
                    *into.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = speeds;
                    ctx.request_repaint();
                }
                std::thread::sleep(crate::engine::SPEEDS_EVERY);
            }
        });
        SpeedsBehind { wanted, said }
    }

    /// What was heard since the last look.
    fn take(&self) -> Vec<(String, u16)> {
        std::mem::take(&mut *self.said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }
}

/// Asks the engine away from the window's own thread.
struct Behind {
    asks: std::sync::mpsc::Sender<bool>,
    said: Arc<std::sync::Mutex<Option<Heard>>>,
    busy: Arc<std::sync::atomic::AtomicBool>,
}

impl Behind {
    fn start(engine: Arc<Engine>, ctx: egui::Context) -> Behind {
        use std::sync::atomic::Ordering;
        let (asks, asked) = std::sync::mpsc::channel::<bool>();
        let said: Arc<std::sync::Mutex<Option<Heard>>> = Arc::default();
        let busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (into, done) = (said.clone(), busy.clone());
        // Ends when the window (the only asker) is gone.
        std::thread::spawn(move || {
            for with_cooling in asked {
                let heard = Heard::ask(&engine, with_cooling);
                *into.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(heard);
                done.store(false, Ordering::SeqCst);
                ctx.request_repaint();
            }
        });
        Behind { asks, said, busy }
    }

    /// Asks, unless the last question is still out.
    fn ask(&self, with_cooling: bool) {
        use std::sync::atomic::Ordering;
        if !self.busy.swap(true, Ordering::SeqCst) && self.asks.send(with_cooling).is_err() {
            self.busy.store(false, Ordering::SeqCst);
        }
    }

    fn take(&self) -> Option<Heard> {
        self.said.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take()
    }
}

impl Panel {
    /// One frame of the window.
    /// Notes whether Breakerbox Camera is switched on, after a try at
    /// offering it didn't work out.
    fn camera_offered(&mut self, on: bool) {
        let mut effects = self.cams.effects();
        effects.offered = on;
        let _ = self.cams.set_effects(effects.clone());
        self.camera_effects = effects;
    }

    /// Shows a camera's picture, or stops showing any.
    fn show_camera(&mut self, path: Option<String>) {
        self.cams.preview(path.as_deref());
        self.camera_effects = self.cams.effects();
        // Switched on, and not offered (it couldn't be at start, say):
        // tried again, and said if it can't be.
        if self.shots.is_none()
            && self.camera_effects.offered
            && self.camera_offer_job.is_none()
            && !crate::vcam::is_offered()
            && let Err(why) = crate::vcam::offer(true)
        {
            self.camera_offer_note = why;
            self.camera_offered(false);
        }
        (self.camera_preview, self.camera_picture, self.camera_picture_problem) = (path, None, None);
    }

    fn draw(&mut self, ctx: &egui::Context) {
        self.frames += 1;
        // A camera's picture is only read while its page is open.
        if self.section != Section::Camera {
            self.camera_auto_shown = false;
            if self.camera_preview.is_some() {
                self.show_camera(None);
            }
        }
        match asked_of(self.tray.as_ref().and_then(|tray| tray.poll()), self.only.asked()) {
            Some(Wake::Quit) => {
                self.after.set(After::Quit);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Some(Wake::Open) => ctx.send_viewport_cmd(egui::ViewportCommand::Focus),
            None => {}
        }
        if self.applied != Some(self.theme) {
            look::apply(ctx, &self.theme);
            self.applied = Some(self.theme);
        }
        // The interface size: the user's own, times the window's when it
        // follows the window. Worked out from the window's real pixels, so
        // the size itself doesn't feed back into it.
        let native = ctx.native_pixels_per_point().unwrap_or(1.0).max(0.1);
        let window = ctx.viewport_rect().size() * ctx.pixels_per_point() / native;
        ctx.set_zoom_factor(look::zoom_for(&self.theme, Some((window.x, window.y))));
        let refresh = if matches!(self.section, Section::Cooling | Section::Lighting | Section::Mouse | Section::Keyboard | Section::Camera | Section::Sound) { Duration::from_secs(1) } else { REFRESH };
        // A test draws made-up devices, and a busy PC can take over a second
        // for one drawing: the engine must not be asked in the middle of it
        // (two tests failed that way once, with a game running beside them).
        let refresh = if cfg!(test) { Duration::from_secs(3600) } else { refresh };
        let said = self.behind.as_ref().and_then(Behind::take);
        if let Some(said) = said {
            self.heard(said);
        }
        // On the Cooling page the speeds come more often than the rest.
        if self.asks_behind && self.shots.is_none() {
            let wanted = self.section == Section::Cooling;
            if wanted || self.speeds_behind.is_some() {
                let behind = self.speeds_behind.get_or_insert_with(|| SpeedsBehind::start(self.engine.clone(), ctx.clone()));
                behind.wanted.store(wanted, std::sync::atomic::Ordering::SeqCst);
                for (serial, rpm) in behind.take() {
                    if let Some(fan) = self.cooling.fans.iter_mut().find(|fan| fan.serial == serial) {
                        fan.rpm = Some(rpm);
                    }
                }
            }
        }
        match self.refreshed {
            // The first look is waited for: the window opens with it.
            None => self.refresh(),
            Some(at) if at.elapsed() >= refresh => {
                if self.asks_behind {
                    self.refresh_behind(ctx);
                } else {
                    self.refresh();
                }
            }
            Some(_) => {}
        }
        ctx.request_repaint_after(TICK);

        crate::changes::held(ctx.input(|input| input.pointer.any_down()));
        self.change_keys(ctx);
        self.read_again();
        let l = look::look(&self.theme);
        // A soft light behind the page, that moves to the tab that is open.
        let whole = ctx.viewport_rect();
        let behind = ctx.layer_painter(egui::LayerId::background());
        behind.rect_filled(whole, 0.0_f32, l.background);
        let over: f32 = ctx.data(|data| data.get_temp(egui::Id::new("light over"))).unwrap_or(whole.width() * 0.2);
        let over = ctx.animate_value_with_time(egui::Id::new("light at"), over, 0.45);
        behind.extend(look::ambient(whole, over, &l));
        egui::TopBottomPanel::top("nav")
            .exact_height(BAR)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(Margin::symmetric(20, 0)))
            .show(ctx, |ui| self.nav(ui, &l));
        if !self.cooling.over.is_empty() {
            egui::TopBottomPanel::top("hot")
                .show_separator_line(false)
                .frame(egui::Frame::new().inner_margin(Margin { left: 20, right: 20, top: 12, bottom: 0 }))
                .show(ctx, |ui| {
                    egui::Frame::new().fill(HOT.gamma_multiply(0.16)).stroke(egui::Stroke::new(1.0_f32, HOT)).corner_radius(look::radius(l.control_radius)).inner_margin(Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for over in &self.cooling.over {
                            ui.label(RichText::new(over.says()).color(l.text));
                        }
                    });
                });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin { left: 20, right: 20, top: 18, bottom: 20 }))
            .show(ctx, |ui| {
                // A page just switched to fades in and settles upward.
                let since = match self.section_shown {
                    Some((shown, at)) if shown == self.section => at,
                    Some(_) => Some(Instant::now()),
                    None => None,
                };
                self.section_shown = Some((self.section, since));
                let arrived = since.map_or(1.0, |at| (at.elapsed().as_secs_f32() / 0.22).min(1.0));
                if arrived < 1.0 {
                    let settled = 1.0 - (1.0 - arrived).powi(3);
                    ui.set_opacity(0.15 + 0.85 * settled);
                    ui.add_space(((1.0 - settled) * 14.0).round());
                    ui.ctx().request_repaint();
                }
                // The first-run walk-through takes the page's place until it is done or skipped.
                if self.welcome.is_some() {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.welcome_page(ui, &l));
                    return;
                }
                match self.section {
                Section::Home => self.home_page(ui, &l),
                Section::Cooling => self.cooling_page(ui, &l),
                Section::Lighting => self.lighting_page(ui, &l),
                Section::Headset => self.headset_page(ui, &l),
                Section::Startup => self.startup_page(ui, &l),
                Section::Controller => self.controller_page(ui, &l),
                Section::Mouse => {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        // Side by side where there is room: the mouse's
                        // settings, and its buttons.
                        self.mice_page(ui, &l);
                    });
                }
                Section::Keyboard => self.keyboard_page(ui, &l),
                Section::Camera => self.camera_page(ui, &l),
                Section::Sound => self.sound_page(ui, &l),
                Section::Look => self.look_page(ui, &l),
                Section::About => {
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.about_page(ui, &l));
                }
                }
            });

        self.profile_window(ctx, &l);
        self.network_window(ctx, &l);
        self.bubbles(ctx, &l);
        // With no frame of Windows' own, the window's edges are Breakerbox's
        // to draw and to be resized by. Last in the frame, so the pointer's
        // shape at an edge wins over whatever lies under it.
        let whole = ctx.viewport_rect();
        if !ctx.input(|input| input.viewport().maximized.unwrap_or(false)) {
            // One of the screen's dots wide, whatever the interface size.
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window-edge"))).rect_stroke(
                whole,
                0.0_f32,
                egui::Stroke::new(1.0 / ctx.pixels_per_point(), l.raised),
                egui::StrokeKind::Inside,
            );
            if let Some(direction) = ctx.pointer_hover_pos().and_then(|at| edge_at(whole, at, 6.0)) {
                use egui::viewport::ResizeDirection as To;
                ctx.set_cursor_icon(match direction {
                    To::North | To::South => egui::CursorIcon::ResizeVertical,
                    To::East | To::West => egui::CursorIcon::ResizeHorizontal,
                    To::NorthWest | To::SouthEast => egui::CursorIcon::ResizeNwSe,
                    To::NorthEast | To::SouthWest => egui::CursorIcon::ResizeNeSw,
                });
                if ctx.input(|input| input.pointer.primary_pressed()) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
            }
        }
        // Windows 11 rounds the corners of a window with a frame of its
        // own; asked for here, once the window is there.
        if self.frames == 3 {
            platform::round_corners(breakerbox_core::NAME);
        }

        // The look is saved once the pointer is let go, not on every step
        // of a slider.
        if self.theme != self.stored && !ctx.input(|input| input.pointer.any_down()) && look::save(&self.dir, &self.theme).is_ok() {
            self.stored = self.theme;
            crate::changes::ring();
        }
        if ctx.input(|input| input.viewport().close_requested()) && self.shots.is_none() {
            self.remember_place(ctx);
        }
        self.shots_step(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_plain() {
        assert_eq!(support_label(Support::Planned), "Coming");
        assert_eq!(support_label(Support::Unknown), "Not known yet");
    }

    use breakerbox_devices::{Lister, Present};

    struct NothingPlugged;

    impl Lister for NothingPlugged {
        fn present(&self) -> Vec<Present> {
            Vec::new()
        }
        fn running(&self) -> Vec<String> {
            Vec::new()
        }
    }

    fn device(name: &str, maker: Maker, kind: Kind, held_by: Option<&str>) -> DeviceInfo {
        DeviceInfo {
            id: name.to_string(),
            vid: 0,
            pid: 0,
            name: name.to_string(),
            maker,
            kind,
            support: Support::Planned,
            held_by: held_by.map(str::to_string),
        }
    }

    /// A panel on one page with made-up devices and a temperature, to be
    /// drawn by the toolkit alone: no window, and nothing asked of Windows.
    fn panel(name: &str, section: Section) -> Panel {
        let engine = Arc::new(crate::engine::spawn(Arc::new(NothingPlugged), Vec::new(), None, None));
        let only = platform::only_instance(&format!("unit-window-{name}-{section:?}"), platform::Ask::Show).expect("a name of its own");
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-window-{name}-{}", std::process::id()));
        // A start-up list of the test's own: Windows' real one is never
        // touched.
        let autostart = Autostart::at(&format!(r"{}unit-{}-window-{name}-{section:?}", crate::autostart::TEST_LISTS, std::process::id()), "Breakerbox");
        let ties = Ties { tray: None, only: Rc::new(only), autostart };
        let mut panel = Panel::new(engine, ties, Rc::new(Cell::new(After::Tray)), dir, None, Vec::new());
        panel.section = section;
        // The fan control card as it is before it shrinks to a pill.
        panel.cooling_card_open = true;
        panel.devices = vec![
            device("iCUE LINK System Hub", Maker::Corsair, Kind::Hub, Some("iCUE")),
            device("K70 RGB PRO", Maker::Corsair, Kind::Keyboard, Some("iCUE")),
            device("POWERPLAY", Maker::Logitech, Kind::Mat, None),
            device("Wave:3", Maker::Elgato, Kind::Microphone, Some("Wave Link")),
        ];
        panel.readings = vec![Reading { id: "gpu0".into(), label: "A graphics card".into(), celsius: 30.0 }];
        panel.cooling = sample_cooling();
        // A made-up camera, so the Camera page has its sliders to draw.
        panel.everything_plugged = true;
        panel.mice = Rc::new(crate::mouse::Sample::default());
        panel.mouse_now = panel.mice.look();
        panel.cams = Box::new(crate::camera::Sample::default());
        panel.cameras = crate::camera::Sample::default().0;
        // The engine already knows where the made-up fans sit, as it
        // would once the page had been open: nothing is waiting to be
        // sent to it.
        let serials: Vec<String> = panel.cooling.fans.iter().filter(|fan| !fan.pump).map(|fan| fan.serial.clone()).collect();
        panel.layout = case::Layout::default();
        panel.layout.settle(&serials, false);
        (panel.cooling.lighting.place, panel.cooling.lighting.place_down) = in_the_case(&panel.layout, &panel.cooling.fans);
        panel
    }

    fn collect_text(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => texts.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_text(shape, texts)),
            _ => {}
        }
    }

    /// Counts the soft-edged shapes: a glow is one.
    fn count_soft(shape: &egui::Shape, count: &mut usize) {
        match shape {
            egui::Shape::Rect(rect) if rect.blur_width > 0.0 => *count += 1,
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| count_soft(shape, count)),
            _ => {}
        }
    }

    /// Counts the pictures drawn (the logo is one).
    fn count_pictures(shape: &egui::Shape, count: &mut usize) {
        match shape {
            egui::Shape::Rect(rect) if rect.brush.as_ref().is_some_and(|brush| matches!(brush.fill_texture_id, egui::TextureId::Managed(id) if id != 0)) => *count += 1,
            egui::Shape::Mesh(mesh) if matches!(mesh.texture_id, egui::TextureId::Managed(id) if id != 0) => *count += 1,
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| count_pictures(shape, count)),
            _ => {}
        }
    }

    /// Draws the panel in a window of this many pixels until it settles,
    /// and gives back everything that was drawn in the last frame.
    fn shapes(panel: &mut Panel, ctx: &egui::Context, pixels: (f32, f32)) -> Vec<egui::Shape> {
        let mut last = Vec::new();
        for _ in 0..4 {
            // Keep the made-up devices: no asking the engine.
            panel.refreshed = Some(Instant::now());
            panel.stored = panel.theme;
            let points = egui::vec2(pixels.0, pixels.1) / ctx.pixels_per_point();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, points)),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| panel.draw(ctx));
            last = output.shapes.into_iter().map(|clipped| clipped.shape).collect();
        }
        last
    }

    /// Every piece of text drawn. In a development build the toolkit
    /// writes "Unaligned" beside anything that has landed between two
    /// pixels.
    /// Everything said on every one of the Sound page's own tabs, one after another.
    fn drawn_tabs(panel: &mut Panel, ctx: &egui::Context, size: (f32, f32)) -> Vec<String> {
        let showing = panel.sound_tab;
        let mut texts = Vec::new();
        for tab in [SoundTab::Microphone, SoundTab::Soundboard] {
            panel.sound_tab = tab;
            texts.extend(drawn(panel, ctx, size));
        }
        panel.sound_tab = showing;
        texts
    }

    fn drawn(panel: &mut Panel, ctx: &egui::Context, pixels: (f32, f32)) -> Vec<String> {
        let mut texts = Vec::new();
        for shape in &shapes(panel, ctx, pixels) {
            collect_text(shape, &mut texts);
        }
        texts
    }

    fn soft_shapes(panel: &mut Panel, ctx: &egui::Context) -> usize {
        let mut count = 0;
        for shape in &shapes(panel, ctx, (1180.0, 1500.0)) {
            count_soft(shape, &mut count);
        }
        count
    }

    #[test]
    fn what_moves_is_drawn_thirty_times_a_second_in_use_and_ten_times_beside_a_game() {
        for (focused, wanted) in [(true, 33u128), (false, 100)] {
            let ctx = egui::Context::default();
            let asked = Arc::new(std::sync::Mutex::new(Vec::new()));
            let heard = asked.clone();
            ctx.set_request_repaint_callback(move |info| heard.lock().unwrap().push(info.delay));
            for round in 0..4 {
                asked.lock().unwrap().clear();
                let input = egui::RawInput { focused, time: Some(f64::from(round) / 30.0), ..Default::default() };
                let _ = ctx.run(input, |ctx| lively(ctx, Duration::from_millis(33)));
            }
            let soonest = asked.lock().unwrap().iter().min().copied().expect("the next picture was asked for");
            assert!(soonest.as_millis().abs_diff(wanted) <= 1, "focused {focused}: asked for after {soonest:?}");
        }
    }

    /// What one drawing of each page costs, on a real PC: laying the page
    /// out, and turning it into triangles for the graphics card.
    #[test]
    #[ignore = "measures on a real PC"]
    fn what_a_drawing_costs_on_this_pc() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        for section in PAGES {
            let mut panel = panel("costs", section);
            panel.micout = Rc::new(crate::micout::Sample::default());
            let (mut drawing, mut turning, mut count, mut points) = (Duration::ZERO, Duration::ZERO, 0u32, 0usize);
            for round in 0..130 {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1920.0, 1010.0))), time: Some(f64::from(round) / 30.0), ..Default::default() };
                let began = Instant::now();
                let output = ctx.run(input, |ctx| panel.draw(ctx));
                let drawn = Instant::now();
                let meshes = ctx.tessellate(output.shapes, 1.0);
                // The first ones build fonts and fade the page in.
                if round >= 30 {
                    (drawing, turning, count) = (drawing + (drawn - began), turning + drawn.elapsed(), count + 1);
                    points = meshes.iter().map(|mesh| if let egui::epaint::Primitive::Mesh(mesh) = &mesh.primitive { mesh.vertices.len() } else { 0 }).sum();
                }
            }
            println!("COST {section:?}: drawing {:.2} ms, triangles {:.2} ms, {points} points", drawing.as_secs_f64() * 1000.0 / f64::from(count), turning.as_secs_f64() * 1000.0 / f64::from(count));
        }
    }

    const PAGES: [Section; 10] = [Section::Startup, Section::Home, Section::Cooling, Section::Lighting, Section::Mouse, Section::Keyboard, Section::Camera, Section::Sound, Section::Look, Section::About];

    #[test]
    fn the_mouse_page_lists_the_buttons_and_saves_new_jobs_to_the_mouse() {
        use breakerbox_mouse::buttons::Job;
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("mouse-buttons", Section::Mouse);
        panel.mice = Rc::new(crate::mouse::Sample::default());
        panel.mouse_now = panel.mice.look();
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        for wanted in ["Buttons", "Left button", "Left click", "Side button, back", "Back", "Thumb button", "DPI shift", "Upper button by the left button", "F14", "F13", "Saved in the mouse, so they work on any PC, even without Breakerbox."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "Save to the mouse"), "nothing to save yet");
        // A job chosen and not yet saved.
        panel.mouse_jobs.insert(3, Job::Key { held: 0, key: 115 });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        for wanted in ["F24", "Not saved", "Save to the mouse", "Cancel"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        // With no left click left, it can't be saved, and the page says why.
        panel.mouse_jobs.insert(0, Job::Nothing);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        assert!(texts.iter().any(|text| text == "One button has to stay Left click."), "{texts:?}");
        // With on-board memory off, Breakerbox does them, and nothing says they don't count.
        panel.mouse_jobs.clear();
        panel.mice.set_own_memory(false);
        panel.mouse_now = panel.mice.look();
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        assert!(texts.iter().any(|text| text.starts_with("These work while Breakerbox is running.")) && !texts.iter().any(|text| text.contains("On-board memory is")), "{texts:?}");
    }

    #[test]
    fn a_camera_setting_offers_a_reset_only_when_it_has_been_changed() {
        assert!(!camera_changed((50, false), (50, false)));
        assert!(camera_changed((60, false), (50, false)));
        assert!(!camera_changed((312, true), (50, true)), "left to the camera, whatever value the camera has picked");
        assert!(camera_changed((50, false), (50, true)), "taken off automatic");
    }

    #[test]
    fn picked_keys_take_a_color_of_their_own_and_give_it_up_again() {
        let mut lights = Lighting { all: [1, 1, 1], ..Lighting::default() };
        assert_eq!(key_color(&lights, 41), [1, 1, 1], "everything's color, with nothing else said");
        // In the picture a layer shows on the keys it covers, and only there.
        {
            use breakerbox_core::{LayerMotion, LightLayer};
            let key = |light: u8| breakerbox_keyboard::layout::K70_PRO.iter().find(|key| key.light == light).expect("the key");
            let layer = |covers: &[&str]| LightLayer { name: "L".into(), on: true, covers: covers.iter().map(|name| name.to_string()).collect(), motion: LayerMotion::Steady, colors: vec![(0, [0, 200, 0, 255])], millis: 4000, brightness: 100, reverse: false, width: 100, down: false, own: None };
            let shown = |covers: &[&str], light: u8| {
                let layered = Lighting { layers: vec![layer(covers)], ..lights.clone() };
                key_shown(&layered, &crate::engine::layers_of(&layered), key(light), 0.0)
            };
            assert_eq!([shown(&["key:41"], 41), shown(&["key:41"], 44), shown(&["keyboard"], 44), shown(&["memory"], 44)], [[0, 200, 0], [1, 1, 1], [0, 200, 0], [1, 1, 1]]);
        }
        lights.each.insert(breakerbox_core::LIGHT_KEYBOARD.to_string(), [2, 2, 2]);
        assert_eq!(key_color(&lights, 41), [2, 2, 2], "the keyboard's color");
        let picked = [41u8, 44].into_iter().collect();
        paint_keys(&mut lights, &picked, Some([9, 0, 0]));
        assert_eq!([41, 44, 4].map(|light| key_color(&lights, light)), [[9, 0, 0], [9, 0, 0], [2, 2, 2]]);
        paint_keys(&mut lights, &[44u8].into_iter().collect(), None);
        assert_eq!([41, 44].map(|light| key_color(&lights, light)), [[9, 0, 0], [2, 2, 2]]);
    }

    #[test]
    fn the_keyboard_page_shows_the_keys_once_its_lights_are_on() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("keyboard", Section::Keyboard);
        panel.cooling.keyboard = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        // Any keyboard: its keys, and swapping them; no lights.
        assert!(texts.iter().any(|text| text == "Your keyboard") && texts.iter().any(|text| text == "Esc") && !texts.iter().any(|text| text == "Lights"), "{texts:?}");
        panel.cooling.keyboard = Some(StripLights { state: MemoryState::Off });
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        // Lights off: the keys are still shown (for what they do), their colors not.
        assert!(texts.iter().any(|text| text == "Lights") && texts.iter().any(|text| text == "Esc") && !texts.iter().any(|text| text == "WHOLE KEYBOARD"), "{texts:?}");
        panel.cooling.keyboard = Some(StripLights { state: MemoryState::InCharge });
        panel.cooling.lighting.keyboard = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        for wanted in ["K70 RGB PRO", "Esc", "Space", "Enter", "F12", "WHOLE KEYBOARD", "Custom color", "Follows the color on the Lighting page.", "Pick all", "Prev", "Prof", "Light", "Lock", "Click keys, or drag over several, to give them their own color."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        // What a key does: one key picked, and the list of remaps.
        use breakerbox_keyboard::remap::Remap;
        assert!(texts.iter().any(|text| text == "WHAT A KEY DOES") && texts.iter().any(|text| text == "Click a key to change what it does."), "{texts:?}");
        assert!(!texts.iter().any(|text| text == "Apply"), "nothing to apply yet: {texts:?}");
        panel.keys_picked = [57u8].into_iter().collect();
        panel.remaps_saved = Ok(vec![Remap { from: 0xE05B, to: 0 }]);
        panel.remaps_wanted = Some(vec![Remap { from: 0x3A, to: 0x1D }, Remap { from: 0xE05B, to: 0 }]);
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        for wanted in ["Caps acts as", "Left Ctrl", "Caps → Left Ctrl", "Left Win → Nothing", "Remove", "Apply", "Cancel"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        panel.keys_picked = [122u8].into_iter().collect();
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert!(texts.iter().any(|text| text == "Fn is built into the keyboard and can't be changed."), "{texts:?}");
        panel.remaps_saved = Err("Windows has key remaps from another program that Breakerbox Hub can't read. They are left as they are.".into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert!(!texts.iter().any(|text| text == "Apply") && texts.iter().any(|text| text.starts_with("Windows has key remaps from another program")), "{texts:?}");
        panel.remaps_saved = Ok(Vec::new());
        panel.remaps_wanted = None;
        panel.keys_picked = [41u8, 44].into_iter().collect();
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert!(texts.iter().any(|text| text == "2 KEYS PICKED") && texts.iter().any(|text| text == "Same as the keyboard"), "{texts:?}");
    }

    #[test]
    fn the_bar_along_the_top_names_every_page() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        // (With every tab there is, the name gives way to the logo in a narrower window.)
        let texts = drawn(&mut panel("bar", Section::Home), &ctx, (1400.0, 720.0));
        for page in ["Breakerbox Hub", "Startup", "Home", "Cooling", "Lighting", "Mouse", "Keyboard", "Look", "About"] {
            assert!(texts.iter().any(|text| text == page), "{page} isn't in the bar: {texts:?}");
        }
    }

    #[test]
    fn a_share_reads_as_percent_and_can_be_typed_either_way() {
        assert_eq!(as_percent(0.75, 0..=2), "75 %");
        assert_eq!((from_percent("75 %"), from_percent(" 120 "), from_percent("wide")), (Some(0.75), Some(1.2), None));
    }

    #[test]
    fn with_nothing_to_light_in_the_case_the_lighting_page_shows_no_case() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("no-case", Section::Lighting);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Processor" || text == "Arrange"), "{texts:?}");
        panel.everything_plugged = false;
        panel.devices.retain(|device| device.kind == Kind::Keyboard);
        panel.devices.iter_mut().for_each(|device| (device.vid, device.pid) = (0x1B1C, 0x1BD4));
        panel.refreshed = Some(Instant::now() + Duration::from_secs(3600));
        panel.cooling = Cooling { keyboard: Some(StripLights { state: MemoryState::Off }), ..Cooling::only(CoolingState::Off) };
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(!texts.iter().any(|text| text == "Processor" || text == "Arrange") && texts.iter().any(|text| text == "Keyboard") && texts.iter().any(|text| text.starts_with("Click a device")), "{texts:?}");
    }

    #[test]
    fn home_lists_the_sensors_with_what_each_reads() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let texts = drawn(&mut panel("sensors", Section::Home), &ctx, (1180.0, 720.0));
        for wanted in ["SENSORS", "GPU", "30 °C"] {
            assert!(texts.iter().any(|text| text == wanted), "{wanted} isn't on Home: {texts:?}");
        }
    }

    #[test]
    fn anti_cheat_is_called_by_its_name_and_offered_no_stop() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("anti-cheat", Section::Home);
        panel.cooling.memory = Some(MemoryLights { sticks: 2, state: MemoryState::HeldBy("vgtray".into()) });
        let texts = drawn(&mut panel, &ctx, (1180.0, 2400.0));
        assert!(texts.iter().any(|text| text == "paused for Riot Vanguard") && !texts.iter().any(|text| text.contains("vgtray")), "{texts:?}");
        assert!(texts.iter().any(|text| text.contains("Breakerbox never stops or touches anti-cheat")), "{texts:?}");
        assert!(!is_marked(&texts), "{texts:?}");
        assert_eq!(paused_says("BEService"), "Paused while BattlEye (anti-cheat) is running. The lights stay as they are.");
        assert_eq!(paused_says("iCUE"), "Paused while iCUE is running.");
    }

    #[test]
    fn a_fan_on_the_motherboard_has_a_tile_and_is_the_boards_until_it_has_a_preset() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("board-fan", Section::Cooling);
        panel.cooling.fans = vec![FanInfo { channel: 3, pump: false, serial: format!("{}1:3", crate::boardfans::BOARD), name: None, rpm: Some(910), celsius: None, percent: Some(45), rules: Vec::new(), preset: None, note: Some("Fan Control is running, so this fan is left to Fan Control.".into()) }];
        let texts = drawn(&mut panel, &ctx, (1180.0, 1600.0));
        for wanted in ["Motherboard fan 3", "Motherboard · header 3", "910 RPM", "The motherboard decides", "The motherboard controls this fan.", "Spin up", "Fan Control is running, so this fan is left to Fan Control."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "Flash lights" || text == "Steady speed"), "{texts:?}");
        // The Lighting page has nothing to light on it.
        panel.section = Section::Lighting;
        assert!(!drawn(&mut panel, &ctx, (1180.0, 1600.0)).iter().any(|text| text.contains("Motherboard fan")));
    }

    #[test]
    fn home_offers_to_stop_a_service_that_holds_devices() {
        use crate::other_lights::Other;
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("home-holders", Section::Home);
        panel.others = vec![Other { name: "CorsairService".into(), title: "Corsair Service".into(), maker: "Corsair", running: true }];
        for width in [820.0, 1180.0] {
            let texts = drawn(&mut panel, &ctx, (width, 2400.0));
            for wanted in ["OTHER LIGHTING SOFTWARE", "Corsair · Running", "Stop"] {
                assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!is_marked(&texts), "{texts:?}");
        }
        // Stopped, it is the pill.
        panel.others[0].running = false;
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let texts = drawn(&mut panel, &ctx, (1180.0, 2400.0));
        assert!(texts.iter().any(|text| text == "Other lighting software  ·  Stopped"), "{texts:?}");
    }

    #[test]
    fn pictures_taken_get_the_first_name_not_in_use() {
        let folder = std::env::temp_dir().join(format!("breakerbox-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let picture = egui::ColorImage::from_rgba_unmultiplied([2, 1], &[255, 0, 0, 255, 0, 255, 0, 255]);
        let first = take_picture(&folder, &picture).expect("saved");
        let second = take_picture(&folder, &picture).expect("saved");
        assert_eq!((first.file_name().unwrap().to_str(), second.file_name().unwrap().to_str()), (Some("Picture 0001.png"), Some("Picture 0002.png")));
        assert!(std::fs::metadata(&first).is_ok_and(|file| file.len() > 0));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_fans_tile_shows_where_its_speed_has_been() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("speed-past", Section::Cooling);
        let mut fans = panel.cooling.fans.clone();
        for rpm in [800u16, 950, 870] {
            fans.iter_mut().for_each(|fan| fan.rpm = Some(rpm));
            note_speeds(&mut panel.past, &fans);
        }
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 2400.0));
            assert_eq!(texts.iter().filter(|text| *text == "800 to 950 RPM in the last minute").count(), fans.len(), "at {width}: {texts:?}");
            assert!(!is_marked(&texts), "at {width}: {texts:?}");
        }
        // Never more than a minute's worth.
        for _ in 0..200 {
            note_speeds(&mut panel.past, &fans);
        }
        assert!(panel.past.values().all(|line| line.len() <= SPEEDS_KEPT));
        // A longer stretch says so.
        panel.speed_span = 300;
        let texts = drawn(&mut panel, &ctx, (1180.0, 2400.0));
        assert!(texts.iter().any(|text| text.ends_with("RPM in the last 5 minutes")) && texts.iter().any(|text| text == "15 min"), "{texts:?}");
        assert!(!is_marked(&texts), "{texts:?}");
    }

    #[test]
    fn the_sensor_tiles_sit_level_with_each_other() {
        fn tops(shape: &egui::Shape, found: &mut Vec<(String, f32)>) {
            match shape {
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| tops(shape, found)),
                egui::Shape::Text(text) => found.push((text.galley.text().to_string(), text.pos.y)),
                _ => {}
            }
        }
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("sensors-level", Section::Home);
        panel.readings.push(breakerbox_core::Reading { id: "cpu".into(), label: "CPU".into(), celsius: 51.0 });
        panel.readings.push(breakerbox_core::Reading { id: "other".into(), label: "Coolant".into(), celsius: 52.0 });
        let mut found = Vec::new();
        for shape in &shapes(&mut panel, &ctx, (1180.0, 1400.0)) {
            tops(shape, &mut found);
        }
        let at = |wanted: &str| found.iter().find(|(text, _)| text == wanted).map(|(_, top)| *top).unwrap_or_else(|| panic!("no {wanted:?}: {found:?}"));
        assert_eq!((at("30 °C"), at("30 °C")), (at("51 °C"), at("52 °C")), "{found:?}");
    }

    #[test]
    fn home_has_a_card_for_each_device_whatever_the_width() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        for width in [780.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel("cards", Section::Home), &ctx, (width, 1400.0));
            for wanted in ["DEVICES", "iCUE LINK System Hub", "K70 RGB PRO", "POWERPLAY", "Wave:3"] {
                assert!(texts.iter().any(|text| text == wanted), "{wanted} isn't on Home at {width}: {texts:?}");
            }
        }
    }

    #[test]
    fn home_lists_the_fans_as_one_group_with_how_many_and_what_else_is_inside() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("inside", Section::Home);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        for wanted in ["Fans", "3 connected · iCUE LINK hub", "AIO cooler", "Pump · 2360 RPM", "Graphics card", "Lighting · 30 LEDs", "Memory", "Lighting · 2 sticks"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} on Home: {texts:?}");
        }
        // Before Breakerbox has ever seen the hub's fans there is no group to show.
        panel.cooling = Cooling::only(CoolingState::Off);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(!texts.iter().any(|text| text == "Fans" || text == "Graphics card"), "{texts:?}");
    }

    #[test]
    fn a_sensors_line_keeps_only_the_latest_readings() {
        let mut past = BTreeMap::new();
        for step in 0..100 {
            remember(&mut past, &[Reading { id: "cpu".into(), label: "Processor".into(), celsius: step as f32 }]);
        }
        let line = &past["cpu"];
        assert_eq!(line.len(), PAST_KEPT);
        assert_eq!((line.front().copied(), line.back().copied()), (Some(100.0 - PAST_KEPT as f32), Some(99.0)));
    }

    #[test]
    fn every_kind_of_device_has_a_drawing_that_stays_inside_its_frame() {
        let l = look::look(&ThemeSettings::default());
        let frame = egui::Rect::from_min_size(egui::pos2(20.0, 30.0), Vec2::new(220.0, 96.0));
        for kind in [Kind::Hub, Kind::Cooler, Kind::Fan, Kind::Lights, Kind::Keyboard, Kind::Mouse, Kind::Mat, Kind::Microphone, Kind::Camera, Kind::Memory, Kind::Graphics, Kind::Audio, Kind::Headset, Kind::Controller, Kind::Deck, Kind::Other] {
            let shapes = device_drawing(frame, kind, &l);
            assert!(shapes.len() >= 2, "{kind:?} has next to nothing drawn");
            for shape in &shapes {
                assert!(frame.expand(0.5).contains_rect(shape.visual_bounding_rect()), "{kind:?} is drawn outside its frame: {shape:?}");
            }
        }
    }

    #[test]
    fn the_lighting_page_shows_the_case_with_every_fan_and_a_colour_for_everything() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("lighting", Section::Lighting);
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1500.0));
            for wanted in ["Colors", "Arrange", "Everything", "EFFECT", "Steady", "Rainbow wave", "Wave", "Pulse", "Watercolor", "COLOR", "BRIGHTNESS", "40 %", "Pump", "Front top", "Fan on port 3", "Rear", "Graphics card"] {
                assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!texts.iter().any(|text| text.contains("limited to")), "a limit is mentioned that isn't in force: {texts:?}");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
    }

    #[test]
    fn a_mouse_that_shows_no_color_can_be_tried_way_by_way() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("light-test", Section::Mouse);
        let key = "gear:046d:c08b".to_string();
        panel.gear_sample = Some(vec![crate::desk::Gear { key: key.clone(), name: panel.mouse_now.name.clone(), kind: breakerbox_gear::Kind::Mouse, says: None, held_by: None, moves: true, can_try: true }]);
        let has = |panel: &mut Panel, wanted: &str| drawn(panel, &ctx, (1180.0, 2200.0)).iter().any(|text| text == wanted);
        assert!(has(&mut panel, "Color not showing?") && !has(&mut panel, "Yes"));
        panel.light_test = Some((key.clone(), 2, Some(false)));
        assert!(has(&mut panel, "Is the light on the mouse purple, fading in and out?") && has(&mut panel, "Test 3 of 5. Give each color about 5 seconds.") && !has(&mut panel, "Color not showing?"));
        (panel.light_test, panel.light_tested) = (None, Some((key, None)));
        assert!(has(&mut panel, "None of the colors showed. The results are in Copy PC details on the About page."));
    }

    #[test]
    fn two_mice_have_a_tab_each_and_keep_their_own_buttons() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("two-mice", Section::Mouse);
        panel.gear_sample = Some(vec![crate::desk::Gear { key: crate::more_mice::M908.into(), name: "Redragon M908 Impact".into(), kind: breakerbox_gear::Kind::Mouse, says: None, held_by: None, moves: false, can_try: false }]);
        panel.more_mice_sample = Some(mice::made_up());
        let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
        let main = panel.mouse_now.name.clone();
        assert!(texts.iter().filter(|text| **text == main).count() == 2 && texts.iter().any(|text| text == "Redragon M908 Impact") && !texts.iter().any(|text| text == "Side button 12"), "{texts:?}");
        panel.mouse_picked = Some(mice::Which::M908);
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 2400.0));
            for wanted in ["Side button 12", "Rapid fire", "Scroll up", "DPI up", "POINTER SPEEDS", "1000 Hz", "LIGHTS", "Follows the color on the Lighting page."] {
                assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!texts.iter().any(|text| text == "Save to the mouse") && !is_marked(&texts), "{texts:?}");
        }
        // A change is held on the page until it is saved, and can't take the left click away.
        let mut wanted = mice::made_up().now.unwrap();
        wanted.buttons[17] = breakerbox_mouse::buttons::Job::Media(0xE9);
        panel.m908_wanted = Some(wanted.clone());
        let texts = drawn(&mut panel, &ctx, (1180.0, 2400.0));
        assert!(["Save to the mouse", "Not saved", "Volume up"].iter().all(|wanted| texts.iter().any(|text| text == wanted)), "{texts:?}");
        wanted.speeds[0].1 = 800;
        panel.m908_wanted = Some(wanted.clone());
        assert_eq!(drawn(&mut panel, &ctx, (820.0, 2400.0)).iter().filter(|text| *text == "Save to the mouse").count(), 2);
        wanted.buttons[0] = breakerbox_mouse::buttons::Job::Nothing;
        panel.m908_wanted = Some(wanted);
        assert!(drawn(&mut panel, &ctx, (1180.0, 2400.0)).iter().any(|text| text == "One button has to stay Left click."));
    }

    #[test]
    fn a_mouse_and_a_keyboard_of_another_maker_have_their_lights_on_their_own_pages() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let gear = |key: &str, name: &str, kind| crate::desk::Gear { key: key.into(), name: name.into(), kind, says: None, held_by: None, moves: true, can_try: key.starts_with("gear:046d") };
        for (section, kind) in [(Section::Mouse, breakerbox_gear::Kind::Mouse), (Section::Keyboard, breakerbox_gear::Kind::Keyboard)] {
            let mut panel = panel("gear-lights", section);
            panel.cooling.keyboard = None;
            panel.gear_sample = Some(vec![gear("gear:046d:c08b", "G502 HERO Gaming Mouse", kind)]);
            // (A mouse beside another has a tab of its own.)
            panel.mouse_picked = Some(mice::Which::Lit("gear:046d:c08b".into()));
            let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
            for wanted in ["LIGHTS", "Custom color", "Follows the color and effect on the Lighting page."] {
                assert!(texts.iter().any(|text| text == wanted), "{section:?}: no {wanted:?}: {texts:?}");
            }
            // A color of its own, picked on either page, is the same one.
            panel.cooling.lighting.each.insert("gear:046d:c08b".into(), [1, 2, 3]);
            let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
            assert!(!texts.iter().any(|text| text.starts_with("Follows the color and effect")), "{texts:?}");
        }
    }

    #[test]
    fn the_startup_page_lists_apps_with_what_they_cost() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("startup", Section::Startup);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        for wanted in ["Startup apps", "Steam", "High", "7.2 s of processor time · 412 MB read and written", "0.4 % processor · 611 MB", "Discord", "Medium", "OFF", "Spotify", "Not running", "Not measured yet"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} in {texts:?}");
        }
        // The heaviest start comes first, and the ones that are off come last.
        let at = |name: &str| texts.iter().position(|text| text == name).unwrap();
        assert!(at("Steam") < at("Discord") && at("Discord") < at("Spotify"));
    }

    #[test]
    fn a_razer_keypad_has_a_card_on_the_keyboard_page_with_its_layouts() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("keypad", Section::Keyboard);
        assert!(!drawn(&mut panel, &ctx, (1180.0, 1600.0)).iter().any(|text| text == "Razer Tartarus keys"), "no keypad, no card");
        let out = |scan, ctrl| crate::keypad::Out { scan, ctrl, ..Default::default() };
        let layouts = vec![
            crate::keypad::Layout { name: "Keymap 1".into(), keys: Default::default() },
            crate::keypad::Layout { name: "Keymap 2".into(), keys: [(1, out(2, true)), (11, out(16, false)), (breakerbox_gear::razer_keys::UP, out(17, false))].into() },
        ];
        panel.keypad_sample = Some((crate::keypad::Set { on: true, layout: 1, layouts }, crate::keypad::Status::Running, true));
        let texts = drawn(&mut panel, &ctx, (1180.0, 1600.0));
        for wanted in ["Razer Tartarus keys", "On. Breakerbox runs the keys.", "Import from Razer Synapse 3", "Keymap 1", "Keymap 2", "01", "Ctrl + 1", "11", "Q", "Thumb pad up", "W", "20", "Space", "+  Layout", "Delete layout", "Click a key to change what it presses. Changed keys are shown in color."] {
            assert!(texts.iter().any(|text| text == wanted), "no \"{wanted}\" in {texts:?}");
        }
        panel.keypad_picked = Some(1);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1600.0));
        assert!(["01 presses", "Ctrl", "Shift", "Alt", "Reset"].iter().all(|wanted| texts.iter().any(|text| text == wanted)), "{texts:?}");
        panel.keypad_sample.as_mut().unwrap().1 = crate::keypad::Status::Trouble("Razer's driver is in use by another program. Close Razer Synapse and stop its services first.".into());
        assert!(drawn(&mut panel, &ctx, (1180.0, 1600.0)).iter().any(|text| text.contains("Close Razer Synapse and stop its services first.")));
    }

    #[test]
    fn a_lighting_service_stopped_from_home_stops_saying_working_once_it_is_done() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("others-home", Section::Home);
        panel.others = vec![crate::other_lights::Other { name: "Razer Synapse Service".into(), title: "Razer Synapse Service".into(), maker: "Razer", running: true }];
        let (done, job) = std::sync::mpsc::channel();
        panel.others_job = Some(job);
        assert!(drawn(&mut panel, &ctx, (1180.0, 1500.0)).iter().any(|text| text == "Working…"));
        done.send(Ok(())).unwrap();
        assert!(!drawn(&mut panel, &ctx, (1180.0, 1500.0)).iter().any(|text| text == "Working…"), "Home never looked whether the job was over");
        assert!(panel.others_job.is_none());
    }

    #[test]
    fn a_picked_fan_offers_a_colour_of_its_own_and_while_arranging_its_size_and_find() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("picked", Section::Lighting);
        panel.picked = Some("FAN-A".into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Custom color"), "{texts:?}");
        panel.arranging = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        for wanted in ["120 mm", "140 mm", "Flash lights", "Spin up"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
    }

    #[test]
    fn the_picked_light_strips_have_their_switch_and_say_how_they_stand() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("strips", Section::Lighting);
        panel.picked = Some(STRIPS.into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        for wanted in ["Light strips", "Control with Breakerbox", "Using their own effect."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        panel.cooling.strips = Some(StripLights { state: MemoryState::HeldBy("iCUE".into()) });
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Paused while iCUE is running."), "{texts:?}");
        panel.cooling.strips = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Everything"), "the strips stay picked though they are gone: {texts:?}");
    }

    #[test]
    fn the_keyboard_has_its_switch_under_everything_while_there_is_one() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("keyboard", Section::Lighting);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        // The word is in the bar along the top, as the Keyboard tab: once.
        let keyboards = |texts: &[String]| texts.iter().filter(|text| *text == "Keyboard").count();
        assert_eq!(keyboards(&texts), 1, "no keyboard, no switch: {texts:?}");
        panel.cooling.keyboard = Some(StripLights { state: MemoryState::Off });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        for wanted in ["OTHER DEVICES", "Keyboard", "Using its own lighting."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert_eq!(keyboards(&texts), 2, "the tab and the switch: {texts:?}");
        panel.cooling.keyboard = Some(StripLights { state: MemoryState::InCharge });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        assert!(texts.iter().any(|text| text == "Nothing is saved to the keyboard."), "{texts:?}");
        assert!(!texts.iter().any(|text| text == "Mouse mat"), "no mat, no switch: {texts:?}");
        panel.cooling.mat = Some(StripLights { state: MemoryState::InCharge });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        for wanted in ["Mouse mat", "Keeps this color until the mat is unplugged."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
    }

    #[test]
    fn a_curves_line_is_stairs_when_stepped_and_a_pasted_curve_fits_its_new_range() {
        let points = [(40.0, 30), (60.0, 50)];
        assert_eq!(curve_line(&points, (30.0, 90.0), false), [(30.0, 30), (40.0, 30), (60.0, 50), (90.0, 50)]);
        assert_eq!(curve_line(&points, (30.0, 90.0), true), [(30.0, 30), (40.0, 30), (60.0, 30), (60.0, 50), (90.0, 50)]);
        assert!(curve_line(&[], (30.0, 90.0), true).is_empty());
        assert_eq!(pasted(&[(40.0, 30), (85.0, 100)], (20.0, 50.0)), [(40.0, 30), (50.0, 100)]);
    }

    #[test]
    fn tabs_for_hardware_that_isnt_there_are_left_out() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("tabs", Section::Lighting);
        panel.everything_plugged = false;
        panel.cooling = Cooling::only(CoolingState::NoHub);
        panel.devices.retain(|device| device.vid == 0x0FD9);
        panel.refreshed = Some(Instant::now());
        panel.camera_plugged = false;
        for section in [Section::Lighting, Section::Cooling, Section::Camera] {
            assert!(!panel.has_page(section), "{section:?}");
        }
        for section in [Section::Home, Section::Sound, Section::Mouse, Section::Keyboard, Section::Look, Section::About] {
            assert!(panel.has_page(section), "{section:?}");
        }
        let _ = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert_eq!(panel.section, Section::Home, "a page that has nothing to show gives way");
        panel.cooling.memory = Some(MemoryLights { sticks: 2, state: MemoryState::InCharge });
        assert!(panel.has_page(Section::Lighting) && !panel.has_page(Section::Camera));
    }

    #[test]
    fn an_effect_is_made_beside_the_case_and_listed_with_the_rest() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("made", Section::Lighting);
        let mut lights = panel.cooling.lighting.clone();
        let comet = crate::made::starters().remove(0);
        panel.open_maker(&mut lights, comet.clone(), None);
        panel.cooling.lighting = lights;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        for wanted in ["Make an effect", "Save effect", "Cancel", "COLORS", "MOVES", "REACTS TO"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "SCENES" || text == "WHAT CHANGES"), "{texts:?}");
        // Kept: a choice like any other, in place of the plain color.
        panel.made.keep(comet, None);
        panel.making = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1400.0));
        assert!(texts.iter().any(|text| text == "Comet") && texts.iter().any(|text| text == "SCENES"), "{texts:?}");
        assert!(!texts.iter().any(|text| text == "COLOR"), "a made effect has its own colors: {texts:?}");
    }

    #[test]
    fn scenes_are_listed_under_everything_and_can_be_saved() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("scenes", Section::Lighting);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        for wanted in ["SCENES", "Save scene"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "Right-click a scene to delete it."), "{texts:?}");
        panel.scenes.keep("Evening", &Lighting::default());
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        for wanted in ["Evening", "Right-click a scene to delete it."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
    }

    #[test]
    fn the_camera_page_lists_a_cameras_settings_and_says_how_things_stand() {
        use crate::camera::{CamerasNow, Sample};
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("camera", Section::Camera);
        // Whatever the page is told, whether it has just asked or not.
        let with = |panel: &mut Panel, now: CamerasNow| {
            panel.cams = Box::new(Sample(now.clone(), None, crate::camera::Effects::default(), 0));
            panel.cameras = now;
            drawn(panel, &ctx, (1180.0, 1000.0))
        };
        let texts = with(&mut panel, CamerasNow::Looking);
        assert!(texts.iter().any(|text| text == "Camera"), "no Camera tab: {texts:?}");
        assert!(texts.iter().any(|text| text == "Looking for cameras…"), "{texts:?}");
        let texts = with(&mut panel, Sample::default().0);
        for wanted in ["Elgato Facecam", "Reset to defaults", "ZOOM", "EXPOSURE", "LIGHTER OR DARKER", "WHITE BALANCE", "CONTRAST", "SATURATION", "SHARPNESS", "Auto", "-3.3", "SET EXPOSURE FROM", "Center", "Whole picture", "ANTI-FLICKER", "Off", "50 Hz", "60 Hz", "Noise reduction"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "FOCUS"), "a setting the camera hasn't got is shown: {texts:?}");
        let texts = with(&mut panel, CamerasNow::Paused("Camera Hub".into()));
        assert!(texts.iter().any(|text| text == "Paused while Camera Hub is running."), "{texts:?}");
        let texts = with(&mut panel, CamerasNow::Found(Vec::new()));
        assert!(texts.iter().any(|text| text == "No camera is connected."), "{texts:?}");
        assert!(texts.iter().any(|text| text == "Add a phone"), "{texts:?}");
        // With two, one is picked from a list and only that one is shown.
        let CamerasNow::Found(mut two) = Sample::default().0 else { panic!("a camera") };
        assert!(!with(&mut panel, CamerasNow::Found(two.clone())).iter().any(|text| text == "192.168.1.20"));
        two.push(crate::camera::CameraNow { name: "Pixel 9".into(), path: "phone:192.168.1.20:4747".into(), settings: Vec::new(), extras: crate::camera::Extras::default() });
        panel.camera_preview = None;
        let texts = with(&mut panel, CamerasNow::Found(two.clone()));
        assert!(texts.iter().any(|text| text == "ZOOM") && !texts.iter().any(|text| text == "Remove" || text == "Pixel 9"), "{texts:?}");
        panel.cams = Box::new(Sample(CamerasNow::Found(two.clone()), None, crate::camera::Effects::default(), 0));
        panel.cameras = CamerasNow::Found(two);
        panel.camera_used("phone:192.168.1.20:4747");
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert!(texts.iter().any(|text| text == "Remove") && !texts.iter().any(|text| text == "ZOOM" || text == "Reset to defaults"), "{texts:?}");
    }

    #[test]
    fn the_sound_page_has_mic_out_with_its_microphone_and_soundboard() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("mic-out", Section::Sound);
        // Without the driver the page says what is needed, and nothing else.
        let texts = drawn(&mut panel, &ctx, (1180.0, 1600.0));
        assert!(texts.iter().any(|text| text == "Install the sound driver") && !texts.iter().any(|text| text == "+  Add a sound"), "{texts:?}");
        // With no installer beside Breakerbox, its own page is offered; once it is in, a restart is asked for.
        panel.drivers.known.retain(|one| one.key != "usbip");
        assert!(drawn(&mut panel, &ctx, (1180.0, 1600.0)).iter().any(|text| text == "Get usbip-win2"));
        panel.drivers = drivers::Drivers::made_up();
        panel.drivers.known.iter_mut().for_each(|one| (one.there, one.can_add, one.can_remove) = (true, false, true));
        assert!(drawn(&mut panel, &ctx, (1180.0, 1600.0)).iter().any(|text| text.contains("Restart your PC to finish")));
        panel.drivers = drivers::Drivers::made_up();
        // About lists the drivers: the one that is installed can be taken off, the other added.
        panel.section = Section::About;
        let texts = drawn(&mut panel, &ctx, (1180.0, 2600.0));
        assert!(["Extra drivers", "PawnIO", "usbip-win2", "Uninstall", "Install"].iter().all(|wanted| texts.iter().any(|text| text == wanted)), "{texts:?}");
        assert!(texts.iter().any(|text| text.starts_with("Installed · Processor temperature")) && texts.iter().any(|text| text.starts_with("Not installed · Microphone")));
        panel.section = Section::Sound;
        panel.micout = Rc::new(crate::micout::Sample::default());
        let texts = drawn_tabs(&mut panel, &ctx, (1180.0, 1600.0));
        for wanted in ["Your microphone", "Microphone", "Windows' default microphone", "Windows' default output", "Your voice", "Going out", "100 %", "Mute", "Hear yourself", "Microphone effects", "Customize", "+  Add effect", "SOUND CHECK", "Voice cleanup", "Noise gate", "De-esser", "EQ", "TDR Nova", "In Discord, OBS and games, pick \"Mic out (Breakerbox)\" as the microphone.", "+  Add a sound", "Airhorn", "80 %", "All", "+ Category", "Stop"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "Get VB-CABLE"));
    }

    #[test]
    fn the_sound_page_offers_breakerboxs_own_devices_and_their_channels() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("own-devices", Section::Sound);
        panel.micout = Rc::new(crate::micout::Sample::default());
        let texts = drawn_tabs(&mut panel, &ctx, (1180.0, 2200.0));
        for wanted in ["Channels", "Mixes", "MIC OUT", "Your voice", "Hear yourself", "Level", "Channels", "Game", "Music", "+ Discord", "+ Game chat", "Add channel", "+  Add app", "Escape From Tarkov", "No apps yet", "Stream mix", "Effects (1)", "Everything else", "Stays on your usual output", "In Discord, OBS and games, pick \"Mic out (Breakerbox)\" as the microphone."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        // Only the voice chat's channel is asked about screen shares.
        assert!(!texts.iter().any(|text| text == "Keep out of screen shares"), "{texts:?}");
        let mut set = panel.micout.set();
        set.channels.push(crate::micout::Channel::new("Discord"));
        panel.micout.change(set.clone());
        assert!(drawn_tabs(&mut panel, &ctx, (1180.0, 2200.0)).iter().any(|text| text == "Keep out of screen shares"));
        set.channels.pop();
        panel.micout.change(set);
        // A channel that is there isn't offered again.
        assert!(!texts.iter().any(|text| text == "+ Game") && !is_marked(&texts), "{texts:?}");
        // Switched off, the channels stay to be set up, and the card says how to bring them up.
        panel.micout.change(crate::micout::Set { on: false, ..panel.micout.set() });
        let texts = drawn_tabs(&mut panel, &ctx, (1180.0, 2200.0));
        // The microphone off leaves the channels as they are: each has its own switch.
        assert!(panel.micout.set().channels_on && panel.micout.look().own_running && texts.iter().any(|text| text == "Game"), "{texts:?}");
    }

    #[test]
    fn the_first_run_walk_through_asks_one_thing_a_step_and_can_be_skipped() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("welcome", Section::Home);
        panel.micout = Rc::new(crate::micout::Sample::default());
        panel.welcome = Some(welcome::Step::Hello);
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        for wanted in ["Welcome to Breakerbox", "Start", "Skip setup"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(texts.iter().any(|text| text.starts_with("SETTING UP  ·  1 OF ")) && !is_marked(&texts), "{texts:?}");
        // Every step draws cleanly, and says something of its own.
        for (step, says) in [(welcome::Step::Cooling, "Fans and pump"), (welcome::Step::Sound, "Microphone and channels"), (welcome::Step::Start, "Start with Windows"), (welcome::Step::Done, "You're set")] {
            panel.welcome = Some(step);
            let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
            assert!(texts.iter().any(|text| text == says) && !is_marked(&texts), "{step:?}: {texts:?}");
        }
        // Without it, the page is back.
        panel.welcome = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(!texts.iter().any(|text| text == "You're set"), "{texts:?}");
    }

    #[test]
    fn a_channel_has_effects_of_its_own_in_a_panel() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("channel-effects", Section::Sound);
        panel.micout = Rc::new(crate::micout::Sample::default());
        panel.channel_panel = Some((0, voice::Open::default()));
        let texts = drawn(&mut panel, &ctx, (1180.0, 2200.0));
        for wanted in ["Compressor", "Customize", "+  Add effect", "Close"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!is_marked(&texts), "{texts:?}");
        panel.channel_panel = Some((0, voice::Open { customizing: Some(0), ..Default::default() }));
        let texts = drawn(&mut panel, &ctx, (1180.0, 2200.0));
        assert!(texts.iter().any(|text| text == "Make-up") && texts.iter().any(|text| text == "Back") && !is_marked(&texts), "{texts:?}");
        // A channel that is gone takes its panel with it.
        panel.channel_panel = Some((9, voice::Open::default()));
        drawn(&mut panel, &ctx, (1180.0, 2200.0));
        assert!(panel.channel_panel.is_none());
    }

    #[test]
    fn the_microphones_panel_lists_its_effects_and_each_ones_own_settings() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("voice-panel", Section::Sound);
        panel.micout = Rc::new(crate::micout::Sample::default());
        let texts = drawn(&mut panel, &ctx, (1180.0, 1700.0));
        for wanted in ["Microphone", "Effects", "In", "After effects", "SOUND CHECK", "Record", "Play", "Voice cleanup", "Weak", "Strong", "Low cut", "Noise gate", "De-esser", "EQ", "Compressor", "Limiter", "Customize", "+  Add effect"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!is_marked(&texts), "something landed between pixels: {texts:?}");
        // Each effect's own settings, with a way back.
        let own = [(0, "Strong"), (1, "Cuts below"), (2, "Threshold"), (3, "Ratio"), (4, "Presets"), (4, "Save preset"), (5, "Make-up"), (6, "Ceiling")];
        for (place, wanted) in own {
            panel.voice_open = voice::Open { customizing: Some(place), ..Default::default() };
            let texts = drawn(&mut panel, &ctx, (1180.0, 1700.0));
            for wanted in ["Back", "Reset", wanted] {
                assert!(texts.iter().any(|text| text == wanted), "effect {place}: no {wanted:?}: {texts:?}");
            }
            assert!(!is_marked(&texts), "effect {place}: something landed between pixels: {texts:?}");
        }
    }

    #[test]
    fn the_fan_control_card_is_a_pill_once_breakerbox_runs_the_fans() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("fan-pill", Section::Cooling);
        panel.cooling.state = CoolingState::InCharge;
        panel.cooling_card_open = false;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Fan control  ·  On") && !texts.iter().any(|text| text == "Control fans and pump"), "{texts:?}");
        assert!(!is_marked(&texts), "{texts:?}");
        // Opened by hand it offers to shrink again; with something to say it never shrinks.
        panel.cooling_card_open = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Control fans and pump") && texts.iter().any(|text| text == "Minimize"), "{texts:?}");
        panel.cooling_card_open = false;
        panel.cooling.state = CoolingState::Off;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Control fans and pump") && !texts.iter().any(|text| text == "Minimize"), "{texts:?}");
    }

    #[test]
    fn a_light_off_the_hub_can_be_given_a_color_of_its_own_once_breakerbox_has_it() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        for picked in [CARD, MEMORY, STRIPS] {
            let mut panel = panel("own-color", Section::Lighting);
            panel.picked = Some(picked.into());
            let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
            assert!(!texts.iter().any(|text| text == "Custom color"), "{picked}: offered before Breakerbox has its lights: {texts:?}");
            let mut lights = panel.cooling.lighting.clone();
            (lights.card, lights.memory, lights.strips) = (true, true, true);
            panel.cooling.lighting = lights;
            let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
            assert!(texts.iter().any(|text| text == "Custom color"), "{picked}: no Custom color: {texts:?}");
        }
    }

    #[test]
    fn the_picked_memory_has_its_switch_and_says_how_it_stands() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("memory", Section::Lighting);
        panel.picked = Some(MEMORY.into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        for wanted in ["Memory", "Control with Breakerbox", "Using its own effect."] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        panel.cooling.memory = Some(MemoryLights { sticks: 0, state: MemoryState::Problem("PawnIO isn't installed, or wouldn't open.".into()) });
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text.contains("PawnIO isn't installed") && text.contains("Breakerbox Setup")), "{texts:?}");
        panel.cooling.memory = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Everything"), "the memory stays picked though it is gone: {texts:?}");
    }

    #[test]
    fn while_arranging_a_fan_can_be_added_by_hand_and_taken_out_again() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("own", Section::Lighting);
        panel.arranging = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        assert!(texts.iter().any(|text| text == "ADD A FAN"), "{texts:?}");
        let own = panel.layout.add_own(140, false);
        panel.picked = Some(own);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1000.0));
        for wanted in ["Manual fan", "Remove", "140 mm"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
    }

    #[test]
    fn with_no_pump_the_processor_is_drawn_for_a_fan_to_sit_on() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("air", Section::Lighting);
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(!texts.iter().any(|text| text == "Processor"), "{texts:?}");
        panel.cooling.fans.retain(|fan| !fan.pump);
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Processor"), "{texts:?}");
    }

    #[test]
    fn the_picked_graphics_card_has_its_switch_and_says_how_it_stands() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("card", Section::Lighting);
        panel.picked = Some(CARD.into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "Control with Breakerbox"), "{texts:?}");
        assert!(texts.iter().any(|text| text == "Using its own effect."), "{texts:?}");
        panel.cooling.card = Some(CardLights { name: "X".into(), lights: 30, state: CardState::HeldBy("LightingService.exe".into()) });
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(texts.iter().any(|text| text == "LightingService.exe is controlling the card."), "{texts:?}");
        panel.cooling.card = None;
        let texts = drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert!(!texts.iter().any(|text| text == "Graphics card"), "a PC with no card to reach is offered one: {texts:?}");
    }

    #[test]
    fn a_card_that_cant_be_reached_says_why_and_how_to_go_back() {
        for state in [CardState::NotFound, CardState::Problem(-104)] {
            let says = card_says(&CardLights { name: String::new(), lights: 0, state }, true);
            assert!(says.contains("graphics driver") && says.contains("LightingService"), "{says}");
        }
    }

    #[test]
    fn the_lighting_page_says_when_brightness_is_held_back_and_when_nothing_will_show() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("lighting-notes", Section::Lighting);
        panel.cooling.brightest = 66;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text.contains("limited to 66%")), "{texts:?}");
        panel.cooling.state = CoolingState::Off;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Turn on Fan control on the Cooling page to see fan colors."), "{texts:?}");
        // A picked fan that is gone is let go of: back to everything.
        panel.picked = Some("FAN-A".into());
        panel.cooling.fans.clear();
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Everything") && !texts.iter().any(|text| text == "Custom color"), "{texts:?}");
    }

    #[test]
    fn the_cooling_page_shows_every_fan_and_the_pump_with_what_they_are_doing() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("fans", Section::Cooling);
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1500.0));
            for wanted in ["Cooling", "Breakerbox is controlling your fans and pump.", "Pump", "Front top", "Fan on port 3", "2360 RPM", "860 RPM", "40 %", "70 %", "31 °C", "Flash lights", "Spin up", "Coolant"] {
                assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!texts.iter().any(|text| text.contains("FAN-A")), "a serial number is shown where a name belongs: {texts:?}");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
    }

    #[test]
    fn the_cooling_page_says_who_has_the_hub_and_what_to_do_about_it() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("states", Section::Cooling);
        let has = |texts: &[String], wanted: &str| texts.iter().any(|text| text.contains(wanted));
        let mut page = |state: CoolingState| {
            panel.cooling = Cooling::only(state);
            drawn(&mut panel, &ctx, (1180.0, 1500.0))
        };
        let texts = page(CoolingState::Off);
        assert!(has(&texts, "Your fans are running on the hub's own settings."), "{texts:?}");
        assert!(!has(&texts, "Stop iCUE's service"));
        let texts = page(CoolingState::HeldBy("iCUE".into()));
        assert!(has(&texts, "iCUE is controlling your fans") && has(&texts, "Close iCUE to let Breakerbox take over"), "{texts:?}");
        assert!(!has(&texts, "Stop iCUE's service"), "stopping the service doesn't help while iCUE is open");
        let texts = page(CoolingState::HeldBy(breakerbox_devices::ICUE_SERVICE.into()));
        assert!(has(&texts, "background service is controlling your fans") && has(&texts, "Stop iCUE's service"), "{texts:?}");
        let texts = page(CoolingState::NoHub);
        assert!(has(&texts, "No supported fan hub was found"), "{texts:?}");
        let texts = page(CoolingState::NotAnswering);
        assert!(has(&texts, "isn't responding"), "{texts:?}");
    }

    #[test]
    fn with_no_fans_to_show_the_page_says_where_they_are() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("no-fans", Section::Cooling);
        panel.cooling = Cooling { presets: sample_cooling().presets, ..Cooling::only(CoolingState::HeldBy(breakerbox_devices::ICUE_SERVICE.into())) };
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text.contains("Turn on Fan control to see your fans here")), "{texts:?}");
        // Known from an earlier time, they are shown without readings, and
        // can't be lit while the hub isn't Breakerbox's.
        panel.cooling.fans = sample_cooling().fans.into_iter().map(|fan| FanInfo { rpm: None, celsius: None, percent: None, ..fan }).collect();
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(!texts.iter().any(|text| text.contains("to see your fans here")), "{texts:?}");
        assert!(texts.iter().any(|text| text == "Front top") && texts.iter().any(|text| text == "No reading"), "{texts:?}");
        assert!(texts.iter().any(|text| text.contains("These are the last known speeds")), "{texts:?}");
    }

    #[test]
    fn the_fan_that_is_lit_alone_says_so_and_the_others_offer_to_be_found() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("shown", Section::Cooling);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert_eq!(texts.iter().filter(|text| *text == "Flash lights").count(), 4, "the pump and each of the three fans");
        assert_eq!(texts.iter().filter(|text| *text == "Spin up").count(), 3, "fans only: the pump isn't spun up");
        panel.cooling.showing = Some("FAN-A".into());
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert_eq!(texts.iter().filter(|text| *text == "Flash lights").count(), 3);
        assert!(texts.iter().any(|text| text == "Stop"), "{texts:?}");
        assert!(texts.iter().any(|text| text.contains("Only this one is lit")), "{texts:?}");
    }

    #[test]
    fn each_tile_shows_its_fans_preset_and_what_that_goes_by() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("goes-by", Section::Cooling);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        // Fan A has the GPU preset; the others have none.
        assert_eq!(texts.iter().filter(|text| *text == "Steady speed").count(), 3, "{texts:?}");
        for wanted in ["Follows the graphics card", "Steady at 40 %", "Steady at 70 %"] {
            assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text == "Set speed"), "the old button is still there");
        assert_eq!(goes_by(&[FanRule { follows: Follows::Coolant, points: Vec::new(), steps: false }, FanRule { follows: Follows::Fixed(35), points: Vec::new(), steps: false }]), "Follows the coolant, or 35 % if that is more");
        assert_eq!(goes_by(&[FanRule { follows: Follows::Cpu, points: Vec::new(), steps: false }]), "Follows the processor");
    }

    #[test]
    fn an_undo_leaves_the_preset_being_edited_open() {
        let mut panel = panel("undo-editor", Section::Cooling);
        let id = panel.cooling.presets[0].id;
        panel.edit_preset(id);
        // Something else was undone: what is being drawn stays as it is.
        panel.edit.as_mut().unwrap().name = "Half typed".into();
        panel.editor_goes_on();
        assert_eq!(panel.edit.as_ref().map(|preset| preset.name.as_str()), Some("Half typed"));
        // The curve itself was undone: still open, with the curve as it is now.
        panel.cooling.presets[0].rules[0].points = vec![(20.0, 20), (60.0, 90)];
        panel.editor_goes_on();
        assert_eq!(panel.edit, Some(panel.cooling.presets[0].clone()));
        assert_eq!(panel.edit_sent, panel.edit, "it would be saved over the undo");
        // Only a preset that is gone closes it.
        panel.cooling.presets.retain(|preset| preset.id != id);
        panel.editor_goes_on();
        assert!(panel.edit.is_none());
    }

    #[test]
    fn the_presets_are_listed_and_the_chosen_one_can_be_changed() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("editor", Section::Cooling);
        // As after the one that opened by itself was deleted.
        panel.preset_opened = true;
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1800.0));
            for wanted in ["Presets", "New preset", "Quiet", "GPU", "CPU", "Pick a preset to edit"] {
                assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!texts.iter().any(|text| text == "Add a point"), "an editor is open with no preset chosen");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
        panel.edit_preset(3);
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 2200.0));
            for wanted in ["Name", "The graphics card", "Add a point", "Steps", "Copy", "Follow a second sensor", "Delete this preset", "1 fan uses this preset", "100 %", "90 °C", "now 30 °C", "RESPONSE", "Ignore changes under", "Speed up", "Slow down", "No limit"] {
                assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
        // One nothing has says so.
        panel.edit_preset(1);
        let texts = drawn(&mut panel, &ctx, (1180.0, 2200.0));
        assert!(texts.iter().any(|text| text.contains("No fan uses this preset yet")), "{texts:?}");
    }

    #[test]
    fn the_processor_is_shown_and_offered_once_it_can_be_read() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("processor", Section::Cooling);
        panel.readings.push(Reading { id: "cpu".into(), label: "Processor".into(), celsius: 61.4 });
        panel.edit_preset(4);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
        for wanted in ["61 °C", "The processor", "now 61 °C", "95 °C"] {
            assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?}: {texts:?}");
        }
        assert!(CHOICES.contains(&Follows::Cpu));
        assert!(!texts.iter().any(|text| text.contains("can't be read")), "{texts:?}");
        // Without a reading, the editor says so and what the fans do meanwhile.
        panel.readings.retain(|reading| reading.id != "cpu");
        let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
        assert!(texts.iter().any(|text| text.contains("The processor's temperature can't be read") && text.contains("70 %") && text.contains("Breakerbox Setup")), "{texts:?}");
    }

    /// How far right any text reaches, in points.
    fn rightmost_text(shape: &egui::Shape, most: &mut f32) {
        match shape {
            egui::Shape::Text(text) => *most = most.max(text.pos.x + text.galley.rect.right()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| rightmost_text(shape, most)),
            _ => {}
        }
    }

    #[test]
    fn the_preset_editor_keeps_inside_the_window_however_narrow() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("editor-width", Section::Cooling);
        panel.cooling.presets[1].rules.push(FanRule { follows: Follows::Fixed(35), points: Vec::new(), steps: false });
        panel.edit_preset(3);
        for width in [820.0, 1180.0, 1900.0] {
            let mut most = 0.0;
            for shape in &shapes(&mut panel, &ctx, (width, 1800.0)) {
                rightmost_text(shape, &mut most);
            }
            let edge = width / ctx.pixels_per_point();
            assert!(most <= edge - 20.0, "text reaches {most} in a window {edge} wide");
        }
    }

    #[test]
    fn a_point_on_the_graph_and_its_place_on_screen_go_both_ways() {
        let area = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 200.0));
        let range = (30.0, 90.0);
        assert_eq!(on_screen(area, range, (30.0, 0)), egui::pos2(100.0, 250.0));
        assert_eq!(on_screen(area, range, (90.0, 100)), egui::pos2(500.0, 50.0));
        assert_eq!(on_graph(area, range, egui::pos2(300.0, 150.0)), (60.0, 50));
        // Outside the graph is brought back to its edge.
        assert_eq!(on_graph(area, range, egui::pos2(0.0, 999.0)), (30.0, 0));
        assert_eq!(on_graph(area, range, egui::pos2(999.0, 0.0)), (90.0, 100));
    }

    #[test]
    fn a_dragged_point_stays_between_its_neighbours() {
        let mut points = vec![(40.0, 30), (60.0, 50), (80.0, 100)];
        move_point(&mut points, 1, (95.0, 70));
        assert_eq!(points[1], (79.0, 70), "it can't pass the point to its right");
        move_point(&mut points, 1, (10.0, 20));
        assert_eq!(points[1], (41.0, 20), "nor the one to its left");
        move_point(&mut points, 0, (10.0, 5));
        assert_eq!(points[0], (10.0, 5), "an end point is free on its open side");
    }

    #[test]
    fn a_new_point_goes_into_the_widest_gap_on_the_line() {
        let mut points = vec![(40.0, 30), (80.0, 100), (90.0, 100)];
        add_point(&mut points);
        assert_eq!(points, vec![(40.0, 30), (60.0, 65), (80.0, 100), (90.0, 100)]);
    }

    #[test]
    fn starting_icues_service_again_is_offered_once_it_is_stopped() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("service", Section::Cooling);
        assert!(!drawn(&mut panel, &ctx, (1180.0, 1500.0)).iter().any(|text| text.contains("Start iCUE's service")));
        panel.icue_service_stopped = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Start iCUE's service again"), "{texts:?}");
        assert!(texts.iter().any(|text| text.contains("iCUE can't see your devices while its service is stopped")), "{texts:?}");
    }

    fn is_marked(texts: &[String]) -> bool {
        texts.iter().any(|text| text == "Unaligned")
    }

    #[test]
    fn nothing_lands_between_pixels_whatever_the_spacing() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut marked = Vec::new();
        for section in PAGES {
            let mut panel = panel("spacing", section);
            // Every step of the Spacing slider.
            for step in 70..=140 {
                panel.theme.density = step as f32 / 100.0;
                if is_marked(&drawn(&mut panel, &ctx, (1180.0, 1500.0))) {
                    marked.push(format!("{section:?} at spacing {}", panel.theme.density));
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn nothing_lands_between_pixels_whatever_the_text_size() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut marked = Vec::new();
        for section in PAGES {
            let mut panel = panel("text", section);
            for size in 11..=20 {
                panel.theme.text_size = size as f32;
                if is_marked(&drawn(&mut panel, &ctx, (1180.0, 1500.0))) {
                    marked.push(format!("{section:?} at text size {size}"));
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn nothing_lands_between_pixels_whatever_the_window_width() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut marked = Vec::new();
        for section in PAGES {
            let mut panel = panel("width", section);
            for width in (780..=2560).step_by(13) {
                if is_marked(&drawn(&mut panel, &ctx, (width as f32, 1500.0))) {
                    marked.push(format!("{section:?} at {width} wide"));
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn nothing_lands_between_pixels_whatever_the_interface_size() {
        let mut marked = Vec::new();
        for section in PAGES {
            let mut panel = panel("size", section);
            // Every fifth step of the Interface size slider.
            for step in (75..=175).step_by(5) {
                let ctx = egui::Context::default();
                look::install_fonts(&ctx);
                panel.theme.ui_scale = step as f32 / 100.0;
                // A fresh toolkit each time: apply the look to it, and let
                // go of the logo picture the last one made.
                panel.applied = None;
                panel.logo = None;
                for width in [900.0, 1180.0, 1337.0, 2560.0] {
                    if is_marked(&drawn(&mut panel, &ctx, (width, 1500.0))) {
                        marked.push(format!("{section:?} at interface size {} and {width} wide", panel.theme.ui_scale));
                    }
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn the_about_page_offers_starting_with_windows() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("start", Section::About);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        for wanted in ["Check for updates", "Start with Windows", "Settings backup", "Back up now", "Automatic backups", "Weekly"] {
            assert!(texts.iter().any(|text| text == wanted), "{wanted} is not on the About page: {texts:?}");
        }
        assert!(!panel.starts_with_windows, "off until the user switches it on");

        panel.set_start_with_windows(true);
        assert!(panel.starts_with_windows);
        let command = panel.autostart.command().expect("switched on, so there is a command");
        assert!(command.ends_with(" --tray"), "it should start in the tray: {command}");
        panel.set_start_with_windows(false);
        assert!(!panel.starts_with_windows);
        assert_eq!(panel.autostart.command(), None);
        crate::autostart::remove_test_list(&panel.autostart.key);
    }

    #[test]
    fn the_devices_page_says_when_icue_is_closed_but_its_service_is_not() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        // As it comes: iCUE itself is running. No more to say.
        let mut panel = panel("holders", Section::Home);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "in use by iCUE"), "{texts:?}");
        assert!(!texts.iter().any(|text| text.contains("iCUE is closed")), "said iCUE was closed while it runs: {texts:?}");

        // iCUE closed, its service still there: the tiles name the
        // service, and the page says what that means.
        for device in panel.devices.iter_mut().filter(|device| device.maker == Maker::Corsair) {
            device.held_by = Some(breakerbox_devices::ICUE_SERVICE.to_string());
        }
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1500.0));
            assert!(texts.iter().any(|text| text == "in use by iCUE's service"), "at {width}: {texts:?}");
            assert!(!texts.iter().any(|text| text == "in use by iCUE"), "a closed iCUE is still named at {width}: {texts:?}");
            assert!(texts.iter().any(|text| text.contains("iCUE is closed")), "nothing explains it at {width}: {texts:?}");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
    }

    #[test]
    fn the_look_page_offers_glow_and_a_size_that_follows_the_window() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("controls", Section::Look);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        for wanted in ["Glow", "Scale with the window"] {
            assert!(texts.iter().any(|text| text == wanted), "no \"{wanted}\" on the Look page: {texts:?}");
        }
    }

    #[test]
    fn the_cooling_page_lists_the_warnings_and_a_tripped_one_is_said_on_every_page() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("warnings", Section::Cooling);
        panel.warnings_open = true;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
        assert!(!texts.iter().any(|text| text == "Add warning"), "everything read has a warning already, and more is offered");
        // Something read with no warning yet can be given one.
        panel.readings.push(Reading { id: "cpu".into(), label: "A processor".into(), celsius: 40.0 });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
        for wanted in ["TEMPERATURE WARNINGS", "85 °C", "45 °C", "Fans to full", "Remove", "Add warning"] {
            assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?}: {texts:?}");
        }
        assert!(!texts.iter().any(|text| text.contains("Warning set at")), "nothing is over, and something says so");
        panel.cooling.over = vec![breakerbox_core::Over { sensor: "gpu0".into(), name: "GPU".into(), celsius: 86.0, at: 85.0, fans_full: true }];
        for section in [Section::Cooling, Section::Home, Section::Look] {
            panel.section = section;
            let texts = drawn(&mut panel, &ctx, (1180.0, 1800.0));
            assert!(texts.iter().any(|text| text == "GPU is at 86 °C. Warning set at 85 °C. Fans are at full."), "not said on a page: {texts:?}");
            assert!(!is_marked(&texts), "something sits between two pixels");
        }
    }

    #[test]
    fn things_on_the_desk_and_other_makers_software_are_shown_only_where_this_pc_has_them() {
        use crate::other_lights::Other;
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("others", Section::Lighting);
        // A PC with none of it: no keyboard, no mat, no other software.
        panel.everything_plugged = false;
        panel.cooling.keyboard = Some(StripLights { state: MemoryState::Off });
        panel.cooling.mat = Some(StripLights { state: MemoryState::Off });
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        // ("Keyboard" alone is also a tab along the top: counted below.)
        let keyboards = |texts: &[String]| texts.iter().filter(|text| *text == "Keyboard").count();
        assert_eq!(keyboards(&texts), 1, "{texts:?}");
        for hidden in ["OTHER DEVICES", "Mouse mat", "OTHER LIGHTING SOFTWARE"] {
            assert!(!texts.iter().any(|text| text == hidden), "{hidden:?} shown on a PC without it: {texts:?}");
        }
        // The keyboard is plugged in, and ASUS's service is running.
        panel.devices = vec![DeviceInfo { id: "k".into(), vid: 0x1B1C, pid: 0x1BD4, name: "K70 RGB PRO".into(), maker: Maker::Corsair, kind: Kind::Keyboard, support: Support::Ready, held_by: None }];
        panel.others = vec![
            Other { name: "LightingService".into(), title: "LightingService".into(), maker: "ASUS and others", running: true },
            Other { name: "Mystic_Light_Service".into(), title: "Mystic_Light_Service".into(), maker: "MSI", running: false },
            Other { name: crate::other_lights::DYNAMIC.into(), title: "Dynamic Lighting".into(), maker: "Windows", running: true },
        ];
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1800.0));
            for wanted in ["OTHER DEVICES", "Keyboard", "OTHER LIGHTING SOFTWARE", "ASUS and others · Running", "Stop", "MSI · Stopped", "Start", "Windows · On", "Turn off", "Keep these stopped", "These can change your lights while they run."] {
                assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} at {width}: {texts:?}");
            }
            assert_eq!(keyboards(&texts), 2, "the tab and the switch at {width}: {texts:?}");
            assert!(!texts.iter().any(|text| text == "Mouse mat"), "the mat is shown though it isn't plugged in");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
        // With every one stopped they are a pill, until it is clicked.
        // (A window of its own each time: nothing is part-way through shrinking.)
        panel.others.iter_mut().for_each(|other| other.running = false);
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Other lighting software  ·  Stopped") && !texts.iter().any(|text| text == "Keep these stopped"), "{texts:?}");
        assert!(!is_marked(&texts), "{texts:?}");
        panel.others_open = true;
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        for wanted in ["OTHER LIGHTING SOFTWARE", "Keep these stopped", "Minimize"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        assert!(!is_marked(&texts), "{texts:?}");
    }

    #[test]
    fn a_cameras_picture_is_shown_only_when_asked_for_and_only_on_its_page() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("preview", Section::Camera);
        // The user switched the preview off the last time.
        panel.cams.set_effects(crate::camera::Effects { preview: false, ..Default::default() }).unwrap();
        let pictures = |panel: &mut Panel, ctx: &egui::Context| {
            let mut count = 0;
            for shape in &shapes(panel, ctx, (1180.0, 1500.0)) {
                count_pictures(shape, &mut count);
            }
            count
        };
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Preview"), "{texts:?}");
        assert!(!texts.iter().any(|text| text.contains("Other apps")), "a note about a preview that is off");
        let before = pictures(&mut panel, &ctx);
        panel.show_camera(Some("sample".into()));
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 1500.0));
            assert!(texts.iter().any(|text| text == "Other apps may not be able to use this camera while the preview is on."), "{texts:?}");
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
        assert_eq!(pictures(&mut panel, &ctx), before + 1, "the picture isn't drawn");
        // What is done to the picture is offered with it.
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        for wanted in ["FOR OTHER APPS", "Breakerbox Camera", "720p", "1080p", "30 fps", "60 fps", "Turn on Breakerbox Camera to use this picture, with your effects, in other apps.", "EFFECTS", "Mirror", "Flip", "LOOK", "Off", "Warm", "Black and white", "Add your own…"] {
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
        }
        // Background blur is offered on any PC.
        assert!(texts.iter().any(|text| text == "BACKGROUND") && texts.iter().any(|text| text == "Blur"), "{texts:?}");
        assert!(!texts.iter().any(|text| text == "Strength"), "a strength for no look");
        panel.cams.set_effects(crate::camera::Effects { look: crate::camera::Look::BuiltIn(breakerbox_camera::effects::BuiltIn::Warm), preview: false, ..Default::default() }).unwrap();
        panel.show_camera(Some("sample".into()));
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Strength"), "{texts:?}");
        assert!(panel.cams.picture().unwrap().is_some());
        // Leaving the page stops it.
        panel.section = Section::Home;
        drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert_eq!(panel.camera_preview, None);
        assert_eq!(panel.cams.picture(), Ok(None), "the camera is still being read with its page closed");
        // Unless switched off, the preview starts by itself with the page.
        panel.cams.set_effects(crate::camera::Effects::default()).unwrap();
        panel.section = Section::Camera;
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert_eq!(panel.camera_preview.as_deref(), Some("sample"));
        assert!(texts.iter().any(|text| text == "EFFECTS"), "{texts:?}");
    }

    #[test]
    fn a_wide_window_shows_the_camera_and_its_effects_without_scrolling() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("camera-wide", Section::Camera);
        panel.show_camera(Some("sample".into()));
        for size in [(1600.0, 900.0), (2150.0, 1120.0), (3440.0, 1300.0)] {
            drawn(&mut panel, &ctx, size);
            // Everything drawn is inside the window: the note under the picture and the last of the effects.
            let texts = drawn(&mut panel, &ctx, size);
            for wanted in ["Other apps may not be able to use this camera while the preview is on.", "LOOK", "Add your own…"] {
                assert!(texts.iter().any(|text| text == wanted), "no {wanted:?} at {size:?}: {texts:?}");
            }
        }
        // Hidden, the picture is by itself.
        panel.camera_side_hidden = true;
        let texts = drawn(&mut panel, &ctx, (2150.0, 1120.0));
        assert!(!texts.iter().any(|text| text == "LOOK" || text == "Reset to defaults"), "{texts:?}");
    }

    #[test]
    fn the_mouse_page_shows_the_mouse_and_says_so_when_it_cant_be_reached() {
        use crate::mouse::{Mice, MouseNow, MouseState, Sample};
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("mouse", Section::Mouse);
        for width in [820.0, 1180.0, 1900.0] {
            let texts = drawn(&mut panel, &ctx, (width, 900.0));
            for wanted in ["G502 X LIGHTSPEED", "Battery 81 %", "Pointer speed", "1000 DPI", "1600", "Profile", "Main", "Games", "SPEEDS STORED IN THE MOUSE", "1750", "25600", "Normal speed", "While DPI shift is held", "Save to mouse", "Report rate", "1000 Hz", "125 Hz", "On-board memory", "Each profile has its own buttons and speeds. Right-click a profile to rename or remove it."] {
                assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?} at {width}: {texts:?}");
            }
            assert!(!is_marked(&texts), "something sits between two pixels at {width}");
        }
        // What is chosen goes to the mouse, and is what it is kept at.
        panel.mice.set_dpi(1600);
        panel.mice.set_rate(2);
        let now = panel.mice.look();
        assert_eq!((now.dpi, now.rate, now.kept.dpi, now.kept.rate), (Some(1600), Some(2), Some(1600), Some(2)));
        for (state, wanted) in [
            (MouseState::Looking, "Looking for a mouse…"),
            (MouseState::HeldBy("G HUB".into()), "Paused while G HUB is running."),
        ] {
            panel.mouse_now = Sample(std::cell::RefCell::new(MouseNow { state, ..Default::default() })).look();
            let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
            assert!(texts.iter().any(|text| text == wanted), "no {wanted:?}: {texts:?}");
            assert!(!texts.iter().any(|text| text == "Pointer speed"), "settings shown for a mouse that can't be reached");
        }
        // A mouse that was seen and has gone to sleep stays on the page.
        panel.mouse_now = MouseNow { state: MouseState::Asleep, ..Sample::default().look() };
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        for wanted in ["G502 X LIGHTSPEED", "Asleep", "Pointer speed", "Report rate", "Your changes apply when it wakes up"] {
            assert!(texts.iter().any(|text| text.contains(wanted)), "no {wanted:?}: {texts:?}");
        }
        // One never seen has only a line saying so.
        panel.mouse_now = MouseNow { state: MouseState::Asleep, ..Default::default() };
        let texts = drawn(&mut panel, &ctx, (1180.0, 900.0));
        assert!(texts.iter().any(|text| text == "The mouse isn't responding. Move the mouse or turn it on."), "{texts:?}");
    }

    #[test]
    fn a_warning_can_be_added_for_each_thing_read_that_has_none() {
        let reading = |id: &str, label: &str| Reading { id: id.into(), label: label.into(), celsius: 50.0 };
        let readings = [reading("cpu", "Ryzen"), reading("gpu0", "RTX 4080")];
        let none: [breakerbox_core::Warning; 0] = [];
        let names = |free: Vec<(String, String)>| free.into_iter().map(|(_, name)| name).collect::<Vec<_>>();
        assert_eq!(names(can_watch(&readings, Some(31.0), &none)), ["CPU", "GPU", "Coolant"]);
        assert_eq!(names(can_watch(&readings, None, &none)), ["CPU", "GPU"], "no coolant reading, nothing to warn about");
        let set = [breakerbox_core::Warning { sensor: "gpu0".into(), at: 85.0, fans_full: true }];
        assert_eq!(names(can_watch(&readings, Some(31.0), &set)), ["CPU", "Coolant"]);
        assert_eq!((usual_limit("gpu0"), usual_limit("cpu"), usual_limit("coolant")), (85.0, 90.0, 45.0));
        assert_eq!(watched_now("coolant", &readings, Some(31.0)), Some(31.0));
    }

    #[test]
    fn tiles_glow_only_when_glow_is_turned_up() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        for section in PAGES {
            let mut panel = panel("glow", section);
            if section == Section::Keyboard {
                panel.cooling.keyboard = Some(StripLights { state: MemoryState::Off });
            }
            assert_eq!(soft_shapes(&mut panel, &ctx), 0, "{section:?} glows with glow at nothing");
            panel.theme.glow = 0.6;
            assert!(soft_shapes(&mut panel, &ctx) > 0, "{section:?} has no glow with glow turned up");
        }
    }

    #[test]
    fn nothing_lands_between_pixels_whatever_the_glow() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut marked = Vec::new();
        for section in PAGES {
            let mut panel = panel("glow-grid", section);
            for step in 0..=10 {
                panel.theme.glow = step as f32 / 10.0;
                if is_marked(&drawn(&mut panel, &ctx, (1180.0, 1500.0))) {
                    marked.push(format!("{section:?} at glow {}", panel.theme.glow));
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn the_interface_grows_with_the_window_only_when_asked() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("follow", Section::Home);
        drawn(&mut panel, &ctx, (2360.0, 1440.0));
        assert_eq!(ctx.zoom_factor(), 1.0, "a big window alone changes nothing");
        panel.theme.scale_with_window = true;
        drawn(&mut panel, &ctx, (2360.0, 1440.0));
        assert_eq!(ctx.zoom_factor(), 2.0, "twice the window, twice the size");
        drawn(&mut panel, &ctx, (1180.0, 720.0));
        assert_eq!(ctx.zoom_factor(), 1.0, "back at its first size");
    }

    #[test]
    fn nothing_lands_between_pixels_while_the_size_follows_the_window() {
        let mut marked = Vec::new();
        for section in PAGES {
            let ctx = egui::Context::default();
            look::install_fonts(&ctx);
            let mut panel = panel("follow-grid", section);
            panel.theme.scale_with_window = true;
            for (width, height) in [(900.0, 600.0), (1180.0, 720.0), (1337.0, 911.0), (1600.0, 1000.0), (2560.0, 1400.0)] {
                if is_marked(&drawn(&mut panel, &ctx, (width, height))) {
                    marked.push(format!("{section:?} in a {width} x {height} window"));
                }
            }
        }
        assert!(marked.is_empty(), "marked Unaligned: {marked:?}");
    }

    #[test]
    fn the_look_page_keeps_its_own_looks() {
        let ctx = egui::Context::default();
        look::install_fonts(&ctx);
        let mut panel = panel("words", Section::Look);
        let texts = drawn(&mut panel, &ctx, (1180.0, 1500.0));
        assert!(texts.iter().any(|text| text == "Reset to default"), "the page wasn't drawn in full: {texts:?}");
        assert!(texts.iter().any(|text| text == "Save"));
    }

    #[test]
    fn a_quit_is_asked_nicely_first_and_forced_only_if_the_window_never_answers() {
        let start = Instant::now();
        let mut since = None;
        assert_eq!(pulse_step(Some(Wake::Quit), &mut since, start), Pulse::AskToClose);
        assert_eq!(pulse_step(None, &mut since, start + QUIT_PATIENCE / 2), Pulse::Nothing);
        assert_eq!(pulse_step(None, &mut since, start + QUIT_PATIENCE), Pulse::Force);
    }

    #[test]
    fn asking_for_the_window_shows_it_and_nothing_is_forced_afterwards() {
        let start = Instant::now();
        let mut since = None;
        assert_eq!(pulse_step(Some(Wake::Open), &mut since, start), Pulse::Show);
        assert_eq!(pulse_step(None, &mut since, start + QUIT_PATIENCE * 4), Pulse::Nothing);
    }

    #[test]
    fn the_windows_edges_resize_it_and_its_middle_does_not() {
        use egui::viewport::ResizeDirection as To;
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1000.0, 700.0));
        let at = |x: f32, y: f32| edge_at(window, egui::pos2(x, y), 6.0);
        assert_eq!(at(2.0, 2.0), Some(To::NorthWest));
        assert_eq!(at(998.0, 698.0), Some(To::SouthEast));
        assert_eq!(at(998.0, 3.0), Some(To::NorthEast));
        assert_eq!(at(3.0, 697.0), Some(To::SouthWest));
        assert_eq!(at(500.0, 3.0), Some(To::North));
        assert_eq!(at(500.0, 697.0), Some(To::South));
        assert_eq!(at(3.0, 300.0), Some(To::West));
        assert_eq!(at(997.0, 300.0), Some(To::East));
        assert_eq!(at(500.0, 30.0), None);
        assert_eq!(at(500.0, 350.0), None);
        assert_eq!(at(1200.0, 350.0), None);
    }

    #[test]
    fn quit_wins_whoever_asked() {
        assert_eq!(asked_of(None, None), None);
        assert_eq!(asked_of(Some(TrayAction::Open), None), Some(Wake::Open));
        assert_eq!(asked_of(None, Some(Wake::Open)), Some(Wake::Open));
        assert_eq!(asked_of(Some(TrayAction::Quit), Some(Wake::Open)), Some(Wake::Quit));
        assert_eq!(asked_of(Some(TrayAction::Open), Some(Wake::Quit)), Some(Wake::Quit));
    }
}
