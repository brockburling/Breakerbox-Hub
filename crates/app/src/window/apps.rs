//! The apps on a channel: the open ones, each with its icon and how
//! loud it is, and the whole list a click away.

use super::{caption, staying_menu, wheel_over};
use super::outputs::{Asked, settling, tile_picture};
use crate::micout::{Channel, Now, app_name, program_typed};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Align, Color32, Layout, Rect, RichText, Sense, Vec2, pos2, vec2};
use std::time::{Duration, Instant};

/// An app's picture once it was looked for, and when.
#[derive(Clone)]
struct Picture(Option<egui::TextureHandle>, Instant);

/// An app's own icon in `square`, or its first letter where there is none yet.
pub(super) fn icon(ui: &egui::Ui, square: Rect, program: &str, tint: Color32, strong: bool) {
    let id = egui::Id::new(("app icon", program.to_lowercase()));
    let has: Option<Picture> = ui.data(|data| data.get_temp(id));
    // One that isn't kept yet is looked for again every few seconds.
    let picture = has.filter(|Picture(picture, at)| picture.is_some() || at.elapsed() < Duration::from_secs(3)).unwrap_or_else(|| {
        let small = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let read = crate::appicons::file(program).filter(|file| file.is_file()).and_then(|file| tile_picture(&file));
        let made = Picture(read.map(|picture| ui.ctx().load_texture("app icon", picture, small)), Instant::now());
        ui.data_mut(|data| data.insert_temp(id, made.clone()));
        made
    });
    let square = Rect::from_min_size(square.min.round(), square.size());
    match picture.0 {
        Some(picture) => egui::Image::new(&picture).tint(if strong { Color32::WHITE } else { Color32::from_white_alpha(110) }).paint_at(ui, square),
        None => {
            let tint = if strong { tint } else { tint.gamma_multiply(0.5) };
            ui.painter().rect_filled(square, look::radius(square.width() * 0.28), tint.gamma_multiply(0.22));
            let letter = app_name(program).chars().next().unwrap_or('?').to_uppercase().to_string();
            ui.painter().text(square.center(), egui::Align2::CENTER_CENTER, letter, look::heading(square.height() * 0.62), tint);
        }
    }
}

/// Three small bars that move with an app's sound.
fn bars(ui: &egui::Ui, at: Rect, loud: f32, tint: Color32) {
    let time = ui.input(|input| input.time) as f32;
    let strength = loud.clamp(0.0, 1.0).sqrt();
    for (place, pace) in [7.0f32, 9.5, 8.2].into_iter().enumerate() {
        let sway = 0.7 + 0.3 * (time * pace + place as f32 * 1.7).sin();
        let high = (at.height() * (strength * 1.4 * sway).min(1.0)).max(2.0).round();
        let left = at.left() + place as f32 * 4.0;
        ui.painter().rect_filled(Rect::from_min_max(pos2(left, at.bottom() - high), pos2(left + 2.5, at.bottom())), 1.0, if loud > 0.0 { tint } else { tint.gamma_multiply(0.35) });
    }
}

/// How loud Windows has an app set, where it is known.
fn volume_of(ui: &egui::Ui, now: &Now, program: &str) -> Option<(egui::Id, f32)> {
    let known = now.program_levels.iter().find(|(has, _)| has.eq_ignore_ascii_case(program)).map(|(_, level)| *level)?;
    let moving = egui::Id::new(("program level", program.to_lowercase()));
    Some((moving, settling(ui, moving, known)))
}

