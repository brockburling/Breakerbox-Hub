//! Changes in the window: a bubble in the corner for each one as it is
//! made, "Recent changes" on the About page, and Ctrl+Z.

use super::Panel;
use crate::changes::{self, Change};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Align, Align2, Layout, Margin, RichText, Vec2};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How many are up at once.
const MOST: usize = 3;
/// How long one stays, in seconds, and how long it takes to go.
const STAYS: f32 = 5.0;
const GOES: f32 = 0.3;
const WIDE: f32 = 330.0;
const HIGH: f32 = 44.0;
const APART: f32 = 8.0;
/// How many are listed on About before "Show all".
const LISTED: usize = 5;

struct Bubble {
    id: u64,
    /// Seconds left before it goes; then, below zero, how far it has gone.
    left: f32,
    wrong: Option<String>,
}

pub(super) struct Changes {
    opened: Instant,
    /// When each change shown was last made or gone on with.
    seen: BTreeMap<u64, Instant>,
    /// Oldest first: that one is at the bottom.
    up: Vec<Bubble>,
    /// Whether the list on About is open, and shows all of them.
    open: bool,
    all: bool,
    wrong: Option<(u64, String)>,
}

impl Default for Changes {
    fn default() -> Changes {
        // (`BREAKERBOX_SHOTS_CHANGES=list`: with the list open, for a picture.)
        Changes { opened: Instant::now(), seen: BTreeMap::new(), up: Vec::new(), open: std::env::var("BREAKERBOX_SHOTS_CHANGES").is_ok_and(|what| what == "list"), all: false, wrong: None }
    }
}

impl Changes {
    /// Takes in what was changed lately, and has the time go by.
    fn step(&mut self, lately: &[(Change, Instant)], passed: f32, over: Option<u64>) {
        for (change, at) in lately.iter().rev() {
            if *at < self.opened || self.seen.get(&change.id) == Some(at) {
                continue;
            }
            self.seen.insert(change.id, *at);
            // One already up is only told the news; one on its way out comes back.
            match self.up.iter_mut().find(|bubble| bubble.id == change.id && bubble.left > 0.0) {
                Some(bubble) => (bubble.left, bubble.wrong) = (STAYS, None),
                None => {
                    self.up.retain(|bubble| bubble.id != change.id);
                    self.up.push(Bubble { id: change.id, left: STAYS, wrong: None });
                }
            }
        }
        for bubble in &mut self.up {
            // Pointed at, it waits.
            if over != Some(bubble.id) || bubble.left <= 0.0 {
                bubble.left -= passed;
            } else {
                bubble.left = bubble.left.max(1.5);
            }
        }
        // A fourth sends the oldest on its way.
        let staying = self.up.iter().filter(|bubble| bubble.left > 0.0).count();
        for bubble in self.up.iter_mut().filter(|bubble| bubble.left > 0.0).take(staying.saturating_sub(MOST)) {
            bubble.left = 0.0;
        }
        self.up.retain(|bubble| bubble.left > -GOES);
    }
}

/// A change in one line. Colors are shown, not spelled.
fn line(ui: &mut egui::Ui, l: &Look, change: &Change, color: egui::Color32) {
    let undone = if change.undone { "Undone: " } else { "" };
    let swatch = |text: &str| egui::Color32::from_hex(text).ok().filter(|_| text.starts_with('#'));
    if swatch(&change.from).is_none() && swatch(&change.to).is_none() {
        ui.add(egui::Label::new(RichText::new(format!("{undone}{}", change.line())).color(color)).truncate());
        return;
    }
    ui.spacing_mut().item_spacing.x = 6.0;
    ui.add(egui::Label::new(RichText::new(format!("{undone}{}", change.what)).color(color)).truncate());
    for (at, shown) in [&change.from, &change.to].into_iter().enumerate() {
        if at == 1 {
            ui.label(RichText::new("→").color(color));
        }
        match swatch(shown) {
            Some(fill) => {
                let (spot, _) = ui.allocate_exact_size(Vec2::splat(14.0), egui::Sense::hover());
                ui.painter().rect(spot, 4.0_f32, fill, egui::Stroke::new(1.0_f32, l.dim.gamma_multiply(0.6)), egui::StrokeKind::Inside);
            }
            None => {
                ui.label(RichText::new("none").color(color));
            }
        }
    }
}

