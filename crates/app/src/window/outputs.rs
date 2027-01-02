//! The Sound page's card for Breakerbox's own sound devices: what they
//! are, the switch, and the channels programs can play into.

use super::{caption, level_slider, show_tile, staying_context, staying_menu, wheel_whole};
use crate::micout::{Channel, InMix, MIXES_MOST, Now, Set, assign, name_taken, rename};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};

/// Channels most people want, offered with one click.
const USUAL: [&str; 4] = ["Game", "Discord", "Game chat", "Music"];

/// How many colors a channel can choose from.
const COLORS: u8 = 6;

/// A channel's color: the look's own three, and three more.
fn color(l: &Look, which: u8) -> Color32 {
    [l.accent, l.second, l.good, Color32::from_rgb(236, 98, 72), Color32::from_rgb(190, 140, 255), Color32::from_rgb(90, 200, 220)][usize::from(which % COLORS)]
}

/// How many pictures a channel can have, the plain dot included.
const ICONS: u8 = 6;

/// A channel's small picture: a dot, a game pad, a note, a speech
/// bubble, a globe or a play mark. Breakerbox's own shapes.
fn mark(painter: &egui::Painter, c: egui::Pos2, colour: Color32, icon: u8) {
    use egui::{Rect, Shape, Stroke, vec2};
    let line = Stroke::new(1.5_f32, colour);
    match icon % ICONS {
        1 => {
            painter.rect_filled(Rect::from_center_size(c, vec2(14.0, 8.0)), 4.0, colour);
            painter.circle_filled(c + vec2(-3.5, 0.0), 1.3, Color32::from_black_alpha(200));
            painter.circle_filled(c + vec2(3.5, 0.0), 1.3, Color32::from_black_alpha(200));
        }
        2 => {
            painter.circle_filled(c + vec2(-2.0, 3.5), 2.5, colour);
            painter.line_segment([c + vec2(0.5, 3.5), c + vec2(0.5, -5.0)], line);
            painter.line_segment([c + vec2(0.5, -5.0), c + vec2(4.5, -3.0)], line);
        }
        3 => {
            painter.rect_filled(Rect::from_center_size(c + vec2(0.0, -1.0), vec2(13.0, 9.0)), 3.0, colour);
            painter.add(Shape::convex_polygon(vec![c + vec2(-4.0, 3.0), c + vec2(-1.0, 3.0), c + vec2(-4.5, 6.5)], colour, Stroke::NONE));
        }
        4 => {
            painter.circle_stroke(c, 5.5, line);
            painter.line_segment([c + vec2(-5.5, 0.0), c + vec2(5.5, 0.0)], Stroke::new(1.0_f32, colour));
            painter.line_segment([c + vec2(0.0, -5.5), c + vec2(0.0, 5.5)], Stroke::new(1.0_f32, colour));
        }
        5 => {
            painter.add(Shape::convex_polygon(vec![c + vec2(-4.0, -5.5), c + vec2(5.5, 0.0), c + vec2(-4.0, 5.5)], colour, Stroke::NONE));
        }
        _ => {
            painter.circle_filled(c, 5.0, colour);
        }
    }
}

/// A row's place in one of the user's own mixes, as a tick and a level.
/// Unticked, the row stays in the list muted, so its level is still
/// there when it is ticked again.
fn place_in(places: &[InMix], mix: u32) -> (bool, u8) {
    places.iter().find(|place| place.mix == mix).map_or((false, 100), |place| (!place.muted, place.level))
}

/// Writes a row's place in a mix back. One that was never in and still isn't leaves nothing behind.
fn set_place(places: &mut Vec<InMix>, mix: u32, on: bool, level: u8) {
    match places.iter_mut().find(|place| place.mix == mix) {
        Some(place) => (place.level, place.muted) = (level, !on),
        None if on => places.push(InMix { mix, level, muted: false }),
        None => {}
    }
}

/// A name for a new mix that none has yet: "Mix 1", "Mix 2" and so on.
fn fresh_mix_name(set: &Set) -> String {
    (1..).map(|number| format!("Mix {number}")).find(|name| !set.mixes.iter().any(|mix| mix.name.eq_ignore_ascii_case(name))).unwrap_or_default()
}

/// How a crossing in the mixer is shown.
#[derive(Clone, Copy)]
enum Lit {
    In,
    Out,
    Muted,
}