/// An app's own volume, to be moved.
fn volume(ui: &mut egui::Ui, l: &Look, now: &Now, program: &str, wide: f32, asked: &mut Vec<Asked>) {
    let Some((moving, mut level)) = volume_of(ui, now, program) else { return };
    ui.spacing_mut().slider_width = wide;
    let slider = ui.add(egui::Slider::new(&mut level, 0.0..=1.0).show_value(false)).on_hover_text("This app's own volume in Windows.");
    let turned = wheel_over(ui, &slider);
    if turned != 0.0 {
        level = (level + turned * 0.02).clamp(0.0, 1.0);
    }
    if slider.changed() || turned != 0.0 {
        ui.data_mut(|data| data.insert_temp(moving, (level, Instant::now())));
        asked.push(Asked::Program(program.to_string(), level));
    }
    ui.add_sized([44.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(format!("{} %", (level * 100.0).round())).color(l.dim)).halign(Align::RIGHT));
}

/// An app that is open: its icon, name, volume and moving bars. A
/// click opens its volume and what else can be done with it.
fn chip(ui: &mut egui::Ui, l: &Look, now: &Now, program: &str, loud: f32, tint: Color32) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let name = ui.painter().layout_no_wrap(app_name(program), font.clone(), l.text);
    let level = volume_of(ui, now, program).map(|(_, level)| ui.painter().layout_no_wrap(format!("{} %", (level * 100.0).round()), font, l.dim));
    let wide = 8.0 + 20.0 + 8.0 + name.size().x + level.as_ref().map_or(0.0, |level| 8.0 + level.size().x) + 10.0 + 11.0 + 12.0;
    let (area, response) = ui.allocate_exact_size(vec2(wide.ceil(), 32.0), Sense::click());
    if ui.is_rect_visible(area) {
        let area = Rect::from_min_size(area.min.round(), area.size());
        let over = ui.ctx().animate_bool_with_time(response.id, response.hovered(), 0.12);
        ui.painter().rect_filled(area, look::radius(l.control_radius.min(16.0)), l.raised.gamma_multiply(0.75 + 0.25 * over));
        icon(ui, Rect::from_min_size(pos2(area.left() + 8.0, area.top() + 6.0), Vec2::splat(20.0)), program, tint, true);
        let mut x = area.left() + 36.0;
        let middle = |galley: &egui::Galley| (area.center().y - galley.size().y / 2.0).round();
        let y = middle(&name);
        let next = x + name.size().x + 8.0;
        ui.painter().galley(pos2(x.round(), y), name, l.text);
        x = next;
        if let Some(level) = level {
            let (y, wide) = (middle(&level), level.size().x);
            ui.painter().galley(pos2(x.round(), y), level, l.dim);
            x += wide + 8.0;
        }
        bars(ui, Rect::from_min_size(pos2((x + 2.0).round(), area.top() + 10.0), vec2(11.0, 12.0)), loud, tint);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The search for an app to put on the channel. Gives back what was picked: which, and on or off.
fn add_app(ui: &mut egui::Ui, l: &Look, channel: &Channel, now: &Now, tint: Color32) -> Option<(String, bool)> {
    let mut picked = None;
    staying_menu(ui, "+  Add app", |ui| {
        ui.set_min_width(280.0);
        // A name typed narrows the list; one that isn't open yet can be added as typed.
        let id = ui.id().with("add an app");
        let mut typed: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
        let field = super::type_box(ui, egui::TextEdit::singleline(&mut typed).hint_text(RichText::new("Search, or type an app's name").weak()).desired_width(260.0));
        let asked = typed.trim().to_lowercase();
        // The apps playing sound first, then this channel's own and every
        // app with a window open. With something typed, everything running
        // is searched, background programs too.
        let mut listed: Vec<(&String, bool)> = now.programs.iter().map(|name| (name, true)).collect();
        let rest = if asked.is_empty() { &now.open_programs } else { &now.running_programs };
        for name in channel.programs.iter().chain(rest.iter()) {
            if !listed.iter().any(|(has, _)| has.eq_ignore_ascii_case(name)) {
                listed.push((name, false));
            }
        }
        listed.retain(|(name, _)| asked.is_empty() || name.to_lowercase().contains(&asked) || app_name(name).to_lowercase().contains(&asked));
        // Always the same height, so it can't come out as a sliver near the window's lower edge.
        egui::ScrollArea::vertical().max_height(300.0).min_scrolled_height(300.0).auto_shrink([false, false]).show(ui, |ui| {
            ui.set_min_width(260.0);
            let mut said_rest = false;
            if listed.first().is_some_and(|(_, playing)| *playing) {
                caption(ui, l, "PLAYING SOUND NOW");
            }
            for (program, playing) in &listed {
                if !playing && !std::mem::replace(&mut said_rest, true) {
                    caption(ui, l, if asked.is_empty() { "OPEN APPS" } else { "EVERYTHING RUNNING" });
                }
                let mut on = channel.programs.iter().any(|has| has.eq_ignore_ascii_case(program));
                ui.horizontal(|ui| {
                    let (square, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    icon(ui, square, program, tint, true);
                    if super::tick_box(ui, &mut on, app_name(program)).on_hover_text(program.as_str()).changed() {
                        picked = Some(((*program).clone(), on));
                    }
                });
            }
            if listed.is_empty() {
                ui.label(RichText::new("No open app matches.").color(l.dim));
            }
            // Only open apps can be listed: said where someone ends up looking for one that is missing.
            if asked.is_empty() {
                ui.label(RichText::new("Missing an app? Open the app first, or type its name above.").color(l.dim));
            }
        });
        if !asked.is_empty() {
            let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if (ui.button(format!("Add \"{}\"", typed.trim())).on_hover_text("Adds an app that isn't open, by its file name, like \"League of Legends.exe\".").clicked() || entered)
                && let Some(program) = program_typed(&typed)
            {
                picked = Some((program, true));
                typed.clear();
            }
        }
        ui.data_mut(|data| data.insert_temp(id, typed));
    });
    picked
}

/// The apps' part of a channel's block. Gives back an app to put on the
/// channel, or to take off it.
pub(super) fn apps(ui: &mut egui::Ui, l: &Look, channel: &Channel, now: &Now, tint: Color32, asked: &mut Vec<Asked>) -> Option<(String, bool)> {
    let mut change = None;
    let mut playing: Vec<(&String, f32)> = now.heard.iter().filter(|(on, _, _)| *on == channel.name).map(|(_, program, loud)| (program, *loud)).collect();
    // The channel's own apps stay while they are open, silent or not.
    for program in &channel.programs {
        if !playing.iter().any(|(has, _)| has.eq_ignore_ascii_case(program)) && now.running_programs.iter().any(|has| has.eq_ignore_ascii_case(program)) {
            playing.push((program, 0.0));
        }
    }
    // Always in the same order, so none jumps as it makes a sound.
    playing.sort_by_key(|(program, _)| app_name(program).to_lowercase());
    let id = egui::Id::new(("channel apps", &channel.serial));
    // (`BREAKERBOX_SHOTS_APPS`: open from the start, for a picture.)
    let mut open: bool = ui.data(|data| data.get_temp(id)).unwrap_or_else(|| cfg!(debug_assertions) && std::env::var_os("BREAKERBOX_SHOTS_APPS").is_some());
    let opened = ui.ctx().animate_bool_with_time(id, open, 0.14);
    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
        ui.set_min_height(32.0);
        if !channel.programs.is_empty() {
            // How many there are, with an arrow that turns as the list opens.
            let says = format!("{} app{}", channel.programs.len(), if channel.programs.len() == 1 { "" } else { "s" });
            let galley = egui::WidgetText::from(says).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
            let (area, response) = ui.allocate_exact_size(vec2((galley.size().x + 40.0).ceil(), 32.0), Sense::click());
            let ink = l.dim.lerp_to_gamma(l.text, ui.ctx().animate_bool_with_time(response.id, response.hovered() || open, 0.12));
            ui.painter().galley_with_override_text_color(pos2((area.left() + 8.0).round(), (area.center().y - galley.size().y / 2.0).round()), galley, ink);
            let (c, turn) = (pos2(area.right() - 14.0, area.center().y), opened * std::f32::consts::PI);
            let spin = |x: f32, y: f32| c + vec2(x * turn.cos() - y * turn.sin(), x * turn.sin() + y * turn.cos());
            ui.painter().line(vec![spin(-4.0, -2.0), spin(0.0, 2.0), spin(4.0, -2.0)], egui::Stroke::new(1.5_f32, ink));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show every app on this channel.").clicked() {
                open = !open;
                ui.data_mut(|data| data.insert_temp(id, open));
            }
        }
        // As tall as the apps beside it.
        ui.scope(|ui| {
            let row = ui.text_style_height(&egui::TextStyle::Button);
            (ui.spacing_mut().button_padding.y, ui.spacing_mut().interact_size.y) = (((32.0 - row) / 2.0).max(2.0), row);
            change = add_app(ui, l, channel, now, tint);
        });
        // What is open now, in the room that is left.
        ui.with_layout(Layout::left_to_right(Align::TOP).with_main_wrap(true), |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if playing.is_empty() {
                let says = if channel.programs.is_empty() { "No apps yet" } else { "No apps open" };
                ui.allocate_ui_with_layout(vec2(110.0, 32.0), Layout::left_to_right(Align::Center), |ui| ui.label(RichText::new(says).color(l.dim)));
            }
            for (program, loud) in &playing {
                let chosen = channel.programs.iter().any(|has| has.eq_ignore_ascii_case(program));
                let shown = chip(ui, l, now, program, *loud, tint);
                egui::Popup::menu(&shown).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                    ui.set_min_width(230.0);
                    ui.horizontal(|ui| {
                        ui.label("Volume");
                        volume(ui, l, now, program, 120.0, asked);
                    });
                    // One that is here by "Everything else", or by its own choice, can be given a place here.
                    if ui.button(if chosen { "Remove from this channel" } else { "Always play here" }).clicked() {
                        change = Some(((*program).clone(), !chosen));
                        ui.close();
                    }
                });
            }
        });
    });
    if open && !channel.programs.is_empty() {
        ui.spacing_mut().item_spacing.y = 0.0;
        let line = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover()).0;
        ui.painter().rect_filled(Rect::from_center_size(line.center(), vec2(line.width(), 1.0)), 0.0, l.raised);
        let mut names: Vec<&String> = channel.programs.iter().collect();
        names.sort_by_key(|name| app_name(name).to_lowercase());
        for program in names {
            let heard = playing.iter().any(|(has, _)| has.eq_ignore_ascii_case(program));
            let running = heard || now.running_programs.iter().any(|has| has.eq_ignore_ascii_case(program));
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 38.0), Layout::left_to_right(Align::Center), |ui| {
                // Each part is as tall as the row, so they all share its middle.
                ui.set_height(38.0);
                let (cell, _) = ui.allocate_exact_size(vec2(22.0, 38.0), Sense::hover());
                icon(ui, Rect::from_center_size(cell.center(), Vec2::splat(22.0)), program, tint, running);
                ui.add_space(2.0);
                let room = (ui.available_width() * 0.4).clamp(110.0, 240.0);
                ui.allocate_ui_with_layout(vec2(room, 38.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.set_width(room);
                    ui.add(egui::Label::new(RichText::new(app_name(program)).color(if running { l.text } else { l.dim })).truncate()).on_hover_text(program.as_str());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("×").size(l.text_size * 1.2).color(l.dim)).fill(Color32::TRANSPARENT)).on_hover_text("Remove from this channel").clicked() {
                        change = Some((program.clone(), false));
                    }
                    if volume_of(ui, now, program).is_some() {
                        // Laid out from the right: a part of its own keeps the slider before its number.
                        ui.allocate_ui_with_layout(vec2(190.0, 38.0), Layout::left_to_right(Align::Center), |ui| volume(ui, l, now, program, 120.0, asked));
                    } else {
                        ui.label(RichText::new(if running { "Open" } else { "Not running" }).color(l.dim));
                    }
                });
            });
        }
    }
    change
}
