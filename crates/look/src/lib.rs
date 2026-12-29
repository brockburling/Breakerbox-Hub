//! Breakerbox's look: the settings behind it, where they are kept, and how
//! they are applied to the window.

mod art;
mod depth;
mod edges;
mod files;
mod theme;

pub use art::logo_rgba;
pub use depth::{ambient, bright_bar, halo, soft_light, under_line};
pub use files::{list_named, load, load_named, remove_named, save, save_named};
pub use theme::{HEADING, Look, apply, glow_reach, glow_shadow, heading, install_fonts, look, radius, rgb, zoom_for};

use serde::{Deserialize, Serialize};

/// A colour as red, green, blue.
pub type Rgb = [u8; 3];

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
}

/// Base colours for one mode.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct Palette {
    /// Behind everything.
    pub background: Rgb,
    /// Tiles and panels.
    pub surface: Rgb,
    pub text: Rgb,
}

impl Palette {
    pub const DARK: Self = Self { background: [0x0A, 0x0B, 0x0D], surface: [0x14, 0x16, 0x1A], text: [0xF2, 0xF3, 0xF5] };
    /// The dark colours of the first look, "Blocks".
    pub const BLOCKS_DARK: Self = Self { background: [0x10, 0x11, 0x14], surface: [0x1B, 0x1D, 0x22], text: [0xF2, 0xF3, 0xF5] };
    pub const LIGHT: Self = Self { background: [0xEC, 0xEE, 0xF3], surface: [0xFF, 0xFF, 0xFF], text: [0x16, 0x18, 0x1E] };
}

impl Default for Palette {
    fn default() -> Self {
        Self::DARK
    }
}

/// Everything about the look the user can change.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(default)]
pub struct ThemeSettings {
    pub mode: ThemeMode,
    pub accent: Rgb,
    /// The second colour (warm, beside the accent).
    pub second: Rgb,
    pub dark: Palette,
    pub light: Palette,
    /// Corner radius of tiles and panels, in points.
    pub panel_radius: f32,
    /// Corner radius of buttons and fields, in points.
    pub control_radius: f32,
    /// How solid tiles are (1 = solid, lower = see-through).
    pub glass_opacity: f32,
    /// Strength of the coloured glow behind the tiles (0 = none).
    pub glow: f32,
    /// Space between things (0.7 = compact, 1.3 = roomy).
    pub density: f32,
    pub text_size: f32,
    /// Grow and shrink the controls with the window.
    pub scale_with_window: bool,
    pub ui_scale: f32,
}

impl ThemeSettings {
    pub fn palette(&self) -> &Palette {
        match self.mode {
            ThemeMode::Dark => &self.dark,
            ThemeMode::Light => &self.light,
        }
    }

    pub fn palette_mut(&mut self) -> &mut Palette {
        match self.mode {
            ThemeMode::Dark => &mut self.dark,
            ThemeMode::Light => &mut self.light,
        }
    }
}

impl ThemeSettings {
    /// The first look, picked on 2026-12-21 and set aside the day after:
    /// "Blocks". Kept so a saved copy of it can be told from a look of the
    /// user's own.
    pub const BLOCKS: Self = Self {
        mode: ThemeMode::Dark,
        accent: [0x8F, 0xA8, 0xFF],
        second: [0xFF, 0xAE, 0x6B],
        dark: Palette::BLOCKS_DARK,
        light: Palette::LIGHT,
        panel_radius: 20.0,
        control_radius: 14.0,
        glass_opacity: 1.0,
        glow: 0.0,
        density: 1.15,
        text_size: 14.0,
        scale_with_window: false,
        ui_scale: 1.0,
    };
}

/// The look the user asked for on 2026-12-22: darker, with thin edges.
impl Default for ThemeSettings {
    fn default() -> Self {
        Self { accent: [0x8F, 0xA2, 0xFF], dark: Palette::DARK, panel_radius: 16.0, control_radius: 10.0, density: 1.0, ..Self::BLOCKS }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// An empty folder of this test's own.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("breakerbox-look-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_default_is_the_look_picked_on_2026_12_22() {
        let look = ThemeSettings::default();
        assert_eq!(look.mode, ThemeMode::Dark);
        assert_eq!(look.accent, [0x8F, 0xA2, 0xFF]);
        assert_eq!(look.dark.background, [0x0A, 0x0B, 0x0D]);
        assert_eq!(look.dark.surface, [0x14, 0x16, 0x1A]);
        assert_eq!((look.panel_radius, look.control_radius), (16.0, 10.0));
        assert_eq!((look.glass_opacity, look.glow), (1.0, 0.0));
    }