/// The mixer: everything that makes sound down the side (your voice,
/// then each channel), and across the top where it goes: what you
/// hear, Mic out, and the Stream mix. Each crossing has its own level,
/// or a tick for whether it goes there at all. Nothing is drawn while
/// Breakerbox's own devices are off or there are no channels.
pub(super) fn mixer(ui: &mut egui::Ui, l: &Look, set: &mut Set, now: &Now) {
    if !set.channels_on || set.channels.is_empty() {
        return;
    }
    // The widths of the four columns.
    // (Narrower with the second mix on, so all of it fits the tile.)
    // Narrow columns only where the wide ones wouldn't all fit.
    let columns = 1 + usize::from(set.stream) + set.mixes.len();
    let wanted = 96.0 + 118.0 * columns as f32 + 40.0;
    let narrow = ui.available_width() - 38.0 < wanted;
    // The user's own mixes: each one's number, for the rows.
    let own: Vec<u32> = set.mixes.iter().map(|mix| mix.id).collect();
    let mut gone = None;
    let mut stream_gone = false;
    #[allow(non_snake_case)]
    let (NAME, least) = if narrow { (84.0, 76.0) } else { (96.0, 110.0) };
    // The columns share the card's whole width, up to a size that still reads as a column.
    let SEND = ((ui.available_width() - 46.0 - NAME - 16.0 * (columns as f32 + 1.0)) / columns as f32).floor().clamp(least, 230.0);
    let (short, bar) = if narrow { (SEND - 32.0, SEND - 8.0) } else { (SEND - 46.0, SEND - 14.0) };
    let high = ui.spacing().interact_size.y;
    let cell = |ui: &mut egui::Ui, wide: f32, inside: &mut dyn FnMut(&mut egui::Ui)| {
        ui.allocate_ui_with_layout(Vec2::new(wide, high), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(wide);
            inside(ui);
        });
    };
    // A crossing of a row and a mix, on a tile of its own: lit where the
    // row is in the mix, bare where it isn't, red where it is muted.
    let tile = |ui: &mut egui::Ui, wide: f32, lit: Lit, inside: &mut dyn FnMut(&mut egui::Ui)| {
        let behind = ui.painter().add(egui::Shape::Noop);
        let drawn = ui.allocate_ui_with_layout(Vec2::new(wide, high), Layout::left_to_right(Align::Center), |ui| {
            ui.set_width(wide);
            inside(ui);
        });
        let fill = match lit {
            Lit::In => l.raised.linear_multiply(0.6),
            Lit::Out => Color32::TRANSPARENT,
            Lit::Muted => Color32::from_rgba_unmultiplied(190, 60, 60, 80),
        };
        ui.painter().set(behind, egui::Shape::rect_filled(drawn.response.rect.expand2(Vec2::new(3.0, 3.0)), 8.0, fill));
    };
    let lit = |on: bool| if on { Lit::In } else { Lit::Out };
    // A tick for whether it goes there, and how loud beside it.
    let send = |ui: &mut egui::Ui, on: &mut bool, level: &mut u8, salt: (&str, usize)| {
        super::tick_box(ui, on, "");
        ui.spacing_mut().slider_width = short;
        let slider = ui.push_id(salt, |ui| ui.add_enabled(*on, egui::Slider::new(level, 0..=200).show_value(false))).inner;
        wheel_whole(ui, &slider, level, 5.0, 0, 200);
        slider.on_hover_text(format!("{level} %"));
    };
    let stream = set.stream;
    let live = now.own_running;
    show_tile(ui, l, |ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().floor().max(wanted.min(420.0)));
            ui.spacing_mut().item_spacing = Vec2::new(10.0, 12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Mixes").font(look::heading(l.text_size * 1.2)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !set.stream && ui.button("+  Stream mix").on_hover_text("A second microphone for OBS, with your voice, the soundboard and the channels you pick.").clicked() {
                        set.stream = true;
                    }
                    if ui.add_enabled(own.len() < MIXES_MOST, egui::Button::new("+  Add mix")).on_hover_text("Plays the channels you pick on the outputs you pick.").on_disabled_hover_text("You can have up to four mixes.").clicked() {
                        let name = fresh_mix_name(set);
                        set.add_mix(&name);
                    }
                });
            });
            // With every mix on it can be wider than its tile: it slides sideways then, and its bar stays in view.
            egui::ScrollArea::horizontal().id_salt("mixer").scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded).show(ui, |ui| {
            ui.vertical(|ui| {
            ui.horizontal(|ui| {
                cell(ui, NAME, &mut |_| {});
                cell(ui, SEND, &mut |ui| caption(ui, l, "MIC OUT"));
                if stream {
                    cell(ui, SEND, &mut |ui| {
                        staying_menu(ui, RichText::new("Stream mix").size(l.text_size * 0.86), |ui| {
                            ui.set_min_width(240.0);
                            ui.add(egui::Label::new(RichText::new("In OBS, add \"Stream mix (Breakerbox Hub)\" as an audio input.").color(l.dim)).wrap());
                            ui.separator();
                            if ui.button("Remove").clicked() {
                                stream_gone = true;
                                ui.close();
                            }
                        })
                        .on_hover_text("A second microphone for OBS. Click to see how to use it.");
                    });
                }
                // The user's own mixes: each name opens what it is called, where it plays and how loud; a right-click does too.
                let outs = &now.outs;
                for mix in set.mixes.iter_mut() {
                    cell(ui, SEND, &mut |ui| {
                        let title = if mix.outputs.is_empty() { mix.name.clone() } else { format!("{} · {}", mix.name, mix.outputs.len()) };
                        let (id, hint) = (mix.id, if mix.outputs.is_empty() { "Not playing anywhere yet. Click to choose where." } else { "Click to rename, choose outputs or remove." });
                        let inside = |ui: &mut egui::Ui| {
                            ui.set_min_width(220.0);
                            super::type_box(ui, egui::TextEdit::singleline(&mut mix.name).char_limit(20).hint_text(RichText::new("Name").weak()));
                            caption(ui, l, "PLAYS ON");
                            if outs.is_empty() {
                                ui.label(RichText::new("No outputs found.").color(l.dim));
                            }
                            for (id, name) in outs {
                                let mut on = mix.outputs.contains(id);
                                if super::tick_box(ui, &mut on, name.as_str()).changed() {
                                    mix.outputs.retain(|has| has != id);
                                    if on {
                                        mix.outputs.push(id.clone());
                                    }
                                }
                            }
                            caption(ui, l, "LEVEL");
                            let slider = ui.add(egui::Slider::new(&mut mix.level, 0..=200).suffix(" %"));
                            wheel_whole(ui, &slider, &mut mix.level, 5.0, 0, 200);
                            ui.separator();
                            if ui.button("Remove mix").clicked() {
                                gone = Some(mix.id);
                                ui.close();
                            }
                        };
                        ui.push_id(("mix", id), |ui| {
                            staying_menu(ui, RichText::new(title).size(l.text_size * 0.86), inside).on_hover_text(hint);
                        });
                    });
                }
            });
            // Your voice: heard by you only if asked, always in Mic out and the Stream mix.
            ui.horizontal(|ui| {
                cell(ui, NAME, &mut |ui| {
                    ui.label(RichText::new("Your voice").color(l.text));
                });
                let voice_lit = if set.muted { Lit::Muted } else { Lit::In };
                tile(ui, SEND, voice_lit, &mut |ui| {
                    let mut on = !set.muted;
                    if super::tick_box(ui, &mut on, "").changed() {
                        set.muted = !on;
                    }
                    level_slider(ui, l, if narrow { 46.0 } else { 78.0 }, &mut set.level, if now.running && !set.muted { now.mic_loud } else { 0.0 });
                });
                for _ in 0..usize::from(stream) {
                    cell(ui, SEND, &mut |ui| {
                        ui.label(RichText::new(if narrow { "Always" } else { "As in Mic out" }).color(l.dim));
                    });
                }
                for mix in &own {
                    let there = lit(place_in(&set.voice_in_mixes, *mix).0);
                    tile(ui, SEND, there, &mut |ui| {
                        let (mut on, mut level) = place_in(&set.voice_in_mixes, *mix);
                        send(ui, &mut on, &mut level, ("voice in mix", *mix as usize));
                        set_place(&mut set.voice_in_mixes, *mix, on, level);
                    });
                }
            });
            for (place, channel) in set.channels.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    cell(ui, NAME, &mut |ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                        mark(ui.painter(), dot.center(), color(l, channel.color), channel.icon);
                        ui.add(egui::Label::new(RichText::new(&channel.name).color(l.text)).truncate());
                    });
                    let to_mic = lit(channel.to_mic);
                    tile(ui, SEND, to_mic, &mut |ui| send(ui, &mut channel.to_mic, &mut channel.mic_level, ("to mic", place)));
                    if stream {
                        let to_stream = lit(!channel.off_stream);
                        tile(ui, SEND, to_stream, &mut |ui| {
                            let mut on = !channel.off_stream;
                            send(ui, &mut on, &mut channel.stream_level, ("to stream", place));
                            channel.off_stream = !on;
                        });
                    }
                    for mix in &own {
                        let there = lit(place_in(&channel.in_mixes, *mix).0);
                        tile(ui, SEND, there, &mut |ui| {
                            let (mut on, mut level) = place_in(&channel.in_mixes, *mix);
                            ui.push_id(("in mix", *mix), |ui| send(ui, &mut on, &mut level, ("row", place)));
                            set_place(&mut channel.in_mixes, *mix, on, level);
                        });
                    }
                });
            }
            // What comes of it: each mix's own level.
            ui.horizontal(|ui| {
                cell(ui, NAME, &mut |ui| {
                    ui.label(RichText::new("Level").color(l.dim));
                });
                cell(ui, SEND, &mut |ui| super::voice::meter(ui, l, bar, if now.running { now.out_loud } else { 0.0 }));
                if stream {
                    cell(ui, SEND, &mut |ui| super::voice::meter(ui, l, bar, if live { now.stream_loud } else { 0.0 }));
                }
                for mix in &own {
                    let loud = now.mix_loud.iter().find(|(id, _)| id == mix).map_or(0.0, |(_, loud)| *loud);
                    cell(ui, SEND, &mut |ui| super::voice::meter(ui, l, bar, if live { loud } else { 0.0 }));
                }
            });
            });
            });
        });
    });
    if stream_gone {
        set.stream = false;
    }
    if let Some(id) = gone {
        set.remove_mix(id);
    }
    // A name emptied while typing isn't kept that way.
    for mix in set.mixes.iter_mut().filter(|mix| mix.name.trim().is_empty()) {
        mix.name = format!("Mix {}", mix.id);
    }
    ui.add_space(14.0);
}

