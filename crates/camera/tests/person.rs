//! The person found, and what is behind them blurred or replaced, on a
//! real picture: NASA's portrait of Eileen Collins, which is free for
//! anyone to use, at 256 by 144 (`astronaut.nv12`).

use breakerbox_camera::person::Finder;

/// The portrait, each dot drawn `times` as large.
fn portrait(times: usize) -> (Vec<u8>, usize, usize) {
    let small = include_bytes!("astronaut.nv12");
    let (wide, high) = (256 * times, 144 * times);
    let mut picture = Vec::with_capacity(wide * high * 3 / 2);
    for row in 0..high {
        picture.extend((0..wide).map(|at| small[row / times * 256 + at / times]));
    }
    for row in 0..high / 2 {
        picture.extend((0..wide).map(|at| small[256 * 144 + row / times * 256 + at / 2 / times * 2 + at % 2]));
    }
    (picture, wide, high)
}

/// How much neighboring dots differ around a place, given in parts of the picture.
fn detail(picture: &[u8], wide: usize, high: usize, (across, down): (f32, f32)) -> u32 {
    let (across, down) = ((across * wide as f32) as usize, (down * high as f32) as usize);
    (down - 20..down + 20).flat_map(|row| (across - 20..across + 20).map(move |at| row * wide + at)).map(|at| u32::from(picture[at].abs_diff(picture[at + 4]))).sum()
}

/// Her eyes and mouth, and the shuttle and the flag behind her.
const HERS: [(f32, f32); 3] = [(0.40, 0.35), (0.48, 0.35), (0.43, 0.50)];
const BEHIND: [(f32, f32); 3] = [(0.77, 0.62), (0.80, 0.20), (0.06, 0.20)];

#[test]
fn the_background_is_blurred_and_the_person_is_not() {
    let (before, wide, high) = portrait(4);
    let mut finder = Finder::new(wide as u32, high as u32).unwrap();
    assert_eq!(finder.size(), (wide as u32, high as u32));
    let mut after = before.clone();
    finder.run_nv12(&mut after, wide as u32, high as u32, 0.5).unwrap();
    for place in HERS {
        let (was, is) = (detail(&before, wide, high, place), detail(&after, wide, high, place));
        assert!(is.abs_diff(was) * 20 <= was, "her face changed at {place:?}: {was} to {is}");
    }
    for place in BEHIND {
        let (was, is) = (detail(&before, wide, high, place), detail(&after, wide, high, place));
        assert!(is * 3 < was * 2, "not blurred at {place:?}: {was} to {is}");
    }
    // Blurred, not darkened or tinted.
    let middle = |plane: &[u8]| plane.iter().map(|value| u64::from(*value)).sum::<u64>() / plane.len() as u64;
    assert!(middle(&before[..wide * high]).abs_diff(middle(&after[..wide * high])) <= 2);
    assert!(middle(&before[wide * high..]).abs_diff(middle(&after[wide * high..])) <= 2);
}

#[test]
fn a_picture_goes_behind_the_person() {
    let (before, wide, high) = portrait(4);
    let mut finder = Finder::new(wide as u32, high as u32).unwrap();
    let mut after = before.clone();
    let behind = vec![90u8; before.len()];
    finder.run_picture_nv12(&mut after, wide as u32, high as u32, &behind).unwrap();
    let at = |(across, down): (f32, f32)| (down * high as f32) as usize * wide + (across * wide as f32) as usize;
    for place in HERS {
        assert!(after[at(place)].abs_diff(before[at(place)]) <= 1, "her face changed at {place:?}");
    }
    for place in BEHIND {
        assert_eq!(after[at(place)], 90, "still what was there at {place:?}");
    }
}

#[test]
fn an_empty_room_is_blurred_all_over_and_odd_sizes_dont_trip_it() {
    for (wide, high) in [(1280u32, 720u32), (854, 480), (322, 242), (34, 32)] {
        let mut finder = Finder::new(wide, high).unwrap();
        // Stripes, two dots each.
        let mut picture: Vec<u8> = (0..wide * high * 3 / 2).map(|at| if at >= wide * high { 128 } else if at % wide / 2 % 2 == 0 { 60 } else { 180 }).collect();
        for strength in [0.0, 1.0, 7.0] {
            finder.run_nv12(&mut picture, wide, high, strength).unwrap();
        }
        let middle = (high / 2 * wide + wide / 2) as usize;
        assert!(picture[middle].abs_diff(picture[middle + 2]) < 30, "stripes still there at {wide} by {high}");
        assert!(finder.run_nv12(&mut picture[1..], wide, high, 0.5).is_err());
        assert!(finder.run_nv12(&mut picture, wide + 2, high, 0.5).is_err());
        assert!(finder.run_picture_nv12(&mut picture, wide, high, &[0; 9]).is_err());
    }
    assert!(Finder::new(0, 0).is_err() && Finder::new(641, 480).is_err());
}

/// How long it takes on this PC. Run by hand.
#[test]
#[ignore = "takes a few seconds and only tells how long"]
fn how_long_the_own_blur_takes_on_this_pc() {
    for (wide, high) in [(1280u32, 720u32), (1920, 1080)] {
        let mut finder = Finder::new(wide, high).unwrap();
        let mut picture = vec![90u8; (wide * high * 3 / 2) as usize];
        let mut times: Vec<_> = (0..120)
            .map(|_| {
                std::thread::sleep(std::time::Duration::from_millis(12));
                let start = std::time::Instant::now();
                finder.run_nv12(&mut picture, wide, high, 0.5).unwrap();
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("BLUR {wide} by {high}: fast {:?}, middle {:?}, slow {:?}", times[12], times[60], times[108]);
    }
}
