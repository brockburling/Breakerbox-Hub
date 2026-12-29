//! Turning the look's settings into colours, sizes and egui's styling.

use crate::{Rgb, ThemeMode, ThemeSettings};
use egui::{Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Visuals};
use std::sync::Arc;

/// The font family for headings and big numbers.
pub const HEADING: &str = "heading";

/// Colours and sizes worked out from the settings, used when drawing.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub dark: bool,
    pub accent: Color32,
    /// Text drawn on top of the accent or the second colour.
    pub on_accent: Color32,
    pub second: Color32,
    pub background: Color32,
    /// Tiles.
    pub surface: Color32,
    /// Buttons and fields on a tile.
    pub raised: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub good: Color32,
    pub panel_radius: f32,
    pub control_radius: f32,
    /// Strength of the glow behind tiles, from 0 (none) to 1.
    pub glow: f32,
    pub density: f32,
    pub text_size: f32,
}

pub fn rgb(c: Rgb) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// `a` moved `t` of the way toward `b`.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let part = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(part(a.r(), b.r()), part(a.g(), b.g()), part(a.b(), b.b()))
}

pub fn radius(r: f32) -> CornerRadius {
    CornerRadius::same(r.round().clamp(0.0, 255.0) as u8)
}

pub fn look(theme: &ThemeSettings) -> Look {
    let palette = theme.palette();
    let (background, surface, text) = (rgb(palette.background), rgb(palette.surface), rgb(palette.text));
    // See-through tiles let the background show: here that is a blend.
    let surface = mix(background, surface, theme.glass_opacity.clamp(0.0, 1.0));
    // On light tiles both colors are drawn deeper, so words and numbers in them can be read.
    let dark = theme.mode == ThemeMode::Dark;
    let deeper = |color: Color32, by: f32| if dark { color } else { mix(color, Color32::BLACK, by) };
    Look {
        dark,
        accent: deeper(rgb(theme.accent), 0.18),
        on_accent: rgb(crate::Palette::DARK.background),
        second: deeper(rgb(theme.second), 0.32),
        background,
        surface,
        raised: mix(surface, text, if dark { 0.08 } else { 0.13 }),
        text,
        dim: mix(text, background, 0.35),
        good: Color32::from_rgb(0x6E, 0xE7, 0xA8),
        panel_radius: theme.panel_radius,
        control_radius: theme.control_radius,
        glow: theme.glow.clamp(0.0, 1.0),
        density: theme.density.clamp(0.5, 2.0),
        text_size: theme.text_size.clamp(9.0, 28.0),
    }
}

/// The coloured glow behind a tile: a soft halo in the accent colour, the
/// same all round. No shadow at all with glow at nothing.
pub fn glow_shadow(l: &Look) -> Shadow {
    if l.glow <= 0.0 || l.glow.is_nan() {
        return Shadow::NONE;
    }
    let [r, g, b, _] = l.accent.to_srgba_unmultiplied();
    Shadow {
        offset: [0, 0],
        blur: (4.0 + 16.0 * l.glow).round() as u8,
        spread: (2.0 * l.glow).round() as u8,
        color: Color32::from_rgba_unmultiplied(r, g, b, (40.0 + 130.0 * l.glow).round() as u8),
    }
}

/// How far the glow reaches beyond a tile's edge, in points. Never as far
/// as the next tile (they sit 14 points apart).
pub fn glow_reach(l: &Look) -> f32 {
    glow_shadow(l).margin().left
}

/// The window's first size, at which a size that follows the window is
/// the user's own.
const FIRST_SIZE: (f32, f32) = (1180.0, 720.0);

/// The interface size to draw at: the user's own setting, and, when the
/// size follows the window, that times how much bigger or smaller the
/// window is than its first size. `window` is the inside of the window in
/// points at 100%. It moves in steps of a twentieth, so dragging the
/// window's edge doesn't redo all the lettering at every pixel.
pub fn zoom_for(theme: &ThemeSettings, window: Option<(f32, f32)>) -> f32 {
    let follow = match window {
        Some((w, h)) if theme.scale_with_window => {
            let grown = (w / FIRST_SIZE.0).min(h / FIRST_SIZE.1).clamp(0.75, 2.5);
            (grown * 20.0).round() / 20.0
        }
        _ => 1.0,
    };
    (theme.ui_scale * follow).clamp(0.6, 2.5)
}