/// A volume in Windows the card was asked to set, from 0 to 1.
pub(super) enum Asked {
    /// A program's own, by its file's name.
    Program(String, f32),
}

/// A level just set by hand is shown as set for a moment, until what
/// Windows says has caught up: otherwise the handle would jump back
/// under the pointer. `known` is what Windows last said.
pub(super) fn settling(ui: &egui::Ui, id: egui::Id, known: f32) -> f32 {
    let set: Option<(f32, std::time::Instant)> = ui.data(|data| data.get_temp(id));
    set.filter(|(_, at)| at.elapsed() < std::time::Duration::from_secs(3)).map_or(known, |(level, _)| level)
}

/// The card. `new_name` is the name being typed for a new channel.
/// `renaming` is the channel being renamed, with the name being typed.
#[allow(clippy::too_many_arguments)] // The page's own things, each lent for the card to change.
pub(super) fn card(ui: &mut egui::Ui, l: &Look, set: &mut Set, now: &Now, new_name: &mut String, effects_of: &mut Option<usize>, renaming: &mut Option<(usize, String)>, asked: &mut Vec<Asked>) {
    show_tile(ui, l, |ui| {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width().floor());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                super::heading_icon(ui, l, super::HeadingIcon::Speaker);
                ui.label(RichText::new("Channels").font(look::heading(l.text_size * 1.2)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(now.usbip, |ui| super::voice::switch(ui, l, &mut set.channels_on));
                });
            });
            ui.label(RichText::new("Separate volume and effects for your game, voice chat, music and more.").color(l.dim));
            // Without the driver there is nothing to set up yet: the microphone's card says what to get.
            if !now.usbip {
                return;
            }
            // Only when there is something to do or wait for: which microphone to pick is said on the Mic out card.
            if set.channels_on && !now.own_running {
                ui.label(RichText::new("Starting…").color(l.dim));
            }
            if now.ears_breaks > 0 {
                ui.label(RichText::new(format!("Your sound has skipped {} time{}.", now.ears_breaks, if now.ears_breaks == 1 { "" } else { "s" })).color(l.dim)).on_hover_text("This happens when the PC is too busy to keep up.");
            }
            ui.add_space(4.0);
            let mut removed = None;
            let mut renamed: Option<(usize, String)> = None;
            // A program put on a channel, or taken off: (channel, program, on).
            let mut assigned: Option<(usize, String, bool)> = None;
            let rest_has_channel = set.channels.iter().any(|channel| channel.the_rest);
            for (place, channel) in set.channels.iter_mut().enumerate() {
                let block = ui.scope_builder(egui::UiBuilder::new().id_salt(("channel", place)).sense(Sense::click()), |ui| {
                    // A block a channel: its color, name and level, with its
                    // effects; under them the programs that play into it,
                    // each a chip. Its levels are set in the mixer.
                    egui::Frame::new().fill(l.background).stroke(egui::Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(l.control_radius)).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), Sense::hover());
                        mark(ui.painter(), dot.center(), color(l, channel.color), channel.icon);
                        match renaming.as_mut().filter(|(which, _)| *which == place) {
                            Some((_, typed)) => {
                                super::type_box(ui, egui::TextEdit::singleline(typed).desired_width(120.0).char_limit(24));
                                if ui.small_button("OK").clicked() {
                                    renamed = Some((place, typed.clone()));
                                }
                            }
                            None => {
                                ui.allocate_ui_with_layout(Vec2::new(150.0, ui.spacing().interact_size.y), Layout::left_to_right(Align::Center), |ui| ui.add(egui::Label::new(RichText::new(&channel.name).color(l.text)).truncate().selectable(false)));
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let on = channel.effects.iter().filter(|effect| effect.on).count();
                            if ui.button(if on == 0 { "Effects".to_string() } else { format!("Effects ({on})") }).clicked() {
                                *effects_of = Some(place);
                            }
                        });
                    });
                    // Its volume in what you hear (the mixer's "You hear"), with
                    // its sound moving behind the handle; as wide as the block allows.
                    ui.horizontal(|ui| {
                        let loud = if now.own_running && !channel.muted { now.channel_loud.get(place).copied().unwrap_or(0.0) } else { 0.0 };
                        level_slider(ui, l, (ui.available_width() - 130.0).clamp(120.0, 520.0).floor(), &mut channel.level, loud);
                        ui.add_sized([44.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(format!("{} %", channel.level)).color(l.dim)).halign(Align::RIGHT));
                        super::tick_box(ui, &mut channel.muted, "Mute");
                    });
                    // The apps that play into it: what is heard now, and the whole list a click away.
                    if let Some((program, on)) = super::apps::apps(ui, l, channel, now, color(l, channel.color), asked) {
                        assigned = Some((place, program, on));
                    }
                    // On the voice chat's channel: no echo for the people watching a share.
                    if channel.is_for_chat() || channel.out_of_shares {
                        ui.horizontal_wrapped(|ui| {
                            super::tick_box(ui, &mut channel.out_of_shares, "Keep out of screen shares").on_hover_text("When you share your whole screen with sound in Discord, people watching can hear their own voices echo. This stops that. They still hear your game and music.\n\nWhile this is on, only Breakerbox can play on your headphones or speakers, so every other app needs a channel. Set \"Everything else\" to cover the rest.");
                            ui.label(RichText::new("Stops people hearing themselves on your stream").color(l.dim));
                        });
                        if channel.out_of_shares && now.running {
                            if let Some(why) = &now.ears_note {
                                ui.label(RichText::new(format!("This output doesn't support that: {why}.")).color(l.second));
                            } else if !rest_has_channel {
                                ui.label(RichText::new("Apps with no channel are silent while this is on. Choose a channel for \"Everything else\" below.").color(l.second));
                            }
                        }
                    }
                    });
                });
                // A right-click anywhere on it: its name, its look, and how games start on it.
                staying_context(&block.response, |ui| {
                    if ui.button("Rename").clicked() {
                        *renaming = Some((place, channel.name.clone()));
                        ui.close();
                    }
                    if ui.button("Remove").clicked() {
                        removed = Some(place);
                        ui.close();
                    }
                    if channel.is_for_games() {
                        let mut lowered = !channel.games_start_full;
                        if super::tick_box(ui, &mut lowered, format!("Start new games at {} %", channel.games_start_at)).on_hover_text("New games start at this volume the first time they play. You can change each game's volume any time.").changed() {
                            channel.games_start_full = !lowered;
                        }
                        ui.spacing_mut().slider_width = 150.0;
                        let slider = ui.add_enabled(lowered, egui::Slider::new(&mut channel.games_start_at, 5..=100).step_by(5.0).show_value(false));
                        wheel_whole(ui, &slider, &mut channel.games_start_at, 5.0, 5, 100);
                    }
                    // Its color: one of six.
                    ui.horizontal(|ui| {
                        for which in 0..COLORS {
                            let (spot, response) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                            ui.painter().circle_filled(spot.center(), if channel.color == which { 8.0 } else { 6.0 }, color(l, which));
                            if response.clicked() {
                                channel.color = which;
                                ui.close();
                            }
                        }
                    });
                    // Its picture: a dot, or one of five.
                    ui.horizontal(|ui| {
                        for which in 0..ICONS {
                            let (spot, response) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                            mark(ui.painter(), spot.center(), if channel.icon == which { color(l, channel.color) } else { l.dim }, which);
                            if response.clicked() {
                                channel.icon = which;
                                ui.close();
                            }
                        }
                    });
                });
            }
            if let Some((place, program, on)) = assigned {
                assign(&mut set.channels, place, &program, on);
            }
            // A name that is taken stays in its box to be changed.
            if let Some((place, name)) = renamed
                && (set.channels.get(place).is_some_and(|channel| channel.name == name.trim()) || rename(&mut set.channels, place, &name))
            {
                *renaming = None;
            }
            if let Some(place) = removed {
                set.channels.remove(place);
                *renaming = None;
            }
            set.share_as_chosen();
            if set.channels.is_empty() {
                ui.label(RichText::new("No channels yet. Add one for each kind of sound, like your game or music.").color(l.dim));
            }
            if !set.channels.is_empty() {
                // The channel for every program that has none of its own.
                ui.horizontal(|ui| {
                    ui.add_sized([120.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new("Everything else").color(l.text)).halign(Align::LEFT));
                    let chosen = set.channels.iter().find(|channel| channel.the_rest).map_or("Stays on your usual output".to_string(), |channel| format!("Plays into {}", channel.name));
                    let mut pick: Option<Option<usize>> = None;
                    egui::ComboBox::from_id_salt("everything else").selected_text(chosen).width(300.0).show_ui(ui, |ui| {
                        if ui.selectable_label(!set.channels.iter().any(|channel| channel.the_rest), "Stays on your usual output").clicked() {
                            pick = Some(None);
                        }
                        for (place, channel) in set.channels.iter().enumerate() {
                            if ui.selectable_label(channel.the_rest, format!("Plays into {}", channel.name)).clicked() {
                                pick = Some(Some(place));
                            }
                        }
                    });
                    if let Some(pick) = pick {
                        for (place, channel) in set.channels.iter_mut().enumerate() {
                            channel.the_rest = pick == Some(place);
                        }
                    }
                })
                .response
                .on_hover_text("Where apps without a channel play. Windows' own sounds stay on your usual output.");
            }
            // A new channel: one of the usual names with a click, or any name typed.
            ui.horizontal_wrapped(|ui| {
                for name in USUAL.iter().filter(|name| !name_taken(&set.channels, name)).copied().collect::<Vec<_>>() {
                    if ui.button(format!("+ {name}")).clicked() {
                        set.channels.push(Channel { color: set.channels.len() as u8 % COLORS, ..Channel::new(name) });
                    }
                }
            });
            ui.horizontal(|ui| {
                super::type_box(ui, egui::TextEdit::singleline(new_name).hint_text(RichText::new("Channel name").weak()).desired_width(160.0).char_limit(24));
                if ui.add_enabled(!name_taken(&set.channels, new_name), egui::Button::new("Add channel")).clicked() {
                    set.channels.push(Channel { color: set.channels.len() as u8 % COLORS, ..Channel::new(new_name) });
                    new_name.clear();
                }
            });
            if !set.channels.is_empty() {
                let first = &set.channels[0].name;
                ui.label(RichText::new(format!("Channels also show up as speakers in Windows, so you can pick \"{first}\" in an app's own sound settings.")).color(l.dim));
            }
        });
    });
}

