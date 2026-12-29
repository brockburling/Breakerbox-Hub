//! The Controller page: there while a game controller, a Stream Deck or
//! MIDI gear is connected. What each button does, one row or one key each.

use super::*;
use crate::actions::Action;
use crate::pads::{Chosen, Pad, Sort, choose, is_knob, look, watch};
use breakerbox_mouse::buttons::{Job, choices};

/// The names an action can be about.
struct Names {
    channels: Vec<String>,
    clips: Vec<String>,
    scenes: Vec<String>,
    profiles: Vec<String>,
}

impl Panel {
    pub(super) fn controller_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        watch();
        // Buttons light up as they are pressed.
        if ui.input(|input| input.focused) {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
        let set = self.micout.set();
        let names = Names { channels: set.channels.iter().map(|channel| channel.name.clone()).collect(), clips: set.clips.iter().map(|clip| clip.name.clone()).collect(), scenes: self.scenes.all.iter().map(|scene| scene.name.clone()).collect(), profiles: self.profiles.all.all.iter().map(|profile| profile.name.clone()).collect() };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 14.0;
            for pad in look() {
                let mut chosen = pad.chosen.clone();
                ui.push_id(&pad.key, |ui| {
                    show_tile(ui, l, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width().min(1200.0).floor());
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&pad.name).font(look::heading(l.text_size * 1.2)));
                                if let Some(battery) = &pad.battery {
                                    ui.label(RichText::new(battery).color(l.accent));
                                }
                            });
                            if let Some(says) = &pad.says {
                                ui.label(RichText::new(says).color(l.second));
                                if says.contains("Stream Deck is running") {
                                    close_offer(ui, l, "Stream Deck", &self.closing);
                                }
                            }
                            match pad.sort {
                                Sort::Deck(model) if model.shows() => deck(ui, l, &pad, &model, &mut chosen, &names),
                                _ => rows(ui, l, &pad, &pad.buttons, &mut chosen, &names),
                            }
                            let says = match pad.sort {
                                Sort::Pad => Some(if pad.buttons.is_empty() { "Press any button on the controller to add that button here." } else { "Games still get every button. Anything you set here happens too." }),
                                Sort::Midi => Some("Press a key or turn a knob on the device to add that control here."),
                                Sort::Deck(_) => None,
                            };
                            if let Some(says) = says {
                                ui.label(RichText::new(says).color(l.dim));
                            }
                        });
                    });
                });
                if chosen != pad.chosen {
                    choose(&pad.key, chosen);
                }
            }
        });
    }
}

/// A row for each button, in as many columns as fit.
fn rows(ui: &mut egui::Ui, l: &Look, pad: &Pad, buttons: &[(u32, String)], chosen: &mut Chosen, names: &Names) {
    let gap = 24.0;
    let columns = ((ui.available_width() + gap) / (330.0 + gap)).floor().clamp(1.0, 3.0);
    let width = ((ui.available_width() + gap) / columns - gap).floor();
    let columns = columns as usize;
    let long = buttons.len().div_ceil(columns).max(1);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for part in buttons.chunks(long) {
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                for (number, name) in part {
                    ui.horizontal(|ui| {
                        ui.set_min_height(30.0);
                        let down = pad.down.contains(number);
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, if down { l.accent } else { l.raised });
                        ui.label(RichText::new(name).color(if down { l.accent } else { l.text }));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let now = chosen.jobs.get(number).cloned().unwrap_or_default();
                            let knob = pad.sort == Sort::Midi && is_knob(*number);
                            if let Some(new) = action_menu(ui, l, *number, &now, names, knob, 180.0) {
                                give(chosen, *number, new);
                            }
                        });
                    });
                }
            });
        }
    });
}

fn give(chosen: &mut Chosen, number: u32, action: Action) {
    if action == Action::Nothing {
        chosen.jobs.remove(&number);
    } else {
        chosen.jobs.insert(number, action);
    }
}

