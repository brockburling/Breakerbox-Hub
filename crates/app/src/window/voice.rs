//! The microphone's own panel, opened from the Sound page: a picture of
//! it with its level, a sound check, and the chain of effects on the
//! voice, each with a switch, its own settings a click away, and
//! "Add effect".

use super::{HOT, caption};
use crate::micout::{CHECK_SECONDS, Check, Now, Set};
use breakerbox_audio::effects::{Bell, Effect, Sibilance, What};
use breakerbox_look::{self as look, Look};
use eframe::egui::{self, Align, Align2, Color32, FontId, Layout, Margin, RichText, Sense, Stroke, Vec2, pos2};

/// The panel while it is open: which effect's own settings are showing,
/// if any (by its place in the chain).
#[derive(Default)]
pub(super) struct Open {
    pub customizing: Option<usize>,
    /// The name being typed for an EQ preset of the user's own.
    pub preset_name: String,
}

/// How many EQ presets of the user's own are kept.
const SAVED_MOST: usize = 24;

/// How things stand for a chain of effects right now: whether sound is
/// flowing, how loud it comes in, how much each effect is turning it
/// down, and why voice cleanup can't run if it can't.
pub(super) struct Live<'a> {
    pub running: bool,
    pub in_loud: f32,
    pub reduced: &'a [f32],
    pub problem: Option<&'a String>,
    /// How loud the sound is in each band as it comes in (empty when that isn't known).
    pub bands: &'a [f32],
}

/// A channel's effects, in a panel of their own over the page. Says
/// true when it was closed.
pub(super) fn show_channel(ctx: &egui::Context, l: &Look, name: &str, effects: &mut Vec<Effect>, saved: &mut Vec<(String, What)>, live: &Live, open: &mut Open) -> bool {
    let mut close = false;
    let frame = egui::Frame::new().fill(l.surface).corner_radius(look::radius(l.panel_radius)).inner_margin(Margin::same(22)).stroke(Stroke::new(1.0_f32, l.raised));
    let wide = (ctx.content_rect().width() - 80.0).clamp(420.0, 600.0).round();
    let modal = egui::Modal::new(egui::Id::new("channel panel")).frame(frame).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
        ui.set_width(wide);
        ui.set_min_height(380.0);
        ui.spacing_mut().item_spacing.y = 10.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).font(look::heading(l.text_size * 1.3)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    close = true;
                }
            });
        });
        ui.add_space(4.0);
        match open.customizing.filter(|place| *place < effects.len()) {
            Some(place) => {
                let reduced = live.reduced.get(place).copied().unwrap_or(0.0);
                if customize(ui, l, &mut effects[place], live, reduced, saved, &mut open.preset_name) {
                    open.customizing = None;
                }
            }
            None => chain(ui, l, effects, live, open),
        }
        if live.running {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        }
    });
    close || modal.should_close()
}