    #[test]
    fn a_saved_look_that_was_never_changed_from_blocks_becomes_the_new_one() {
        let dir = scratch("was-blocks");
        save(&dir, &ThemeSettings::BLOCKS).unwrap();
        assert_eq!(load(&dir), ThemeSettings::default());
    }

    #[test]
    fn a_saved_look_of_the_users_own_is_left_as_it_is() {
        let dir = scratch("own");
        let own = ThemeSettings { accent: [1, 2, 3], ..ThemeSettings::BLOCKS };
        save(&dir, &own).unwrap();
        assert_eq!(load(&dir), own);
    }

    #[test]
    fn missing_file_gives_defaults() {
        assert_eq!(load(&scratch("missing")), ThemeSettings::default());
    }

    #[test]
    fn round_trip_keeps_every_field() {
        let dir = scratch("round");
        let look = ThemeSettings {
            mode: ThemeMode::Light,
            accent: [1, 2, 3],
            second: [4, 5, 6],
            dark: Palette { background: [7, 8, 9], surface: [10, 11, 12], text: [13, 14, 15] },
            light: Palette { background: [16, 17, 18], surface: [19, 20, 21], text: [22, 23, 24] },
            panel_radius: 3.0,
            control_radius: 4.0,
            glass_opacity: 0.5,
            glow: 0.25,
            density: 0.8,
            text_size: 16.0,
            scale_with_window: true,
            ui_scale: 1.25,
        };
        save(&dir, &look).unwrap();
        assert_eq!(load(&dir), look);
        assert!(!dir.join("look.json.part").exists());
    }

