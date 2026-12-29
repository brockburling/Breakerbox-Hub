//! On the user's PC only (`--ignored`): the cameras' own settings.

#![cfg(windows)]

use breakerbox_camera::{Setting, cameras};
use breakerbox_core::{Kind, Maker};
use breakerbox_devices::{Lister, WindowsLister, holder};

fn camera_hub_is_closed() {
    if let Some(app) = holder(Maker::Elgato, Kind::Camera, &WindowsLister.running()) {
        panic!("{app} is running and has the camera: close it first");
    }
}

/// Reads only: every camera, and how each of its settings stands. The
/// picture isn't started.
#[test]
#[ignore]
fn camera_looked_at_on_this_pc() {
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    println!("CAMERAS {}", cameras.len());
    for camera in &cameras {
        println!("CAMERA {:?} {}", camera.name, camera.path);
        let start = std::time::Instant::now();
        println!("AWAKE {} after {:?}", camera.wait_until_awake(std::time::Duration::from_secs(3)), start.elapsed());
        for setting in Setting::ALL {
            match camera.range(setting) {
                Some(range) => println!("SETTING {setting:?}: {range:?}"),
                None => println!("SETTING {setting:?}: not there ({})", camera.asked(setting)),
            }
        }
    }
}

/// Reads only: asks the Facecam for a few settings again and again over
/// some seconds, to see whether it answers once it has woken.
#[test]
#[ignore]
fn camera_asked_again_on_this_pc() {
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let facecam = cameras.iter().find(|camera| camera.path.to_lowercase().contains("vid_0fd9&pid_0078")).expect("the Facecam");
    for attempt in 0..8 {
        let zoom = facecam.range(Setting::Zoom);
        let brightness = facecam.range(Setting::Brightness);
        let balance = facecam.range(Setting::WhiteBalance);
        println!("AGAIN {attempt}: zoom {zoom:?} brightness {brightness:?} white balance {balance:?} ({})", facecam.asked(Setting::Zoom));
        std::thread::sleep(std::time::Duration::from_millis(700));
    }
}

/// Changes a camera setting, so only with `BREAKERBOX_CAMERA_CHANGES=yes`:
/// the Facecam's zoom goes one step in, is read back, and is put back
/// where it was. The picture isn't started.
#[test]
#[ignore]
fn camera_zoom_changed_and_put_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_CAMERA_CHANGES").as_deref(), Ok("yes"), "this changes a camera setting: the user's yes is needed");
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let facecam = cameras.iter().find(|camera| camera.path.to_lowercase().contains("vid_0fd9&pid_0078")).expect("the Facecam");
    assert!(facecam.wait_until_awake(std::time::Duration::from_secs(3)), "the Facecam didn't answer");
    let before = facecam.range(Setting::Zoom).expect("its zoom");
    println!("ZOOM before {before:?}");
    let other = if before.now < before.highest { before.now + before.step.max(1) } else { before.now - before.step.max(1) };
    println!("ZOOM set to {other}: {:?}", facecam.set(Setting::Zoom, other, false));
    std::thread::sleep(std::time::Duration::from_millis(300));
    println!("ZOOM reads {:?}", facecam.range(Setting::Zoom).map(|range| range.now));
    println!("ZOOM put back to {}: {:?}", before.now, facecam.set(Setting::Zoom, before.now, false));
    std::thread::sleep(std::time::Duration::from_millis(300));
    let after = facecam.range(Setting::Zoom).expect("its zoom");
    println!("ZOOM after {after:?}");
    assert_eq!(after.now, before.now, "the zoom wasn't put back");
}

/// Reads only: what the Facecam is made of, the picture settings past
/// the ones with names, and three values kept in the maker's own part
/// (metering, noise reduction, shutter speed).
#[test]
#[ignore]
fn camera_extension_looked_at_on_this_pc() {
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let facecam = cameras.iter().find(|camera| camera.path.to_lowercase().contains("vid_0fd9&pid_0078")).expect("the Facecam");
    assert!(facecam.wait_until_awake(std::time::Duration::from_secs(3)), "the Facecam didn't answer");
    for number in 10..=19 {
        println!("RAW picture {number}: {:?}", facecam.raw_picture(number));
    }
    let own = breakerbox_camera::GUID::from_u128(0xa8e5782b_36e6_4fa1_87f8_83e32b323124);
    let parts = facecam.parts();
    println!("PARTS {parts:?}");
    for part in 0..parts.map(|parts| parts.len()).unwrap_or(0) as u32 {
        for (name, number, length) in [("metering", 8u32, 1usize), ("noise reduction", 18, 1), ("shutter", 20, 4)] {
            println!("PART {part} {name} ({number}): {:02X?}", facecam.part_value(part, own, number, length));
        }
    }
}

