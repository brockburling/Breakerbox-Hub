//! A camera's own settings: brightness, exposure, white balance, zoom
//! and the rest. Windows offers every camera's settings the same way,
//! whoever made it, so nothing here is special to one camera. A setting
//! is a whole number between a lowest and a highest, in steps; some can
//! also be left to the camera ("auto").

pub mod effects;
#[cfg(windows)]
pub mod behind;
#[cfg(windows)]
pub mod nvidia;
pub mod person;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use crate::windows::{Camera, Colors, Preview, Taken, cameras, listed};
#[cfg(windows)]
pub use ::windows::core::GUID;

/// Windows' number for the picture setting that stops lights flickering
/// on camera: 0 off, 1 for 50 Hz mains, 2 for 60 Hz. Reached through
/// `Camera::raw_picture`.
pub const ANTI_FLICKER: i32 = 13;

/// What Elgato's first Facecam keeps in a part of its own, beside the
/// settings every camera has. Known from the open project Obtura's
/// notes (facts only), and read on the user's own camera.
pub mod facecam {
    /// The name of the part's settings, as a number.
    pub const OWN: u128 = 0xa8e5782b_36e6_4fa1_87f8_83e32b323124;
    /// One byte: 1 center-weighted, 2 average. (It reads 0 by itself
    /// while exposure is set by hand; 0 is never written.)
    pub const METERING: u32 = 8;
    /// One byte: 0 off, 1 on.
    pub const NOISE_REDUCTION: u32 = 18;

    /// Whether Windows' path for a camera is this camera's.
    pub fn is(path: &str) -> bool {
        path.to_lowercase().contains("vid_0fd9&pid_0078")
    }
}

/// The settings Windows knows for a camera's picture and for its lens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Setting {
    Brightness,
    Contrast,
    Hue,
    Saturation,
    Sharpness,
    Gamma,
    ColorEnable,
    WhiteBalance,
    BacklightCompensation,
    Gain,
    Pan,
    Tilt,
    Roll,
    Zoom,
    Exposure,
    Iris,
    Focus,
}

impl Setting {
    pub const ALL: [Setting; 17] = [
        Setting::Brightness,
        Setting::Contrast,
        Setting::Hue,
        Setting::Saturation,
        Setting::Sharpness,
        Setting::Gamma,
        Setting::ColorEnable,
        Setting::WhiteBalance,
        Setting::BacklightCompensation,
        Setting::Gain,
        Setting::Pan,
        Setting::Tilt,
        Setting::Roll,
        Setting::Zoom,
        Setting::Exposure,
        Setting::Iris,
        Setting::Focus,
    ];

    /// Windows' number for it, and whether it belongs to the lens (the
    /// camera's own controls) or to the picture.
    pub fn number(self) -> (i32, bool) {
        match self {
            Setting::Brightness => (0, false),
            Setting::Contrast => (1, false),
            Setting::Hue => (2, false),
            Setting::Saturation => (3, false),
            Setting::Sharpness => (4, false),
            Setting::Gamma => (5, false),
            Setting::ColorEnable => (6, false),
            Setting::WhiteBalance => (7, false),
            Setting::BacklightCompensation => (8, false),
            Setting::Gain => (9, false),
            Setting::Pan => (0, true),
            Setting::Tilt => (1, true),
            Setting::Roll => (2, true),
            Setting::Zoom => (3, true),
            Setting::Exposure => (4, true),
            Setting::Iris => (5, true),
            Setting::Focus => (6, true),
        }
    }
}

/// How a setting stands and what it can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub lowest: i32,
    pub highest: i32,
    pub step: i32,
    pub usual: i32,
    /// Whether the camera can look after it by itself.
    pub can_auto: bool,
    pub now: i32,
    pub auto: bool,
}

impl Range {
    /// A value brought into the range and onto a step.
    pub fn fitted(&self, value: i32) -> i32 {
        let value = value.clamp(self.lowest, self.highest);
        let step = self.step.max(1);
        self.lowest + ((value - self.lowest) as f32 / step as f32).round() as i32 * step
    }
}

