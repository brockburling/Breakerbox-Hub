//! The Startup page: the apps Windows starts, what each costs, and a
//! switch for each.

use super::*;
use crate::startup::{Cost, Entry, Place, Use, View, Weight};

/// What a picture or a test shows.
pub(super) fn made_up() -> View {
    let entry = |title: &str, program: &str, place: Place, on: bool| Entry { place, name: title.into(), title: title.into(), program: program.into(), file: None, on, fixed: false };
    let cost = |busy_ms, mb: u64, after_ms| Cost { busy_ms, moved: mb * 1_000_000, after_ms };
    let uses = |now, usual, mb: u64| Use { now, usual, memory: mb * 1_000_000 };
    View {
        entries: vec![
            entry("Discord", "Discord.exe", Place::UserRun, true),
            entry("Steam", "steam.exe", Place::UserRun, true),
            entry("Breakerbox Hub", "Breakerbox-Hub.exe", Place::UserRun, true),
            entry("Windows Security notification icon", "SecurityHealthSystray.exe", Place::MachineRun, true),
            entry("Phone Link", "PhoneExperienceHost.exe", Place::Package("Microsoft.YourPhone_x".into()), true),
            entry("Spotify", "Spotify.exe", Place::UserRun, false),
        ],
        costs: [("steam.exe".into(), cost(7_240, 412, 4_100)), ("discord.exe".into(), cost(3_900, 180, 9_000)), ("breakerbox-hub.exe".into(), cost(420, 21, 2_000)), ("securityhealthsystray.exe".into(), cost(40, 2, 3_000))].into(),
        uses: [("steam.exe".into(), uses(0.4, 0.9, 611)), ("discord.exe".into(), uses(1.2, 0.8, 540)), ("breakerbox-hub.exe".into(), uses(0.6, 0.7, 108)), ("securityhealthsystray.exe".into(), uses(0.0, 0.0, 3))].into(),
        ready: true,
        busy: false,
        note: String::new(),
    }
}

fn megabytes(bytes: u64) -> String {
    let mb = bytes as f64 / 1_000_000.0;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1000.0) } else { format!("{mb:.0} MB") }
}

impl Panel {
    pub(super) fn startup_page(&mut self, ui: &mut egui::Ui, l: &Look) {
        let view = self.startup_sample.clone().unwrap_or_else(|| {
            // Fresh numbers every two seconds while the page is open.
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            crate::startup::look()
        });
        let mut entries: Vec<&Entry> = view.entries.iter().collect();
        let cost_of = |entry: &Entry| view.costs.get(&entry.program.to_lowercase()).copied();
        // The heaviest start first. Never by what is used right now: the rows would jump about.
        entries.sort_by_key(|entry| (!entry.on, std::cmp::Reverse(cost_of(entry).map_or(0, |cost| cost.busy_ms + cost.moved / 50_000)), entry.title.to_lowercase()));
        let mut asked: Option<(Entry, bool)> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            show_tile(ui, l, |ui| {
                ui.set_width(ui.available_width().floor());
                ui.label(RichText::new("Startup apps").font(look::heading(l.text_size * 1.2)));
                ui.label(RichText::new("Apps Windows starts when you sign in. Turning one off only stops it from starting by itself: the app stays installed, and you can open it whenever you like.").color(l.dim));
                if !view.entries.is_empty() {
                    // All of them together. An app with two entries is counted once.
                    let on = entries.iter().filter(|entry| entry.on).count();
                    let programs: std::collections::BTreeSet<String> = entries.iter().filter(|entry| entry.on).map(|entry| entry.program.to_lowercase()).collect();
                    let (mut share, mut memory) = (0.0, 0);
                    for used in programs.iter().filter_map(|program| view.uses.get(program)) {
                        (share, memory) = (share + used.now, memory + used.memory);
                    }
                    ui.add_space(4.0);
                    ui.label(format!("{on} app{} start{} with Windows, together using {share:.1} % of the processor and {} of memory right now.", if on == 1 { "" } else { "s" }, if on == 1 { "s" } else { "" }, megabytes(memory)));
                }
                if !view.entries.is_empty() && view.costs.is_empty() {
                    ui.label(RichText::new("Startup hasn't been measured yet. Let Breakerbox start with Windows (About page) and restart your PC: the numbers are here about four minutes after you sign in.").color(l.second));
                }
                if view.busy {
                    ui.label(RichText::new("Working…").color(l.dim));
                } else if !view.note.is_empty() {
                    ui.label(RichText::new(&view.note).color(l.second));
                }
            });
            ui.add_space(12.0);
            if view.entries.is_empty() {
                ui.label(RichText::new("Looking…").color(l.dim));
                return;
            }
            // What the columns are, in line with the rows' own.
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().floor(), 16.0), egui::Sense::hover());
            let (_, first, second) = columns(line);
            for (from, says) in [(line.left(), "APP"), (first, "AT STARTUP"), (second, "RIGHT NOW")] {
                ui.painter().text(egui::pos2(from.round(), line.center().y.round()), egui::Align2::LEFT_CENTER, says, egui::FontId::proportional(l.text_size * 0.86), l.dim);
            }
            ui.add_space(2.0);
            let mut off_said = false;
            for entry in entries {
                if !entry.on && !std::mem::replace(&mut off_said, true) {
                    ui.add_space(6.0);
                    ui.label(RichText::new("OFF").size(l.text_size * 0.86).color(l.dim));
                    ui.add_space(4.0);
                }
                if let Some(on) = row(ui, l, entry, cost_of(entry), view.uses.get(&entry.program.to_lowercase()).copied(), view.ready, view.busy) {
                    asked = Some((entry.clone(), on));
                }
                ui.add_space(6.0);
            }
            ui.add_space(4.0);
            ui.label(RichText::new("Startup is each app's first minute after you last signed in, its helpers included. Apps started through Windows' Task Scheduler or as services aren't listed.").color(l.dim));
        });
        if let Some((entry, on)) = asked {
            match &mut self.startup_sample {
                Some(sample) => sample.entries.iter_mut().filter(|one| one.name == entry.name).for_each(|one| one.on = on),
                None => crate::startup::set(&entry, on),
            }
        }
    }
}

