//! First run: a short walk through what Breakerbox found, with one
//! question a step. Only steps that have something to ask or say are
//! shown, nothing changes until the user says so, and every step can be
//! skipped. Shown once (a marker file in the settings folder says it
//! has been), and again from the About page when asked for.

use super::{Panel, Section, caption, close_offer, device_drawing, empty_picture, primary, show_tile};
use breakerbox_core::{CoolingState, Kind, Request};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, RichText};
use std::path::Path;

/// The steps, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Step {
    #[default]
    Hello,
    InTheWay,
    Cooling,
    Sound,
    Start,
    Done,
}

/// The file whose being there says the walk-through has been seen.
const SEEN: &str = "welcome-seen";

/// Whether the walk-through is still to be shown.
pub(super) fn wanted(dir: &Path) -> bool {
    !dir.join(SEEN).exists()
}

fn seen(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(SEEN), "seen");
}

impl Panel {
    /// Other makers' apps that hold a device and that Breakerbox knows how to close.
    fn welcome_in_the_way(&self) -> Vec<String> {
        self.devices.iter().filter_map(|device| device.held_by.clone()).filter(|app| crate::closing::words_of(app).is_some()).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
    }

    /// The steps there is something to show for, on this PC, right now.
    fn welcome_steps(&self) -> Vec<Step> {
        let mut steps = vec![Step::Hello];
        if !self.welcome_in_the_way().is_empty() {
            steps.push(Step::InTheWay);
        }
        if self.cooling.state != CoolingState::NoHub && self.has_page(Section::Cooling) {
            steps.push(Step::Cooling);
        }
        steps.extend([Step::Sound, Step::Start, Step::Done]);
        steps
    }