/// One picture from a camera, top row first, four bytes a dot: red,
/// green, blue, and a fourth that is always 255.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A picture as Windows hands it over (blue, green, red and a spare byte
/// for each dot), made into a `Frame` no wider than `most_wide` by
/// keeping every second, third... dot. `stride` is how many bytes one
/// row takes in memory; below zero, the bottom row comes first. `None`
/// when there are fewer bytes than the size says.
pub fn frame_from_bgrx(bytes: &[u8], width: u32, height: u32, stride: i32, most_wide: u32) -> Option<Frame> {
    let pitch = stride.unsigned_abs() as usize;
    let (wide, high) = (width as usize, height as usize);
    if wide == 0 || high == 0 || pitch < wide * 4 || bytes.len() < pitch * (high - 1) + wide * 4 {
        return None;
    }
    let every = wide.div_ceil(most_wide.max(1) as usize).max(1);
    let (out_wide, out_high) = ((wide / every).max(1), (high / every).max(1));
    let mut rgba = vec![0u8; out_wide * out_high * 4];
    for (row, out) in rgba.chunks_exact_mut(out_wide * 4).enumerate() {
        let from = row * every;
        let start = if stride < 0 { high - 1 - from } else { from } * pitch;
        if every == 1 {
            // Every dot kept: a whole row at a time, which the
            // processor does many dots at once.
            for (to, dot) in out.as_chunks_mut::<4>().0.iter_mut().zip(bytes[start..start + wide * 4].as_chunks::<4>().0) {
                *to = [dot[2], dot[1], dot[0], 255];
            }
        } else {
            for (dot, to) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let at = start + dot * every * 4;
                *to = [bytes[at + 2], bytes[at + 1], bytes[at], 255];
            }
        }
    }
    Some(Frame { width: out_wide as u32, height: out_high as u32, rgba })
}

/// An NV12 picture as Windows hands it over, where each row may take
/// more bytes (`stride`) than it has dots: given back with no gaps,
/// straight from `bytes` when there are none and through `spare`
/// otherwise. `None` when there are fewer bytes than the size says.
pub fn nv12_packed<'a>(bytes: &'a [u8], wide: u32, high: u32, stride: u32, spare: &'a mut Vec<u8>) -> Option<&'a [u8]> {
    let (wide, high, stride) = (wide as usize, high as usize, stride as usize);
    if wide == 0 || high == 0 || stride < wide || bytes.len() < stride * (high * 3 / 2 - 1) + wide {
        return None;
    }
    if stride == wide {
        return Some(&bytes[..wide * high * 3 / 2]);
    }
    spare.clear();
    for row in 0..high * 3 / 2 {
        spare.extend_from_slice(&bytes[row * stride..row * stride + wide]);
    }
    Some(spare)
}

/// How an NV12 picture keeps its colors: whether brightness runs over
/// the whole of 0 to 255 (or, as TV has it, from 16 to 235), and whether
/// its color sums are the HD kind (or the older kind most webcams use).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Yuv {
    pub full: bool,
    pub hd: bool,
}

impl Yuv {
    /// What brightness is taken off and multiplied by, and what each
    /// color adds to red, green (twice) and blue, all in 256ths.
    fn sums(self) -> (i32, i32, [i32; 4]) {
        match (self.full, self.hd) {
            (false, false) => (16, 298, [409, -100, -208, 516]),
            (false, true) => (16, 298, [459, -55, -136, 541]),
            (true, false) => (0, 256, [359, -88, -183, 454]),
            (true, true) => (0, 256, [403, -48, -120, 475]),
        }
    }
}

