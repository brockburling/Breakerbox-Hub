//! More than one mouse: a tab for each at the top of the Mouse page, and
//! the page of a mouse that keeps its settings its own way (Redragon's).

use super::*;
use crate::more_mice::{M908, SAVED, View};
use breakerbox_gear::redragon::{self, NAMES, PROFILES, Settings};
use breakerbox_mouse::buttons::Job;

/// One mouse on the page.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tab {
    pub name: String,
    pub which: Which,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Which {
    /// The one `mouse.rs` looks after: Logitech's, or Razer's.
    Main,
    M908,
    /// One whose lights are all Breakerbox knows, by their key.
    Lit(String),
}

/// What a picture or a test shows.
pub(super) fn made_up() -> View {
    let mut buttons = [Job::Nothing; redragon::BUTTONS];
    buttons[..6].copy_from_slice(&[Job::Click(1), Job::Click(2), Job::Click(4), Job::Other([0x99, 0x81, 3, 0]), Job::Mouse(3), Job::Mouse(4)]);
    for (place, job) in buttons[6..18].iter_mut().enumerate() {
        *job = Job::Key { held: 0, key: 0x1E + place.min(9) as u8 };
    }
    (buttons[18], buttons[19]) = (redragon::WHEEL_UP, redragon::WHEEL_DOWN);
    View { here: true, now: Some(Settings { profile: 0, buttons, speeds: [(true, 500), (true, 1000), (true, 2000), (true, 3000), (false, 12_400)], rate: 1 }), busy: false, note: String::new(), done: 0 }
}

impl Panel {
    /// Every mouse plugged in that Breakerbox knows something about.
    pub(super) fn mouse_tabs(&self) -> Vec<Tab> {
        let main = (self.mouse_now.state != crate::mouse::MouseState::NotFound).then(|| Tab { name: if self.mouse_now.name.is_empty() { "Mouse".to_string() } else { self.mouse_now.name.clone() }, which: Which::Main });
        let lit = self.lit_gear(breakerbox_gear::Kind::Mouse).into_iter().filter(|one| one.name != self.mouse_now.name);
        let mut all: Vec<Tab> = main.into_iter().chain(lit.map(|one| Tab { which: if one.key == M908 { Which::M908 } else { Which::Lit(one.key) }, name: one.name })).collect();
        if self.more_mice.here && !all.iter().any(|tab| tab.which == Which::M908) {
            all.push(Tab { name: "Redragon M908 Impact".into(), which: Which::M908 });
        }
        all
    }

