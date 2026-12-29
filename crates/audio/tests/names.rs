//! Renames Breakerbox's own channel devices on this PC so Windows shows
//! each by its channel's name ("Game") in place of "Speakers". CHANGES
//! THOSE DEVICES' NAMES IN WINDOWS: it needs `BREAKERBOX_RENAME` (the
//! channels' names, with commas between) and the user's yes.

#[cfg(windows)]
#[test]
#[ignore = "renames sound devices in Windows"]
fn channels_are_named_for_themselves_on_this_pc() {
    use breakerbox_audio::{Flow, endpoints};
    let names: Vec<String> = std::env::var("BREAKERBOX_RENAME").expect("the channels' names").split(',').map(|name| name.trim().to_string()).collect();
    for output in endpoints().expect("outputs").into_iter().filter(|endpoint| endpoint.flow == Flow::Plays) {
        // "Speakers (Game)" and "Speakers (2- Game)" are both the Game channel's.
        let Some(channel) = names.iter().find(|name| output.name.ends_with(&format!("({name})")) || output.name.ends_with(&format!("- {name})"))) else { continue };
        println!("NAME {} -> {channel}: {:?}", output.name, output.rename(channel));
    }
    for output in endpoints().expect("outputs").into_iter().filter(|endpoint| endpoint.flow == Flow::Plays) {
        println!("NOW {}", output.name);
    }
}

/// A read: the programs Windows lists with sound open, by name.
#[cfg(windows)]
#[test]
#[ignore = "reads this PC's programs"]
fn programs_playing_are_named_on_this_pc() {
    let playing = breakerbox_audio::programs_playing().expect("programs");
    let running = breakerbox_audio::programs_running().expect("running");
    println!("RUNNING {}", running.len());
    for (number, name) in playing {
        println!("PLAYING {number} {name}");
    }
}

/// TAKES AN OUTPUT FOR ITSELF AND PLAYS A QUIET TONE ON IT for three
/// seconds: whatever else is playing there stops being heard
/// meanwhile. Needs `BREAKERBOX_ALONE=yes` (the user's yes) and
/// `BREAKERBOX_ALONE_ON` (part of the output's name).
#[cfg(windows)]
#[test]
#[ignore = "takes a sound output for itself and plays a tone"]
fn an_output_is_held_alone_on_this_pc() {
    use breakerbox_audio::{Flow, endpoints, stream::Render};
    assert_eq!(std::env::var("BREAKERBOX_ALONE").as_deref(), Ok("yes"), "needs the user's yes");
    let wanted = std::env::var("BREAKERBOX_ALONE_ON").expect("which output");
    let output = endpoints().expect("outputs").into_iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains(&wanted)).expect("that output");
    let mut alone = match Render::open_alone(&output) {
        Ok(alone) => alone,
        Err(why) => panic!("ALONE refused on {}: {why}", output.name),
    };
    println!("ALONE {} as {:?}", output.name, alone.kind());
    let tone: Vec<f32> = (0..48_000 * 3).flat_map(|frame| [(frame as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.05; 2]).collect();
    let (mut at, started) = (0, std::time::Instant::now());
    while at < tone.len() && started.elapsed().as_secs() < 6 {
        at += alone.write(&tone[at..]).expect("playing") * 2;
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    println!("ALONE took {} of {} frames in {:?}", at / 2, tone.len() / 2, started.elapsed());
    assert_eq!(at, tone.len());
}

/// A read: asks every sound device how loud it is set and how loud its
/// sound is, each on a thread of its own, and says which don't answer
/// within two seconds.
#[cfg(windows)]
#[test]
#[ignore = "reads this PC's sound devices"]
fn every_device_answers_on_this_pc() {
    let count = breakerbox_audio::endpoints().expect("devices").len();
    for place in 0..count {
        let (done, told) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let found = breakerbox_audio::endpoints().expect("devices");
            let Some(endpoint) = found.get(place) else { return };
            let _ = done.send(format!("{} ...", endpoint.name));
            let level = endpoint.level().map(|level| level.now);
            let _ = done.send(format!("{} level {level:?}", endpoint.name));
            let _ = done.send(format!("{} loud {:?}", endpoint.name, endpoint.loud()));
        });
        let mut last = String::from("(never named)");
        let mut steps = 0;
        while let Ok(said) = told.recv_timeout(std::time::Duration::from_secs(2)) {
            (last, steps) = (said, steps + 1);
        }
        println!("ANSWER {} {last}", if steps == 3 { "all" } else { "STUCK AFTER" });
    }
}

/// A read: where Windows has been told to send each program that is
/// playing sound, beside the outputs' own ids.
#[cfg(windows)]
#[test]
#[ignore = "reads this PC's programs"]
fn each_programs_output_is_read_on_this_pc() {
    let outputs = breakerbox_audio::endpoints().expect("outputs");
    for (number, name) in breakerbox_audio::programs_playing().expect("programs") {
        let sent = breakerbox_audio::program_output(number);
        let named = sent.as_ref().and_then(|id| outputs.iter().find(|endpoint| endpoint.id.eq_ignore_ascii_case(id))).map(|endpoint| endpoint.name.clone());
        println!("SENT {name} -> {named:?} ({sent:?})");
    }
}
