//! The Headset page: there while a headset with settings is plugged in.

use super::*;
use crate::headset::{look, set};
use breakerbox_gear::headset::{Battery, Set};

/// The middle of each band of the two equalizers there are.
const TEN: [&str; 10] = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
const READY: [(&str, [i8; 10]); 4] = [("Flat", [0; 10]), ("Bass", [7, 11, 8, 2, -3, -3, -2, -2, -2, -2]), ("Voices", [-10, -7, -2, -7, -5, 8, 12, -7, 0, 0]), ("Smile", [6, 7, 3, -3, -8, -8, -5, 3, 6, 8])];

impl Panel {
    pub(super) fn headset_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        let Some(now) = look() else { return };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            show_tile(ui, l, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width().min(720.0).floor());
                    ui.spacing_mut().item_spacing.y = 12.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&now.name).font(look::heading(l.text_size * 1.2)));
                        let says = match now.battery {
                            Some(Battery::Percent(level)) => Some((format!("Battery {level} %"), level <= 15)),
                            Some(Battery::Charging) => Some(("Charging".to_string(), false)),
                            Some(Battery::ChargingAt(level)) => Some((format!("Charging · {level} %"), false)),
                            Some(Battery::Away) => Some(("Headset is off".to_string(), false)),
                            None => None,
                        };
                        if let Some((says, low)) = says {
                            ui.label(RichText::new(says).color(if low { l.second } else { l.accent }));
                        }
                    });
                    if let Some(says) = &now.says {
                        ui.label(RichText::new(says).color(l.second));
                    }
                    let held = ui.id().with("headset sliders");
                    let down = ui.input(|input| input.pointer.any_down());
                    // Dragged values are said once they are let go of.
                    let mut working: crate::headset::Chosen = ui.data(|data| data.get_temp(held)).filter(|_| down).unwrap_or_else(|| now.chosen.clone());
                    match now.can.sidetone {
                        0 => {}
                        1 => {
                            let mut on = working.sidetone.unwrap_or(0) > 0;
                            tick_box(ui, &mut on, "Hear yourself in the headset");
                            working.sidetone = working.sidetone.or(on.then_some(0)).map(|_| u8::from(on));
                        }
                        steps => {
                            caption(ui, l, "HEAR YOURSELF");
                            let mut step = working.sidetone.unwrap_or(0);
                            ui.spacing_mut().slider_width = 280.0;
                            let slider = ui.add(egui::Slider::new(&mut step, 0..=steps).show_value(false)).on_hover_text("Your own voice, straight from the headset with no delay.");
                            if slider.changed() {
                                working.sidetone = Some(step);
                            }
                        }
                    }
                    if !now.can.auto_off.is_empty() {
                        caption(ui, l, "TURNS OFF AFTER");
                        ui.horizontal_wrapped(|ui| {
                            for minutes in now.can.auto_off {
                                let name = if *minutes == 0 { "Never".to_string() } else { format!("{minutes} min") };
                                if ui.selectable_label(working.auto_off == Some(*minutes), name).clicked() {
                                    working.auto_off = Some(*minutes);
                                }
                            }
                        });
                    }
                    let (bands, reach) = now.can.bands;
                    if bands > 0 {
                        caption(ui, l, "EQUALIZER");
                        let mut levels = working.bands.clone().unwrap_or_else(|| vec![0; bands]);
                        levels.resize(bands, 0);
                        let before = levels.clone();
                        if bands == 10 {
                            ui.horizontal_wrapped(|ui| {
                                for (name, ready) in READY {
                                    if ui.selectable_label(levels == ready, name).clicked() {
                                        levels = ready.to_vec();
                                    }
                                }
                            });
                        } else if ui.button("Flat").clicked() {
                            levels.fill(0);
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let wide = (ui.available_width() / bands as f32).min(66.0).floor();
                            for (band, level) in levels.iter_mut().enumerate() {
                                ui.allocate_ui_with_layout(Vec2::new(wide, 160.0), Layout::top_down(Align::Min), |ui| {
                                    ui.set_width(wide);
                                    ui.spacing_mut().slider_width = 130.0;
                                    let slider = ui.add(egui::Slider::new(level, -(reach as i8) * 2..=reach as i8 * 2).vertical().show_value(false)).rect;
                                    let (under, _) = ui.allocate_exact_size(Vec2::new(wide, 18.0), egui::Sense::hover());
                                    let name = if bands == 10 { TEN[band].to_string() } else { format!("{}", band + 1) };
                                    ui.painter().text(egui::pos2(slider.center().x, under.center().y), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(l.text_size * 0.86), l.dim);
                                });
                            }
                        });
                        if levels != before {
                            working.bands = Some(levels);
                        }
                        ui.label(RichText::new("Saved in the headset. Your channels have their own EQ on the Sound page.").color(l.dim));
                    }
                    if down {
                        ui.data_mut(|data| data.insert_temp(held, working));
                    } else if working != now.chosen {
                        if working.sidetone != now.chosen.sidetone
                            && let Some(step) = working.sidetone
                        {
                            set(Set::Sidetone(step));
                        }
                        if working.auto_off != now.chosen.auto_off
                            && let Some(minutes) = working.auto_off
                        {
                            set(Set::AutoOff(minutes));
                        }
                        if working.bands != now.chosen.bands
                            && let Some(bands) = working.bands
                        {
                            set(Set::Bands(bands));
                        }
                    }
                });
            });
        });
    }
}