/// An on and off switch that slides.
pub(super) fn switch(ui: &mut egui::Ui, l: &Look, on: &mut bool) -> egui::Response {
    let (area, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let how = ui.ctx().animate_bool_with_time(response.id, *on, 0.12);
    ui.painter().rect_filled(area, look::radius(11.0), l.raised.lerp_to_gamma(l.accent, how));
    let at = pos2(area.left() + 11.0 + (area.width() - 22.0) * how, area.center().y);
    // The knob, growing a touch under the pointer.
    let over = ui.ctx().animate_bool_with_time(response.id.with("over"), response.hovered(), 0.12);
    ui.painter().circle_filled(at, 7.5 + 0.8 * over, l.dim.lerp_to_gamma(Color32::WHITE, how));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A level bar. `loud` is 0 to 1.
pub(super) fn meter(ui: &mut egui::Ui, l: &Look, wide: f32, loud: f32) {
    let (bar, _) = ui.allocate_exact_size(Vec2::new(wide.round(), 8.0), Sense::hover());
    ui.painter().rect_filled(bar, look::radius(4.0), l.raised);
    // Shown the way loudness is heard: quiet sound still moves the bar.
    let lit = egui::Rect::from_min_size(bar.min, Vec2::new((bar.width() * loud.clamp(0.0, 1.0).sqrt()).round(), bar.height()));
    if lit.width() >= 2.0 {
        ui.painter().add(look::bright_bar(lit, if loud > 0.95 { HOT } else { l.accent }, ui.ctx().pixels_per_point()));
    }
}

fn db_of(loud: f32) -> f32 {
    20.0 * loud.max(1e-6).log10()
}

/// A frequency as it is said: "150 Hz", "3.5 kHz".
pub(super) fn hz_text(hz: f32) -> String {
    if hz >= 1000.0 { format!("{:.1} kHz", hz / 1000.0).replace(".0 kHz", " kHz") } else { format!("{hz:.0} Hz") }
}

/// What an effect is doing right now, in a few words, when it has
/// something to say.
fn doing(what: &What, reduced: f32) -> Option<String> {
    match what {
        What::Gate { .. } if reduced > 20.0 => Some("Closed".to_string()),
        What::Gate { .. } => Some("Open".to_string()),
        What::DeEsser { .. } | What::Compressor { .. } | What::Limiter { .. } if reduced >= 0.5 => Some(format!("−{reduced:.0} dB")),
        _ => None,
    }
}

/// The names of the effects that are on, for the Sound page: "Voice
/// cleanup, Noise gate", or "None on".
/// Where a plugin's screen opens: just inside Breakerbox's own window, in dots on the whole desktop.
fn beside_window(ctx: &egui::Context) -> (i32, i32) {
    let (window, scale) = ctx.input(|input| (input.viewport().outer_rect, input.viewport().native_pixels_per_point.unwrap_or(1.0)));
    window.map_or((120, 120), |window| (((window.left() + 60.0) * scale) as i32, ((window.top() + 60.0) * scale) as i32))
}

/// Effects copied from a chain, for pasting into another, and every
/// chain there is by name (the voice's and each channel's), for
/// bringing one's effects into another.
static COPIED: std::sync::Mutex<Vec<Effect>> = std::sync::Mutex::new(Vec::new());
static KNOWN: std::sync::Mutex<Vec<(String, Vec<Effect>)>> = std::sync::Mutex::new(Vec::new());

/// Says which chains there are, so one can be brought into another.
pub(super) fn know(chains: Vec<(String, Vec<Effect>)>) {
    *KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = chains;
}

/// Brings effects into a chain: one of a kind the chain already has
/// takes that one's place, settings and switch; any other is added at
/// the end. A plugin's settings live with the plugin, not in the
/// chain: the same plugin already in the chain is given the copied
/// one's settings, and otherwise a new one is added and given them.
fn bring(into: &mut Vec<Effect>, from: &[Effect]) {
    for effect in from {
        let mut effect = effect.clone();
        if let What::Plugin { id, file, .. } = &mut effect.what {
            let source = *id;
            let same = into.iter().find_map(|has| match &has.what {
                What::Plugin { id, file: theirs, .. } if theirs == file && *id != source => Some(*id),
                _ => None,
            });
            match same {
                Some(there) => crate::plugins::copy_settings(source, there),
                None => {
                    *id = crate::plugins::fresh(into);
                    crate::plugins::copy_settings(source, *id);
                    into.push(effect);
                }
            }
            continue;
        }
        match into.iter_mut().find(|has| has.what.same_kind(&effect.what)) {
            Some(has) => *has = effect,
            None => into.push(effect),
        }
    }
}

/// What an effect does to the sound, for telling when two do the same.
/// A plugin is known only by its name, so only well-worn words are gone by.
fn does(what: &What) -> Option<&'static str> {
    Some(match what {
        What::VoiceCleanup { .. } => "remove background noise",
        What::Gate { .. } => "shut out quiet sound",
        What::DeEsser { .. } => "soften harsh s sounds",
        What::Eq { .. } => "shape the tone",
        What::Compressor { .. } => "even out loud and soft",
        What::Limiter { .. } => "hold the loudest peaks down",
        What::LowCut { .. } => return None,
        What::Plugin { name, .. } => {
            let name = name.to_lowercase();
            let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
            if has(&["de-ess", "deess", "de ess", "sibil"]) {
                "soften harsh s sounds"
            } else if has(&["eq", "nova", "equal", "tone"]) {
                "shape the tone"
            } else if has(&["comp", "kotelnikov", "leveler", "leveller"]) {
                "even out loud and soft"
            } else if has(&["limit"]) {
                "hold the loudest peaks down"
            } else if has(&["gate"]) {
                "shut out quiet sound"
            } else if has(&["noise", "denois", "clear", "rnn"]) {
                "remove background noise"
            } else {
                return None;
            }
        }
    })
}

/// A line for each pair of effects that are both on and do the same
/// thing to the sound: fine if meant, easy to do by accident.
pub(super) fn overlaps(effects: &[Effect]) -> Vec<String> {
    let on: Vec<(&str, &'static str)> = effects.iter().filter(|effect| effect.on).filter_map(|effect| Some((effect.what.title(), does(&effect.what)?))).collect();
    let mut says = Vec::new();
    for (place, (name, job)) in on.iter().enumerate() {
        if let Some((other, _)) = on[place + 1..].iter().find(|(_, others)| others == job) {
            let line = if name == other { format!("Two of {name} are on: both {job}.") } else { format!("{name} and {other} both {job}.") };
            if !says.contains(&line) {
                says.push(line);
            }
        }
    }
    says
}

/// What to say beside a plugin in a chain, and whether it is a problem.
fn plugin_says(status: Option<crate::plugins::Status>) -> Option<(String, bool)> {
    let status = status?;
    match status.problem {
        Some(why) => Some((why, true)),
        None if status.loading => Some(("Loading".to_string(), false)),
        None if status.late_ms >= 1.0 => Some((format!("Adds {:.0} ms of delay", status.late_ms), false)),
        None => None,
    }
}

pub(super) fn on_names(effects: &[Effect]) -> String {
    let names: Vec<&str> = effects.iter().filter(|effect| effect.on).map(|effect| effect.what.title()).collect();
    if names.is_empty() { "None on".to_string() } else { names.join(", ") }
}

/// The microphone's effects, drawn in place on a card: the chain, or
/// one effect's own settings with a way back, and under them the sound
/// check. Gives back what the sound check asked for.
pub(super) fn inline(ui: &mut egui::Ui, l: &Look, set: &mut Set, now: &Now, open: &mut Open) -> Vec<Check> {
    let live = Live { running: now.running && set.effects_on, in_loud: now.in_loud, reduced: &now.reduced, problem: now.voice_problem.as_ref(), bands: &now.voice_bands };
    match open.customizing.filter(|place| *place < set.effects.len()) {
        Some(place) => {
            let reduced = now.reduced.get(place).copied().unwrap_or(0.0);
            if customize(ui, l, &mut set.effects[place], &live, reduced, &mut set.eq_saved, &mut open.preset_name) {
                open.customizing = None;
            }
        }
        None => chain(ui, l, &mut set.effects, &live, open),
    }
    let mut checks = Vec::new();
    ui.add_space(6.0);
    caption(ui, l, "SOUND CHECK");
    sound_check(ui, l, now, &mut checks);
    checks
}

/// Record a few words and play them back through the effects, with
/// how loud the voice is before and after them.
fn sound_check(ui: &mut egui::Ui, l: &Look, now: &Now, checks: &mut Vec<Check>) {
    for (title, loud) in [("In", now.in_loud), ("After effects", now.mic_loud)] {
        ui.horizontal(|ui| {
            ui.add_sized([96.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(title).color(l.dim)).halign(Align::LEFT));
            meter(ui, l, 170.0, if now.running { loud } else { 0.0 });
        });
    }
    ui.horizontal(|ui| {
        if now.check_recording {
            if ui.button("Stop").clicked() {
                checks.push(Check::Stop);
            }
        } else if ui.add_enabled(now.running, egui::Button::new("Record")).clicked() {
            checks.push(Check::Record);
        }
        if now.check_playing {
            if ui.button("Stop playing").clicked() {
                checks.push(Check::Stop);
            }
        } else if ui.add_enabled(now.running && now.check_seconds > 0.2 && !now.check_recording, egui::Button::new("Play")).clicked() {
            checks.push(Check::Play);
        }
    });
    let says = if !now.running {
        "Turn on your microphone to try your voice.".to_string()
    } else if now.check_recording {
        format!("Recording: {:.0} of {CHECK_SECONDS:.0} s", now.check_seconds)
    } else if now.check_playing {
        "Playing on repeat, through your effects. Only you can hear this.".to_string()
    } else if now.check_seconds > 0.2 {
        format!("{:.0} s recorded. Press play and change the effects while you listen.", now.check_seconds)
    } else {
        "Record a few words, then play them back through your effects.".to_string()
    };
    ui.label(RichText::new(says).color(l.dim));
    if now.check_recording || now.check_playing || now.running {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
}

/// What a right-click on an effect offers: its place in the
/// chain, a copy of it, and taking it out. `moved` is (place, by),
/// where by 0 means remove.
fn effect_menu(ui: &mut egui::Ui, place: usize, count: usize, effect: &Effect, moved: &mut Option<(usize, i32)>) {
    if ui.add_enabled(place > 0, egui::Button::new("Move up")).clicked() {
        *moved = Some((place, -1));
        ui.close();
    }
    if ui.add_enabled(place + 1 < count, egui::Button::new("Move down")).clicked() {
        *moved = Some((place, 1));
        ui.close();
    }
    if ui.button("Copy").on_hover_text("Copies this effect, to paste into another channel.").clicked() {
        *COPIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = vec![effect.clone()];
        ui.close();
    }
    if ui.button("Remove").clicked() {
        *moved = Some((place, 0));
        ui.close();
    }
}

/// The chain: every effect with its switch, what it is doing, and its
/// own settings a click away; then "Add effect".
fn chain(ui: &mut egui::Ui, l: &Look, effects: &mut Vec<Effect>, live: &Live, open: &mut Open) {
    if let Some(why) = live.problem {
        ui.label(RichText::new(why).color(l.second));
    }
    // (place, what to do with it)
    let mut moved: Option<(usize, i32)> = None;
    let count = effects.len();
    for (place, effect) in effects.iter_mut().enumerate() {
        let reduced = live.reduced.get(place).copied().unwrap_or(0.0);
        let row = ui.scope_builder(egui::UiBuilder::new().id_salt(("effect", place)).sense(Sense::click()), |ui| {
            // Lit a little under the pointer. Its edge is every block's; its switch says whether it is on.
            let under = ui.response().contains_pointer();
            let block = egui::Frame::new().fill(if under { l.raised.linear_multiply(0.45) } else { l.background }).stroke(Stroke::new(1.0_f32, l.raised)).corner_radius(look::radius(l.control_radius)).inner_margin(Margin::symmetric(10, 6));
            block.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                switch(ui, l, &mut effect.on).on_hover_text(effect.what.says());
                ui.label(RichText::new(effect.what.title()).color(if effect.on { l.text } else { l.dim }));
                if let Some(doing) = doing(&effect.what, reduced).filter(|_| effect.on && live.running) {
                    ui.label(RichText::new(doing).color(l.accent));
                }
                if let What::Plugin { id, .. } = &effect.what
                    && let Some((says, false)) = plugin_says(crate::plugins::status(*id))
                {
                    ui.label(RichText::new(says).color(l.dim));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match &effect.what {
                        What::Plugin { id, .. } => {
                            if ui.button("Open").on_hover_text("Opens the plugin's own screen.").clicked() {
                                crate::plugins::show(*id, beside_window(ui.ctx()));
                            }
                        }
                        _ => {
                            if ui.button("Customize").clicked() {
                                open.customizing = Some(place);
                            }
                        }
                    }
                });
            });
            // Why a plugin isn't at work, under its name.
            if let What::Plugin { id, .. } = &effect.what
                && let Some((why, true)) = plugin_says(crate::plugins::status(*id))
            {
                ui.horizontal(|ui| {
                    ui.add_space(48.0);
                    ui.add(egui::Label::new(RichText::new(why).color(l.second)).wrap());
                });
            }
            // The one setting worth having at hand.
            if let What::VoiceCleanup { strength } = &mut effect.what {
                ui.horizontal(|ui| {
                    ui.add_space(48.0);
                    ui.label(RichText::new("Weak").color(l.dim));
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(egui::Slider::new(strength, 1..=100).show_value(false));
                    ui.label(RichText::new("Strong").color(l.dim));
                });
            }
            });
        });
        row.response.context_menu(|ui| effect_menu(ui, place, count, effect, &mut moved));
    }
    match moved {
        Some((place, 0)) => {
            effects.remove(place);
        }
        Some((place, by)) => effects.swap(place, (place as i32 + by) as usize),
        None => {}
    }
    if effects.is_empty() {
        ui.label(RichText::new("No effects yet.").color(l.dim));
    }
    // Two that do the same job, both on.
    let doubled = overlaps(effects);
    for line in &doubled {
        ui.add(egui::Label::new(RichText::new(line).color(l.second)).wrap());
    }
    if !doubled.is_empty() {
        ui.add(egui::Label::new(RichText::new("If you didn't mean to do that, turn one of them off.").color(l.dim)).wrap());
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
    // From one chain to another: copy here and paste there, or bring another's straight in.
    let copied = COPIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
    if ui.add_enabled(!effects.is_empty(), egui::Button::new("Copy all")).on_hover_text("Copies all the effects here.").clicked() {
        *COPIED.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = effects.clone();
    }
    let what = match copied.as_slice() {
        [] => "Nothing copied yet.".to_string(),
        [one] => format!("Pastes {}. If that effect is already here, its settings are replaced.", one.what.title()),
        more => format!("Pastes {} effects. Any already here get the copied settings.", more.len()),
    };
    if ui.add_enabled(!copied.is_empty(), egui::Button::new("Paste")).on_hover_text(&what).on_disabled_hover_text(&what).clicked() {
        bring(effects, &copied);
    }
    let known: Vec<(String, Vec<Effect>)> = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter().filter(|(_, has)| !has.is_empty() && has != effects).cloned().collect();
    ui.add_enabled_ui(!known.is_empty(), |ui| {
        ui.menu_button("Import from", |ui| {
            for (name, theirs) in &known {
                if ui.button(name).on_hover_text(on_names(theirs)).clicked() {
                    bring(effects, theirs);
                    ui.close();
                }
            }
        })
        .response
        .on_disabled_hover_text("No other channel has effects to bring in.");
    });
    });
    ui.menu_button("+  Add effect", |ui| {
        for what in What::all() {
            // One AI model is plenty: it is the costly one.
            let there = matches!(what, What::VoiceCleanup { .. }) && effects.iter().any(|effect| effect.what.same_kind(&what));
            if ui.add_enabled(!there, egui::Button::new(what.name())).on_hover_text(what.says()).clicked() {
                effects.push(Effect { on: true, what });
                ui.close();
            }
        }
        ui.separator();
        ui.menu_button("Plugins on this PC", |ui| {
            let found = crate::plugins::found();
            if found.is_empty() {
                ui.label(RichText::new("No VST3 plugins found.").color(l.dim));
            }
            for (name, file) in found {
                if ui.button(&name).on_hover_text(&file).clicked() {
                    let id = crate::plugins::fresh(effects);
                    effects.push(Effect { on: true, what: What::Plugin { id, file, name } });
                    ui.close();
                }
            }
        });
    });
    ui.label(RichText::new("Effects run in order, from top to bottom.").color(l.dim));
}

