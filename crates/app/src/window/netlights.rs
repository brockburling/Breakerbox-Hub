//! Lights on the home network in the window: the tile on the Lighting
//! page, and the small window where they are found, added and switched.

use super::{Panel, caption, primary, tick_box, type_box};
use crate::netlights::{self, Light, Sort};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Color32, Margin, RichText, Stroke};

pub(super) struct Shown {
    open: bool,
    /// What is being added by its address.
    sort: Sort,
    typed: String,
}

impl Default for Shown {
    fn default() -> Shown {
        Shown { open: std::env::var_os("BREAKERBOX_SHOTS_NETWORK").is_some(), sort: Sort::Wled, typed: String::new() }
    }
}

/// What a light is, in a few words under its name.
fn says(light: &Light) -> String {
    match light.sort {
        Sort::Wled => format!("WLED · {} · {} light{}", light.address, light.count, if light.count == 1 { "" } else { "s" }),
        Sort::Govee => format!("Govee · {}", light.address),
        Sort::Hue => format!("Philips Hue room · bridge at {}", light.address),
    }
}

impl Panel {
    /// The tile under the lighting's settings.
    pub(super) fn network_tile(&mut self, ui: &mut egui::Ui, l: &Look, width: f32) {
        let set = netlights::set();
        ui.add_space(14.0);
        super::show_tile(ui, l, |ui| {
            ui.vertical(|ui| {
                ui.set_width(width - 38.0);
                ui.horizontal(|ui| {
                    ui.label("Lights on your home network");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Set up").clicked() {
                            self.network.open = true;
                        }
                    });
                });
                let lit = set.lights.iter().filter(|light| light.on).count();
                let now = match (set.on, lit) {
                    (false, _) => "Off. WLED, Govee and Philips Hue lights can follow your colors.".to_string(),
                    (true, 0) => "On, with no lights added yet.".to_string(),
                    (true, 1) => "On, 1 light.".to_string(),
                    (true, more) => format!("On, {more} lights."),
                };
                ui.label(RichText::new(now).color(l.dim));
            });
        });
    }

    /// The small window over the page.
    pub(super) fn network_window(&mut self, ctx: &egui::Context, l: &Look) {
        if !self.network.open {
            return;
        }
        let was = netlights::set();
        let mut set = was.clone();
        let found = if self.shots.is_some() { pictured() } else { netlights::found() };
        if self.shots.is_some() && set.lights.is_empty() {
            set = netlights::Set { on: true, lights: vec![Light { sort: Sort::Wled, address: "192.168.1.50".into(), name: "Desk strip".into(), count: 120, room: None, on: true }, Light { sort: Sort::Hue, address: "192.168.1.2".into(), name: "Office".into(), count: 1, room: Some("2".into()), on: true }], bridges: Default::default() };
        }
        let (mut close, mut look_now, mut pair, mut add) = (false, false, None::<String>, None::<Light>);
        let mut typed = false;
        let frame = egui::Frame::new().fill(l.surface).stroke(Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(l.panel_radius)).inner_margin(Margin::same(20));
        let modal = egui::Modal::new(egui::Id::new("network lights")).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new("Lights on your home network").font(look::heading(l.text_size * 1.3)));
            ui.horizontal(|ui| {
                ui.label("Light these with Breakerbox");
                ui.add_space(8.0);
                super::voice::switch(ui, l, &mut set.on);
            });
            ui.label(RichText::new("WLED strips, Govee lights and Philips Hue rooms follow your colors. Breakerbox talks to these lights directly over your home network, and to nothing outside your home network.").color(l.dim));
            ui.add_space(2.0);
            caption(ui, l, "YOUR LIGHTS");
            if set.lights.is_empty() {
                ui.label(RichText::new("No lights added yet.").color(l.dim));
            }
            let mut gone = None;
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for (place, light) in set.lights.iter_mut().enumerate() {
                    ui.push_id(("network light", place), |ui| {
                        ui.horizontal(|ui| {
                            tick_box(ui, &mut light.on, &light.name).on_hover_text("Lit by Breakerbox while ticked.");
                            ui.label(RichText::new(says(light)).color(l.dim));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Remove").clicked() {
                                    gone = Some(place);
                                }
                            });
                        });
                    });
                }
            });
            if let Some(place) = gone {
                set.lights.remove(place);
            }
            ui.add_space(2.0);
            caption(ui, l, "ADD LIGHTS");
            ui.horizontal(|ui| {
                if ui.add_enabled(!found.busy, egui::Button::new(if found.busy { "Looking…" } else { "Find lights" })).on_hover_text("Asks your home network for WLED lights and Philips Hue bridges. Nothing leaves your home network.").clicked() {
                    look_now = true;
                }
            });
            for light in &found.lights {
                ui.horizontal(|ui| {
                    ui.label(&light.name);
                    ui.label(RichText::new(says(light)).color(l.dim));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Add").clicked() {
                            add = Some(light.clone());
                        }
                    });
                });
            }
            for bridge in &found.bridges {
                ui.horizontal(|ui| {
                    ui.label("Philips Hue bridge");
                    ui.label(RichText::new(bridge).color(l.dim));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(!found.busy, egui::Button::new("Pair")).on_hover_text("Press the round button on top of the bridge, then click Pair within half a minute.").clicked() {
                            pair = Some(bridge.clone());
                        }
                    });
                });
            }
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("network light sort").selected_text(sort_said(self.network.sort)).width(120.0).show_ui(ui, |ui| {
                    for sort in [Sort::Wled, Sort::Govee, Sort::Hue] {
                        ui.selectable_value(&mut self.network.sort, sort, sort_said(sort));
                    }
                });
                let edit = type_box(ui, egui::TextEdit::singleline(&mut self.network.typed).desired_width(170.0).char_limit(45).hint_text(RichText::new("Address, like 192.168.1.50").weak()));
                let entered = edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if (ui.add_enabled(!found.busy && !self.network.typed.trim().is_empty(), egui::Button::new("Add")).clicked() || entered) && !self.network.typed.trim().is_empty() {
                    typed = true;
                }
            });
            if self.network.sort == Sort::Govee {
                ui.label(RichText::new("Turn on LAN Control for the light in the Govee app first. The light's address is on your router's list of devices.").color(l.dim));
            }
            if !found.note.is_empty() {
                ui.label(RichText::new(&found.note).color(l.second));
            }
            ui.add_space(4.0);
            if primary(ui, l, "Done").clicked() {
                close = true;
            }
        });
        if found.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        if self.shots.is_some() {
            return;
        }
        if let Some(light) = add
            && set.lights.len() < netlights::MOST
        {
            set.lights.push(light);
        }
        // A light in the list isn't offered a second time.
        if set != was {
            netlights::change(set.clone());
        }
        netlights::tidy(&set);
        if look_now {
            netlights::look();
        }
        if let Some(bridge) = pair {
            netlights::pair(&bridge);
        }
        if typed {
            netlights::add(self.network.sort, &self.network.typed);
            self.network.typed.clear();
        }
        if close || modal.should_close() {
            self.network.open = false;
        }
    }
}

fn sort_said(sort: Sort) -> &'static str {
    match sort {
        Sort::Hue => "Philips Hue bridge",
        other => other.name(),
    }
}

/// For a picture: what a look around could have found.
fn pictured() -> netlights::Found {
    netlights::Found { busy: false, lights: vec![Light { sort: Sort::Wled, address: "192.168.1.51".into(), name: "Shelf".into(), count: 60, room: None, on: true }], bridges: Vec::new(), note: String::new() }
}