/// The keys as they lie on it, each as it looks; the one picked is set below them.
fn deck(ui: &mut egui::Ui, l: &Look, pad: &Pad, model: &breakerbox_gear::deck::Model, chosen: &mut Chosen, names: &Names) {
    let kept = ui.id().with("picked key");
    let mut picked: u32 = ui.data(|data| data.get_temp(kept)).unwrap_or(0);
    let gap = 10.0;
    let across = f32::from(model.across);
    let side = ((ui.available_width() - gap * (across - 1.0)) / across).clamp(44.0, 92.0).floor();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        for row in 0..model.down {
            ui.horizontal(|ui| {
                for column in 0..model.across {
                    let key = u32::from(row * model.across + column);
                    let (place, response) = ui.allocate_exact_size(Vec2::splat(side), egui::Sense::click());
                    let has = chosen.jobs.contains_key(&key) || chosen.faces.contains_key(&key);
                    let (words, color) = chosen.face(key);
                    let fill = if has { Color32::from_rgb(color[0], color[1], color[2]) } else { l.raised.gamma_multiply(0.5) };
                    ui.painter().rect_filled(place, look::radius(10.0), fill);
                    let ink = if has && crate::faces::dark_ink(color) { Color32::from_gray(18) } else { Color32::from_gray(245) };
                    let mut job = egui::text::LayoutJob::simple(words, egui::FontId::proportional((side * 0.17).max(10.0)), ink, side - 10.0);
                    job.halign = Align::Center;
                    job.wrap.max_rows = 3;
                    let text = ui.painter().layout_job(job);
                    let at = egui::pos2(place.center().x, place.center().y - text.size().y / 2.0);
                    ui.painter().galley(at, text, ink);
                    let line = if picked == key {
                        Some((2.5_f32, l.accent))
                    } else if pad.down.contains(&key) {
                        Some((2.5, l.second))
                    } else {
                        response.hovered().then_some((1.5, l.dim))
                    };
                    if let Some((wide, color)) = line {
                        ui.painter().rect_stroke(place, look::radius(10.0), egui::Stroke::new(wide, color), egui::StrokeKind::Outside);
                    }
                    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = key;
                    }
                }
            });
        }
    });
    ui.data_mut(|data| data.insert_temp(kept, picked));
    caption(ui, l, &format!("KEY {}", picked + 1));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let now = chosen.jobs.get(&picked).cloned().unwrap_or_default();
        if let Some(new) = action_menu(ui, l, picked, &now, names, false, 220.0) {
            give(chosen, picked, new);
        }
        let mut face = chosen.faces.get(&picked).cloned().unwrap_or_default();
        let before = face.clone();
        let mut words = face.label.clone().unwrap_or_default();
        let hint = chosen.jobs.get(&picked).map(Action::label).filter(|label| !label.is_empty()).unwrap_or_else(|| "Words on the key".to_string());
        if type_box(ui, egui::TextEdit::singleline(&mut words).desired_width(170.0).char_limit(40).hint_text(RichText::new(hint).weak())).changed() {
            face.label = (!words.trim().is_empty()).then_some(words);
        }
        swatches(ui, l, &mut face.color);
        if face != before {
            chosen.faces.insert(picked, face);
        }
        let used = chosen.jobs.contains_key(&picked) || chosen.faces.contains_key(&picked);
        if ui.add_enabled(used, egui::Button::new("Clear")).clicked() {
            chosen.jobs.remove(&picked);
            chosen.faces.remove(&picked);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Brightness");
        ui.spacing_mut().slider_width = 200.0;
        ui.add(egui::Slider::new(&mut chosen.bright, 5..=100).suffix(" %"));
    });
    // Its dials and plain buttons, as rows.
    let rest: Vec<(u32, String)> = pad.buttons.iter().filter(|(number, _)| *number >= u32::from(model.keys())).cloned().collect();
    if !rest.is_empty() {
        rows(ui, l, pad, &rest, chosen, names);
    }
}

