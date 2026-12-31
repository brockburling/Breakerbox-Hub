//! Making a lighting effect: the panel beside the case turns into the
//! maker, and the case (and the lights themselves) show it as it is made.

use super::*;
use breakerbox_core::{LightLayer, OwnBeat, OwnDoes, OwnEffect, OwnFollow, OwnPath};

/// An effect being made or changed. The effect itself is `Lighting::own`,
/// so what is seen is what is being made.
pub(super) struct Making {
    /// The name it is kept under already; `None` for a new one.
    was: Option<String>,
    /// What the lights did before, for Cancel.
    before: (LightEffect, Option<LightLayer>),
}

impl Panel {
    pub(super) fn open_maker(&mut self, lights: &mut Lighting, effect: LightLayer, was: Option<String>) {
        self.making = Some(Making { was, before: (lights.effect, lights.own.take()) });
        lights.effect = LightEffect::Steady;
        lights.own = Some(effect);
        self.picked = None;
    }

    /// The effects to choose from: Breakerbox's, the user's own, and a new one.
    pub(super) fn effect_choice(&mut self, ui: &mut egui::Ui, l: &Look, lights: &mut Lighting) {
        let mut open: Option<(LightLayer, Option<String>)> = None;
        let mut gone: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            for (effect, name) in [(LightEffect::Steady, "Steady"), (LightEffect::Breathing, "Breathing"), (LightEffect::Cycle, "Color cycle"), (LightEffect::Rainbow, "Rainbow wave"), (LightEffect::Wave, "Wave"), (LightEffect::Pulse, "Pulse"), (LightEffect::Watercolor, "Watercolor"), (LightEffect::Screen, "Screen colors"), (LightEffect::Keys, "Key presses")] {
                if ui.selectable_label(lights.own.is_none() && lights.effect == effect, name).clicked() {
                    (lights.effect, lights.own) = (effect, None);
                }
            }
        });
        caption(ui, l, "YOUR EFFECTS");
        // One in use that isn't in the list (it came with a scene) is shown too.
        let mut all = self.made.all.clone();
        if let Some(own) = lights.own.as_ref().filter(|own| !all.iter().any(|has| has.name == own.name)) {
            all.push(own.clone());
        }
        ui.horizontal_wrapped(|ui| {
            for effect in &all {
                let on = lights.own.as_ref().is_some_and(|own| own.name == effect.name);
                let kept = self.made.all.iter().any(|has| has.name == effect.name);
                let button = ui.selectable_label(on, &effect.name);
                if button.clicked() {
                    (lights.effect, lights.own) = (LightEffect::Steady, Some(effect.clone()));
                }
                let mut menu = |ui: &mut egui::Ui| {
                    if ui.button("Edit").clicked() {
                        open = Some((effect.clone(), kept.then(|| effect.name.clone())));
                        ui.close();
                    }
                    if ui.button("Make a copy").clicked() {
                        open = Some((effect.clone(), None));
                        ui.close();
                    }
                    if kept && ui.button("Delete").clicked() {
                        gone = Some(effect.name.clone());
                        ui.close();
                    }
                };
                button.on_hover_text("Right-click to edit, copy or delete this effect.").context_menu(&mut menu);
            }
            let full = self.made.all.len() >= crate::made::MOST;
            ui.add_enabled_ui(!full, |ui| {
                ui.menu_button("+ Make an effect", |ui| {
                    if ui.button("Start from scratch").clicked() {
                        open = Some((crate::made::blank(lights.all), None));
                        ui.close();
                    }
                    ui.separator();
                    ui.label(RichText::new("Or start from").color(l.dim));
                    for starter in crate::made::starters() {
                        if ui.button(&starter.name).clicked() {
                            open = Some((starter, None));
                            ui.close();
                        }
                    }
                })
                .response
                .on_disabled_hover_text(format!("{} is the most. Delete one first.", crate::made::MOST));
            });
        });
        if let Some(name) = gone {
            self.made.remove(&name);
            self.made.save(&self.dir);
            if lights.own.as_ref().is_some_and(|own| own.name == name) {
                lights.own = None;
            }
        }
        if let Some((effect, was)) = open {
            self.open_maker(lights, effect, was);
        }
    }

    /// The maker itself.
    pub(super) fn maker(&mut self, ui: &mut egui::Ui, l: &Look, lights: &mut Lighting) {
        let Some(effect) = lights.own.as_mut() else {
            self.making = None;
            return;
        };
        type_box(ui, egui::TextEdit::singleline(&mut effect.name).desired_width(f32::INFINITY).hint_text(RichText::new("Name").weak()).char_limit(32));
        // On top, so they are in sight however long the rest is.
        let mut done = None;
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new("Save effect").color(l.on_accent)).fill(l.accent)).clicked() {
                done = Some(true);
            }
            if ui.button("Cancel").clicked() {
                done = Some(false);
            }
        });
        own_parts(ui, l, effect, false);
        match done {
            Some(true) => {
                let was = self.making.as_ref().and_then(|making| making.was.clone());
                if let Some(name) = self.made.keep(effect.clone(), was.as_deref()) {
                    effect.name = name;
                    self.made.save(&self.dir);
                    self.making = None;
                }
            }
            Some(false) => {
                if let Some(making) = self.making.take() {
                    (lights.effect, lights.own) = making.before;
                }
            }
            None => {}
        }
    }
}