/// Changes two camera settings, so only with
/// `BREAKERBOX_CAMERA_CHANGES=yes`: noise reduction and the power line
/// setting are each flipped, read back, and put back as they were.
#[test]
#[ignore]
fn camera_extras_changed_and_put_back_on_this_pc() {
    assert_eq!(std::env::var("BREAKERBOX_CAMERA_CHANGES").as_deref(), Ok("yes"), "this changes camera settings: the user's yes is needed");
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let facecam = cameras.iter().find(|camera| camera.path.to_lowercase().contains("vid_0fd9&pid_0078")).expect("the Facecam");
    assert!(facecam.wait_until_awake(std::time::Duration::from_secs(3)), "the Facecam didn't answer");
    let own = breakerbox_camera::GUID::from_u128(0xa8e5782b_36e6_4fa1_87f8_83e32b323124);
    let pause = || std::thread::sleep(std::time::Duration::from_millis(300));

    let before = facecam.part_value(2, own, 18, 1).expect("noise reduction");
    let other = [if before[0] == 0 { 1u8 } else { 0 }];
    println!("NOISE before {before:02X?}; set {other:02X?}: {:?}", facecam.set_part_value(2, own, 18, &other));
    pause();
    println!("NOISE reads {:02X?}", facecam.part_value(2, own, 18, 1));
    println!("NOISE put back: {:?}", facecam.set_part_value(2, own, 18, &before));
    pause();
    let after = facecam.part_value(2, own, 18, 1).expect("noise reduction");
    println!("NOISE after {after:02X?}");

    let line = facecam.raw_picture(13).expect("the power line setting");
    let other = if line.now == 2 { 1 } else { 2 };
    println!("LINE before {}; set {other}: {:?}", line.now, facecam.set_raw_picture(13, other));
    pause();
    println!("LINE reads {:?}", facecam.raw_picture(13).map(|range| range.now));
    println!("LINE put back: {:?}", facecam.set_raw_picture(13, line.now));
    pause();
    let line_after = facecam.raw_picture(13).expect("the power line setting");
    println!("LINE after {}", line_after.now);
    assert_eq!((after, line_after.now), (before, line.now), "something wasn't put back");
}