    pub(super) fn mice_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        self.more_mice = self.more_mice_sample.clone().unwrap_or_else(crate::more_mice::look);
        let tabs = self.mouse_tabs();
        // The one picked, for as long as it is there.
        let picked = self.mouse_picked.as_ref().and_then(|picked| tabs.iter().find(|tab| tab.which == *picked)).or(tabs.first()).cloned();
        if tabs.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for tab in &tabs {
                    if ui.selectable_label(Some(tab) == picked.as_ref(), &tab.name).clicked() {
                        self.mouse_picked = Some(tab.which.clone());
                    }
                }
            });
            ui.add_space(10.0);
        }
        match picked {
            Some(Tab { which: Which::M908, name }) => self.m908_page(ui, l, &name),
            Some(Tab { which: Which::Lit(key), name }) => {
                show_tile(ui, l, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width().min(560.0).floor());
                        ui.label(RichText::new(&name).font(look::heading(l.text_size * 1.2)));
                        ui.label(RichText::new("Breakerbox can light this mouse. Its buttons and speeds can't be changed here yet.").color(l.dim));
                        self.gear_lights(ui, l, breakerbox_gear::Kind::Mouse, Some(&key));
                    });
                });
                ui.add_space(14.0);
                self.any_mouse(ui, l);
            }
            _ => self.mouse_page(ui, l),
        }
    }

    fn m908_page(&mut self, ui: &mut egui::Ui, l: &Look, name: &str) {
        let view = self.more_mice.clone();
        // What was held on the page is in the mouse now, or was refused.
        if view.done != self.m908_done {
            (self.m908_done, self.m908_wanted) = (view.done, None);
        }
        let Some(now) = &view.now else {
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(560.0).floor());
                    ui.label(RichText::new(name).font(look::heading(l.text_size * 1.2)));
                    ui.label(RichText::new(if view.note.is_empty() { "Reading the mouse's settings…" } else { &view.note }).color(if view.note.is_empty() { l.dim } else { l.second }));
                    self.gear_lights(ui, l, breakerbox_gear::Kind::Mouse, Some(M908));
                });
            });
            ui.ctx().request_repaint_after(Duration::from_millis(500));
            return;
        };
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        // (Switched with a button on the mouse: what was held belonged to the other profile.)
        let mut wanted = self.m908_wanted.clone().filter(|wanted| wanted.profile == now.profile).unwrap_or_else(|| now.clone());
        let mut save = false;
        let mut cancel = false;
        let beside = ui.available_width() >= 1100.0;
        let layout = if beside { Layout::left_to_right(Align::Min) } else { Layout::top_down(Align::Min) };
        ui.with_layout(layout, |ui| {
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(if beside { 480.0 } else { ui.available_width().min(1200.0).floor() });
                    ui.spacing_mut().item_spacing.y = 12.0;
                    ui.label(RichText::new(name).font(look::heading(l.text_size * 1.2)));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        row_name(ui, "Profile");
                        for profile in 0..PROFILES {
                            if ui.add_enabled(!view.busy, egui::Button::selectable(now.profile == profile, (profile + 1).to_string())).clicked() && profile != now.profile {
                                if self.more_mice_sample.is_none() {
                                    crate::more_mice::use_profile(profile);
                                }
                                self.m908_wanted = None;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.0;
                        row_name(ui, "Report rate").on_hover_text("How often the mouse tells the PC where it is. Higher feels smoother.");
                        for rate in [1u8, 2, 4, 8] {
                            if ui.selectable_label(wanted.rate == rate, crate::mouse::rate_label(rate)).clicked() {
                                wanted.rate = rate;
                            }
                        }
                    });
                    caption(ui, l, "POINTER SPEEDS");
                    let on = wanted.speeds.iter().filter(|(on, _)| *on).count();
                    for (place, (used, dpi)) in wanted.speeds.iter_mut().enumerate() {
                        ui.push_id(("m908 speed", place), |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                // One has to stay on: with none, the pointer stops.
                                ui.add_enabled_ui(!*used || on > 1, |ui| tick_box(ui, used, format!("Speed {}", place + 1)));
                                ui.spacing_mut().slider_width = 180.0;
                                let field = ui.add_enabled(*used, egui::Slider::new(dpi, redragon::SLOWEST..=redragon::FASTEST).logarithmic(true).suffix(" DPI"));
                                if field.changed() {
                                    *dpi = redragon::nearest(*dpi);
                                }
                            });
                        });
                    }
                    ui.label(RichText::new("The DPI buttons step through the speeds that are ticked.").color(l.dim));
                    // (The one below the buttons can be far down.)
                    if (wanted.speeds, wanted.rate) != (now.speeds, now.rate) {
                        ui.horizontal(|ui| {
                            save |= ui.add_enabled(wanted.buttons.contains(&Job::Click(1)) && !view.busy, egui::Button::new("Save to the mouse")).clicked();
                            cancel |= ui.add_enabled(!view.busy, egui::Button::new("Cancel")).clicked();
                        });
                    }
                    self.gear_lights(ui, l, breakerbox_gear::Kind::Mouse, Some(M908));
                });
            });
            if !beside {
                ui.add_space(14.0);
            }
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(if beside { 900.0 } else { 1200.0 }).floor());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.label(RichText::new("Buttons").font(look::heading(l.text_size * 1.2)));
                    let offered = redragon::choices();
                    // Two columns where they fit: the mouse's own six and the wheel, and the twelve at the side.
                    let two = ui.available_width() >= 640.0;
                    let wide = if two { ((ui.available_width() - 30.0) / 2.0).floor() } else { ui.available_width().floor() };
                    let sides: [Vec<usize>; 2] = [(0..6).chain(18..20).collect(), (6..18).collect()];
                    let list = |ui: &mut egui::Ui, buttons: &[usize], wanted: &mut Settings| {
                        ui.vertical(|ui| {
                            ui.set_width(wide);
                            for button in buttons.iter().copied() {
                                ui.horizontal(|ui| {
                                    ui.label(NAMES[button]);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let job = wanted.buttons[button];
                                        egui::ComboBox::from_id_salt(("m908 button", button)).selected_text(redragon::says(job)).width(170.0).height(320.0).show_ui(ui, |ui| {
                                            for choice in &offered {
                                                if ui.selectable_label(job == *choice, redragon::says(*choice)).clicked() {
                                                    wanted.buttons[button] = *choice;
                                                }
                                            }
                                        });
                                        // A change not yet in the mouse is marked.
                                        if wanted.buttons[button] != now.buttons[button] {
                                            ui.label(RichText::new("Not saved").size(l.text_size * 0.86).color(l.second));
                                        }
                                    });
                                });
                            }
                        });
                    };
                    if two {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 30.0;
                            list(ui, &sides[0], &mut wanted);
                            list(ui, &sides[1], &mut wanted);
                        });
                    } else {
                        sides.iter().for_each(|side| list(ui, side, &mut wanted));
                    }
                    let left = wanted.buttons.contains(&Job::Click(1));
                    if wanted != *now {
                        ui.horizontal(|ui| {
                            save |= ui.add_enabled(left && !view.busy, egui::Button::new("Save to the mouse")).clicked();
                            cancel |= ui.add_enabled(!view.busy, egui::Button::new("Cancel")).clicked();
                        });
                        if !left {
                            ui.label(RichText::new("One button has to stay Left click.").color(l.second));
                        }
                    }
                    if view.busy {
                        ui.label(RichText::new("Working…").color(l.dim));
                    } else if !view.note.is_empty() {
                        ui.label(RichText::new(&view.note).color(if view.note == SAVED { l.dim } else { l.second }));
                    }
                    ui.label(RichText::new("Saved in the mouse for this profile, so they work on any PC, even without Breakerbox.").color(l.dim));
                });
            });
        });
        if save && self.more_mice_sample.is_none() {
            crate::more_mice::change(wanted.clone());
        }
        if !cancel && self.m908_wanted.as_ref().is_none_or(|held| held.profile == now.profile) {
            self.m908_wanted = (wanted != *now).then_some(wanted);
        } else {
            self.m908_wanted = None;
        }
    }
}