impl Panel {
    /// Undoes a change or does it again, and says so if it can't be done.
    fn turn_change(&mut self, id: u64) {
        let done = self.with_hands(|hands| changes::turn(id, hands));
        self.changes.wrong = done.as_ref().err().map(|why| (id, why.clone()));
        if let Err(why) = done {
            match self.changes.up.iter_mut().find(|bubble| bubble.id == id) {
                Some(bubble) => (bubble.left, bubble.wrong) = (STAYS, Some(why)),
                None => self.changes.up.push(Bubble { id, left: STAYS, wrong: Some(why) }),
            }
        }
    }

    /// Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z), while nothing is being typed.
    pub(super) fn change_keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let pressed = |held: egui::Modifiers, key: egui::Key| ctx.input_mut(|input| input.consume_key(held, key));
        let turned = if pressed(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::Z) || pressed(egui::Modifiers::CTRL, egui::Key::Y) {
            changes::next_redo()
        } else if pressed(egui::Modifiers::CTRL, egui::Key::Z) {
            changes::next_undo()
        } else {
            None
        };
        if let Some(id) = turned {
            self.turn_change(id);
        }
    }

    pub(super) fn bubbles(&mut self, ctx: &egui::Context, l: &Look) {
        if !changes::bubbles() {
            self.changes.up.clear();
            return;
        }
        let lately = changes::lately(Duration::from_secs(12));
        let over: Option<u64> = ctx.data(|data| data.get_temp(egui::Id::new("bubble pointed at")));
        self.changes.step(&lately, ctx.input(|input| input.unstable_dt).min(0.1), over);
        if self.changes.up.is_empty() {
            return;
        }
        let known = changes::all();
        let corner = ctx.viewport_rect().right_bottom() - Vec2::new(20.0, 20.0);
        let (mut below, mut turned, mut pointed) = (0.0, None, None);
        for bubble in &self.changes.up {
            let Some(change) = known.iter().find(|change| change.id == bubble.id) else { continue };
            let id = egui::Id::new(("bubble", bubble.id));
            // Those above drop down as soon as one begins to go.
            let up = ctx.animate_value_with_time(id.with("up"), below, 0.22);
            if bubble.left > 0.0 {
                below += HIGH + APART;
            }
            let come = ctx.animate_bool_with_time(id.with("here"), true, 0.18);
            let seen = come * (1.0 + bubble.left.min(0.0) / GOES).clamp(0.0, 1.0);
            let area = egui::Area::new(id).order(egui::Order::Foreground).pivot(Align2::RIGHT_BOTTOM).fixed_pos(corner - Vec2::new(0.0, up)).constrain(false).show(ctx, |ui| {
                ui.set_opacity(seen);
                egui::Frame::new().fill(l.raised).stroke(egui::Stroke::new(1.0_f32, l.accent.gamma_multiply(0.45))).corner_radius(look::radius(l.control_radius)).inner_margin(Margin { left: 14, right: 8, top: 0, bottom: 0 }).show(ui, |ui| {
                    ui.set_width(WIDE - 22.0);
                    ui.set_height(HIGH);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if bubble.wrong.is_none() && ui.add(egui::Button::new(RichText::new(if change.undone { "Redo" } else { "Undo" }).color(l.accent)).fill(l.surface)).clicked() {
                            turned = Some(change.id);
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            match &bubble.wrong {
                                Some(why) => {
                                    ui.add(egui::Label::new(RichText::new(why).color(l.second)).truncate()).on_hover_text(why);
                                }
                                None => line(ui, l, change, l.text),
                            }
                        });
                    });
                });
            });
            if area.response.contains_pointer() {
                pointed = Some(bubble.id);
            }
        }
        ctx.data_mut(|data| match pointed {
            Some(id) => data.insert_temp(egui::Id::new("bubble pointed at"), id),
            None => data.remove::<u64>(egui::Id::new("bubble pointed at")),
        });
        if let Some(id) = turned {
            self.turn_change(id);
        }
        // Drawn again as often as something about them moves.
        let next = self.changes.up.iter().map(|bubble| bubble.left).fold(f32::MAX, f32::min);
        let fresh = self.changes.up.iter().any(|bubble| bubble.left > STAYS - 0.4);
        ctx.request_repaint_after(if next <= 0.0 || fresh { Duration::from_millis(16) } else { Duration::from_secs_f32(next.min(0.25)) });
    }

    /// "Recent changes" on the About page.
    pub(super) fn changes_tile(&mut self, ui: &mut egui::Ui, l: &Look) {
        let all = changes::all();
        let mut turned = None;
        super::show_tile(ui, l, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label("Recent changes");
                ui.add_space(8.0);
                if !all.is_empty() && ui.button(if self.changes.open { "Hide".to_string() } else { format!("Show {}", all.len()) }).clicked() {
                    self.changes.open = !self.changes.open;
                }
            });
            ui.label(RichText::new("Undo anything you've changed lately. Ctrl+Z undoes the last change, and Ctrl+Y redoes the change.").color(l.dim));
            if self.changes.open {
                ui.add_space(6.0);
                let shown = if self.changes.all { all.len() } else { LISTED };
                for change in all.iter().take(shown) {
                    ui.push_id(change.id, |ui| {
                        ui.horizontal(|ui| {
                            if ui.add_sized([64.0, ui.spacing().interact_size.y], egui::Button::new(if change.undone { "Redo" } else { "Undo" })).clicked() {
                                turned = Some(change.id);
                            }
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.horizontal(|ui| line(ui, l, change, if change.undone { l.dim } else { l.text }));
                                ui.label(RichText::new(&change.when).small().color(l.dim));
                            });
                        });
                        if let Some((_, why)) = self.changes.wrong.as_ref().filter(|(id, _)| *id == change.id) {
                            ui.label(RichText::new(why).color(l.second));
                        }
                    });
                }
                if all.len() > LISTED && ui.button(if self.changes.all { "Show fewer".to_string() } else { format!("Show all {}", all.len()) }).clicked() {
                    self.changes.all = !self.changes.all;
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Show a note in the corner after each change");
                ui.add_space(8.0);
                let mut on = changes::bubbles();
                let was = on;
                super::voice::switch(ui, l, &mut on);
                if on != was {
                    changes::set_bubbles(on);
                }
            });
        });
        if let Some(id) = turned {
            self.turn_change(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(id: u64) -> Change {
        Change { id, when: String::new(), what: format!("Change {id}"), from: String::new(), to: String::new(), undone: false, parts: Vec::new() }
    }

    fn up(changes: &Changes) -> Vec<(u64, bool)> {
        changes.up.iter().map(|bubble| (bubble.id, bubble.left > 0.0)).collect()
    }

    #[test]
    fn three_are_up_at_most_and_the_oldest_makes_room() {
        let mut changes = Changes::default();
        let at = Instant::now();
        let lately = |newest: u64| (1..=newest).rev().map(|id| (change(id), at + Duration::from_millis(id))).collect::<Vec<_>>();
        changes.step(&lately(3), 0.0, None);
        assert_eq!(up(&changes), [(1, true), (2, true), (3, true)]);
        changes.step(&lately(4), 0.0, None);
        assert_eq!(up(&changes), [(1, false), (2, true), (3, true), (4, true)], "the first fades to make room");
        changes.step(&lately(4), GOES + 0.05, None);
        assert_eq!(up(&changes), [(2, true), (3, true), (4, true)]);
        // The mouse over one keeps it; the others go in their time.
        changes.step(&lately(4), STAYS, Some(3));
        changes.step(&lately(4), GOES + 0.05, Some(3));
        assert_eq!(up(&changes), [(3, true)]);
        // Gone on with, or undone: it stays its whole time again.
        let news = [(change(3), at + Duration::from_secs(1))];
        changes.step(&news, 0.0, None);
        changes.step(&news, STAYS - 0.5, None);
        assert_eq!(up(&changes), [(3, true)]);
        changes.step(&news, 1.0, None);
        assert!(up(&changes).is_empty());
    }

    #[test]
    fn what_was_changed_before_the_window_opened_has_no_bubble() {
        let before = Instant::now();
        std::thread::sleep(Duration::from_millis(2));
        let mut changes = Changes::default();
        changes.step(&[(change(1), before)], 0.0, None);
        assert!(changes.up.is_empty());
    }
}
