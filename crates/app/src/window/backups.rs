//! The settings backup tile on the About page.

use super::{After, Panel, primary};
use crate::backup::{self, Backup, Every, Why};
use breakerbox_look::Look;
use eframe::egui::{self, RichText};

/// How many are listed before "Show all".
const LISTED: usize = 3;

#[derive(Default)]
pub(super) struct Backups {
    /// Read when the page is shown, after each change, and every few seconds (one can be made meanwhile).
    known: Option<(Every, Vec<Backup>)>,
    read: Option<std::time::Instant>,
    all: bool,
    /// The one the user is being asked about.
    asking: Option<Backup>,
    note: String,
}

impl Panel {
    pub(super) fn backups_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        let dir = self.dir.clone();
        if self.backups.read.is_none_or(|at| at.elapsed().as_secs() >= 5) {
            (self.backups.known, self.backups.read) = (None, Some(std::time::Instant::now()));
        }
        let (every, listed) = self.backups.known.get_or_insert_with(|| (backup::chosen(&dir), backup::list(&dir))).clone();
        super::show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.label("Settings backup");
            ui.label(RichText::new("Saves a copy of everything you set in Breakerbox, so you can go back to it later.").color(l.dim));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if primary(ui, l, "Back up now").on_hover_text("Soundboard sounds and pictures you picked stay where they are. They aren't copied.").clicked() {
                    self.backups.note = match backup::make(&dir, Why::Asked) {
                        Ok(_) => "Your settings are backed up.".to_string(),
                        Err(why) => why,
                    };
                    self.backups.known = None;
                }
                if ui.button("Open backups folder").clicked() {
                    let folder = backup::folder(&dir);
                    let _ = std::fs::create_dir_all(&folder);
                    super::open_folder(&folder);
                }
            });
            if !self.backups.note.is_empty() {
                ui.label(RichText::new(&self.backups.note).color(l.second));
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Automatic backups");
                ui.add_space(8.0);
                for (choice, says) in [(Every::Never, "Off"), (Every::Day, "Daily"), (Every::Week, "Weekly"), (Every::Month, "Monthly")] {
                    if ui.selectable_label(every == choice, says).clicked() && every != choice {
                        self.backups.note = backup::choose(&dir, choice).err().map(|err| format!("That couldn't be saved: {err}.")).unwrap_or_default();
                        self.backups.known = None;
                    }
                }
            });
            ui.label(RichText::new("The last 10 automatic backups are kept. Ones you make yourself stay until you delete them from the folder.").color(l.dim));
            if listed.is_empty() {
                return;
            }
            ui.add_space(6.0);
            super::caption(ui, l, "GO BACK TO");
            let shown = if self.backups.all { listed.len() } else { LISTED };
            for one in listed.iter().take(shown) {
                let asked = self.backups.asking.as_ref() == Some(one);
                ui.horizontal(|ui| {
                    ui.label(&one.says);
                    let made = match one.why {
                        Why::Asked => "Made by you",
                        Why::Scheduled => "Automatic",
                        Why::BeforeRestore => "Before you restored a backup",
                    };
                    ui.label(RichText::new(made).color(l.dim));
                    if !asked && ui.button("Restore").clicked() {
                        self.backups.asking = Some(one.clone());
                        self.backups.note.clear();
                    }
                });
                if asked {
                    ui.label(RichText::new("Your current settings are backed up first. Then Breakerbox restarts, and sound stops for a moment.").color(l.dim));
                    ui.horizontal(|ui| {
                        if primary(ui, l, "Restore and restart").clicked() {
                            match backup::want(&dir, one) {
                                Ok(()) => {
                                    self.after.set(After::Restart);
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(why) => self.backups.note = why,
                            }
                            (self.backups.asking, self.backups.known) = (None, None);
                        }
                        if ui.button("Cancel").clicked() {
                            self.backups.asking = None;
                        }
                    });
                }
            }
            if listed.len() > LISTED && ui.button(if self.backups.all { "Show fewer".to_string() } else { format!("Show all {}", listed.len()) }).clicked() {
                self.backups.all = !self.backups.all;
            }
        });
    }
}