/// Everything about a made effect but its name. In a layer, a color can
/// also be see-through.
pub(super) fn own_parts(ui: &mut egui::Ui, l: &Look, effect: &mut LightLayer, layer: bool) {
    let Some(mut own) = effect.own else { return };
    let heat = matches!(own.follow, OwnFollow::Gpu | OwnFollow::Cpu | OwnFollow::Coolant);
    let follows = own.follow != OwnFollow::Nothing;
    let still = follows && own.does != OwnDoes::Brightness;
    caption(ui, l, "COLORS");
    color_bar(ui, l, effect, &own, layer);
    tick_box(ui, &mut own.edges, "Sharp edges between colors");
    choices(ui, l, "MOVES", &mut own.path, &[(OwnPath::Together, "All together", "Every light does the same."), (OwnPath::Across, "Across", "From one side of the case to the other."), (OwnPath::Down, "Down", "From the top to the bottom."), (OwnPath::Outward, "Outward", "From the middle out."), (OwnPath::Around, "Around", "Around each fan."), (OwnPath::Scattered, "Scattered", "Each light on its own.")]);
    let travels = !matches!(own.path, OwnPath::Together | OwnPath::Scattered);
    if !still || own.beat != OwnBeat::Steady {
        let mut seconds = effect.millis as f32 / 1000.0;
        if ui.add(egui::Slider::new(&mut seconds, 0.3..=30.0).logarithmic(true).fixed_decimals(1).suffix(" s").text("per loop")).changed() {
            effect.millis = (seconds * 1000.0).round() as u32;
        }
    }
    if travels {
        own.times = own.times.clamp(1, 6);
        if !still {
            ui.add(egui::Slider::new(&mut own.times, 1..=6).text("repeats"));
        }
        tick_box(ui, &mut effect.reverse, "Reverse");
    }
    if !still {
        tick_box(ui, &mut own.back, "Back and forth");
    }
    choices(ui, l, "BRIGHTNESS", &mut own.beat, &[(OwnBeat::Steady, "Steady", "Always the same."), (OwnBeat::Fade, "Fade", "Down and back up."), (OwnBeat::Heartbeat, "Heartbeat", "Two quick beats and a rest."), (OwnBeat::Trail, "Trail", "Bright at the front, fading behind."), (OwnBeat::Twinkle, "Twinkle", "Lights come up here and there.")]);
    ui.add(egui::Slider::new(&mut effect.brightness, 5..=100).suffix(" %"));
    choices(ui, l, "REACTS TO", &mut own.follow, &[(OwnFollow::Nothing, "Nothing", "Runs by itself."), (OwnFollow::Sound, "Sound", "How loud your PC is. Only the volume level is read."), (OwnFollow::Gpu, "GPU heat", "The graphics card's temperature."), (OwnFollow::Cpu, "CPU heat", "The processor's temperature."), (OwnFollow::Coolant, "Coolant", "The coolant's temperature.")]);
    if follows {
        choices(ui, l, "WHAT CHANGES", &mut own.does, &[(OwnDoes::Color, "Color", "From the left end of the bar to the right."), (OwnDoes::Brightness, "Brightness", "Brighter as the value rises."), (OwnDoes::Fill, "Fill", "More lights come on as the value rises, like a meter.")]);
    }
    if heat {
        let (mut from, mut to) = (own.from, own.to);
        ui.add(egui::Slider::new(&mut from, 20..=95).suffix(" °C").text("low"));
        ui.add(egui::Slider::new(&mut to, 25..=100).suffix(" °C").text("high"));
        if from != own.from {
            (own.from, own.to) = (from, to.max(from + 5));
        } else {
            (own.from, own.to) = (from.min(to - 5), to);
        }
    }
    effect.own = Some(own);
}

/// A heading and a row of choices, one of them on, each saying what it is under the pointer.
fn choices<T: Copy + PartialEq>(ui: &mut egui::Ui, l: &Look, title: &str, on: &mut T, all: &[(T, &str, &str)]) {
    caption(ui, l, title);
    ui.push_id(title, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (choice, name, says) in all {
                ui.selectable_value(on, *choice, *name).on_hover_text(*says);
            }
        });
    });
}

