//! The Lighting page on a PC with nothing to light inside its case: the
//! devices that do light up, each drawn in the colors it has right now,
//! in place of an empty case.

use super::{Panel, caption, custom_color, device_drawing, gear_kind, keyboard_says, mat_says, tick_box};
use breakerbox_core::{CardState, Kind, LIGHT_KEYBOARD, LIGHT_MAT, LightEffect, Lighting, MemoryState};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Color32, RichText, Vec2};
use std::time::Duration;

/// How many colors are shown across a device.
const ACROSS: usize = 16;

const GAP: f32 = 14.0;
/// How high each one's picture is, and the room round them all.
const HIGH: f32 = 166.0;
const ROUND: f32 = 19.0;

/// How many go side by side.
fn columns(room: f32, count: usize) -> f32 {
    ((room + GAP) / (230.0 + GAP)).floor().clamp(1.0, count.max(2) as f32)
}

/// One device there.
struct Lit {
    key: String,
    name: String,
    kind: Kind,
    /// Breakerbox is lighting it.
    on: bool,
    /// It can follow a moving effect.
    moves: bool,
}

impl Panel {
    /// Whether anything in the case is Breakerbox's to light, or is drawn there by the user.
    pub(super) fn lit_in_case(&self, fans: usize, lights: &Lighting) -> bool {
        fans > 0
            || self.plugged(0x1B1C, 0x0C3F)
            || self.cooling.card.as_ref().is_some_and(|card| !matches!(card.state, CardState::NotFound | CardState::Problem(_)))
            || self.cooling.memory.as_ref().is_some_and(|memory| !matches!(memory.state, MemoryState::NotFound | MemoryState::Problem(_)))
            || crate::boardlights::here()
            || self.strips_here(lights)
            || self.layout.own().next().is_some()
    }

    fn lit_devices(&self, lights: &Lighting) -> Vec<Lit> {
        let mut all = Vec::new();
        if self.keyboard_here(lights) {
            all.push(Lit { key: LIGHT_KEYBOARD.into(), name: "Keyboard".into(), kind: Kind::Keyboard, on: lights.keyboard, moves: true });
        }
        if self.mat_here(lights) {
            all.push(Lit { key: LIGHT_MAT.into(), name: "Mouse mat".into(), kind: Kind::Mat, on: lights.mat, moves: false });
        }
        all.extend(crate::desk::look().into_iter().map(|gear| Lit { key: gear.key, name: gear.name, kind: gear_kind(gear.kind), on: gear.held_by.is_none(), moves: gear.moves }));
        all
    }

    /// Whether what is picked is a device outside the case that is still there.
    pub(super) fn device_there(&self, picked: &str, lights: &Lighting) -> bool {
        self.lit_devices(lights).iter().any(|one| one.key == picked)
    }

    /// How high the pictures of them all are, this wide.
    pub(super) fn gallery_height(&self, lights: &Lighting, wide: f32) -> f32 {
        let count = self.lit_devices(lights).len();
        let rows = (count as f32 / columns(wide - ROUND * 2.0, count)).ceil().max(1.0);
        rows * (HIGH + GAP) - GAP + ROUND * 2.0
    }