/// A sound drawn out: how long it is in seconds, and how tall each column of its picture is (0 to 1).
type Drawn = std::sync::Arc<(f32, Vec<f32>)>;

/// The loudest moment in each of `columns` equal stretches of a sound
/// (left and right values in turn): its picture, one line a column.
fn peaks(sound: &[f32], columns: usize) -> Vec<f32> {
    let frames = sound.len() / 2;
    (0..columns)
        .map(|column| {
            let (from, to) = (column * frames / columns.max(1), ((column + 1) * frames / columns.max(1)).min(frames));
            sound[from * 2..to * 2].iter().fold(0.0f32, |loudest, value| loudest.max(value.abs())).min(1.0)
        })
        .collect()
}

#[cfg(test)]
mod drawn_tests {
    #[test]
    fn a_sounds_picture_is_its_loudest_moment_in_each_column() {
        // Four frames: quiet, loud on the right side only, silent, too loud.
        let sound = [0.1, -0.1, 0.0, -0.8, 0.0, 0.0, 3.0, 0.0];
        assert_eq!(super::peaks(&sound, 4), [0.1, 0.8, 0.0, 1.0]);
        assert_eq!(super::peaks(&sound, 2), [0.8, 1.0]);
        // More columns than frames, and no sound at all: nothing breaks.
        assert_eq!(super::peaks(&sound, 8).len(), 8);
        assert_eq!(super::peaks(&[], 3), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_tiles_picture_is_the_middle_square_made_small() {
        // Four dots wide and two high, each dot numbered in its first value.
        let rgba: Vec<u8> = (0..8u8).flat_map(|dot| [dot, 0, 0, 255]).collect();
        let (side, dots) = super::squared(&rgba, 4, 2, 96).expect("a square");
        assert_eq!((side, dots.as_chunks::<4>().0.iter().map(|dot| dot[0]).collect::<Vec<_>>()), (2, vec![1, 2, 5, 6]));
        // Shrunk to one dot: the square's first.
        assert_eq!(super::squared(&rgba, 4, 2, 1).map(|(side, dots)| (side, dots[0])), Some((1, 1)));
        // Nothing to show, or too little of it.
        assert_eq!(super::squared(&rgba, 0, 2, 96), None);
        assert_eq!(super::squared(&rgba[..8], 4, 2, 96), None);
    }
}

/// A tile's picture once it has been read, or that it couldn't be.
#[derive(Clone)]
struct Pictured(Option<egui::TextureHandle>);

/// A PNG or JPEG file as a small square picture for a tile: the middle
/// of it, at most 96 dots a side. `None` if it can't be read.
pub(super) fn tile_picture(file: &std::path::Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(file).ok()?;
    // Red, green, blue and see-through for every dot, with how wide and high.
    let (rgba, wide, high) = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        decoder.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut reader = decoder.read_info().ok()?;
        let mut dots = vec![0u8; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut dots).ok()?;
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => dots[..info.buffer_size()].to_vec(),
            png::ColorType::GrayscaleAlpha => dots[..info.buffer_size()].as_chunks::<2>().0.iter().flat_map(|dot| [dot[0], dot[0], dot[0], dot[1]]).collect(),
            _ => return None,
        };
        (rgba, info.width as usize, info.height as usize)
    } else {
        let options = zune_core::options::DecoderOptions::default().jpeg_set_out_colorspace(zune_core::colorspace::ColorSpace::RGBA);
        let mut decoder = zune_jpeg::JpegDecoder::new_with_options(zune_core::bytestream::ZCursor::new(&bytes), options);
        let rgba = decoder.decode().ok()?;
        let (wide, high) = decoder.dimensions()?;
        (rgba, wide, high)
    };
    squared(&rgba, wide, high, 96).map(|(side, dots)| egui::ColorImage::from_rgba_unmultiplied([side, side], &dots))
}