/// Reads the picture of each camera for a moment, twice over (the light
/// comes on meanwhile; no setting is changed), and says how many
/// pictures came and how big. With `BREAKERBOX_SHOTS` set, the last one
/// is kept there as `preview.ppm`.
#[test]
#[ignore]
fn camera_preview_on_this_pc() {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let mut shown = 0;
    for camera in &cameras {
        if !camera.wait_until_awake(Duration::from_secs(3)) {
            println!("PREVIEW {:?}: no settings of its own, left alone", camera.name);
            continue;
        }
        for turn in 1..=2 {
            let got: Arc<Mutex<(usize, Option<breakerbox_camera::Frame>)>> = Arc::default();
            let into = got.clone();
            let began = Instant::now();
            let preview = match camera.preview(if turn == 1 { 640 } else { 1920 }, if turn == 1 { 15 } else { 60 }, move |frame| {
                let mut got = into.lock().unwrap();
                (got.0, got.1) = (got.0 + 1, Some(frame));
            }) {
                Ok(preview) => preview,
                Err(why) => panic!("PREVIEW {:?} turn {turn}: {why}", camera.name),
            };
            println!("PREVIEW {:?} turn {turn}: reading at {:?}, {} a second, started in {:?}", camera.name, preview.size, preview.per_second, began.elapsed());
            let enough = if turn == 1 { 5 } else { 60 };
            while got.lock().unwrap().0 < enough && began.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let took = began.elapsed();
            let stopping = Instant::now();
            drop(preview);
            let (count, last) = std::mem::take(&mut *got.lock().unwrap());
            let last = last.unwrap_or_else(|| panic!("PREVIEW {:?} turn {turn}: no picture in {took:?}", camera.name));
            let lit = last.rgba.chunks(4).filter(|dot| dot[0] > 16 || dot[1] > 16 || dot[2] > 16).count();
            println!("PREVIEW {:?} turn {turn}: {count} pictures in {took:?}, {}x{}, {lit} dots not black, stopped in {:?}", camera.name, last.width, last.height, stopping.elapsed());
            assert_eq!(last.rgba.len(), (last.width * last.height * 4) as usize);
            assert!(last.width <= if turn == 1 { 640 } else { 1920 } && count >= 5);
            if let Some(dir) = std::env::var_os("BREAKERBOX_SHOTS") {
                let mut file = format!("P6\n{} {}\n255\n", last.width, last.height).into_bytes();
                file.extend(last.rgba.chunks(4).flat_map(|dot| [dot[0], dot[1], dot[2]]));
                std::fs::write(std::path::Path::new(&dir).join("preview.ppm"), file).expect("the picture kept");
            }
        }
        // How the camera's own kind of picture keeps its colors, at
        // each size and smoothness Breakerbox reads it at.
        for (wide, per_second) in [(1920, 60), (1920, 30), (1280, 60), (640, 30)] {
            type Spread = (u32, u32, u8, u8, u8, u8);
            let got: Arc<Mutex<Option<Spread>>> = Arc::default();
            let into = got.clone();
            let preview = camera.preview_as(true, wide, per_second, move |taken| {
                if let breakerbox_camera::Taken::Nv12 { bytes, wide, high, .. } = taken {
                    let dots = (wide * high) as usize;
                    let (low, top) = (*bytes[..dots].iter().min().unwrap(), *bytes[..dots].iter().max().unwrap());
                    let (low_color, top_color) = (*bytes[dots..].iter().min().unwrap(), *bytes[dots..].iter().max().unwrap());
                    *into.lock().unwrap() = Some((wide, high, low, top, low_color, top_color));
                    let share = |wanted: &dyn Fn(u8) -> bool| bytes[..dots].iter().filter(|bright| wanted(**bright)).count() * 1000 / dots;
                    if wide == 1920 {
                        println!("SPREAD per thousand dots: under 8: {}, under 16: {}, 16 to 235: {}, over 235: {}, over 250: {}", share(&|b| b < 8), share(&|b| b < 16), share(&|b| (16..=235).contains(&b)), share(&|b| b > 235), share(&|b| b > 250));
                    }
                }
            });
            match preview {
                Ok(preview) => {
                    std::thread::sleep(Duration::from_millis(700));
                    println!("COLORS asked {wide} at {per_second}: reads {:?} at {}, kind {:?}, {:?}, darkest/lightest/colors {:?}", preview.size, preview.per_second, String::from_utf8_lossy(&preview.colors.kind), preview.colors, got.lock().unwrap());
                }
                Err(why) => println!("COLORS asked {wide} at {per_second}: {why}"),
            }
        }
        // Its settings still answer afterwards.
        println!("PREVIEW {:?}: zoom afterwards {:?}", camera.name, camera.range(Setting::Zoom).map(|range| range.now));
        shown += 1;
    }
    assert!(shown > 0, "no camera to show");
}

/// Only looks: whether NVIDIA's video effects (background blur and the
/// rest) are installed on this PC, and which of their files are there.
#[test]
#[ignore]
fn nvidia_video_effects_on_this_pc() {
    let mut places: Vec<std::path::PathBuf> = ["NV_VIDEO_EFFECTS_PATH", "NV_AR_SDK_PATH", "NVVFX_SDK_DIR"].iter().filter_map(std::env::var_os).map(Into::into).collect();
    for root in ["ProgramFiles", "ProgramW6432"].iter().filter_map(std::env::var_os) {
        let nvidia = std::path::Path::new(&root).join("NVIDIA Corporation");
        places.push(nvidia.clone());
    }
    places.dedup();
    for place in &places {
        println!("NVIDIA place {}: {}", place.display(), if place.is_dir() { "there" } else { "not there" });
        let Ok(entries) = std::fs::read_dir(place) else { continue };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            println!("NVIDIA   {name}");
            let lower = name.to_lowercase();
            let ours = ["video effects", "broadcast", "ar sdk", "maxine", "vfx"].iter().any(|word| lower.contains(word));
            for file in std::fs::read_dir(entry.path()).into_iter().flatten().flatten().take(if ours { 80 } else { 0 }) {
                println!("NVIDIA     {}", file.file_name().to_string_lossy());
            }
        }
    }
}