    /// The devices side by side. A click picks one, and a second click,
    /// or one beside them, goes back to everything.
    pub(super) fn gallery(&mut self, ui: &mut egui::Ui, l: &Look, lights: &Lighting, size: Vec2) {
        let all = self.lit_devices(lights);
        let (area, behind) = ui.allocate_exact_size(size, egui::Sense::click());
        ui.painter().rect_filled(area, look::radius(l.panel_radius), l.surface);
        ui.painter().rect_stroke(area, look::radius(l.panel_radius), egui::Stroke::new(1.0_f32, l.raised), egui::StrokeKind::Inside);
        if behind.clicked() {
            self.picked = None;
        }
        if !lights.off && (lights.effect != LightEffect::Steady || breakerbox_cooling::layers::moving(&crate::engine::layers_of(lights))) {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }
        if self.shots.is_none() {
            crate::engine::heed(lights);
        }
        let moment = ui.input(|input| input.time) as f32;
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(area.shrink(ROUND)).layout(egui::Layout::top_down(egui::Align::Min)));
        egui::ScrollArea::vertical().id_salt("lit devices").show(&mut inside, |ui| {
            if all.is_empty() {
                ui.label(RichText::new("No devices with lights are plugged in.").color(l.dim));
                return;
            }
            let room = ui.available_width();
            let columns = columns(room, all.len());
            let width = ((room + GAP) / columns - GAP).floor();
            ui.spacing_mut().item_spacing = Vec2::splat(GAP);
            for row in all.chunks(columns as usize) {
                ui.horizontal(|ui| {
                    for one in row {
                        let (place, response) = ui.allocate_exact_size(Vec2::new(width, HIGH), egui::Sense::click());
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        let picked = self.picked.as_deref() == Some(one.key.as_str());
                        let near = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.15);
                        let colors = if one.on { crate::desk::preview(lights, &one.key, ACROSS, moment, one.moves) } else { Vec::new() };
                        let color = |at: usize| colors.get(at).map_or(l.raised, |[r, g, b]| Color32::from_rgb(*r, *g, *b));
                        let middle = color(ACROSS / 2);
                        let painter = ui.painter().with_clip_rect(place.intersect(ui.clip_rect()));
                        painter.rect_filled(place, look::radius(12.0), l.background);
                        let drawing = egui::Rect::from_min_size(place.min + Vec2::new(0.0, 8.0), Vec2::new(width, 96.0));
                        if one.on {
                            painter.add(look::soft_light(drawing.center(), Vec2::new(width * 0.6, 70.0), middle.gamma_multiply(0.28 + 0.12 * near)));
                        }
                        // The drawing's own lit parts take the color too.
                        painter.extend(device_drawing(drawing, one.kind, &Look { accent: middle, ..*l }));
                        // Its lights from one side to the other.
                        let bar = egui::Rect::from_center_size(egui::pos2(place.center().x, drawing.bottom() + 12.0), Vec2::new((width - 60.0).min(180.0), 5.0));
                        let step = bar.width() / ACROSS as f32;
                        for at in 0..ACROSS {
                            let part = egui::Rect::from_min_size(bar.min + Vec2::new(at as f32 * step, 0.0), Vec2::new(step + 0.5, 5.0));
                            painter.rect_filled(part, 0.0_f32, color(at));
                        }
                        let name = egui::WidgetText::from(RichText::new(&one.name).color(if picked { l.text } else { l.dim })).into_galley(ui, Some(egui::TextWrapMode::Truncate), width - 20.0, egui::TextStyle::Body);
                        ui.painter().galley(egui::pos2((place.center().x - name.size().x / 2.0).round(), (place.bottom() - name.size().y - 12.0).round()), name, l.dim);
                        let edge = if picked { l.accent } else { l.raised.lerp_to_gamma(l.accent, near * 0.7) };
                        ui.painter().rect_stroke(place, look::radius(12.0), egui::Stroke::new(if picked { 2.0_f32 } else { 1.0 }, edge), egui::StrokeKind::Inside);
                        if response.clicked() {
                            self.picked = (!picked).then(|| one.key.clone());
                        }
                    }
                });
            }
        });
    }

    /// How a device outside the case is called.
    pub(super) fn device_name(&self, picked: &str, lights: &Lighting) -> Option<String> {
        self.lit_devices(lights).into_iter().find(|one| one.key == picked).map(|one| one.name)
    }

    /// What can be set for one of them, where it is picked or listed.
    pub(super) fn device_part(&self, ui: &mut egui::Ui, l: &Look, lights: &mut Lighting, key: &str, switch: &str) {
        let says = |ui: &mut egui::Ui, state: &MemoryState, text: String| {
            let trouble = matches!(state, MemoryState::NotFound | MemoryState::Problem(_));
            ui.label(RichText::new(text).color(if trouble { l.second } else { l.dim }));
        };
        match key {
            LIGHT_KEYBOARD => {
                let Some(keyboard) = &self.cooling.keyboard else { return };
                tick_box(ui, &mut lights.keyboard, switch);
                says(ui, &keyboard.state, keyboard_says(keyboard, lights.keyboard));
                if lights.keyboard {
                    custom_color(ui, l, lights, LIGHT_KEYBOARD);
                }
            }
            LIGHT_MAT => {
                let Some(mat) = &self.cooling.mat else { return };
                tick_box(ui, &mut lights.mat, switch);
                says(ui, &mat.state, mat_says(mat, lights.mat));
                if lights.mat {
                    custom_color(ui, l, lights, LIGHT_MAT);
                }
            }
            _ => {
                // Other makers' gear follows by itself, and can have a color of its own.
                if let Some(one) = crate::desk::look().into_iter().find(|one| one.key == key) {
                    if let Some(trouble) = &one.says {
                        ui.label(RichText::new(trouble).color(l.second));
                    }
                    custom_color(ui, l, lights, key);
                    if !one.moves {
                        ui.label(RichText::new("This device shows one steady color, whatever the effect.").color(l.dim));
                    }
                }
            }
        }
    }

    /// The devices outside the case as a list, where the case is what the page shows.
    pub(super) fn device_list(&self, ui: &mut egui::Ui, l: &Look, lights: &mut Lighting) {
        let all = self.lit_devices(lights);
        if all.is_empty() {
            return;
        }
        caption(ui, l, "OTHER DEVICES");
        for one in all {
            if !matches!(one.key.as_str(), LIGHT_KEYBOARD | LIGHT_MAT) {
                ui.label(&one.name);
            }
            self.device_part(ui, l, lights, &one.key, &one.name);
        }
    }
}
