//! Setup's window.

use crate::choices::{self, Drivers};
use breakerbox_look::{self as look, Look, ThemeSettings};
use eframe::egui::{self, Margin, RichText, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// The window's size, in points. It can't be resized.
pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 700.0;

/// What the window can set going. The tests leave these out, so nothing
/// happens when they draw it.
#[derive(Clone, Copy)]
pub struct Doing {
    /// Installs into the folder, with a Desktop shortcut or not, and
    /// with the drivers chosen. Run off the window's own thread, since Windows
    /// may stop to ask permission.
    pub install: fn(PathBuf, bool, Drivers) -> Result<(), String>,
    /// Windows' "choose a folder" box.
    pub browse: fn() -> Option<PathBuf>,
    /// Starts the installed Breakerbox.
    pub start: fn(&Path),
}

enum Stage {
    Choosing,
    Working(Receiver<Result<(), String>>),
    Done,
}

pub struct SetupWindow {
    version: String,
    /// The folder, as typed.
    folder: String,
    /// A Breakerbox already installed: its folder and version.
    installed: Option<(PathBuf, String)>,
    desktop: bool,
    /// Whether PawnIO goes in too, and usbip-win2. `None` when there is no
    /// choice to make: Setup has none inside, or the PC has it already.
    pawnio: Option<bool>,
    usbip: Option<bool>,
    /// usbip-win2 was put in, and works once the PC has been restarted.
    restart: bool,
    start_when_done: bool,
    stage: Stage,
    /// What went wrong last time, if anything did.
    problem: String,
    /// Whether the typed folder needs Windows' permission, and for which
    /// text that was worked out.
    permission: Option<(String, bool)>,
    doing: Option<Doing>,
    theme: ThemeSettings,
    applied: bool,
    logo: Option<egui::TextureHandle>,
}

/// The size of the window's one main button.
const MAIN_BUTTON: Vec2 = Vec2::new(132.0, 42.0);

/// Where the main button goes: the bottom right corner.
fn main_button(ui: &egui::Ui) -> egui::Rect {
    egui::Rect::from_min_size(ui.max_rect().right_bottom() - MAIN_BUTTON, MAIN_BUTTON)
}

fn tile(l: &Look) -> egui::Frame {
    egui::Frame::new().fill(l.surface).corner_radius(look::radius(l.panel_radius)).inner_margin(Margin::same(18))
}

impl SetupWindow {
    /// Offers the drivers there are to offer, switched on.
    pub fn offering(mut self, pawnio: bool, usbip: bool) -> Self {
        (self.pawnio, self.usbip) = (pawnio.then_some(true), usbip.then_some(true));
        self
    }

    pub fn added_usbip(&mut self) {
        self.restart = true;
    }

    pub fn new(version: &str, folder: PathBuf, installed: Option<(PathBuf, String)>) -> Self {
        Self {
            version: version.to_string(),
            folder: folder.display().to_string(),
            installed,
            desktop: false,
            pawnio: None,
            usbip: None,
            restart: false,
            start_when_done: true,
            stage: Stage::Choosing,
            problem: String::new(),
            permission: None,
            doing: None,
            theme: ThemeSettings::default(),
            applied: false,
            logo: None,
        }
    }

    pub fn with_doing(mut self, doing: Doing) -> Self {
        self.doing = Some(doing);
        self
    }

    /// The install has ended: well, or with a reason it didn't.
    pub fn finish(&mut self, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.stage = Stage::Done;
                self.problem.clear();
                if let (true, Some(doing), Ok(dir)) = (self.start_when_done, self.doing, choices::usable(&self.folder)) {
                    (doing.start)(&dir.join("Breakerbox Hub.exe"));
                }
            }
            Err(why) => {
                self.stage = Stage::Choosing;
                self.problem = why;
            }
        }
    }

    fn begin(&mut self) {
        let dir = match choices::usable(&self.folder) {
            Ok(dir) => dir,
            Err(why) => {
                self.problem = why;
                return;
            }
        };
        self.folder = dir.display().to_string();
        self.problem.clear();
        let Some(doing) = self.doing else { return };
        let (done, result) = channel();
        let (desktop, drivers) = (self.desktop, Drivers { pawnio: self.pawnio.unwrap_or(false), usbip: self.usbip.unwrap_or(false) });
        self.restart = drivers.usbip;
        std::thread::spawn(move || {
            let _ = done.send((doing.install)(dir, desktop, drivers));
        });
        self.stage = Stage::Working(result);
    }

    /// A line under the folder: what is there already, or that Windows
    /// will ask.
    fn note(&mut self) -> String {
        let typed = self.folder.trim().trim_end_matches(['\\', '/']).to_lowercase();
        if let Some((dir, version)) = &self.installed
            && dir.display().to_string().to_lowercase() == typed
        {
            return format!("Breakerbox Hub {version} is installed here. This puts {} in its place.", self.version);
        }
        if self.permission.as_ref().is_none_or(|(for_text, _)| *for_text != typed) {
            let needed = choices::usable(&self.folder).is_ok_and(|dir| !breakerbox_install::is_elevated() && !breakerbox_install::can_write_in(&dir));
            self.permission = Some((typed, needed));
        }
        match self.permission {
            Some((_, true)) => "Windows will ask for its permission to install in this folder.".to_string(),
            _ => String::new(),
        }
    }

    fn header(&mut self, ui: &mut egui::Ui, l: &Look) {
        if self.logo.is_none()
            && let Some((rgba, width, height)) = look::logo_rgba()
        {
            let picture = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            self.logo = Some(ui.ctx().load_texture("logo", picture, egui::TextureOptions::LINEAR));
        }
        ui.horizontal(|ui| {
            if let Some(logo) = &self.logo {
                ui.add(egui::Image::new(logo).fit_to_exact_size(Vec2::splat(64.0)));
                ui.add_space(8.0);
            }
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(format!("Breakerbox Hub {}", self.version)).font(look::heading(l.text_size * 2.0)));
                ui.label(RichText::new("Setup").color(l.dim));
            });
        });
    }

    fn choosing(&mut self, ui: &mut egui::Ui, l: &Look) {
        let note = self.note();
        tile(l).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label("Install in");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.folder).desired_width(480.0));
                if ui.button("Browse…").clicked()
                    && let Some(doing) = self.doing
                    && let Some(picked) = (doing.browse)()
                {
                    self.folder = choices::folder_for(&picked).display().to_string();
                }
            });
            if !note.is_empty() {
                ui.label(RichText::new(note).color(l.dim));
            }
            ui.add_space(8.0);
            egui::Grid::new("choices").num_columns(2).spacing([28.0, 12.0]).show(ui, |ui| {
                ui.label("Desktop shortcut");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.desktop, false, "Off");
                    ui.selectable_value(&mut self.desktop, true, "On");
                });
                ui.end_row();
                for (what, driver) in [("Microphone effects and sound channels", &mut self.usbip), ("Processor temperature, memory lights and motherboard fans", &mut self.pawnio)] {
                    if let Some(driver) = driver {
                        ui.label(what);
                        ui.horizontal(|ui| {
                            ui.selectable_value(driver, false, "Off");
                            ui.selectable_value(driver, true, "On");
                        });
                        ui.end_row();
                    }
                }
                ui.label("Start Breakerbox Hub when done");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.start_when_done, false, "Off");
                    ui.selectable_value(&mut self.start_when_done, true, "On");
                });
                ui.end_row();
            });
        });
        if self.usbip == Some(true) {
            ui.add_space(8.0);
            ui.label(RichText::new("The sound part installs usbip-win2, a free signed driver. USB devices may stop for a moment while it installs, and your PC needs a restart afterward.").color(l.dim));
        }
        if self.pawnio == Some(true) {
            ui.add_space(8.0);
            ui.label(RichText::new("Processor temperature, memory lights and motherboard fans use PawnIO, a small signed driver. FACEIT's anti-cheat won't start while PawnIO is installed.").color(l.dim));
        }
        ui.add_space(12.0);
        if !self.problem.is_empty() {
            // Kept to the left of the button, which sits beside it when
            // the choices above are at their tallest.
            ui.scope(|ui| {
                ui.set_max_width(ui.available_width() - MAIN_BUTTON.x - 16.0);
                ui.label(RichText::new(&self.problem).color(l.second));
            });
        }
        let install = egui::Button::new(RichText::new("Install").color(l.on_accent)).fill(l.accent);
        if ui.put(main_button(ui), install).clicked() {
            self.begin();
        }
    }

    fn done(&mut self, ui: &mut egui::Ui, l: &Look) {
        tile(l).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(format!("Breakerbox Hub {} is installed in {}.", self.version, self.folder));
            ui.label(RichText::new("Breakerbox Hub is in the Start menu. To remove Breakerbox Hub later, use Windows' list of installed apps.").color(l.dim));
        });
        if self.restart {
            ui.add_space(12.0);
            ui.label("Restart your PC before you use microphone effects or sound channels.");
        }
        if ui.put(main_button(ui), egui::Button::new("Close")).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// One frame of the window.
    pub fn draw(&mut self, ctx: &egui::Context) {
        if !self.applied {
            look::apply(ctx, &self.theme);
            self.applied = true;
        }
        if let Stage::Working(result) = &self.stage {
            match result.try_recv() {
                Ok(result) => self.finish(result),
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(100)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.finish(Err("Setup stopped before finishing.".to_string())),
            }
        }
        let l = look::look(&self.theme);
        egui::CentralPanel::default().frame(egui::Frame::new().fill(l.background).inner_margin(Margin::same(28))).show(ctx, |ui| {
            self.header(ui, &l);
            ui.add_space(18.0);
            match self.stage {
                Stage::Choosing => self.choosing(ui, &l),
                Stage::Working(_) => {
                    tile(&l).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Installing…");
                        });
                    });
                }
                Stage::Done => self.done(ui, &l),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect_text(shape: &egui::Shape, texts: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => texts.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_text(shape, texts)),
            _ => {}
        }
    }

    /// Draws the window with the toolkit alone until it settles, and
    /// gives back every piece of text drawn.
    fn drawn(setup: &mut SetupWindow) -> Vec<String> {
        let ctx = egui::Context::default();
        breakerbox_look::install_fonts(&ctx);
        let mut texts = Vec::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, HEIGHT))),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| setup.draw(ctx));
            texts.clear();
            for clipped in &output.shapes {
                collect_text(&clipped.shape, &mut texts);
            }
        }
        texts
    }

    fn has(texts: &[String], wanted: &str) -> bool {
        texts.iter().any(|text| text.contains(wanted))
    }

    fn collect_places(shape: &egui::Shape, places: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(text) => places.push((text.galley.text().to_string(), egui::Rect::from_min_size(text.pos, text.galley.size()))),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_places(shape, places)),
            _ => {}
        }
    }

    /// Like `drawn`, with where each piece of text was put.
    fn placed(setup: &mut SetupWindow) -> Vec<(String, egui::Rect)> {
        let ctx = egui::Context::default();
        breakerbox_look::install_fonts(&ctx);
        let mut places = Vec::new();
        for _ in 0..4 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, HEIGHT))),
                ..Default::default()
            };
            let output = ctx.run(input, |ctx| setup.draw(ctx));
            places.clear();
            for clipped in &output.shapes {
                collect_places(&clipped.shape, &mut places);
            }
        }
        places
    }

    #[test]
    fn a_long_reason_stays_clear_of_the_install_button() {
        // The tallest the choices get: an older Breakerbox is in the
        // folder, and the last try failed with a long reason.
        let there = PathBuf::from(r"C:\Program Files\Breakerbox Hub");
        let mut setup = SetupWindow::new("9.8.7", there.clone(), Some((there, "9.0.0".to_string()))).offering(true, true);
        // Every line that can be there is there.
        let long = r"Couldn't write C:\Users\Someone\AppData\Local\Programs\Breakerbox Hub\Breakerbox Hub.exe: The process cannot access the file because it is being used by another process. (os error 32)";
        setup.finish(Err(long.to_string()));
        let places = placed(&mut setup);
        let reason = places.iter().find(|(text, _)| text.contains("os error 32")).expect("the reason is shown").1;
        let button = places.iter().find(|(text, _)| text == "Install").expect("the Install button is shown").1;
        let button = egui::Rect::from_center_size(button.center(), MAIN_BUTTON);
        assert!(!reason.intersects(button), "the reason {reason:?} runs under the Install button {button:?}");
        assert!(reason.max.y <= HEIGHT - 28.0, "the reason {reason:?} runs off the bottom of the window");
    }

    #[test]
    fn the_window_says_what_setup_will_do() {
        let mut setup = SetupWindow::new("9.8.7", PathBuf::from(r"C:\Program Files\Breakerbox Hub"), None);
        let texts = drawn(&mut setup);
        for wanted in ["Breakerbox Hub 9.8.7", "Install in", "Browse", "Desktop shortcut", "Start Breakerbox Hub when done", "Install"] {
            assert!(has(&texts, wanted), "no \"{wanted}\" in the window: {texts:?}");
        }
        assert!(!has(&texts, "Unaligned"), "something sits between two pixels: {texts:?}");
        assert!(!has(&texts, "Close"), "nothing is done yet");
    }

    #[test]
    fn the_drivers_are_offered_only_when_there_are_any_to_install() {
        let mut plain = SetupWindow::new("9.8.7", PathBuf::from(r"C:\Program Files\Breakerbox Hub"), None);
        let texts = drawn(&mut plain);
        assert!(!has(&texts, "memory lights") && !has(&texts, "sound channels"), "{texts:?}");
        let mut offering = SetupWindow::new("9.8.7", PathBuf::from(r"C:\Program Files\Breakerbox Hub"), None).offering(true, true);
        let texts = drawn(&mut offering);
        assert!(has(&texts, "Microphone effects and sound channels") && has(&texts, "usbip-win2") && has(&texts, "restart"), "{texts:?}");
        assert!(has(&texts, "memory lights") && texts.iter().any(|text| text.contains("FACEIT")), "{texts:?}");
        assert!(!has(&texts, "Unaligned"), "something sits between two pixels: {texts:?}");
        offering.pawnio = Some(false);
        offering.usbip = Some(false);
        let texts = drawn(&mut offering);
        assert!(!texts.iter().any(|text| text.contains("FACEIT") || text.contains("usbip-win2")), "the notes stay though both are switched off");
        // Only what was put in asks for a restart at the end.
        offering.finish(Ok(()));
        assert!(!has(&drawn(&mut offering), "Restart your PC"));
        offering.added_usbip();
        assert!(has(&drawn(&mut offering), "Restart your PC"));
    }

    #[test]
    fn an_older_breakerbox_in_the_folder_is_mentioned() {
        let there = PathBuf::from(r"D:\Apps\Breakerbox Hub");
        let mut setup = SetupWindow::new("9.8.7", there.clone(), Some((there, "9.0.0".to_string())));
        let texts = drawn(&mut setup);
        assert!(has(&texts, "9.0.0 is installed"), "the installed version isn't mentioned: {texts:?}");
    }

    #[test]
    fn when_it_is_done_it_says_so_and_offers_to_close() {
        let mut setup = SetupWindow::new("9.8.7", PathBuf::from(r"D:\Apps\Breakerbox Hub"), None);
        setup.finish(Ok(()));
        let texts = drawn(&mut setup);
        assert!(has(&texts, "is installed") && has(&texts, "Close"), "{texts:?}");
        assert!(!has(&texts, "Browse"), "the choices are still showing after the install");

        let mut failed = SetupWindow::new("9.8.7", PathBuf::from(r"D:\Apps\Breakerbox Hub"), None);
        failed.finish(Err("Couldn't write Breakerbox Hub.exe: the disk is full".to_string()));
        let texts = drawn(&mut failed);
        assert!(has(&texts, "the disk is full"), "the reason isn't shown: {texts:?}");
        assert!(has(&texts, "Install"), "after a failure the choices come back to try again");
    }
}