impl Frame {
    /// A small picture in red, green and blue from an NV12 one, by
    /// taking every second, third... dot: about `most_wide` wide, and
    /// never narrower.
    pub fn small_from_nv12(nv12: &[u8], wide: u32, high: u32, most_wide: u32, colors: Yuv) -> Option<Frame> {
        let (black, gain, [red_v, green_u, green_v, blue_u]) = colors.sums();
        let (wide, high) = (wide as usize, high as usize);
        if wide == 0 || high == 0 || nv12.len() < wide * high * 3 / 2 {
            return None;
        }
        // Never made smaller than asked for: a picture a little wider
        // than `most_wide` is kept whole.
        let every = (wide / most_wide.max(1) as usize).max(1);
        let (out_wide, out_high) = ((wide / every).max(1), (high / every).max(1));
        let mut rgba = vec![0u8; out_wide * out_high * 4];
        // Each dot of the small picture is the average of the square of
        // dots it stands for, so nothing turns blocky or speckled.
        let squares = (every * every) as i32;
        for (row, out) in rgba.chunks_exact_mut(out_wide * 4).enumerate() {
            let color = wide * high + ((row * every + every / 2).min(high - 1) / 2) * wide;
            for (dot, to) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let column = dot * every;
                let mut sum = 0i32;
                for down in 0..every {
                    let start = (row * every + down) * wide + column;
                    sum += nv12[start..start + every].iter().map(|bright| i32::from(*bright)).sum::<i32>();
                }
                let y = gain * (sum / squares - black);
                let middle = (column + every / 2).min(wide - 1);
                let (u, v) = (i32::from(nv12[color + (middle & !1)]) - 128, i32::from(nv12[color + (middle | 1)]) - 128);
                let part = |value: i32| ((value + 128) >> 8).clamp(0, 255) as u8;
                *to = [part(y + red_v * v), part(y + green_u * u + green_v * v), part(y + blue_u * u), 255];
            }
        }
        Some(Frame { width: out_wide as u32, height: out_high as u32, rgba })
    }

    /// The same picture no wider than `most_wide`, by keeping every
    /// second, third... dot of every second, third... row.
    pub fn shrunk(&self, most_wide: u32) -> Frame {
        let (wide, high) = (self.width as usize, self.height as usize);
        let every = wide.div_ceil(most_wide.max(1) as usize).max(1);
        if every == 1 || self.rgba.len() < wide * high * 4 {
            return self.clone();
        }
        let (out_wide, out_high) = ((wide / every).max(1), (high / every).max(1));
        let mut rgba = Vec::with_capacity(out_wide * out_high * 4);
        for row in 0..out_high {
            let start = row * every * wide * 4;
            for dot in 0..out_wide {
                let at = start + dot * every * 4;
                rgba.extend_from_slice(&self.rgba[at..at + 4]);
            }
        }
        Frame { width: out_wide as u32, height: out_high as u32, rgba }
    }
}

/// Which of a camera's picture sizes to show a small picture from: the
/// smallest that is at least `wanted` wide, or the widest it has.
pub fn pick_mode(sizes: &[(u32, u32)], wanted: u32) -> Option<usize> {
    let enough = sizes.iter().enumerate().filter(|(_, (wide, _))| *wide >= wanted).min_by_key(|(_, (wide, high))| (*wide, *high));
    enough.or_else(|| sizes.iter().enumerate().max_by_key(|(_, (wide, high))| (*wide, *high))).map(|(place, _)| place)
}