/// Loads the fonts: Windows' own Segoe UI when it is there (nothing to
/// download), egui's built-in ones otherwise.
pub fn install_fonts(ctx: &Context) {
    // Once for each window, like the fonts: its outlines are drawn evenly from here on.
    crate::edges::even(ctx);
    let mut fonts = FontDefinitions::default();
    let mut heading: Vec<String> = Vec::new();
    if let Some(dir) = std::env::var_os("WINDIR").map(|windows| std::path::PathBuf::from(windows).join("Fonts")) {
        if let Ok(bytes) = std::fs::read(dir.join("segoeui.ttf")) {
            fonts.font_data.insert("body".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "body".to_owned());
        }
        if let Ok(bytes) = std::fs::read(dir.join("seguisb.ttf")) {
            fonts.font_data.insert(HEADING.to_owned(), Arc::new(FontData::from_owned(bytes)));
            heading.push(HEADING.to_owned());
        }
    }
    heading.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
    fonts.families.insert(FontFamily::Name(HEADING.into()), heading);
    ctx.set_fonts(fonts);
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(HEADING.into()))
}

/// Applies the look to everything egui draws by itself. The interface size
/// is set apart from this, with `zoom_for`: it can depend on the window.
pub fn apply(ctx: &Context, theme: &ThemeSettings) {
    let l = look(theme);
    let mut visuals = if l.dark { Visuals::dark() } else { Visuals::light() };
    visuals.panel_fill = l.background;
    visuals.window_fill = l.surface;
    visuals.extreme_bg_color = mix(l.background, l.text, 0.04);
    visuals.faint_bg_color = l.surface;
    visuals.override_text_color = Some(l.text);
    visuals.hyperlink_color = l.accent;
    visuals.selection.bg_fill = mix(l.surface, l.accent, 0.45);
    visuals.selection.stroke = Stroke::new(1.0_f32, l.accent);
    visuals.window_corner_radius = radius(l.panel_radius);
    visuals.menu_corner_radius = radius(l.control_radius);
    // Scrolling areas cut drawing off at their edge, give or take this
    // margin: room for the tiles' glow.
    visuals.clip_rect_margin = 3.0 + glow_reach(&l);
    let corner = radius(l.control_radius);
    let text = Stroke::new(1.0_f32, l.text);
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.noninteractive, l.surface),
        (&mut widgets.inactive, l.raised),
        (&mut widgets.hovered, mix(l.raised, l.text, 0.10)),
        (&mut widgets.active, mix(l.raised, l.accent, 0.40)),
        (&mut widgets.open, l.raised),
    ] {
        state.corner_radius = corner;
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = text;
        state.expansion = 0.0;
    }
    // Sliders: a round knob, and the part up to it filled.
    visuals.slider_trailing_fill = true;
    visuals.handle_shape = egui::style::HandleShape::Circle;
    let buttons = [l.raised, visuals.widgets.hovered.bg_fill, visuals.widgets.active.bg_fill, visuals.selection.bg_fill];
    crate::depth::Depth::of(&l, &buttons).keep(ctx);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, mix(l.surface, l.text, 0.12));

    let size = l.text_size;
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        // Whole points at every setting: a half or a tenth of a point
        // would put edges between two pixels.
        let whole = |size: f32| (size * l.density).round().max(1.0);
        style.spacing.item_spacing = egui::vec2(whole(10.0), whole(10.0));
        style.spacing.button_padding = egui::vec2(whole(16.0), whole(9.0));
        style.spacing.interact_size.y = whole(34.0);
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(size * 0.88)),
            (TextStyle::Body, FontId::proportional(size)),
            (TextStyle::Button, FontId::proportional(size)),
            (TextStyle::Monospace, FontId::monospace(size)),
            (TextStyle::Heading, heading(size * 2.4)),
        ]
        .into();
    });
}
