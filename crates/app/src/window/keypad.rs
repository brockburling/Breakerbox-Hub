//! The card on the Keyboard page for a Razer keypad's keys.

use super::*;
use crate::keypad::{Set, Status};
use breakerbox_gear::razer_keys;

impl Panel {
    /// Draws the card when a keypad is plugged in or layouts are kept. Says whether it was drawn.
    pub(super) fn keypad_tile(&mut self, ui: &mut egui::Ui, l: &Look) -> bool {
        let (set, status, here): (Set, Status, bool) = self.keypad_sample.clone().unwrap_or_else(crate::keypad::look);
        if !here && set.layouts.is_empty() {
            return false;
        }
        let real = self.keypad_sample.is_none();
        let (mut on, mut layout, mut import, mut close) = (set.on, set.layout, false, false);
        // What is changed by hand, put in after the card is drawn.
        let (mut add, mut remove, mut rename, mut given) = (false, false, None, None);
        // Closing Synapse from here is the same job as stopping a maker's lighting services: how it went is taken in here too.
        self.other_lights_heard();
        let closing = self.others_job.is_some();
        show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width().floor());
            ui.horizontal(|ui| {
                ui.label(RichText::new("Razer Tartarus keys").font(look::heading(l.text_size * 1.2)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    voice::switch(ui, l, &mut on);
                });
            });
            ui.label(RichText::new("Gives the keypad's keys other jobs, through the driver Razer Synapse installed. Close Razer Synapse and stop its services first: only one program can run the keys.").color(l.dim));
            let (says, trouble) = match &status {
                Status::Off => (if here { "Off. The keys do what is printed on them, or what Razer Synapse says." } else { "Off. The keypad isn't plugged in." }.to_string(), false),
                Status::NoKeypad => ("Waiting for the keypad to be plugged in.".to_string(), false),
                Status::NoDriver => ("Razer's driver isn't on this PC. Razer Synapse installs the driver, and the driver stays while Synapse is closed.".to_string(), true),
                Status::Running => ("On. Breakerbox runs the keys.".to_string(), false),
                Status::Trouble(why) => (why.clone(), true),
            };
            ui.label(RichText::new(says).color(if trouble { l.second } else { l.dim }));
            if matches!(&status, Status::Trouble(why) if why.contains("in use by another program")) {
                ui.horizontal(|ui| {
                    close = ui.add_enabled(!closing, egui::Button::new("Close Razer Synapse")).on_hover_text("Closes Razer Synapse and stops its services. Windows asks first. Your Synapse settings stay as they are.").clicked();
                    if closing {
                        ui.label(RichText::new("Working…").color(l.dim));
                    } else if !self.others_note.is_empty() {
                        ui.label(RichText::new(&self.others_note).color(l.second));
                    }
                });
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                import = ui.button("Import from Razer Synapse 3").on_hover_text("Reads the layouts out of a profile exported from Synapse (a .synapse3 file).").clicked();
                for (at, one) in set.layouts.iter().enumerate() {
                    ui.selectable_value(&mut layout, at, &one.name);
                }
                add = ui.button("+  Layout").on_hover_text("Adds a layout in which every key does what is printed on it, for you to change.").clicked();
            });
            if !self.keypad_note.is_empty() {
                ui.label(RichText::new(&self.keypad_note).color(l.dim));
            }
            if let Some(chosen) = set.layouts.get(set.layout) {
                ui.add_space(6.0);
                // The keys as they sit on the keypad, five to a row, then the thumb's.
                let wide = ((ui.available_width() - 4.0 * 8.0) / 5.0).clamp(90.0, 200.0).floor();
                for row in razer_keys::KEYS.chunks(5) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for (key, _, _) in row {
                            let picked = self.keypad_picked == Some(*key);
                            let changed = chosen.keys.contains_key(key);
                            let (area, response) = ui.allocate_exact_size(Vec2::new(wide, 46.0), egui::Sense::click());
                            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let over = ui.ctx().animate_bool_with_time(response.id, response.hovered() || picked, 0.12);
                            ui.painter().rect_filled(area, look::radius(l.control_radius), if picked { l.accent.gamma_multiply(0.22) } else { l.surface });
                            ui.painter().rect_stroke(area, look::radius(l.control_radius), egui::Stroke::new(1.0_f32, l.raised.lerp_to_gamma(l.accent, over)), egui::StrokeKind::Inside);
                            let small = egui::FontId::proportional((l.text_size * 0.82).max(9.0));
                            let words = ui.painter().with_clip_rect(area.shrink(4.0));
                            words.text(area.min + Vec2::new(10.0, 7.0), egui::Align2::LEFT_TOP, razer_keys::name(*key), small, l.dim);
                            words.text(egui::pos2(area.min.x + 10.0, area.max.y - 7.0), egui::Align2::LEFT_BOTTOM, crate::keypad::said(set.out(*key)), egui::FontId::proportional(l.text_size), if changed { l.accent } else { l.text });
                            if response.clicked() {
                                self.keypad_picked = if picked { None } else { Some(*key) };
                            }
                        }
                    });
                }
                ui.add_space(6.0);
                if let Some(key) = self.keypad_picked {
                    let was = set.out(key);
                    let mut out = was;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} presses", razer_keys::name(key)));
                        let plain = crate::keypad::Out { ctrl: false, shift: false, alt: false, ..was };
                        egui::ComboBox::from_id_salt("keypad key").selected_text(crate::keypad::said(plain)).height(320.0).show_ui(ui, |ui| {
                            for choice in crate::keypad::choices() {
                                if ui.selectable_label(choice == plain, crate::keypad::said(choice)).clicked() {
                                    (out.scan, out.extended) = (choice.scan, choice.extended);
                                }
                            }
                        });
                        tick_box(ui, &mut out.ctrl, "Ctrl");
                        tick_box(ui, &mut out.shift, "Shift");
                        tick_box(ui, &mut out.alt, "Alt");
                        if chosen.keys.contains_key(&key) && ui.button("Reset").on_hover_text("The key does what is printed on it again.").clicked() {
                            out = razer_keys::KEYS.iter().find(|(has, _, _)| *has == key).map(|(_, scan, extended)| crate::keypad::Out { scan: *scan, extended: *extended, ..Default::default() }).unwrap_or_default();
                        }
                    });
                    if out != was {
                        given = Some((key, out));
                    }
                } else {
                    ui.label(RichText::new("Click a key to change what it presses. Changed keys are shown in color.").color(l.dim));
                }
                ui.horizontal(|ui| {
                    ui.label("Layout name");
                    let mut name = chosen.name.clone();
                    if ui.add(egui::TextEdit::singleline(&mut name).desired_width(160.0).char_limit(40)).changed() {
                        rename = Some(name);
                    }
                    // Asked twice: a layout takes a while to set up.
                    let sure = ui.id().with("sure to delete");
                    let asked: Option<usize> = ui.data(|data| data.get_temp(sure));
                    let really = asked == Some(set.layout);
                    if ui.button(if really { "Click again to delete" } else { "Delete layout" }).clicked() {
                        remove = really;
                        ui.data_mut(|data| if really { data.remove::<usize>(sure) } else { data.insert_temp(sure, set.layout) });
                    }
                });
            }
        });
        if real && close {
            let names: Vec<String> = crate::other_lights::look().into_iter().filter(|other| other.maker == "Razer" && other.running).map(|other| other.name).collect();
            self.other_lights(true, names);
        }
        if real {
            if on != set.on || layout != set.layout {
                crate::keypad::change(|set| (set.on, set.layout) = (on, layout));
            }
            if let Some((key, out)) = given {
                crate::keypad::change(|set| crate::keypad::give(set, key, out));
            }
            if let Some(name) = rename {
                crate::keypad::change(|set| {
                    if let Some(one) = set.layouts.get_mut(set.layout) {
                        one.name = name;
                    }
                });
            }
            if remove {
                crate::keypad::change(|set| {
                    if set.layout < set.layouts.len() {
                        set.layouts.remove(set.layout);
                    }
                    set.layout = set.layout.saturating_sub(1);
                });
            }
            if add {
                crate::keypad::change(crate::keypad::add_layout);
            }
            if import && let Some(file) = crate::platform::pick_file("Razer Synapse 3 profiles", "synapse3") {
                self.keypad_note = match crate::keypad::import(&file) {
                    Ok((found, left_out)) => {
                        let count = found.len();
                        // The first layout that changes anything is the one put in use.
                        let first = found.iter().position(|one| !one.keys.is_empty()).unwrap_or(0);
                        crate::keypad::change(|set| (set.layouts, set.layout) = (found, first));
                        let more = match left_out {
                            0 => String::new(),
                            1 => " One assignment has no counterpart here (the wheel, a macro or HyperShift) and was left out.".to_string(),
                            many => format!(" {many} assignments have no counterpart here (the wheel, macros or HyperShift) and were left out."),
                        };
                        format!("{count} layout{} read in.{more}", if count == 1 { "" } else { "s" })
                    }
                    Err(why) => why,
                };
            }
        }
        true
    }
}