/// The most colors on a bar.
const MOST_COLORS: usize = 8;

/// The colors along the effect: a bar to click for a new one, with a
/// handle under each to pick and drag.
fn color_bar(ui: &mut egui::Ui, l: &Look, effect: &mut LightLayer, own: &OwnEffect, layer: bool) {
    let recipe = crate::engine::own_of(own);
    let id = ui.id().with("color bar");
    let mut picked = ui.data(|data| data.get_temp::<usize>(id)).unwrap_or(0).min(effect.colors.len().saturating_sub(1));
    let wide = ui.available_width().floor();
    let (area, response) = ui.allocate_exact_size(Vec2::new(wide, 46.0), egui::Sense::click());
    // Kept in from the ends by half a handle.
    let bar = egui::Rect::from_min_size(area.min + Vec2::new(8.0, 0.0), Vec2::new(wide - 16.0, 24.0));
    let painter = ui.painter();
    let mut mesh = egui::Mesh::default();
    const PIECES: u32 = 160;
    for piece in 0..PIECES {
        let place = piece as f32 / PIECES as f32;
        let [r, g, b, solid] = breakerbox_cooling::own::bar(&effect.colors, &recipe, place);
        let color = l.raised.lerp_to_gamma(Color32::from_rgb(r, g, b), f32::from(solid) / 255.0);
        let left = bar.left() + bar.width() * place;
        mesh.add_colored_rect(egui::Rect::from_min_max(egui::pos2(left, bar.top()), egui::pos2(left + bar.width() / PIECES as f32 + 0.5, bar.bottom())), color);
    }
    painter.add(mesh);
    painter.rect_stroke(bar.expand(1.0), look::radius(5.0), egui::Stroke::new(3.0_f32, l.surface), egui::StrokeKind::Outside);
    painter.rect_stroke(bar, look::radius(4.0), egui::Stroke::new(1.0_f32, l.raised), egui::StrokeKind::Outside);
    let mut over_one = false;
    for place in 0..effect.colors.len() {
        let x = |at: u16| bar.left() + bar.width() * f32::from(at) / 1000.0;
        let middle = egui::pos2(x(effect.colors[place].0), bar.bottom() + 11.0);
        let handle = ui.interact(egui::Rect::from_center_size(middle, Vec2::splat(18.0)), id.with(place), egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        over_one |= handle.hovered() || handle.dragged();
        if handle.clicked() || handle.drag_started() {
            picked = place;
        }
        if handle.dragged()
            && let Some(pointer) = handle.interact_pointer_pos()
        {
            effect.colors[place].0 = ((pointer.x - bar.left()) / bar.width() * 1000.0).clamp(0.0, 1000.0) as u16;
        }
        let middle = egui::pos2(x(effect.colors[place].0), middle.y);
        let [r, g, b, _] = effect.colors[place].1;
        let on = picked == place;
        ui.painter().line_segment([egui::pos2(middle.x, bar.bottom() - 5.0), middle], egui::Stroke::new(1.5_f32, l.text));
        ui.painter().circle(middle, if on { 8.0 } else { 6.5 }, Color32::from_rgb(r, g, b), egui::Stroke::new(if on { 2.5_f32 } else { 1.5 }, if on { l.accent } else { l.dim }));
    }
    let room = effect.colors.len() < MOST_COLORS;
    if response.clicked()
        && !over_one
        && room
        && let Some(pointer) = response.interact_pointer_pos().filter(|pointer| bar.contains(*pointer))
    {
        let place = (pointer.x - bar.left()) / bar.width();
        let [r, g, b, solid] = breakerbox_cooling::own::bar(&effect.colors, &recipe, place);
        effect.colors.push(((place * 1000.0) as u16, [r, g, b, solid]));
        picked = effect.colors.len() - 1;
    }
    response.on_hover_text(if room { "Click to add a color. Drag its dot to move it." } else { "Drag a dot to move its color." });
    if let Some((_, color)) = effect.colors.get_mut(picked) {
        let mut plain = [color[0], color[1], color[2]];
        ui.push_id("bar color", |ui| swatches(ui, l, &mut plain));
        color[..3].copy_from_slice(&plain);
        if layer {
            let mut clear = 100 - (u32::from(color[3]) * 100 / 255) as u8;
            if ui.add(egui::Slider::new(&mut clear, 0..=100).suffix(" %").text("see-through")).changed() {
                color[3] = (u32::from(100 - clear) * 255 / 100) as u8;
            }
        }
    }
    if effect.colors.len() > 1 && ui.button("Remove this color").clicked() {
        effect.colors.remove(picked);
        picked = picked.saturating_sub(1);
    }
    ui.data_mut(|data| data.insert_temp(id, picked));
}
