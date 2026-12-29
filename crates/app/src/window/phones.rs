//! Adding a phone as a camera: from the top of the Camera page, or from
//! About while the PC has no camera.

use super::*;
use crate::phone::{Phone, at_address, on_usb};

/// What is being typed and tried.
#[derive(Default)]
pub(super) struct Adding {
    pub open: bool,
    address: String,
    job: Option<std::sync::mpsc::Receiver<Result<Phone, String>>>,
    note: String,
}

impl Panel {
    pub(super) fn phone_button(&mut self, ui: &mut egui::Ui) {
        if ui.button("Add a phone").on_hover_text("Use an iPhone or Android phone as a camera.").clicked() {
            self.phone.open = true;
        }
    }

    pub(super) fn phone_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        if let Some(done) = self.phone.job.as_ref().and_then(|job| job.try_recv().ok()) {
            self.phone.job = None;
            match done {
                Ok(phone) => {
                    let key = phone.key();
                    crate::phone::add(phone);
                    self.phone = Adding::default();
                    self.camera_used(&key);
                    self.cameras = self.cams.look();
                    self.camera_auto_shown = true;
                    self.show_camera(Some(key));
                }
                Err(why) => self.phone.note = why,
            }
        }
        if !self.phone.open {
            return;
        }
        let trying = self.phone.job.is_some();
        if trying {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let mut job: Option<Box<dyn FnOnce() -> Result<Phone, String> + Send>> = None;
        show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width().min(560.0).floor());
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Add a phone").font(look::heading(l.text_size * 1.2)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!trying, egui::Button::new("Close")).clicked() {
                            self.phone = Adding::default();
                        }
                    });
                });
                ui.label(RichText::new("Open DroidCam (iPhone or Android) or IP Webcam (Android) on the phone.").color(l.dim));
                caption(ui, l, "WI-FI");
                ui.horizontal(|ui| {
                    let typed = type_box(ui, egui::TextEdit::singleline(&mut self.phone.address).desired_width(230.0).char_limit(80).hint_text(RichText::new("192.168.1.20:4747").weak()));
                    let enter = typed.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                    let ready = !trying && !self.phone.address.trim().is_empty();
                    if ui.add_enabled(ready, egui::Button::new("Connect")).clicked() || ready && enter {
                        let address = self.phone.address.clone();
                        job = Some(Box::new(move || at_address(&address)));
                    }
                });
                ui.label(RichText::new("The address is shown in the app. The phone has to be on the same network as this PC.").color(l.dim));
                caption(ui, l, "USB");
                if ui.add_enabled(!trying, egui::Button::new("Find on USB")).clicked() {
                    job = Some(Box::new(on_usb));
                }
                ui.label(RichText::new("iPhone: needs Apple Devices or iTunes on this PC. Android: needs USB debugging on, and DroidCam's Windows app.").color(l.dim));
                if trying {
                    ui.label(RichText::new("Looking for the phone…").color(l.accent));
                } else if !self.phone.note.is_empty() {
                    ui.label(RichText::new(&self.phone.note).color(l.second));
                }
                ui.label(RichText::new("If your phone's app adds its own webcam to Windows, look for it in the list of cameras instead. The same goes for Webcam mode over USB on newer Android phones.").color(l.dim));
            });
        });
        // Not in a picture run: nothing is really looked for there.
        if let Some(work) = job.filter(|_| self.shots.is_none()) {
            let (done, wait) = std::sync::mpsc::channel();
            self.phone.note.clear();
            self.phone.job = Some(wait);
            std::thread::spawn(move || {
                let _ = done.send(work());
            });
        }
    }

    /// The camera Breakerbox Camera goes on with once the page is closed.
    pub(super) fn camera_used(&mut self, path: &str) {
        let mut effects = self.cams.effects();
        effects.used = path.to_string();
        if self.cams.set_effects(effects.clone()).is_ok() {
            self.camera_effects = effects;
        }
    }
}