/// The middle square of a picture (four values a dot), shrunk to at
/// most `most` dots a side by taking the nearest dot.
fn squared(rgba: &[u8], wide: usize, high: usize, most: usize) -> Option<(usize, Vec<u8>)> {
    if wide == 0 || high == 0 || rgba.len() < wide * high * 4 {
        return None;
    }
    let part = wide.min(high);
    let (left, top, side) = ((wide - part) / 2, (high - part) / 2, part.min(most.max(1)));
    let mut dots = Vec::with_capacity(side * side * 4);
    for row in 0..side {
        for column in 0..side {
            let from = ((top + row * part / side) * wide + left + column * part / side) * 4;
            dots.extend_from_slice(&rgba[from..from + 4]);
        }
    }
    Some((side, dots))
}

/// What the soundboard was asked to do this frame.
#[derive(Default)]
pub(super) struct BoardDid {
    pub play: Option<usize>,
    pub stop: bool,
}

/// The soundboard: the user's categories across the top, and under
/// them each sound as a tile. A click plays it; a right-click has
/// everything about it (name, level, what a press does, trim,
/// category, color and picture, remove).
pub(super) fn soundboard(ui: &mut egui::Ui, l: &Look, set: &mut Set, now: &Now) -> BoardDid {
    use crate::micout::{ClipSet, Press, add_category, clip_name, remove_category, rename_category};
    let mut did = BoardDid::default();
    let id = ui.id().with("soundboard");
    // The category being shown; none is all of them.
    let mut showing: Option<String> = ui.data(|data| data.get_temp::<Option<String>>(id)).flatten().filter(|name| set.clip_categories.contains(name));
    // A sound asked for, with the empty pad after the last one.
    let mut adding = false;
    ui.horizontal(|ui| {
        super::heading_icon(ui, l, super::HeadingIcon::Pads);
        ui.label(RichText::new("Soundboard").font(look::heading(l.text_size * 1.2)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(now.playing > 0, egui::Button::new("Stop")).clicked() {
                did.stop = true;
            }
        });
    });
    ui.add_space(4.0);
    // The categories.
    let (mut renamed, mut gone): (Option<(usize, String)>, Option<usize>) = (None, None);
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(showing.is_none(), "All").clicked() {
            showing = None;
        }
        for (place, name) in set.clip_categories.iter().enumerate() {
            let chip = ui.selectable_label(showing.as_ref() == Some(name), name).on_hover_text("Right-click to rename or remove this category.");
            if chip.clicked() {
                showing = Some(name.clone());
            }
            let mut menu = |ui: &mut egui::Ui| {
                let typing = id.with(("rename category", place));
                let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_else(|| name.clone());
                ui.horizontal(|ui| {
                    super::type_box(ui, egui::TextEdit::singleline(&mut typed).desired_width(140.0).char_limit(24));
                    if ui.button("Rename").clicked() {
                        renamed = Some((place, typed.clone()));
                        ui.close();
                    }
                });
                ui.data_mut(|data| data.insert_temp(typing, typed));
                if ui.button("Remove").on_hover_text("Its sounds are kept.").clicked() {
                    gone = Some(place);
                    ui.close();
                }
            };
            staying_context(&chip, &mut menu);
        }
        let mut added = None;
        staying_menu(ui, "+ Category", |ui| {
            let typing = id.with("new category");
            let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_default();
            ui.horizontal(|ui| {
                let field = super::type_box(ui, egui::TextEdit::singleline(&mut typed).hint_text(RichText::new("Name").weak()).desired_width(140.0).char_limit(24));
                let entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.button("Add").clicked() || entered {
                    added = Some(std::mem::take(&mut typed));
                    ui.close();
                }
            });
            ui.data_mut(|data| data.insert_temp(typing, typed));
        });
        if let Some(name) = added
            && let Some(kept) = add_category(set, &name)
        {
            showing = Some(kept);
        }
    });
    if let Some((place, typed)) = renamed {
        let was = set.clip_categories.get(place).cloned();
        if rename_category(set, place, &typed) && showing == was {
            showing = set.clip_categories.get(place).cloned();
        }
    }
    if let Some(place) = gone {
        remove_category(set, place);
        showing = showing.filter(|name| set.clip_categories.contains(name));
    }
    ui.add_space(6.0);
    // The sounds.
    let categories = set.clip_categories.clone();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut removed = None;
    let mut shown = 0;
    // The pads share each row's whole width, as many as fit at a size that reads well.
    let room = ui.available_width().floor();
    let across = ((room + 10.0) / 200.0).floor().max(1.0);
    let pad = Vec2::new(((room + 10.0) / across - 10.0).floor(), 84.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
        for (place, clip) in set.clips.iter_mut().enumerate() {
            if showing.as_ref().is_some_and(|name| *name != clip.category) {
                continue;
            }
            shown += 1;
            let (tile, response) = ui.allocate_exact_size(pad, Sense::click());
            let tile = egui::Rect::from_min_size(tile.min.round(), tile.size());
            let tint = color(l, clip.color);
            let fill = if response.hovered() && now.running { l.raised } else { l.background };
            ui.painter().rect_filled(tile, look::radius(l.control_radius), fill);
            ui.painter().rect_filled(egui::Rect::from_min_size(tile.min, Vec2::new(4.0, tile.height())), look::radius(2.0), if now.running { tint } else { l.dim });
            // Its own picture where it has one (read once and kept), or its small mark.
            let shown = clip.picture.as_ref().and_then(|file| {
                let kept = id.with(("tile picture", file));
                let has: Option<Pictured> = ui.data(|data| data.get_temp(kept));
                has.unwrap_or_else(|| {
                    let made = Pictured(tile_picture(file).map(|picture| ui.ctx().load_texture("soundboard tile", picture, egui::TextureOptions::LINEAR)));
                    ui.data_mut(|data| data.insert_temp(kept, made.clone()));
                    made
                })
                .0
            });
            let words = ui.painter().with_clip_rect(tile.shrink2(Vec2::new(8.0, 0.0)));
            let name_at = match &shown {
                Some(picture) => {
                    let square = egui::Rect::from_min_size(tile.min + Vec2::new(12.0, 8.0), Vec2::splat(28.0));
                    egui::Image::new(picture).corner_radius(look::radius(6.0)).tint(if now.running { Color32::WHITE } else { Color32::GRAY }).paint_at(ui, square);
                    48.0
                }
                None => {
                    mark(ui.painter(), tile.min + Vec2::new(24.0, 20.0), if now.running { tint } else { l.dim }, clip.icon);
                    42.0
                }
            };
            words.text(tile.min + Vec2::new(name_at, 11.0), egui::Align2::LEFT_TOP, &clip.name, font.clone(), if now.running { l.text } else { l.dim });
            let under = match (clip.shortcut, clip.press, clip.shaped()) {
                // Its shortcut, where it has one: what is wanted at a glance.
                (Some(shortcut), _, _) if now.keys_refused.contains(&place) => format!("{} taken", shortcut.name()),
                (Some(shortcut), _, _) => format!("{} % · {}", clip.level, shortcut.name()),
                (None, Press::Overlap, false) => format!("{} %", clip.level),
                (None, press, false) => format!("{} % · {}", clip.level, press.name()),
                (None, press, true) => format!("{} % · {} · trimmed", clip.level, press.name()),
            };
            words.text(tile.min + Vec2::new(14.0, 54.0), egui::Align2::LEFT_TOP, under, font.clone(), l.dim);
            // While it plays, a line along the bottom fills with how far through it is.
            if let Some(through) = now.playing_at.iter().filter(|(has, _)| *has == place).map(|(_, through)| *through).reduce(f32::max) {
                let line = egui::Rect::from_min_size(egui::pos2(tile.left() + 4.0, tile.bottom() - 4.0), Vec2::new(((tile.width() - 4.0) * through).round(), 4.0));
                ui.painter().rect_filled(line, look::radius(2.0), tint);
                super::lively(ui.ctx(), std::time::Duration::from_millis(33));
            }
            if response.clicked() && now.running {
                did.play = Some(place);
            }
            let response = response.on_hover_text(if now.running { "Click to play. Right-click for settings." } else { "Turn on your microphone to play sounds. Right-click for settings." });
            let mut settings = |ui: &mut egui::Ui| {
                ui.set_min_width(240.0);
                super::type_box(ui, egui::TextEdit::singleline(&mut clip.name).desired_width(220.0).char_limit(40));
                ui.horizontal(|ui| {
                    ui.label("Level");
                    ui.spacing_mut().slider_width = 130.0;
                    let slider = ui.add(egui::Slider::new(&mut clip.level, 0..=200).suffix(" %"));
                    wheel_whole(ui, &slider, &mut clip.level, 5.0, 0, 200);
                });
                ui.menu_button(format!("Pressed again: {}", clip.press.name()), |ui| {
                    for press in Press::all() {
                        if ui.selectable_label(clip.press == press, press.name()).on_hover_text(press.says()).clicked() {
                            clip.press = press;
                            ui.close();
                        }
                    }
                });
                // The part of it that plays, and its fades.
                ui.menu_button(if clip.shaped() { "Trim •" } else { "Trim" }, |ui| {
                    ui.set_min_width(230.0);
                    // The sound drawn out: drag on it to set where it starts and ends.
                    let kept = id.with(("drawn", &clip.path));
                    let drawn: Option<Drawn> = ui.data(|data| data.get_temp(kept)).or_else(|| {
                        // One that can't be read is remembered as empty, so it isn't read again at every draw.
                        let sound = std::fs::read(&clip.path).ok().and_then(|bytes| breakerbox_audio::mix::Clip::from_file(&bytes).ok());
                        let made: Drawn = std::sync::Arc::new(sound.map_or((0.0, Vec::new()), |sound| (sound.seconds(), peaks(&sound.0, 230))));
                        ui.data_mut(|data| data.insert_temp(kept, made.clone()));
                        Some(made)
                    });
                    match drawn {
                        Some(drawn) if drawn.0 > 0.0 => {
                            let (whole, heights) = (drawn.0, &drawn.1);
                            let (area, dragged) = ui.allocate_exact_size(Vec2::new(230.0, 56.0), Sense::click_and_drag());
                            let area = egui::Rect::from_min_size(area.min.round(), area.size());
                            ui.painter().rect_filled(area, look::radius(6.0), l.background);
                            let (from, to) = (clip.start_ms as f32 / 1000.0, if clip.end_ms == 0 { whole } else { (clip.end_ms as f32 / 1000.0).min(whole) });
                            for (column, height) in heights.iter().enumerate() {
                                let at = (column as f32 + 0.5) / heights.len() as f32 * whole;
                                let x = area.left() + column as f32 + 0.5;
                                let half = (height.sqrt() * 24.0).max(0.5);
                                ui.painter().line_segment([egui::pos2(x, area.center().y - half), egui::pos2(x, area.center().y + half)], egui::Stroke::new(1.0_f32, if at >= from && at <= to { color(l, clip.color) } else { l.dim.gamma_multiply(0.5) }));
                            }
                            // Whichever end is nearer the pointer follows it.
                            if let Some(pointer) = dragged.interact_pointer_pos() {
                                let at = ((pointer.x - area.left()) / area.width()).clamp(0.0, 1.0) * whole;
                                if (at - from).abs() <= (at - to).abs() {
                                    clip.start_ms = (at.min(to - 0.05).max(0.0) * 1000.0).round() as u32;
                                } else {
                                    let end = at.max(from + 0.05);
                                    clip.end_ms = if end >= whole - 0.01 { 0 } else { (end * 1000.0).round() as u32 };
                                }
                            }
                            ui.label(RichText::new(format!("{whole:.2} s long. Drag on the picture to set the start and the end.")).color(l.dim));
                        }
                        _ => {
                            ui.label(RichText::new("This file couldn't be read.").color(l.dim));
                        }
                    }
                    let seconds = |ui: &mut egui::Ui, name: &str, ms: &mut u32, most: f32, hint: &str| {
                        let mut value = *ms as f32 / 1000.0;
                        ui.horizontal(|ui| {
                            ui.label(name);
                            if ui.add(egui::DragValue::new(&mut value).range(0.0..=most).speed(0.02).fixed_decimals(2).suffix(" s")).on_hover_text(hint).changed() {
                                *ms = (value * 1000.0).round() as u32;
                            }
                        });
                    };
                    seconds(ui, "Starts at", &mut clip.start_ms, 600.0, "Where the sound starts.");
                    seconds(ui, "Ends at", &mut clip.end_ms, 600.0, "Where the sound stops. 0 plays to the end.");
                    seconds(ui, "Fade in", &mut clip.fade_in_ms, 10.0, "How long the sound takes to reach full volume.");
                    seconds(ui, "Fade out", &mut clip.fade_out_ms, 10.0, "How long the sound takes to fade out at the end.");
                    if clip.shaped() && ui.button("Play the whole sound").clicked() {
                        (clip.start_ms, clip.end_ms, clip.fade_in_ms, clip.fade_out_ms) = (0, 0, 0, 0);
                    }
                });
                if !categories.is_empty() {
                    ui.menu_button(if clip.category.is_empty() { "Category".to_string() } else { format!("Category: {}", clip.category) }, |ui| {
                        if ui.selectable_label(clip.category.is_empty(), "None").clicked() {
                            clip.category.clear();
                            ui.close();
                        }
                        for name in &categories {
                            if ui.selectable_label(clip.category == *name, name).clicked() {
                                clip.category = name.clone();
                                ui.close();
                            }
                        }
                    });
                }
                // The keys that play it from any program.
                let catching = id.with("shortcut being set");
                let caught: Option<usize> = ui.data(|data| data.get_temp(catching));
                if caught == Some(place) {
                    ui.label(RichText::new("Press the keys now: Ctrl or Alt with a letter or number, or an F key. Press Esc to cancel.").color(l.second));
                    // The first key pressed with what is held, if it can be a shortcut.
                    let pressed = ui.input(|input| {
                        input.events.iter().find_map(|event| match event {
                            egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                            _ => None,
                        })
                    });
                    if let Some((key, held)) = pressed {
                        if key == egui::Key::Escape {
                            ui.data_mut(|data| data.remove::<usize>(catching));
                        } else if let Some(shortcut) = crate::hotkeys::Shortcut::from_name(key.name(), held.ctrl, held.alt, held.shift) {
                            clip.shortcut = Some(shortcut);
                            ui.data_mut(|data| data.remove::<usize>(catching));
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui.button(clip.shortcut.map_or("Set a shortcut".to_string(), |shortcut| format!("Shortcut: {}", shortcut.name()))).on_hover_text("Plays this sound from any app or game while your microphone is on.").clicked() {
                            ui.data_mut(|data| data.insert_temp(catching, place));
                        }
                        if clip.shortcut.is_some() && ui.button("Clear").clicked() {
                            clip.shortcut = None;
                        }
                    });
                    if now.keys_refused.contains(&place) {
                        ui.label(RichText::new("Those keys are already in use. Try others.").color(l.second));
                    }
                }
                // Its color and its picture, as a channel's.
                ui.horizontal(|ui| {
                    for which in 0..COLORS {
                        let (spot, picked) = ui.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
                        ui.painter().circle_filled(spot.center(), if clip.color == which { 8.0 } else { 6.0 }, color(l, which));
                        if picked.clicked() {
                            clip.color = which;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    for which in 0..ICONS {
                        let (spot, picked) = ui.allocate_exact_size(Vec2::new(22.0, 20.0), Sense::click());
                        mark(ui.painter(), spot.center(), if clip.icon == which { tint } else { l.dim }, which);
                        if picked.clicked() {
                            clip.icon = which;
                        }
                    }
                });
                // A picture of the user's own on the tile.
                ui.horizontal(|ui| {
                    if ui.button(if clip.picture.is_some() { "Change picture…" } else { "Picture…" }).on_hover_text("Shows your own picture on the tile (PNG or JPEG).").clicked()
                        && let Some(file) = crate::platform::pick_file("Pictures", "png;*.jpg;*.jpeg")
                    {
                        clip.picture = Some(file);
                    }
                    if clip.picture.is_some() && ui.button("No picture").clicked() {
                        clip.picture = None;
                    }
                });
                ui.separator();
                if ui.button("Remove").clicked() {
                    removed = Some(place);
                    ui.close();
                }
            };
            staying_context(&response, &mut settings);
        }
        // An empty pad after the last one: the next sound goes here.
        let (empty, response) = ui.allocate_exact_size(pad, Sense::click());
        let empty = egui::Rect::from_min_size(empty.min.round(), empty.size());
        ui.painter().rect_stroke(empty.shrink(0.5), look::radius(l.control_radius), egui::Stroke::new(1.0_f32, if response.hovered() { l.accent } else { l.raised }), egui::StrokeKind::Inside);
        ui.painter().text(empty.center().round(), egui::Align2::CENTER_CENTER, "+  Add a sound", egui::TextStyle::Body.resolve(ui.style()), if response.hovered() { l.text } else { l.dim });
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            adding = true;
        }
    });
    if let Some(place) = removed {
        set.clips.remove(place);
    }
    if adding && let Some(path) = crate::platform::pick_file("Sounds", "wav;*.mp3;*.ogg;*.flac") {
        set.clips.push(ClipSet { name: clip_name(&path), path, category: showing.clone().unwrap_or_default(), ..ClipSet::plain() });
    }
    let says = if set.clips.is_empty() {
        "Add sound files (WAV, MP3, OGG or FLAC). Other people hear them through your microphone."
    } else if shown == 0 {
        "Nothing here yet. Add a sound, or right-click one under All to move it here."
    } else if !now.running {
        "Turn on your microphone to play sounds."
    } else {
        "Click a sound to play. Other people hear the sound through your microphone. Right-click for settings."
    };
    ui.label(RichText::new(says).color(l.dim));
    did
}