    #[test]
    fn unknown_fields_are_ignored_and_missing_ones_defaulted() {
        let dir = scratch("partial");
        std::fs::write(dir.join("look.json"), r#"{"accent":[1,2,3],"future":true}"#).unwrap();
        let look = load(&dir);
        assert_eq!(look.accent, [1, 2, 3]);
        assert_eq!(look.panel_radius, ThemeSettings::default().panel_radius);
    }

    #[test]
    fn a_broken_file_is_kept_not_overwritten() {
        let dir = scratch("broken");
        std::fs::write(dir.join("look.json"), "{oops").unwrap();
        assert_eq!(load(&dir), ThemeSettings::default());
        assert_eq!(std::fs::read_to_string(dir.join("look.json.bad")).unwrap(), "{oops");
    }

    #[test]
    fn a_leftover_part_file_is_harmless() {
        let dir = scratch("part");
        std::fs::write(dir.join("look.json.part"), "{half").unwrap();
        assert_eq!(load(&dir), ThemeSettings::default());
    }

    #[test]
    fn spacing_lands_on_whole_points_at_every_step_of_the_slider() {
        // Half and tenth points put edges between pixels, and leave the
        // toolkit's cursor off its grid.
        let ctx = egui::Context::default();
        let mut uneven = Vec::new();
        for step in 50..=200 {
            let density = step as f32 / 100.0;
            apply(&ctx, &ThemeSettings { density, ..ThemeSettings::default() });
            let spacing = ctx.style().spacing.clone();
            let sizes = [spacing.item_spacing.x, spacing.item_spacing.y, spacing.button_padding.x, spacing.button_padding.y, spacing.interact_size.y];
            if sizes.iter().any(|size| size.fract() != 0.0 || *size < 1.0) {
                uneven.push((density, sizes));
            }
        }
        assert!(uneven.is_empty(), "not whole points: {uneven:?}");
    }

    fn with_glow(glow: f32) -> Look {
        look(&ThemeSettings { glow, ..ThemeSettings::default() })
    }

    #[test]
    fn no_glow_means_no_shadow_at_all() {
        assert_eq!(glow_shadow(&with_glow(0.0)), egui::Shadow::NONE);
        assert_eq!(glow_reach(&with_glow(0.0)), 0.0);
        // A setting from a file can be out of range.
        assert_eq!(glow_shadow(&with_glow(-3.0)), egui::Shadow::NONE);
    }

    #[test]
    fn glow_is_the_accent_colour_and_grows_with_the_setting() {
        let (soft, full) = (glow_shadow(&with_glow(0.3)), glow_shadow(&with_glow(1.0)));
        assert!(soft.blur > 0 && full.blur > soft.blur, "{soft:?} {full:?}");
        assert!(soft.color.a() > 0 && full.color.a() > soft.color.a());
        assert_eq!((soft.offset, full.offset), ([0, 0], [0, 0]), "a glow sits evenly all round");
        let accent = ThemeSettings::default().accent;
        let [r, g, b, _] = full.color.to_srgba_unmultiplied();
        for (got, wanted) in [(r, accent[0]), (g, accent[1]), (b, accent[2])] {
            assert!((got as i32 - wanted as i32).abs() <= 3, "the glow is {:?}, the accent {accent:?}", [r, g, b]);
        }
    }

    #[test]
    fn glow_never_reaches_across_the_gap_to_the_next_tile() {
        // Tiles sit 14 points apart: a glow that reached further would lie
        // over its neighbour.
        for step in 0..=100 {
            let reach = glow_reach(&with_glow(step as f32 / 100.0));
            assert!(reach <= 12.0, "glow {} reaches {reach} points", step as f32 / 100.0);
        }
        assert!(glow_reach(&with_glow(9.0)) <= 12.0, "an out-of-range setting is held to the limit");
        assert!(glow_reach(&with_glow(1.0)) >= 8.0, "full glow is plain to see");
    }

    #[test]
    fn room_is_left_round_the_tiles_for_their_glow() {
        // egui cuts drawing off at the edge of a scrolling area, give or
        // take this margin.
        let ctx = egui::Context::default();
        apply(&ctx, &ThemeSettings { glow: 1.0, ..ThemeSettings::default() });
        assert!(ctx.style().visuals.clip_rect_margin >= glow_reach(&with_glow(1.0)));
        apply(&ctx, &ThemeSettings::default());
        assert_eq!(ctx.style().visuals.clip_rect_margin, 3.0, "egui's own margin when there is no glow");
    }

    #[test]
    fn the_interface_size_is_the_users_own_unless_it_follows_the_window() {
        let fixed = ThemeSettings { ui_scale: 1.25, ..ThemeSettings::default() };
        assert_eq!(zoom_for(&fixed, Some((2360.0, 1440.0))), 1.25);
        assert_eq!(zoom_for(&fixed, None), 1.25);
        assert_eq!(zoom_for(&ThemeSettings { ui_scale: 40.0, ..fixed }, None), 2.5, "held to a size that can be used");
    }

    #[test]
    fn following_the_window_scales_from_its_first_size() {
        let follow = ThemeSettings { scale_with_window: true, ..ThemeSettings::default() };
        assert_eq!(zoom_for(&follow, Some((1180.0, 720.0))), 1.0);
        assert_eq!(zoom_for(&follow, Some((2360.0, 1440.0))), 2.0);
        // The tighter side decides, so nothing is pushed off the window.
        assert_eq!(zoom_for(&follow, Some((2360.0, 720.0))), 1.0);
        // In steps, so dragging the window's edge doesn't redo all the
        // lettering at every pixel.
        assert_eq!(zoom_for(&follow, Some((1300.0, 800.0))), 1.1);
        assert_eq!(zoom_for(&follow, Some((1310.0, 805.0))), 1.1);
        // Within limits.
        assert_eq!(zoom_for(&follow, Some((400.0, 200.0))), 0.75);
        assert_eq!(zoom_for(&follow, Some((9000.0, 9000.0))), 2.5);
        // On top of the user's own size.
        assert_eq!(zoom_for(&ThemeSettings { ui_scale: 1.2, ..follow }, Some((1180.0, 720.0))), 1.2);
        // Until the window's size is known, the user's own size.
        assert_eq!(zoom_for(&follow, None), 1.0);
    }

    #[test]
    fn the_logo_picture_can_be_read() {
        let (pixels, width, height) = logo_rgba().expect("the logo should decode");
        assert_eq!((width, height), (256, 256));
        assert_eq!(pixels.len(), 256 * 256 * 4);
        assert!(pixels.chunks(4).any(|pixel| pixel[3] == 255), "the picture is wholly see-through");
    }

    #[test]
    fn named_looks_round_trip() {
        let dir = scratch("named");
        let look = ThemeSettings { accent: [9, 9, 9], ..ThemeSettings::default() };
        save_named(&dir, "Night shift", &look).unwrap();
        assert_eq!(list_named(&dir), ["Night shift"]);
        assert_eq!(load_named(&dir, "Night shift"), Some(look));
        assert_eq!(load_named(&dir, "Nope"), None);
    }

    #[test]
    fn named_looks_reject_path_tricks() {
        let dir = scratch("tricks");
        for name in ["..\\x", "../x", "a/b", "", "  ", "con:"] {
            assert!(save_named(&dir, name, &ThemeSettings::default()).is_err(), "{name:?} was accepted");
        }
        assert!(list_named(&dir).is_empty());
    }
}