/// Runs NVIDIA's background blur on a made-up picture a few times (the
/// graphics card works for a moment; no camera is touched), and says how
/// long setting up and each picture took.
#[test]
#[ignore]
fn nvidia_blur_on_this_pc() {
    use breakerbox_camera::nvidia::{Blur, folder};
    use std::time::Instant;
    println!("BLUR folder {:?}", folder());
    let (wide, high) = (640u32, 360u32);
    let made_up = || breakerbox_camera::Frame { width: wide, height: high, rgba: (0..high).flat_map(|row| (0..wide).flat_map(move |dot| [(dot % 256) as u8, (row % 256) as u8, ((dot / 8 + row / 8) % 2 * 200) as u8, 255])).collect() };
    let began = Instant::now();
    let mut blur = match Blur::new(wide, high) {
        Ok(blur) => blur,
        Err(why) => panic!("BLUR couldn't be set up after {:?}: {why}", began.elapsed()),
    };
    println!("BLUR set up in {:?}", began.elapsed());
    for turn in 1..=5 {
        let mut frame = made_up();
        let began = Instant::now();
        if let Err(why) = blur.run(&mut frame, 0.7) {
            panic!("BLUR turn {turn}: {why}");
        }
        let changed = frame.rgba.iter().zip(made_up().rgba.iter()).filter(|(now, was)| now != was).count();
        println!("BLUR turn {turn}: {:?}, {changed} bytes changed", began.elapsed());
        assert_eq!(frame.rgba.len(), (wide * high * 4) as usize);
        // No person in it: all of it is background, so it is blurred.
        assert!(changed > 1000, "the picture came back as it went");
    }
    // The same at full size, handed over as NV12: stripes of light and
    // dark, with some color.
    let (wide, high) = (1920u32, 1080u32);
    let made_up = || -> Vec<u8> { (0..high).flat_map(|row| (0..wide).map(move |dot| if (dot / 16 + row / 16) % 2 == 0 { 200 } else { 40 })).chain((0..wide * high / 2).map(|at| if at % 2 == 0 { 110 } else { 150 })).collect() };
    let mut blur = Blur::new(wide, high).unwrap_or_else(|why| panic!("BLUR at full size: {why}"));
    for turn in 1..=5 {
        let mut nv12 = made_up();
        let began = Instant::now();
        if let Err(why) = blur.run_nv12(&mut nv12, wide, high, 0.7) {
            panic!("BLUR nv12 turn {turn}: {why}");
        }
        let was = made_up();
        let changed = nv12.iter().zip(was.iter()).filter(|(now, was)| now != was).count();
        let dots = (wide * high) as usize;
        let mean = |bytes: &[u8]| bytes.iter().map(|byte| u64::from(*byte)).sum::<u64>() / bytes.len() as u64;
        println!("BLUR nv12 turn {turn}: {:?}, {changed} bytes changed, brightness {} -> {}, color {} -> {}", began.elapsed(), mean(&was[..dots]), mean(&nv12[..dots]), mean(&was[dots..]), mean(&nv12[dots..]));
        assert!(changed > 1000, "the picture came back as it went");
        // Blurred, not recolored: brightness and color stay about where they were.
        assert!(mean(&nv12[..dots]).abs_diff(mean(&was[..dots])) <= 6 && mean(&nv12[dots..]).abs_diff(mean(&was[dots..])) <= 6, "the picture's colors moved");
    }
}

