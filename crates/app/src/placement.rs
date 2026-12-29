//! Where the window goes: back where it was, and always on a monitor that
//! is still there. Everything here is in real screen pixels; `to_points`
//! turns a place into what the window library asks for.

use serde::{Deserialize, Serialize};

/// The window's first size, on a monitor at 100%.
pub const DEFAULT_W: u32 = 1180;
pub const DEFAULT_H: u32 = 720;

/// Where the window was when it last closed: its top left corner, and the
/// size of its inside.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Saved {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// The name of the monitor it was on.
    pub monitor: String,
}

/// One monitor, in desktop coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub primary: bool,
    /// How much Windows enlarges things on it: 1.0 is 100%, 1.5 is 150%.
    pub scale: f32,
}

/// The first size, centred, enlarged as the monitor is.
fn first_place(on: &Monitor) -> (i32, i32, u32, u32) {
    let scaled = |size: u32| (size as f32 * on.scale).round() as u32;
    centred(on, scaled(DEFAULT_W), scaled(DEFAULT_H))
}

fn centred(on: &Monitor, w: u32, h: u32) -> (i32, i32, u32, u32) {
    let (w, h) = (w.min(on.w), h.min(on.h));
    (on.x + ((on.w - w) / 2) as i32, on.y + ((on.h - h) / 2) as i32, w, h)
}

fn primary(monitors: &[Monitor]) -> Option<&Monitor> {
    monitors.iter().find(|m| m.primary).or(monitors.first())
}

/// Position and size for the window: where it was if its monitor is still
/// there (moved fully onto it), else centred on the main monitor.
pub fn place(saved: Option<&Saved>, monitors: &[Monitor]) -> (i32, i32, u32, u32) {
    let Some(main) = primary(monitors) else { return (100, 100, DEFAULT_W, DEFAULT_H) };
    let Some(saved) = saved else { return first_place(main) };
    let Some(home) = monitors.iter().find(|m| m.name == saved.monitor) else {
        return centred(main, saved.w, saved.h);
    };
    let (w, h) = (saved.w.min(home.w), saved.h.min(home.h));
    let x = saved.x.clamp(home.x, home.x + (home.w - w) as i32);
    let y = saved.y.clamp(home.y, home.y + (home.h - h) as i32);
    (x, y, w, h)
}

/// For test runs: a monitor that isn't the main one when there is one, so
/// a test window never opens over what the user is doing.
pub fn place_for_tests(monitors: &[Monitor]) -> (i32, i32, u32, u32) {
    match monitors.iter().find(|m| !m.primary).or(primary(monitors)) {
        Some(monitor) => first_place(monitor),
        None => (100, 100, DEFAULT_W, DEFAULT_H),
    }
}

/// A test run is anything but the everyday program: one taking pictures of
/// itself, or one started under another instance name.
pub fn is_test_run(instance: &str, taking_pictures: bool) -> bool {
    taking_pictures || instance != "main"
}

/// Where the window opens. A test run's window keeps off the main monitor,
/// wherever a window was last left.
pub fn open_at(test_run: bool, saved: Option<&Saved>, monitors: &[Monitor]) -> (i32, i32, u32, u32) {
    if test_run { place_for_tests(monitors) } else { place(saved, monitors) }
}

/// A place in the window library's units. It multiplies what it is given
/// by the main monitor's scale when it makes a window, whichever monitor
/// the window is for, so real pixels are divided by that scale here.
pub fn to_points(place: (i32, i32, u32, u32), monitors: &[Monitor]) -> (f32, f32, f32, f32) {
    let scale = primary(monitors).map_or(1.0, |main| main.scale).max(0.1);
    let (x, y, w, h) = place;
    (x as f32 / scale, y as f32 / scale, w as f32 / scale, h as f32 / scale)
}

/// Where the window is now, to remember: its corner and the size of its
/// inside as the window library reports them, each unit of its being
/// `pixels_per_point` real pixels. `None` when it is on no monitor.
pub fn saved_from_points(corner: (f32, f32), inside: (f32, f32), pixels_per_point: f32, monitors: &[Monitor]) -> Option<Saved> {
    let real = |points: f32| (points * pixels_per_point).round();
    let (x, y) = (real(corner.0) as i32, real(corner.1) as i32);
    let (w, h) = (real(inside.0).max(0.0) as u32, real(inside.1).max(0.0) as u32);
    let monitor = monitor_at(x + (w / 2) as i32, y + (h / 2) as i32, monitors)?;
    Some(Saved { x, y, w, h, monitor: monitor.name.clone() })
}