/// The button that says what a button does, and the list of what it can.
fn action_menu(ui: &mut egui::Ui, l: &Look, number: u32, now: &Action, names: &Names, knob: bool, width: f32) -> Option<Action> {
    let mut picked: Option<Action> = None;
    let words = RichText::new(now.says()).color(if *now == Action::Nothing { l.dim } else { l.text });
    let offer = |ui: &mut egui::Ui, action: Action, name: &str, picked: &mut Option<Action>| {
        if ui.selectable_label(*now == action, name).clicked() {
            *picked = Some(action);
            ui.close();
        }
    };
    ui.push_id(("what it does", number), |ui| {
        ui.style_mut().spacing.button_padding.x = 12.0;
        let button = egui::Button::new(words).min_size(Vec2::new(width, 28.0)).truncate();
        egui::containers::menu::MenuButton::from_button(button).ui(ui, |ui| {
            ui.set_min_width(180.0);
            offer(ui, Action::Nothing, "Nothing", &mut picked);
            ui.menu_button("Key or click", |ui| {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    ui.set_min_width(150.0);
                    for job in choices().into_iter().filter(|job| matches!(job, Job::Click(_) | Job::Key { .. })) {
                        offer(ui, Action::press(job), &job.says(), &mut picked);
                    }
                });
            });
            // Keys held with the one it presses.
            if let Action::Press(bytes) = now
                && let Job::Key { held, key } = Job::read(*bytes)
            {
                ui.menu_button("Hold these too", |ui| {
                    for (bit, name) in [(1u8, "Ctrl"), (2, "Shift"), (4, "Alt"), (8, "Win")] {
                        let mut on = held & bit != 0;
                        if tick_box(ui, &mut on, name).changed() {
                            picked = Some(Action::press(Job::Key { held: held ^ bit, key }));
                        }
                    }
                });
            }
            ui.menu_button("Media", |ui| {
                for job in choices().into_iter().filter(|job| matches!(job, Job::Media(_))) {
                    offer(ui, Action::press(job), &job.says(), &mut picked);
                }
            });
            ui.menu_button("Sound", |ui| {
                offer(ui, Action::MuteMic, "Mute microphone", &mut picked);
                for name in std::iter::once("").chain(names.channels.iter().map(String::as_str)) {
                    let shown = if name.is_empty() { "Main volume" } else { name };
                    ui.menu_button(shown, |ui| {
                        if knob {
                            offer(ui, Action::Level(name.into()), "Follow the knob", &mut picked);
                        }
                        offer(ui, Action::Louder(name.into()), "Louder", &mut picked);
                        offer(ui, Action::Quieter(name.into()), "Quieter", &mut picked);
                        if !name.is_empty() {
                            offer(ui, Action::MuteChannel(name.into()), "Mute", &mut picked);
                        }
                    });
                }
            });
            if !names.clips.is_empty() {
                ui.menu_button("Soundboard", |ui| {
                    for name in &names.clips {
                        offer(ui, Action::Clip(name.clone()), name, &mut picked);
                    }
                    offer(ui, Action::StopClips, "Stop all", &mut picked);
                });
            }
            ui.menu_button("Lights", |ui| {
                offer(ui, Action::LightsOff, "On or off", &mut picked);
                if knob {
                    offer(ui, Action::Brightness, "Brightness, by the knob", &mut picked);
                }
                offer(ui, Action::Brighter, "Brighter", &mut picked);
                offer(ui, Action::Dimmer, "Dimmer", &mut picked);
                for name in &names.scenes {
                    offer(ui, Action::Scene(name.clone()), name, &mut picked);
                }
            });
            if !names.profiles.is_empty() {
                ui.menu_button("Profiles", |ui| {
                    for name in &names.profiles {
                        offer(ui, Action::Profile(name.clone()), name, &mut picked);
                    }
                });
            }
            if ui.button("Open an app").clicked() {
                if let Some(path) = crate::platform::pick_file("Apps", "*.exe;*.lnk") {
                    picked = Some(Action::Open(path.to_string_lossy().into_owned()));
                }
                ui.close();
            }
        });
    });
    picked
}
