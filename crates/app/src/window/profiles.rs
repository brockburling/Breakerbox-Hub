//! Profiles in the window: the button in the bar along the top with its
//! menu, and the small window where one is made or changed.

use super::{Panel, caption, primary, tick_box, type_box};
use crate::profiles::{self, Covers, Profile, Profiles};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Sense, Stroke, Vec2};

/// What is being made or changed.
struct Editing {
    /// The one being changed; `None` for a new one.
    of: Option<String>,
    name: String,
    covers: Vec<Covers>,
    shortcut: Option<crate::hotkeys::Shortcut>,
    /// The keys for the shortcut are being waited for.
    catching: bool,
    note: String,
}

#[derive(Default)]
pub(super) struct Shown {
    pub all: Profiles,
    editing: Option<Editing>,
    note: String,
    /// The menu stands open, for a picture.
    pictured: bool,
}

impl Shown {
    pub(super) fn load(dir: &std::path::Path) -> Shown {
        let mut shown = Shown { all: Profiles::load(dir), ..Shown::default() };
        // For a picture: `BREAKERBOX_SHOTS_CHANGES` as `menu` or `profile`.
        if let Some(what) = std::env::var("BREAKERBOX_SHOTS_CHANGES").ok().filter(|what| what == "menu" || what == "profile") {
            let named = |name: &str| Profile { name: name.into(), covers: vec![Covers::Sound, Covers::Lights, Covers::Cooling], sets: Default::default(), shortcut: crate::hotkeys::Shortcut::from_name("F9", false, false, false) };
            shown.all = Profiles { all: ["Gaming", "Streaming", "Work"].map(named).to_vec(), active: Some("Streaming".into()) };
            shown.pictured = what == "menu";
            shown.editing = (what == "profile").then(|| editing(&shown.all.all[1]));
        }
        shown
    }
}

/// How wide the button is in the bar, with its words or without.
pub(super) fn button_width(ui: &egui::Ui, l: &Look, profiles: &Profiles, words: bool) -> f32 {
    if !words {
        return 34.0;
    }
    let long = ui.painter().layout_no_wrap(says(profiles), egui::FontId::proportional(l.text_size), l.text).size().x;
    long.min(130.0) + 46.0
}

fn says(profiles: &Profiles) -> String {
    profiles.active.clone().unwrap_or_else(|| "Profiles".into())
}