/// A slider with its name in front and its value after.
fn setting(ui: &mut egui::Ui, l: &Look, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, says: impl Fn(f32) -> String, log: bool) {
    ui.horizontal(|ui| {
        ui.add_sized([92.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(name).color(l.text)).halign(Align::LEFT));
        ui.spacing_mut().slider_width = (ui.available_width() - 100.0).clamp(120.0, 320.0).round();
        ui.push_id(name, |ui| ui.add(egui::Slider::new(value, range).show_value(false).logarithmic(log)));
        ui.label(RichText::new(says(*value)).color(l.dim));
    });
}

/// Where a frequency sits across a graph (20 Hz at the left, 20 kHz at
/// the right, each doubling the same width), and back.
/// A button that listens to the sound coming in for a few seconds, so a
/// setting can be worked out from it. While listening it says what to
/// do and how long is left. Gives back, once, how loud it was at each
/// look (in dB, quietest first) when the time is up.
fn listen(ui: &mut egui::Ui, l: &Look, what: &str, live: &Live, seconds: f64, offer: &str, doing: &str) -> Option<Vec<f32>> {
    let id = egui::Id::new(("listening for", what));
    let time = ui.input(|input| input.time);
    let listening: Option<(f64, Vec<f32>)> = ui.ctx().data(|data| data.get_temp(id));
    match listening {
        None => {
            if ui.add_enabled(live.running, egui::Button::new(offer)).on_hover_text("Listens for a few seconds and sets this up for you.").clicked() {
                ui.ctx().data_mut(|data| data.insert_temp(id, (time, Vec::<f32>::new())));
            }
            None
        }
        Some((began, mut heard)) => {
            if live.in_loud > 0.0003 {
                heard.push(20.0 * live.in_loud.log10());
            }
            let left = seconds - (time - began);
            if left > 0.0 {
                ui.label(RichText::new(format!("{doing} {left:.0} s")).color(l.accent));
                ui.ctx().data_mut(|data| data.insert_temp(id, (began, heard)));
                ui.ctx().request_repaint();
                None
            } else {
                ui.ctx().data_mut(|data| data.remove::<(f64, Vec<f32>)>(id));
                heard.sort_by(f32::total_cmp);
                Some(heard)
            }
        }
    }
}