/// The monitor a point is on.
pub fn monitor_at(x: i32, y: i32, monitors: &[Monitor]) -> Option<&Monitor> {
    monitors.iter().find(|m| x >= m.x && x < m.x + m.w as i32 && y >= m.y && y < m.y + m.h as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary() -> Monitor {
        Monitor { name: "DISPLAY1".into(), x: 0, y: 0, w: 2560, h: 1440, primary: true, scale: 1.0 }
    }

    fn second() -> Monitor {
        Monitor { name: "DISPLAY2".into(), x: 2560, y: 0, w: 1920, h: 1080, primary: false, scale: 1.0 }
    }

    /// A 4K monitor set to 150% in Windows.
    fn big() -> Monitor {
        Monitor { name: "DISPLAY1".into(), x: 0, y: 0, w: 3840, h: 2160, primary: true, scale: 1.5 }
    }

    fn saved(x: i32, y: i32) -> Saved {
        Saved { x, y, w: 1000, h: 700, monitor: "DISPLAY2".into() }
    }

    #[test]
    fn window_returns_to_its_monitor() {
        assert_eq!(place(Some(&saved(2700, 100)), &[primary(), second()]), (2700, 100, 1000, 700));
    }

    #[test]
    fn window_comes_back_when_its_monitor_is_gone() {
        assert_eq!(place(Some(&saved(2700, 100)), &[primary()]), (780, 370, 1000, 700));
    }

    #[test]
    fn window_is_clamped_onto_the_screen() {
        assert_eq!(place(Some(&saved(4000, 800)), &[primary(), second()]), (3480, 380, 1000, 700));
    }

    #[test]
    fn a_window_bigger_than_its_monitor_is_shrunk_to_fit() {
        let huge = Saved { x: 2560, y: 0, w: 5000, h: 3000, monitor: "DISPLAY2".into() };
        assert_eq!(place(Some(&huge), &[primary(), second()]), (2560, 0, 1920, 1080));
    }

    #[test]
    fn first_run_is_centred_on_primary() {
        assert_eq!(place(None, &[second(), primary()]), (690, 360, DEFAULT_W, DEFAULT_H));
    }

    #[test]
    fn with_no_monitor_list_there_is_still_an_answer() {
        assert_eq!(place(None, &[]), (100, 100, DEFAULT_W, DEFAULT_H));
    }

    #[test]
    fn test_windows_stay_off_the_main_monitor() {
        assert_eq!(place_for_tests(&[primary(), second()]), (2930, 180, DEFAULT_W, DEFAULT_H));
        assert_eq!(place_for_tests(&[primary()]), (690, 360, DEFAULT_W, DEFAULT_H));
    }

    #[test]
    fn the_first_window_is_made_bigger_for_a_scaled_up_monitor() {
        // 1180 x 720 at 150% is 1770 x 1080 real pixels, centred.
        assert_eq!(place(None, &[big(), second()]), (1035, 540, 1770, 1080));
    }

    #[test]
    fn a_test_window_takes_the_scale_of_the_monitor_it_opens_on() {
        let side = Monitor { name: "DISPLAY2".into(), x: 3840, y: 0, w: 2560, h: 1440, primary: false, scale: 1.25 };
        assert_eq!(place_for_tests(&[big(), side]), (4382, 270, 1475, 900));
    }

    #[test]
    fn a_place_is_handed_to_the_window_library_in_the_main_monitors_units() {
        // The library multiplies by the main monitor's scale when it makes
        // the window, so real pixels are divided by it first.
        assert_eq!(to_points((3000, 300, 1770, 1080), &[big(), second()]), (2000.0, 200.0, 1180.0, 720.0));
        assert_eq!(to_points((3000, 300, 1770, 1080), &[primary(), second()]), (3000.0, 300.0, 1770.0, 1080.0));
        assert_eq!(to_points((10, 20, 30, 40), &[]), (10.0, 20.0, 30.0, 40.0));
    }

    #[test]
    fn where_the_window_was_is_remembered_in_real_pixels() {
        // A window on the 150% monitor: the library reports it in its own
        // units, 1.5 real pixels each.
        let was = saved_from_points((200.0, 100.0), (1180.0, 720.0), 1.5, &[big(), second()]);
        assert_eq!(was, Some(Saved { x: 300, y: 150, w: 1770, h: 1080, monitor: "DISPLAY1".into() }));
        // Opened again, it is the same window in the same place.
        assert_eq!(place(was.as_ref(), &[big(), second()]), (300, 150, 1770, 1080));
    }

    #[test]
    fn a_window_off_every_monitor_isnt_remembered() {
        assert_eq!(saved_from_points((-5000.0, -5000.0), (800.0, 600.0), 1.0, &[primary()]), None);
    }

    #[test]
    fn only_the_main_instance_is_not_a_test_run() {
        assert!(!is_test_run("main", false));
        assert!(is_test_run("main", true), "taking pictures is a test run");
        assert!(is_test_run("test", false));
        assert!(is_test_run("test-life", false));
    }

    #[test]
    fn a_test_run_opens_off_the_main_monitor_wherever_the_window_was_saved() {
        let monitors = [primary(), second()];
        let on_main = Saved { x: 100, y: 100, w: 1000, h: 700, monitor: "DISPLAY1".into() };
        assert_eq!(open_at(true, Some(&on_main), &monitors), (2930, 180, DEFAULT_W, DEFAULT_H));
        assert_eq!(open_at(false, Some(&on_main), &monitors), (100, 100, 1000, 700));
    }

    #[test]
    fn the_monitor_under_a_window_is_found() {
        let monitors = [primary(), second()];
        assert_eq!(monitor_at(3000, 500, &monitors).map(|m| m.name.as_str()), Some("DISPLAY2"));
        assert_eq!(monitor_at(-50, -50, &monitors), None);
    }
}