impl Panel {
    /// The button in the bar, and the menu it opens.
    pub(super) fn profiles_button(&mut self, ui: &mut egui::Ui, l: &Look, words: bool) {
        let size = Vec2::new(button_width(ui, l, &self.profiles.all, words), 30.0);
        let (rect, button) = ui.allocate_exact_size(size, Sense::click());
        let over = ui.ctx().animate_bool_with_time(button.id.with("over"), button.hovered(), 0.12);
        ui.painter().rect(rect, look::radius(l.control_radius), l.raised.gamma_multiply(0.45 + 0.55 * over), Stroke::new(1.0_f32, l.raised), egui::StrokeKind::Inside);
        // Two sheets, one behind the other.
        let at = egui::pos2(rect.left() + 17.0, rect.center().y);
        let sheet = |by: f32| egui::Rect::from_center_size(at + Vec2::new(by, -by), Vec2::new(10.0, 10.0));
        ui.painter().rect_stroke(sheet(2.0), 2.0_f32, Stroke::new(1.2_f32, l.dim), egui::StrokeKind::Middle);
        ui.painter().rect(sheet(-2.0), 2.0_f32, l.surface, Stroke::new(1.2_f32, l.text), egui::StrokeKind::Middle);
        if words {
            let inside = egui::Rect::from_min_max(egui::pos2(rect.left() + 32.0, rect.top()), rect.right_bottom() - Vec2::new(8.0, 0.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(inside).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.add(egui::Label::new(RichText::new(says(&self.profiles.all)).size(l.text_size)).truncate().selectable(false));
            });
        }
        let button = button.on_hover_text("Switch sound, lights and more at once.");
        let menu = egui::Popup::menu(&button);
        let menu = if self.profiles.pictured { menu.open(true) } else { menu };
        menu.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(250.0);
            self.profiles_menu(ui, l);
        });
    }

    fn profiles_menu(&mut self, ui: &mut egui::Ui, l: &Look) {
        let mut chosen = None;
        let mut change = None;
        for profile in &self.profiles.all.all {
            ui.push_id(&profile.name, |ui| {
                ui.horizontal(|ui| {
                    let active = self.profiles.all.active.as_deref() == Some(profile.name.as_str());
                    let row = ui.add_sized([ui.available_width() - 62.0, ui.spacing().interact_size.y], egui::Button::selectable(active, &profile.name).truncate());
                    let row = match &profile.shortcut {
                        Some(shortcut) => row.on_hover_text(format!("Shortcut: {}", shortcut.name())),
                        None => row,
                    };
                    if row.clicked() {
                        chosen = Some(profile.name.clone());
                    }
                    if ui.button("Edit").clicked() {
                        change = Some(editing(profile));
                    }
                });
            });
        }
        if self.profiles.all.all.is_empty() {
            ui.label(RichText::new("Save how things are set now, then switch back to it with one click.").color(l.dim));
        } else {
            ui.separator();
        }
        if ui.button("New profile").clicked() {
            change = Some(Editing { of: None, name: String::new(), covers: vec![Covers::Sound, Covers::Lights], shortcut: None, catching: false, note: String::new() });
        }
        if !self.profiles.note.is_empty() {
            ui.label(RichText::new(&self.profiles.note).color(l.second));
        }
        if let Some(name) = chosen {
            match self.with_hands(|hands| profiles::switch(&name, hands)) {
                Ok(()) => {
                    self.profiles.note.clear();
                    ui.close();
                }
                Err(why) => self.profiles.note = format!("Some of it couldn't be set: {why}"),
            }
        }
        if change.is_some() {
            self.profiles.editing = change;
            ui.close();
        }
    }

    /// The small window over the page, while a profile is being made or changed.
    pub(super) fn profile_window(&mut self, ctx: &egui::Context, l: &Look) {
        let Some(mut editing) = self.profiles.editing.take() else { return };
        #[derive(PartialEq)]
        enum Done {
            Keep,
            Save,
            Update,
            Remove,
            Close,
        }
        let mut done = Done::Keep;
        let frame = egui::Frame::new().fill(l.surface).stroke(Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(l.panel_radius)).inner_margin(Margin::same(20));
        let modal = egui::Modal::new(egui::Id::new("profile")).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.label(RichText::new(if editing.of.is_some() { "Edit profile" } else { "New profile" }).font(look::heading(l.text_size * 1.3)));
            let name = type_box(ui, egui::TextEdit::singleline(&mut editing.name).desired_width(240.0).char_limit(24).hint_text(RichText::new("Name").weak()));
            if editing.of.is_none() && editing.name.is_empty() && !ui.ctx().memory(|memory| memory.focused().is_some()) {
                name.request_focus();
            }
            ui.add_space(2.0);
            caption(ui, l, "WHAT IT CHANGES");
            for covers in Covers::ALL {
                let mut on = editing.covers.contains(&covers);
                if tick_box(ui, &mut on, covers.name()).on_hover_text(covers.says()).changed() {
                    editing.covers.retain(|has| *has != covers);
                    if on {
                        editing.covers.push(covers);
                    }
                }
            }
            if editing.of.is_some() {
                ui.add_space(2.0);
                shortcut(ui, l, &mut editing);
            }
            if !editing.note.is_empty() {
                ui.label(RichText::new(&editing.note).color(l.second));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if editing.of.is_none() {
                    if primary(ui, l, "Save current settings").clicked() {
                        done = Done::Save;
                    }
                } else {
                    if primary(ui, l, "Save").clicked() {
                        done = Done::Save;
                    }
                    if ui.button("Use current settings").on_hover_text("Replaces what's saved in this profile with how things are set right now.").clicked() {
                        done = Done::Update;
                    }
                    if ui.button("Remove").clicked() {
                        done = Done::Remove;
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = Done::Close;
                }
            });
        });
        if modal.should_close() && !editing.catching {
            done = Done::Close;
        }
        let mut all = self.profiles.all.clone();
        let result = match (&done, editing.of.clone()) {
            (Done::Keep, _) => {
                self.profiles.editing = Some(editing);
                return;
            }
            (Done::Close, _) => return,
            (Done::Remove, Some(name)) => {
                all.remove(&name);
                Ok(())
            }
            (_, None) => self.with_hands(|hands| all.add(&editing.name, &editing.covers, hands)),
            (how, Some(name)) => {
                if editing.covers.is_empty() {
                    Err("Tick at least one thing for it to change.".to_string())
                } else if !all.rename(&name, &editing.name) {
                    Err("Give it a name no other profile has.".to_string())
                } else {
                    let name = profiles::named(&editing.name).unwrap_or(name);
                    let (update, active) = (*how == Done::Update, all.active.clone());
                    self.with_hands(|hands| {
                        let before = all.all.iter().find(|profile| profile.name == name).cloned();
                        // What it covers anew is taken from how things are now.
                        all.update(&name, &editing.covers, hands);
                        if !update {
                            all.active = active;
                            if let (Some(before), Some(profile)) = (before, all.all.iter_mut().find(|profile| profile.name == name)) {
                                for (part, value) in &mut profile.sets {
                                    if let Some(had) = before.sets.get(part) {
                                        *value = had.clone();
                                    }
                                }
                            }
                        }
                    });
                    if let Some(profile) = all.all.iter_mut().find(|profile| profile.name == name) {
                        profile.shortcut = editing.shortcut;
                    }
                    Ok(())
                }
            }
        };
        match result {
            Ok(()) => {
                all.save(&self.dir);
                self.profiles.all = all;
                self.profiles_changed();
            }
            Err(why) => {
                editing.note = why;
                self.profiles.editing = Some(editing);
            }
        }
    }

    /// The tray icon's menu and the shortcuts go by the list as it is now.
    pub(super) fn profiles_changed(&self) {
        if self.shots.is_none() && self.asks_behind {
            profiles::shortcuts(&self.profiles.all);
            if let Some(tray) = &self.tray {
                tray.profiles(&self.profiles.all);
            }
        }
    }
}