    /// The walk-through, in place of the page.
    pub(super) fn welcome_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        let Some(step) = self.welcome else { return };
        let steps = self.welcome_steps();
        // A step that no longer applies (its app was closed) gives way to the next that does.
        let at = steps.iter().position(|has| *has == step).unwrap_or_else(|| steps.iter().position(|has| *has as u8 > step as u8).unwrap_or(steps.len() - 1));
        let step = steps[at];
        // What the user chose this frame: on to the next step, or done with all of it.
        let (mut next, mut over, mut back) = (false, false, false);
        let wide = (ui.available_width() - 38.0).min(620.0);
        ui.add_space(((ui.available_height() - 420.0) / 3.0).clamp(0.0, 120.0).floor());
        ui.horizontal(|ui| {
            ui.add_space(((ui.available_width() - wide - 38.0) / 2.0).max(0.0).floor());
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(wide);
                    ui.spacing_mut().item_spacing.y = 10.0;
                    // A step just arrived at fades in over a fifth of a second.
                    let moment = ui.input(|input| input.time);
                    let since = ui.data_mut(|data| {
                        let kept = data.get_temp_mut_or(egui::Id::new("welcome step"), (step as u8, f64::NEG_INFINITY));
                        if kept.0 != step as u8 {
                            *kept = (step as u8, moment);
                        }
                        kept.1
                    });
                    let arrived = ((moment - since) / 0.2).min(1.0) as f32;
                    if arrived < 1.0 {
                        ui.set_opacity(0.15 + 0.85 * arrived);
                        ui.ctx().request_repaint();
                    }
                    caption(ui, l, &format!("SETTING UP  ·  {} OF {}", at + 1, steps.len()));
                    let heading = |ui: &mut egui::Ui, says: &str| {
                        ui.label(RichText::new(says).font(look::heading(l.text_size * 1.5)));
                    };
                    let says = |ui: &mut egui::Ui, text: &str| {
                        ui.label(RichText::new(text).color(l.dim));
                    };
                    match step {
                        Step::Hello => {
                            heading(ui, "Welcome to Breakerbox");
                            let desk = crate::desk::look();
                            let theirs = desk.iter().filter(|gear| !self.devices.iter().any(|device| gear.key == format!("gear:{:04x}:{:04x}", device.vid, device.pid)));
                            let mut names: Vec<(&str, Kind)> = self.devices.iter().map(|device| (device.name.as_str(), device.kind)).chain(theirs.map(|gear| (gear.name.as_str(), super::gear_kind(gear.kind)))).collect();
                            names.sort_unstable_by_key(|(name, _)| *name);
            names.dedup();
                            if names.is_empty() {
                                says(ui, "No supported devices found yet. You can still set up the rest.");
                            } else {
                                says(ui, "Found on your PC:");
                                // Each with its drawing, its name under it.
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::Vec2::splat(8.0);
                                    for (name, kind) in names.iter().take(9) {
                                        let (area, _) = ui.allocate_exact_size(egui::Vec2::new(196.0, 122.0), egui::Sense::hover());
                                        let area = egui::Rect::from_min_size(area.min.round(), area.size());
                                        let picture = egui::Rect::from_min_size(area.min, egui::Vec2::new(196.0, 96.0));
                                        ui.painter().rect_filled(picture, look::radius(10.0), l.background);
                                        ui.painter().extend(device_drawing(picture, *kind, l));
                                        ui.painter().with_clip_rect(area).text(egui::pos2(area.center().x.round(), picture.bottom() + 5.0), egui::Align2::CENTER_TOP, name, egui::FontId::proportional(l.text_size), l.text);
                                    }
                                });
                            }
                            says(ui, "Just a few questions. Nothing changes until you say yes, and you can skip any step.");
                            ui.horizontal(|ui| {
                                next = primary(ui, l, "Start").clicked();
                                over = ui.button("Skip setup").clicked();
                            });
                        }
                        Step::InTheWay => {
                            heading(ui, "Other apps are in the way");
                            says(ui, "These apps are controlling some of your devices. Close an app to let Breakerbox take over, or keep using that app.");
                            let closing = self.closing.clone();
                            for app in self.welcome_in_the_way() {
                                ui.horizontal(|ui| {
                                    ui.label(&app);
                                    close_offer(ui, l, &app, &closing);
                                });
                            }
                            next = primary(ui, l, "Next").clicked();
                        }
                        Step::Cooling => {
                            empty_picture(ui, l, Kind::Fan);
                            heading(ui, "Fans and pump");
                            match self.cooling.state.clone() {
                                CoolingState::InCharge => {
                                    says(ui, "Breakerbox is controlling your fans and pump. Set their speeds on the Cooling page.");
                                    next = primary(ui, l, "Next").clicked();
                                }
                                CoolingState::HeldBy(app) => {
                                    says(ui, &format!("{app} is controlling your fans. To switch, close {app} and turn on Fan control on the Cooling page."));
                                    next = primary(ui, l, "Next").clicked();
                                }
                                CoolingState::Off => {
                                    says(ui, "Let Breakerbox control your fans and pump? You can set speeds and curves on the Cooling page.");
                                    ui.horizontal(|ui| {
                                        if primary(ui, l, "Yes").clicked() {
                                            self.ask_cooling(Request::CoolingOn { on: true });
                                            next = true;
                                        }
                                        next |= ui.button("Not now").clicked();
                                    });
                                }
                                _ => {
                                    says(ui, "The fan hub isn't responding. You can turn on Fan control later on the Cooling page.");
                                    next = primary(ui, l, "Next").clicked();
                                }
                            }
                        }
                        Step::Sound => {
                            empty_picture(ui, l, Kind::Microphone);
                            heading(ui, "Microphone and channels");
                            let (now, mut set) = (self.micout.look(), self.micout.set());
                            if !now.usbip {
                                says(ui, "Add effects to your microphone, and get separate volumes for your game, voice chat and music. This needs usbip-win2, a free, open-source driver. Open Breakerbox Setup again to add it, or get it from its own page.");
                                ui.horizontal(|ui| {
                                    if ui.button("Get usbip-win2").clicked() {
                                        crate::platform::open_link(crate::micout::USBIP_SITE);
                                    }
                                    next = primary(ui, l, "Next").clicked();
                                });
                            } else if set.on {
                                says(ui, &format!("Your microphone and channels are on. In Discord, OBS and games, pick \"{}\" as the microphone.", set.mic_shown()));
                                next = primary(ui, l, "Next").clicked();
                            } else {
                                says(ui, "Turn on microphone effects, and separate volumes for your game, voice chat and music? Then pick \"Mic out (Breakerbox)\" as the microphone in Discord, OBS and games.");
                                ui.horizontal(|ui| {
                                    if primary(ui, l, "Yes, turn them on").clicked() {
                                        (set.on, set.own_devices) = (true, true);
                                        if set.channels.is_empty() {
                                            set.channels = ["Game", "Discord", "Music"].iter().enumerate().map(|(place, name)| crate::micout::Channel { color: place as u8, ..crate::micout::Channel::new(name) }).collect();
                                        }
                                        self.micout.change(set);
                                        next = true;
                                    }
                                    next |= ui.button("Not now").clicked();
                                });
                            }
                        }
                        Step::Start => {
                            heading(ui, "Start with Windows");
                            if self.starts_with_windows {
                                says(ui, "Breakerbox starts with Windows.");
                                next = primary(ui, l, "Next").clicked();
                            } else {
                                says(ui, "Start Breakerbox with Windows? Your fans, lights and sound will be ready as soon as you sign in.");
                                ui.horizontal(|ui| {
                                    if primary(ui, l, "Yes").clicked() {
                                        self.set_start_with_windows(true);
                                        next = true;
                                    }
                                    next |= ui.button("Not now").clicked();
                                });
                            }
                        }
                        Step::Done => {
                            heading(ui, "You're set");
                            if self.has_page(Section::Lighting) {
                                says(ui, "Your lights are already on. Pick colors and effects on the Lighting page, or click any part of the picture there to change just that part.");
                            }
                            says(ui, "Each kind of device Breakerbox finds has its own page at the top.");
                            says(ui, "You can run this setup again from the About page.");
                            over = primary(ui, l, "Finish").clicked();
                        }
                    }
                    // A way back a step, and a way out of all of it, from every step after the first.
                    if at > 0 {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 16.0;
                            back = ui.add(egui::Label::new(RichText::new("Back").color(l.dim).underline()).sense(egui::Sense::click())).clicked();
                            if step != Step::Done && ui.add(egui::Label::new(RichText::new("Skip setup").color(l.dim).underline()).sense(egui::Sense::click())).clicked() {
                                over = true;
                            }
                        });
                    }
                });
            });
        });
        if over || (next && at + 1 >= steps.len()) {
            seen(&breakerbox_core::settings_dir());
            self.welcome = None;
        } else if next {
            self.welcome = Some(steps[at + 1]);
        } else if back && at > 0 {
            self.welcome = Some(steps[at - 1]);
        }
    }
}