/// The same, where each size also says how many pictures a second it
/// comes at: of the sizes that fit, the slowest that is at least as
/// smooth as `per_second`, or the smoothest there is.
pub fn pick_mode_at(modes: &[(u32, u32, u32)], wanted: u32, per_second: u32) -> Option<usize> {
    let sizes: Vec<(u32, u32)> = modes.iter().map(|(wide, high, _)| (*wide, *high)).collect();
    let size = sizes[pick_mode(&sizes, wanted)?];
    let fits = || modes.iter().enumerate().filter(|(_, (wide, high, _))| (*wide, *high) == size);
    fits().filter(|(_, (_, _, rate))| *rate >= per_second).min_by_key(|(_, (_, _, rate))| *rate).or_else(|| fits().max_by_key(|(_, (_, _, rate))| *rate)).map(|(place, _)| place)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_number_of_its_own_on_its_side() {
        let mut seen: Vec<(i32, bool)> = Setting::ALL.iter().map(|setting| setting.number()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), Setting::ALL.len());
        assert_eq!((Setting::WhiteBalance.number(), Setting::Exposure.number(), Setting::Zoom.number()), ((7, false), (4, true), (3, true)));
    }

    #[test]
    fn the_facecam_is_known_by_its_makers_and_products_numbers() {
        assert!(facecam::is(r"\\?\usb#VID_0FD9&PID_0078&mi_00#7&12345678&1&0000#{e5323777}\global"));
        assert!(!facecam::is(r"\\?\usb#vid_046d&pid_085e&mi_00#x"));
    }

    #[test]
    fn a_value_is_brought_into_range_and_onto_a_step() {
        let range = Range { lowest: 2800, highest: 7500, step: 100, usual: 5000, can_auto: true, now: 5000, auto: true };
        assert_eq!(range.fitted(5049), 5000);
        assert_eq!(range.fitted(5050), 5100);
        assert_eq!(range.fitted(100), 2800);
        assert_eq!(range.fitted(9999), 7500);
        let stepless = Range { step: 0, ..range };
        assert_eq!(stepless.fitted(5049), 5049);
    }

    #[test]
    fn a_picture_from_windows_comes_out_the_right_way_up_and_in_the_right_colors() {
        // Two dots by two: blue, green / red, white. Six bytes of
        // padding end each row, as a camera's driver may leave.
        let row = |a: [u8; 4], b: [u8; 4]| [a.as_slice(), b.as_slice(), &[9; 6]].concat();
        let (blue, green, red, white) = ([255, 0, 0, 0], [0, 255, 0, 0], [0, 0, 255, 0], [255, 255, 255, 0]);
        let top_first = [row(blue, green), row(red, white)].concat();
        let wanted = vec![0, 0, 255, 255, 0, 255, 0, 255, 255, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(frame_from_bgrx(&top_first, 2, 2, 14, 640), Some(Frame { width: 2, height: 2, rgba: wanted.clone() }));
        let bottom_first = [row(red, white), row(blue, green)].concat();
        assert_eq!(frame_from_bgrx(&bottom_first, 2, 2, -14, 640).map(|frame| frame.rgba), Some(wanted));
        assert_eq!(frame_from_bgrx(&top_first[..20], 2, 2, 14, 640), None, "fewer bytes than the size says");
        assert_eq!(frame_from_bgrx(&[], 0, 0, 0, 640), None);
    }

    #[test]
    fn a_wide_picture_is_made_small_by_keeping_every_few_dots() {
        let bytes: Vec<u8> = (0..1920 * 4 * 4).map(|n| (n / 4 % 251) as u8).collect();
        let frame = frame_from_bgrx(&bytes, 1920, 4, 1920 * 4, 640).unwrap();
        assert_eq!((frame.width, frame.height, frame.rgba.len()), (640, 1, 640 * 4));
        // The second dot kept is the fourth across.
        assert_eq!(frame.rgba[4..8], [3, 3, 3, 255]);
        assert_eq!(frame_from_bgrx(&bytes, 1920, 4, 1920 * 4, 1000).map(|frame| frame.width), Some(960));
    }

    #[test]
    fn an_nv12_picture_loses_the_gaps_between_its_rows() {
        // Two dots by two, each row padded to four bytes.
        let padded = [1, 2, 9, 9, 3, 4, 9, 9, 5, 6, 9, 9];
        let mut spare = Vec::new();
        assert_eq!(nv12_packed(&padded, 2, 2, 4, &mut spare), Some([1, 2, 3, 4, 5, 6].as_slice()));
        let tight = [1, 2, 3, 4, 5, 6];
        assert_eq!(nv12_packed(&tight, 2, 2, 2, &mut spare), Some(tight.as_slice()));
        assert_eq!(nv12_packed(&tight[..4], 2, 2, 2, &mut spare), None, "fewer bytes than the size says");
        assert_eq!(nv12_packed(&tight, 2, 2, 1, &mut spare), None);
    }

    #[test]
    fn a_small_picture_in_colors_is_made_from_an_nv12_one() {
        // Four by two: white on the left, black on the right, no color.
        let nv12 = [235, 235, 16, 16, 235, 235, 16, 16, 128, 128, 128, 128];
        let tv = Yuv::default();
        let frame = Frame::small_from_nv12(&nv12, 4, 2, 640, tv).unwrap();
        assert_eq!((frame.width, frame.height), (4, 2));
        assert_eq!(frame.rgba[..8], [255, 255, 255, 255, 255, 255, 255, 255]);
        assert_eq!(frame.rgba[8..16], [0, 0, 0, 255, 0, 0, 0, 255]);
        // Shrunk to two wide: one white, one black.
        let small = Frame::small_from_nv12(&nv12, 4, 2, 2, tv).unwrap();
        assert_eq!((small.width, small.height, &small.rgba[..]), (2, 1, [255, 255, 255, 255, 0, 0, 0, 255].as_slice()));
        // Red comes back red, in each way of keeping colors.
        for (red, colors) in [
            ([63u8, 63, 63, 63, 102, 240], Yuv { full: false, hd: true }),
            ([81, 81, 81, 81, 90, 240], Yuv { full: false, hd: false }),
            ([76, 76, 76, 76, 85, 255], Yuv { full: true, hd: false }),
            ([54, 54, 54, 54, 99, 255], Yuv { full: true, hd: true }),
        ] {
            let frame = Frame::small_from_nv12(&red, 2, 2, 640, colors).unwrap();
            assert!(frame.rgba[0] > 240 && frame.rgba[1] < 14 && frame.rgba[2] < 14, "{colors:?}: {:?}", &frame.rgba[..4]);
        }
        // Brightness over the whole range: 0 is black and 255 white,
        // where the TV kind would crush the darks and blow the lights.
        let whole = [0, 255, 0, 255, 128, 128];
        let frame = Frame::small_from_nv12(&whole, 2, 2, 640, Yuv { full: true, hd: false }).unwrap();
        assert_eq!(frame.rgba[..8], [0, 0, 0, 255, 255, 255, 255, 255]);
        let middle = [100, 100, 100, 100, 128, 128];
        assert_eq!(Frame::small_from_nv12(&middle, 2, 2, 640, Yuv { full: true, hd: false }).unwrap().rgba[0], 100);
        assert_eq!(Frame::small_from_nv12(&middle, 2, 2, 640, tv).unwrap().rgba[0], 98);
        assert_eq!(Frame::small_from_nv12(&middle[..3], 2, 2, 640, tv), None);
        // Shrunk by half, each dot is the average of four: a checkered
        // square of light and dark comes out an even grey, not either.
        let checkered = [235, 16, 235, 16, 16, 235, 16, 235, 128, 128, 128, 128];
        let grey = Frame::small_from_nv12(&checkered, 4, 2, 2, tv).unwrap();
        assert!(grey.rgba.chunks(4).all(|dot| (120..=135).contains(&dot[0]) && dot[0] == dot[1] && dot[1] == dot[2]), "{:?}", grey.rgba);
    }

    #[test]
    fn a_picture_is_shrunk_by_keeping_every_few_dots() {
        let frame = Frame { width: 6, height: 4, rgba: (0..24u8).flat_map(|dot| [dot, dot, dot, 255]).collect() };
        let small = frame.shrunk(3);
        assert_eq!((small.width, small.height), (3, 2));
        assert_eq!(small.rgba.chunks(4).map(|dot| dot[0]).collect::<Vec<_>>(), [0, 2, 4, 12, 14, 16]);
        assert_eq!(frame.shrunk(6), frame, "already small enough");
        assert_eq!(frame.shrunk(100), frame);
    }

    #[test]
    fn of_a_size_the_smoothness_asked_for_is_taken_where_the_camera_has_it() {
        let modes = [(1920, 1080, 60), (1920, 1080, 30), (1280, 720, 30), (1280, 720, 60), (960, 540, 30)];
        assert_eq!(pick_mode_at(&modes, 1920, 60), Some(0));
        assert_eq!(pick_mode_at(&modes, 1920, 30), Some(1));
        assert_eq!(pick_mode_at(&modes, 1280, 60), Some(3));
        assert_eq!(pick_mode_at(&modes, 640, 60), Some(4), "no 60 at that size: the smoothest it has");
        assert_eq!(pick_mode_at(&[], 640, 30), None);
    }

    #[test]
    fn the_smallest_size_that_is_wide_enough_is_the_one_shown_from() {
        let sizes = [(1920, 1080), (1280, 720), (960, 540), (424, 240)];
        assert_eq!(pick_mode(&sizes, 640), Some(2));
        assert_eq!(pick_mode(&sizes[3..], 640), Some(0), "none wide enough: the widest there is");
        assert_eq!(pick_mode(&[], 640), None);
    }
}