/// The sound as it is right now, as soft bars behind a graph: across is
/// the pitch, up is how loud (the top is as loud as it gets, the bottom 60 dB under).
fn heard_bars(ui: &egui::Ui, l: &Look, area: egui::Rect, bands: &[f32]) {
    for (place, loud) in bands.iter().enumerate() {
        let part = ((20.0 * loud.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        if part <= 0.0 {
            continue;
        }
        let x = (area.left() + area.width() * across(breakerbox_audio::effects::band_hz(place))).round();
        let top = (area.bottom() - 6.0 - (area.height() - 12.0) * part).round();
        ui.painter().rect_filled(egui::Rect::from_min_max(pos2(x - 3.0, top), pos2(x + 3.0, area.bottom() - 6.0)), 2.0, l.accent.gamma_multiply(0.22));
    }
}

fn across(hz: f32) -> f32 {
    ((hz.clamp(20.0, 20_000.0) / 20.0).log10() / 3.0).clamp(0.0, 1.0)
}

fn hz_at(part: f32) -> f32 {
    20.0 * 10f32.powf(part.clamp(0.0, 1.0) * 3.0)
}

/// A graph's frame, with a few frequencies marked along the bottom.
/// Gives back the area the curve is drawn in.
fn graph_frame(ui: &mut egui::Ui, l: &Look, high: f32) -> egui::Rect {
    let (whole, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().round(), high + 20.0), Sense::hover());
    let area = egui::Rect::from_min_size(whole.min, Vec2::new(whole.width(), high));
    ui.painter().rect_filled(area, look::radius(l.control_radius), l.background);
    for hz in [80.0, 300.0, 1400.0, 5000.0, 12_000.0] {
        let x = (area.left() + area.width() * across(hz)).round();
        ui.painter().line_segment([pos2(x, area.top() + 6.0), pos2(x, area.bottom() - 6.0)], Stroke::new(1.0_f32, l.raised));
        ui.painter().text(pos2(x, area.bottom() + 4.0), Align2::CENTER_TOP, hz_text(hz), FontId::proportional((l.text_size * 0.8).round()), l.dim);
    }
    area
}

/// A point on a graph that can be dragged. Gives back where the pointer
/// has taken it, as parts of the area (0 to 1 across, 0 to 1 down).
fn handle(ui: &mut egui::Ui, area: egui::Rect, id: impl std::hash::Hash, at: egui::Pos2, colour: Color32) -> Option<(f32, f32)> {
    let response = ui.interact(egui::Rect::from_center_size(at, Vec2::splat(22.0)), ui.id().with(id), Sense::drag());
    let grown = ui.ctx().animate_bool_with_time(response.id, response.hovered() || response.dragged(), 0.12);
    ui.painter().circle_filled(at, 6.0 + grown * 2.0, colour);
    ui.painter().circle_stroke(at, 6.0 + grown * 2.0, Stroke::new(1.5_f32, Color32::from_black_alpha(120)));
    let to = response.interact_pointer_pos().filter(|_| response.dragged())?;
    Some((((to.x - area.left()) / area.width()).clamp(0.0, 1.0), ((to.y - area.top()) / area.height()).clamp(0.0, 1.0)))
}

/// The line an EQ or a low cut draws: louder above the middle, quieter
/// below, 12 dB to the top and to the bottom.
fn curve(ui: &mut egui::Ui, l: &Look, area: egui::Rect, what: &What) {
    let middle = area.center().y.round();
    ui.painter().line_segment([pos2(area.left() + 6.0, middle), pos2(area.right() - 6.0, middle)], Stroke::new(1.0_f32, l.raised));
    let points: Vec<egui::Pos2> = (0..=120)
        .map(|step| {
            let part = step as f32 / 120.0;
            let db = what.curve_db(hz_at(part)).clamp(-12.0, 12.0);
            pos2(area.left() + area.width() * part, middle - db / 12.0 * (area.height() / 2.0 - 8.0))
        })
        .collect();
    ui.painter().with_clip_rect(area).add(egui::Shape::line(points, Stroke::new(2.0_f32, l.accent)));
}

/// One effect's own settings. Says true when "Back" was pressed.
fn customize(ui: &mut egui::Ui, l: &Look, effect: &mut Effect, live: &Live, reduced: f32, saved: &mut Vec<(String, What)>, typed: &mut String) -> bool {
    let mut back = false;
    ui.horizontal(|ui| {
        if ui.button("Back").clicked() {
            back = true;
        }
        ui.label(RichText::new(effect.what.title()).font(look::heading(l.text_size * 1.15)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button("Reset").clicked()
                && let Some(fresh) = What::all().into_iter().find(|what| what.same_kind(&effect.what))
            {
                effect.what = fresh;
            }
            switch(ui, l, &mut effect.on);
        });
    });
    ui.label(RichText::new(effect.what.says()).color(l.dim));
    ui.add_space(4.0);
    let db = |value: f32| format!("{value:.0} dB");
    let ms = |value: f32| format!("{value:.0} ms");
    let working = effect.on && live.running;
    // An EQ preset picked this frame.
    let mut preset: Option<What> = None;
    match &mut effect.what {
        What::VoiceCleanup { strength } => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Weak").color(l.dim));
                ui.spacing_mut().slider_width = 260.0;
                ui.add(egui::Slider::new(strength, 1..=100).show_value(false));
                ui.label(RichText::new("Strong").color(l.dim));
            });
            ui.label(RichText::new("Runs on this PC with a free AI model (DeepFilterNet 3). Nothing is sent online.").color(l.dim));
            ui.label(RichText::new("Adds a 0.04 second delay to your voice.").color(l.dim));
            if let Some(why) = live.problem {
                ui.label(RichText::new(why).color(l.second));
            }
        }
        What::LowCut { hz } => {
            let shown = What::LowCut { hz: *hz };
            let area = graph_frame(ui, l, 150.0);
            curve(ui, l, area, &shown);
            setting(ui, l, "Cuts below", hz, 40.0..=300.0, hz_text, true);
        }
        What::Gate { threshold_db, hold_ms, release_ms, ahead_ms } => {
            // Set from the room itself: just above the loudest the room gets with nobody talking.
            if let Some(heard) = listen(ui, l, "gate", live, 3.0, "Set for my room", "Stay quiet…") {
                *threshold_db = heard.last().map_or(-45.0, |loudest| (loudest + 6.0).clamp(-70.0, -20.0).round());
                (*hold_ms, *release_ms) = (200.0, 150.0);
            }
            // The voice coming in, against the threshold: left of the
            // line is shut out, right of it comes through.
            let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().round(), 26.0), Sense::hover());
            ui.painter().rect_filled(bar, look::radius(6.0), l.background);
            let place = |db: f32| (bar.left() + bar.width() * ((db + 80.0) / 80.0).clamp(0.0, 1.0)).round();
            let loud = egui::Rect::from_min_max(bar.min, pos2(place(db_of(live.in_loud)), bar.bottom()));
            let open = reduced < 20.0;
            if live.running {
                ui.painter().rect_filled(loud, look::radius(6.0), if open { l.accent } else { l.dim.gamma_multiply(0.6) });
            }
            let line = place(*threshold_db);
            ui.painter().line_segment([pos2(line, bar.top() - 3.0), pos2(line, bar.bottom() + 3.0)], Stroke::new(2.0_f32, l.second));
            let says = if !working { "Turn on this effect and your microphone to see a preview." } else if open { "Open: your voice is going through." } else { "Closed: nothing is getting through right now." };
            ui.label(RichText::new(says).color(if working && open { l.accent } else { l.dim }));
            setting(ui, l, "Threshold", threshold_db, -80.0..=-10.0, db, false);
            ui.label(RichText::new("Stay quiet and set the line just above the bar. Only sounds louder than the line get through.").color(l.dim));
            setting(ui, l, "Stays open", hold_ms, 0.0..=1000.0, ms, false);
            setting(ui, l, "Closes over", release_ms, 20.0..=1000.0, ms, false);
            setting(ui, l, "Opens ahead", ahead_ms, 0.0..=30.0, ms, false);
            ui.label(RichText::new("Opens a little early, so the start of a word isn't cut off. Delays your voice by the same amount.").color(l.dim));
        }
        What::DeEsser { ch, s, ratio, attack_ms, release_ms } => {
            let area = graph_frame(ui, l, 150.0);
            heard_bars(ui, l, area, live.bands);
            // Each band's point: across is where it listens, down is how
            // loud a hiss has to be before it is softened.
            let colours = [l.second, l.accent];
            let limits = [(2000.0, 6000.0), (5000.0, 12_000.0)];
            for (which, band) in [&mut *ch, &mut *s].into_iter().enumerate() {
                let down = (-band.threshold_db / 60.0).clamp(0.0, 1.0);
                let at = pos2((area.left() + area.width() * across(band.hz)).round(), (area.top() + 8.0 + (area.height() - 16.0) * down).round());
                // A soft bump shows the band.
                ui.painter().circle_filled(at, 22.0, colours[which].gamma_multiply(0.12));
                if let Some((x, y)) = handle(ui, area, ("sibilance", which), at, colours[which]) {
                    *band = Sibilance { hz: hz_at(x).clamp(limits[which].0, limits[which].1), threshold_db: -(y * 60.0).clamp(6.0, 60.0) };
                }
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("\"Ch\" at {}, from {:.0} dB", hz_text(ch.hz), ch.threshold_db)).color(colours[0]));
                ui.add_space(12.0);
                ui.label(RichText::new(format!("\"S\" at {}, from {:.0} dB", hz_text(s.hz), s.threshold_db)).color(colours[1]));
            });
            if working && reduced >= 0.5 {
                ui.label(RichText::new(format!("Softening by {reduced:.0} dB")).color(l.accent));
            }
            setting(ui, l, "Ratio", ratio, 1.0..=10.0, |value| format!("{value:.0}/1"), false);
            setting(ui, l, "Attack", attack_ms, 1.0..=50.0, ms, false);
            setting(ui, l, "Release", release_ms, 20.0..=500.0, ms, false);
        }
        What::Eq { low_cut_hz, bells, high_cut_hz } => {
            let shown = What::Eq { low_cut_hz: *low_cut_hz, bells: *bells, high_cut_hz: *high_cut_hz };
            ui.horizontal(|ui| {
                super::staying_menu(ui, "Presets", |ui| {
                    for (name, what) in breakerbox_audio::effects::eq_presets() {
                        if ui.button(name).clicked() {
                            preset = Some(what);
                            ui.close();
                        }
                    }
                    // The user's own, and a way to take one off the list.
                    if !saved.is_empty() {
                        ui.separator();
                        for (name, what) in saved.iter() {
                            if ui.button(name).clicked() {
                                preset = Some(what.clone());
                                ui.close();
                            }
                        }
                        // Each of the user's own, to rename or take off the list.
                        ui.menu_button("Rename or remove", |ui| {
                            let mut gone = None;
                            let taken: Vec<String> = saved.iter().map(|(name, _)| name.to_lowercase()).collect();
                            for (place, (name, _)) in saved.iter_mut().enumerate() {
                                ui.push_id(("my preset", place), |ui| {
                                    ui.menu_button(name.clone(), |ui| {
                                        let typing = ui.id().with("renaming");
                                        let mut typed: String = ui.data(|data| data.get_temp(typing)).unwrap_or_else(|| name.clone());
                                        ui.horizontal(|ui| {
                                            super::type_box(ui, egui::TextEdit::singleline(&mut typed).desired_width(140.0).char_limit(24));
                                            // A name that is its own, and nobody else's.
                                            let fine = !typed.trim().is_empty() && !taken.iter().enumerate().any(|(at, has)| at != place && *has == typed.trim().to_lowercase());
                                            if ui.add_enabled(fine, egui::Button::new("Rename")).clicked() {
                                                *name = typed.trim().to_string();
                                                ui.close();
                                            }
                                        });
                                        ui.data_mut(|data| data.insert_temp(typing, typed));
                                        if ui.button("Remove").clicked() {
                                            gone = Some(place);
                                            ui.close();
                                        }
                                    });
                                });
                            }
                            if let Some(place) = gone {
                                saved.remove(place);
                            }
                        });
                    }
                });
                super::type_box(ui, egui::TextEdit::singleline(typed).desired_width(150.0).hint_text(RichText::new("Name").weak()).char_limit(24));
                let name = typed.trim().to_string();
                let known = saved.iter().position(|(saved, _)| saved.eq_ignore_ascii_case(&name));
                let room = known.is_some() || saved.len() < SAVED_MOST;
                let save = ui.add_enabled(!name.is_empty() && room, egui::Button::new(if known.is_some() { "Replace preset" } else { "Save preset" }));
                if save.on_hover_text("Keeps this curve under the name, in Presets.").clicked() {
                    match known {
                        Some(place) => saved[place].1 = shown.clone(),
                        None => saved.push((name, shown.clone())),
                    }
                    typed.clear();
                }
            });
            let area = graph_frame(ui, l, 200.0);
            heard_bars(ui, l, area, live.bands);
            curve(ui, l, area, &shown);
            let middle = area.center().y.round();
            let half = area.height() / 2.0 - 8.0;
            let x_of = |hz: f32| (area.left() + area.width() * across(hz)).round();
            // The two ends: drag sideways to cut the lows or the highs.
            if let Some((x, _)) = handle(ui, area, "low cut", pos2(x_of(*low_cut_hz), middle), l.dim) {
                *low_cut_hz = hz_at(x).clamp(20.0, 400.0);
            }
            if let Some((x, _)) = handle(ui, area, "high cut", pos2(x_of(*high_cut_hz), middle), l.dim) {
                *high_cut_hz = hz_at(x).clamp(3000.0, 20_000.0);
            }
            let colours = [l.second, l.good, l.accent];
            for (which, bell) in bells.iter_mut().enumerate() {
                let at = pos2(x_of(bell.hz), (middle - bell.gain_db / 12.0 * half).round());
                if let Some((x, y)) = handle(ui, area, ("bell", which), at, colours[which]) {
                    *bell = Bell { hz: hz_at(x).clamp(30.0, 16_000.0), gain_db: ((0.5 - y) * 24.0).clamp(-12.0, 12.0), q: bell.q };
                }
            }
            ui.label(RichText::new("Drag a point up to make that part of the sound louder, or down for quieter. The gray points at the ends cut the lows and highs.").color(l.dim));
            for (which, bell) in bells.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized([150.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new(format!("{}  {:+.1} dB", hz_text(bell.hz), bell.gain_db)).color(colours[which])).halign(Align::LEFT));
                    ui.label(RichText::new("Wide").color(l.dim));
                    ui.spacing_mut().slider_width = 140.0;
                    ui.push_id(("width", which), |ui| ui.add(egui::Slider::new(&mut bell.q, 0.3..=4.0).show_value(false)));
                    ui.label(RichText::new("Narrow").color(l.dim));
                });
            }
        }
        What::Compressor { threshold_db, ratio, attack_ms, release_ms, makeup_db } => {
            // Set from the voice itself: the threshold a little under how loud it gets, and make-up to match.
            if let Some(heard) = listen(ui, l, "compressor", live, 5.0, "Set for my voice", "Talk as you normally would…") {
                match heard.get(heard.len() * 9 / 10) {
                    Some(loud) => {
                        *threshold_db = (loud - 10.0).clamp(-45.0, -6.0).round();
                        (*ratio, *attack_ms, *release_ms) = (3.0, 5.0, 120.0);
                        *makeup_db = ((loud - *threshold_db) * (1.0 - 1.0 / *ratio) * 0.6).clamp(0.0, 12.0).round();
                    }
                    None => {
                        ui.label(RichText::new("Nothing was heard. Check that your microphone is on and try again.").color(l.second));
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.add_sized([92.0, ui.spacing().interact_size.y], egui::Label::new(RichText::new("Turning down").color(l.dim)).halign(Align::LEFT));
                meter(ui, l, 200.0, if working { (reduced / 24.0).powi(2) } else { 0.0 });
                ui.label(RichText::new(if working { format!("{reduced:.0} dB") } else { String::new() }).color(l.dim));
            });
            setting(ui, l, "Threshold", threshold_db, -60.0..=0.0, db, false);
            setting(ui, l, "Ratio", ratio, 1.0..=20.0, |value| format!("{value:.1}/1"), true);
            setting(ui, l, "Attack", attack_ms, 0.5..=100.0, ms, true);
            setting(ui, l, "Release", release_ms, 20.0..=1000.0, ms, true);
            setting(ui, l, "Make-up", makeup_db, 0.0..=24.0, |value| format!("+{value:.0} dB"), false);
            ui.label(RichText::new("Turns down anything louder than the threshold. Make-up then raises everything.").color(l.dim));
        }
        What::Plugin { id, .. } => {
            if ui.button("Open its screen").clicked() {
                crate::plugins::show(*id, beside_window(ui.ctx()));
            }
        }
        What::Limiter { ceiling_db } => {
            setting(ui, l, "Ceiling", ceiling_db, -12.0..=0.0, db, false);
            if working && reduced >= 0.5 {
                ui.label(RichText::new(format!("Holding back {reduced:.0} dB")).color(l.accent));
            }
            ui.label(RichText::new("Put this effect last, so shouting or laughing never distorts.").color(l.dim));
        }
    }
    if let Some(what) = preset {
        effect.what = what;
    }
    back
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies_are_said_plainly_and_sit_evenly_across_a_graph() {
        assert_eq!((hz_text(150.0), hz_text(3500.0), hz_text(12_000.0)), ("150 Hz".to_string(), "3.5 kHz".to_string(), "12 kHz".to_string()));
        assert!(across(20.0) == 0.0 && (across(632.0) - 0.5).abs() < 0.01 && across(20_000.0) == 1.0);
        for hz in [20.0, 150.0, 3500.0, 20_000.0] {
            assert!((hz_at(across(hz)) / hz - 1.0).abs() < 0.001);
        }
    }

    #[test]
    fn the_sound_page_names_the_effects_that_are_on() {
        let mut effects: Vec<Effect> = What::all().into_iter().map(|what| Effect { on: false, what }).collect();
        assert_eq!(on_names(&effects), "None on");
        (effects[0].on, effects[2].on) = (true, true);
        assert_eq!(on_names(&effects), "Voice cleanup, Noise gate");
    }

    #[test]
    fn an_effect_says_what_it_is_doing_only_when_there_is_something_to_say() {
        let gate = What::Gate { threshold_db: -40.0, hold_ms: 200.0, release_ms: 150.0, ahead_ms: 10.0 };
        assert_eq!((doing(&gate, 60.0), doing(&gate, 0.0)), (Some("Closed".to_string()), Some("Open".to_string())));
        let squeeze = What::Compressor { threshold_db: -18.0, ratio: 3.0, attack_ms: 5.0, release_ms: 120.0, makeup_db: 4.0 };
        assert_eq!((doing(&squeeze, 6.2), doing(&squeeze, 0.1)), (Some("−6 dB".to_string()), None));
        assert_eq!(doing(&What::LowCut { hz: 90.0 }, 0.0), None);
    }

    #[test]
    fn effects_brought_into_a_chain_take_the_place_of_their_own_kind_or_are_added() {
        let eq = |gain: f32| {
            let mut what = What::all().into_iter().find(|what| matches!(what, What::Eq { .. })).expect("an EQ");
            if let What::Eq { bells, .. } = &mut what {
                bells[0].gain_db = gain;
            }
            what
        };
        let mut chain = vec![Effect { on: false, what: What::LowCut { hz: 90.0 } }, Effect { on: false, what: eq(0.0) }];
        // An EQ from elsewhere takes the place of the one here, switch and all; a limiter is added.
        bring(&mut chain, &[Effect { on: true, what: eq(4.0) }, Effect { on: true, what: What::Limiter { ceiling_db: -3.0 } }]);
        assert_eq!(chain.len(), 3);
        assert_eq!(chain[1], Effect { on: true, what: eq(4.0) });
        assert!(matches!(chain[2].what, What::Limiter { .. }) && matches!(chain[0].what, What::LowCut { .. }));
        // A plugin comes as a new one with a number of its own; brought again, the one now here takes the settings and no third appears.
        let plugin = Effect { on: true, what: What::Plugin { id: 7, file: "x.vst3".into(), name: "X".into() } };
        bring(&mut chain, std::slice::from_ref(&plugin));
        bring(&mut chain, std::slice::from_ref(&plugin));
        let ids: Vec<u32> = chain.iter().filter_map(|effect| if let What::Plugin { id, .. } = &effect.what { Some(*id) } else { None }).collect();
        assert_eq!(ids.len(), 1);
        assert!(ids[0] != 7);
    }

    #[test]
    fn two_effects_that_do_the_same_job_are_pointed_out_only_while_both_are_on() {
        let eq = What::all().into_iter().find(|what| matches!(what, What::Eq { .. })).expect("an EQ");
        let squeeze = What::all().into_iter().find(|what| matches!(what, What::Compressor { .. })).expect("a compressor");
        let plugin = |name: &str| What::Plugin { id: 1, file: String::new(), name: name.into() };
        let on = |what: &What| Effect { on: true, what: what.clone() };
        assert_eq!(overlaps(&[on(&eq), on(&squeeze), on(&plugin("TDR Nova"))]), ["EQ and TDR Nova both shape the tone."]);
        assert!(overlaps(&[Effect { on: false, what: eq.clone() }, on(&plugin("TDR Nova"))]).is_empty(), "one of them is off");
        assert_eq!(overlaps(&[on(&squeeze), on(&squeeze)]), ["Two of Compressor are on: both even out loud and soft."]);
        assert!(overlaps(&[on(&eq), on(&squeeze), on(&plugin("Some Reverb")), on(&What::LowCut { hz: 90.0 })]).is_empty());
        assert_eq!(overlaps(&[on(&squeeze), on(&plugin("TDR Kotelnikov"))]), ["Compressor and TDR Kotelnikov both even out loud and soft."]);
    }

    #[test]
    fn a_plugin_in_a_chain_says_only_what_is_worth_saying() {
        use crate::plugins::Status;
        assert_eq!(plugin_says(None), None);
        assert_eq!(plugin_says(Some(Status::default())), None);
        assert_eq!(plugin_says(Some(Status { loading: true, ..Status::default() })), Some(("Loading".to_string(), false)));
        assert_eq!(plugin_says(Some(Status { late_ms: 3.8, ..Status::default() })), Some(("Adds 4 ms of delay".to_string(), false)));
        assert_eq!(plugin_says(Some(Status { late_ms: 0.2, ..Status::default() })), None);
        assert_eq!(plugin_says(Some(Status { problem: Some("It wouldn't start.".into()), loading: true, late_ms: 9.0 })), Some(("It wouldn't start.".to_string(), true)));
        // A plugin goes by its own name where the effects that are on are listed.
        let effects = vec![Effect { on: true, what: What::Plugin { id: 1, file: "C:\\x\\TDR Nova.vst3".into(), name: "TDR Nova".into() } }, Effect { on: true, what: What::LowCut { hz: 90.0 } }];
        assert_eq!(on_names(&effects), "TDR Nova, Low cut");
    }
}