/// Where a row's three columns begin: what the app is, what its start took, what it uses.
fn columns(area: egui::Rect) -> (f32, f32, f32) {
    let (left, width) = (area.left() + 64.0, area.width() - 254.0);
    (left, left + width * 0.34, left + width * 0.74)
}

/// One app's row. Says what its switch was turned to.
fn row(ui: &mut egui::Ui, l: &Look, entry: &Entry, cost: Option<Cost>, used: Option<Use>, ready: bool, busy: bool) -> Option<bool> {
    let mut turned = None;
    let (area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().floor(), 62.0), egui::Sense::hover());
    if !ui.is_rect_visible(area) {
        return None;
    }
    let strong = if entry.on { l.text } else { l.dim };
    ui.painter().rect(area, look::radius(l.panel_radius), l.surface, egui::Stroke::new(1.0_f32, l.raised), egui::StrokeKind::Inside);
    apps::icon(ui, egui::Rect::from_center_size(egui::pos2(area.left() + 34.0, area.center().y), Vec2::splat(30.0)), if entry.program.is_empty() { &entry.title } else { &entry.program }, l.accent, entry.on);
    let (usual, small) = (egui::FontId::proportional(l.text_size), egui::FontId::proportional((l.text_size * 0.88).max(9.0)));
    let (high, low) = (area.center().y - 10.0, area.center().y + 11.0);
    let (left, first, second) = columns(area);
    let write = |from: f32, to: f32, y: f32, text: String, font: &egui::FontId, color: Color32| {
        let room = ui.painter().with_clip_rect(egui::Rect::from_min_max(egui::pos2(from, area.top()), egui::pos2(to - 10.0, area.bottom())));
        room.text(egui::pos2(from.round(), y.round()), egui::Align2::LEFT_CENTER, text, font.clone(), color);
    };
    write(left, first, high, entry.title.clone(), &usual, strong);
    let whose = match entry.place {
        Place::UserRun | Place::UserFolder => "Starts for you",
        Place::MachineRun | Place::MachineRun32 | Place::MachineFolder => "Starts for everyone on this PC",
        Place::Package(_) => "Microsoft Store app",
    };
    write(left, first, low, whose.to_string(), &small, l.dim);
    match cost {
        Some(cost) => {
            let (word, color) = match cost.weight() {
                Weight::High => ("High", HOT),
                Weight::Medium => ("Medium", l.accent),
                Weight::Low => ("Low", l.dim),
            };
            ui.painter().circle_filled(egui::pos2(first + 4.0, high), 4.0, if entry.on { color } else { color.gamma_multiply(0.5) });
            write(first + 15.0, second, high, word.to_string(), &usual, strong);
            write(first, second, low, format!("{:.1} s of processor time · {} read and written", cost.busy_ms as f64 / 1000.0, megabytes(cost.moved)), &small, l.dim);
        }
        None => write(first, second, area.center().y, "Not measured yet".to_string(), &small, l.dim),
    }
    match used {
        Some(used) => {
            write(second, area.right() - 70.0, high, if ready { format!("{:.1} % processor · {}", used.now, megabytes(used.memory)) } else { megabytes(used.memory) }, &usual, strong);
            write(second, area.right() - 70.0, low, format!("{:.1} % on average while open", used.usual), &small, l.dim);
        }
        None => write(second, area.right() - 70.0, area.center().y, "Not running".to_string(), &small, l.dim),
    }
    // Breakerbox's own start is set where it always was, so that the two can't disagree.
    let own = entry.program.starts_with("Breakerbox");
    let place = egui::Rect::from_min_max(egui::pos2(area.right() - 58.0, area.center().y - 11.0), egui::pos2(area.right() - 18.0, area.center().y + 11.0));
    let mut on = entry.on;
    let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(place));
    if own || entry.fixed || busy {
        inside.disable();
    }
    let response = voice::switch(&mut inside, l, &mut on);
    if own {
        response.on_disabled_hover_text("Set on the About page");
    } else if entry.fixed {
        response.on_disabled_hover_text("Set by whoever manages this PC");
    } else if on != entry.on {
        turned = Some(on);
    }
    turned
}
