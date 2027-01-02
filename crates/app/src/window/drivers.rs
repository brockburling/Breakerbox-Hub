//! The drivers other people made that Breakerbox can use: listed on the
//! About page with a button to take each off the PC again, and added
//! from here when a feature that needs one is first wanted (the Sound
//! page offers the sound driver).

use super::*;
use breakerbox_install::Extra;

/// What the window knows of the extra drivers.
#[derive(Default)]
pub(super) struct Drivers {
    pub known: Vec<Extra>,
    pub read: Option<std::time::Instant>,
    pub job: Option<Receiver<Result<String, String>>>,
    pub note: String,
}

impl Drivers {
    /// What a picture or a test shows: one that is installed, one that can be added.
    pub fn made_up() -> Drivers {
        let one = |key, name, what, there: bool| Extra { key, name, what, there, can_add: !there, can_remove: there };
        Drivers { known: vec![one("pawnio", "PawnIO", "Processor temperature, memory lights and motherboard fans.", true), one("usbip", "usbip-win2", "Microphone effects and sound channels.", false)], ..Drivers::default() }
    }
}

/// Where Breakerbox itself is installed: the drivers' installers are beside it.
fn beside() -> PathBuf {
    std::env::current_exe().ok().and_then(|file| file.parent().map(Path::to_path_buf)).unwrap_or_default()
}

impl Panel {
    /// The drivers as they are now, looked up every few seconds while a
    /// page that shows them is open, and how a job that was running went.
    pub(super) fn drivers_now(&mut self) {
        let done = match self.drivers.job.as_ref().map(|job| job.try_recv()) {
            Some(Ok(done)) => Some(done),
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Some(Err("That didn't finish.".to_string())),
            _ => None,
        };
        if let Some(done) = done {
            self.drivers.job = None;
            self.drivers.note = done.unwrap_or_else(|why| why);
            self.drivers.read = None;
        }
        // Pictures and tests keep what they were given.
        if self.shots.is_none() && !cfg!(test) && self.drivers.read.is_none_or(|at| at.elapsed().as_secs() >= 3) {
            (self.drivers.known, self.drivers.read) = (breakerbox_install::extras(&beside()), Some(std::time::Instant::now()));
        }
    }

    /// Adds or removes one, away from the window: Windows asks first, and its own installer takes a while.
    pub(super) fn driver_asked(&mut self, key: &'static str, add: bool) {
        let (done, job) = std::sync::mpsc::channel();
        (self.drivers.job, self.drivers.note) = (Some(job), String::new());
        if self.shots.is_some() || cfg!(test) {
            return;
        }
        crate::log::say("drivers", &format!("{} {key}", if add { "adding" } else { "removing" }));
        std::thread::spawn(move || {
            let dir = beside();
            let went = if add {
                breakerbox_install::add_extra(key, &dir).map(|restart| if restart { "Installed. Restart your PC to finish." } else { "Installed." }.to_string())
            } else {
                breakerbox_install::remove_extra(key, &dir).map(|()| "Removed. Restart your PC to finish.".to_string())
            };
            crate::log::say("drivers", &format!("{key}: {went:?}"));
            let _ = done.send(went);
        });
    }

    /// The card on the About page.
    pub(super) fn drivers_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        self.drivers_now();
        let (busy, mut asked) = (self.drivers.job.is_some(), None);
        super::show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.label("Extra drivers");
            ui.label(RichText::new("Drivers from other makers that a few features use. Breakerbox works without them, and you can take one off your PC here.").color(l.dim));
            ui.add_space(6.0);
            for one in &self.drivers.known {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(one.name);
                        ui.label(RichText::new(format!("{} · {}", if one.there { "Installed" } else { "Not installed" }, one.what)).color(l.dim));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            if one.can_remove && ui.button("Uninstall").on_hover_text(format!("Takes {} off this PC. Windows asks first.", one.name)).clicked() {
                                asked = Some((one.key, false));
                            }
                            if one.can_add && ui.button("Install").on_hover_text(format!("Installs {}. Windows asks first.", one.name)).clicked() {
                                asked = Some((one.key, true));
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
            if busy {
                ui.label(RichText::new("Working…").color(l.dim));
            } else if !self.drivers.note.is_empty() {
                ui.label(RichText::new(&self.drivers.note).color(l.second));
            }
            if self.drivers.known.iter().any(|one| one.key == "pawnio" && one.there) {
                ui.label(RichText::new("FACEIT's anti-cheat won't start while PawnIO is installed.").color(l.dim));
            }
        });
        if let Some((key, add)) = asked {
            self.driver_asked(key, add);
        }
    }
}