/// Changes camera settings, so only with `BREAKERBOX_CAMERA_CHANGES=yes`:
/// with the picture running, tries a few values of Brightness (which is
/// exposure compensation while exposure is automatic) and both ways of
/// metering, says how bright and how colored the picture comes out at
/// each, and puts everything back as it was.
#[test]
#[ignore]
fn camera_exposure_tried_on_this_pc() {
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    assert_eq!(std::env::var("BREAKERBOX_CAMERA_CHANGES").as_deref(), Ok("yes"), "this changes camera settings: the user's yes is needed");
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let camera = cameras.iter().find(|camera| breakerbox_camera::facecam::is(&camera.path)).expect("the Facecam");
    assert!(camera.wait_until_awake(Duration::from_secs(3)));
    for setting in Setting::ALL {
        if let Some(range) = camera.range(setting) {
            println!("EXPOSURE now {setting:?}: {} (auto {}), usual {}, {}..{}", range.now, range.auto, range.usual, range.lowest, range.highest);
        }
    }
    // Mean brightness of the whole picture and of its middle third, the
    // share of dots blown out, and the mean of each color in the middle.
    type Stats = (u32, u32, u32, u32, u32);
    let stats: Arc<Mutex<Option<Stats>>> = Arc::default();
    let into = stats.clone();
    let _preview = camera
        .preview_as(true, 1920, 30, move |taken| {
            if let breakerbox_camera::Taken::Nv12 { bytes, wide, high, .. } = taken {
                let (wide, high) = (wide as usize, high as usize);
                let dots = wide * high;
                let mean = |sum: u64, count: usize| (sum / count.max(1) as u64) as u32;
                let whole = mean(bytes[..dots].iter().map(|b| u64::from(*b)).sum(), dots);
                let (mut middle, mut count) = (0u64, 0usize);
                for row in high / 3..high * 2 / 3 {
                    middle += bytes[row * wide + wide / 3..row * wide + wide * 2 / 3].iter().map(|b| u64::from(*b)).sum::<u64>();
                    count += wide / 3;
                }
                let blown = (bytes[..dots].iter().filter(|b| **b > 250).count() * 1000 / dots) as u32;
                let (mut u, mut v, mut colors) = (0u64, 0u64, 0usize);
                for row in high / 6..high / 3 {
                    for pair in bytes[dots + row * wide + wide / 3..dots + row * wide + wide * 2 / 3].as_chunks::<2>().0 {
                        u += u64::from(pair[0]);
                        v += u64::from(pair[1]);
                        colors += 1;
                    }
                }
                *into.lock().unwrap() = Some((whole, mean(middle, count), blown, mean(u, colors), mean(v, colors)));
            }
        })
        .expect("the picture");
    let settle = |what: &str| {
        std::thread::sleep(Duration::from_millis(2500));
        println!("EXPOSURE {what}: whole/middle brightness, blown per thousand, middle colors {:?}", stats.lock().unwrap());
    };
    settle("as it is");
    let brightness = camera.range(Setting::Brightness).expect("brightness");
    for value in [100, 128, 160, 190] {
        camera.set(Setting::Brightness, value, false).expect("brightness set");
        settle(&format!("brightness {value}"));
    }
    camera.set(Setting::Brightness, brightness.now, false).expect("brightness put back");
    let own = breakerbox_camera::GUID::from_u128(breakerbox_camera::facecam::OWN);
    if let Some(part) = camera.own_part(own, breakerbox_camera::facecam::NOISE_REDUCTION) {
        let was = camera.part_value(part, own, breakerbox_camera::facecam::METERING, 1).expect("metering");
        for way in [1u8, 2] {
            camera.set_part_value(part, own, breakerbox_camera::facecam::METERING, &[way]).expect("metering set");
            settle(&format!("metering {way} (1 center, 2 whole picture)"));
        }
        camera.set_part_value(part, own, breakerbox_camera::facecam::METERING, &was).expect("metering put back");
    }
    settle("put back");
    println!("EXPOSURE brightness back at {:?}", camera.range(Setting::Brightness).map(|range| range.now));
}

/// Changes nothing: reads the Facecam's picture at 60 a second for five
/// seconds and says how evenly the pictures arrive.
#[test]
#[ignore]
fn camera_picture_timing_on_this_pc() {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    camera_hub_is_closed();
    let cameras = cameras().expect("the cameras");
    let camera = cameras.iter().find(|camera| breakerbox_camera::facecam::is(&camera.path)).expect("the Facecam");
    assert!(camera.wait_until_awake(Duration::from_secs(3)));
    for setting in [Setting::Brightness, Setting::Exposure] {
        println!("TIMING {setting:?}: {:?}", camera.range(setting).map(|range| (range.now, range.auto)));
    }
    let times: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let into = times.clone();
    let preview = camera.preview_as(true, 1920, 60, move |_| into.lock().unwrap().push(Instant::now())).expect("the picture");
    println!("TIMING asked 60, given {:?} at {} a second", preview.size, preview.per_second);
    // With BREAKERBOX_TEST_ASKING=1 the camera's settings are read all
    // the while, the way the Camera page has them read (nothing is set).
    if std::env::var("BREAKERBOX_TEST_ASKING").is_ok() {
        let began = Instant::now();
        let (mut reads, mut longest) = (0u32, Duration::ZERO);
        while began.elapsed() < Duration::from_secs(6) {
            let at = Instant::now();
            for setting in Setting::ALL {
                let _ = camera.range(setting);
            }
            reads += 1;
            longest = longest.max(at.elapsed());
            std::thread::sleep(Duration::from_millis(400));
        }
        println!("TIMING settings read {reads} times meanwhile, the longest taking {longest:?}");
    } else {
        std::thread::sleep(Duration::from_secs(6));
    }
    let times = times.lock().unwrap().clone();
    // The first second is the camera settling.
    let gaps: Vec<f64> = times.windows(2).skip(60).map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0).collect();
    assert!(gaps.len() > 30, "too few pictures: {}", times.len());
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    let mut sorted = gaps.clone();
    sorted.sort_by(f64::total_cmp);
    println!("TIMING {} pictures; gap mean {mean:.1} ms, least {:.1}, middle {:.1}, 95th {:.1}, most {:.1}; over 25 ms: {}, under 8 ms: {}", gaps.len(), sorted[0], sorted[sorted.len() / 2], sorted[sorted.len() * 95 / 100], sorted[sorted.len() - 1], gaps.iter().filter(|gap| **gap > 25.0).count(), gaps.iter().filter(|gap| **gap < 8.0).count());
}