fn editing(profile: &Profile) -> Editing {
    Editing { of: Some(profile.name.clone()), name: profile.name.clone(), covers: profile.covers.clone(), shortcut: profile.shortcut, catching: false, note: String::new() }
}

fn shortcut(ui: &mut egui::Ui, l: &Look, editing: &mut Editing) {
    if editing.catching {
        ui.label(RichText::new("Press the keys now: Ctrl or Alt with a letter or number, or an F key. Esc leaves it as it is.").color(l.second));
        let pressed = ui.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        if let Some((key, held)) = pressed {
            if key == egui::Key::Escape {
                editing.catching = false;
            } else if let Some(shortcut) = crate::hotkeys::Shortcut::from_name(key.name(), held.ctrl, held.alt, held.shift) {
                (editing.shortcut, editing.catching) = (Some(shortcut), false);
            }
        }
        return;
    }
    ui.horizontal(|ui| {
        if ui.button(editing.shortcut.map_or("Set a shortcut".to_string(), |shortcut| format!("Shortcut: {}", shortcut.name()))).on_hover_text("Switches to this profile from any app or game.").clicked() {
            // The name isn't being typed any more: the keys are for this.
            ui.ctx().memory_mut(|memory| memory.stop_text_input());
            editing.catching = true;
        }
        if editing.shortcut.is_some() && ui.button("Clear").clicked() {
            editing.shortcut = None;
        }
    });
}
