//! On the user's PC only (`--ignored`): loads a VST3 plugin they have
//! installed and runs a made-up tone through it. Nothing reaches the
//! microphone or any sound device.

#![cfg(windows)]

use breakerbox_vst3::Plugin;

/// The plugin named in `BREAKERBOX_VST3` (a `.vst3` file or folder):
/// loaded, a tone run through it as it starts out, and let go of.
#[test]
#[ignore]
fn a_plugin_is_loaded_and_passes_a_tone_on_this_pc() {
    let path = std::path::PathBuf::from(std::env::var("BREAKERBOX_VST3").expect("the plugin's file"));
    let mut plugin = Plugin::load(&path, 48_000.0, 480).expect("loaded");
    println!("VST3 loaded {:?}; {} frames late", plugin.name, plugin.latency());
    let mut turn = 0.0f32;
    let mut loudest = 0.0f32;
    // Two seconds of a 440 Hz tone at half loudness, ten milliseconds at a time.
    for round in 0..200 {
        let mut sound: Vec<f32> = (0..480)
            .flat_map(|_| {
                turn += 440.0 * std::f32::consts::TAU / 48_000.0;
                [turn.sin() * 0.5; 2]
            })
            .collect();
        plugin.run(&mut sound).expect("run");
        assert!(sound.iter().all(|value| value.is_finite()), "the plugin gave back something that isn't sound");
        if round >= 100 {
            loudest = sound.iter().fold(loudest, |most, value| most.max(value.abs()));
        }
    }
    println!("VST3 a tone at 0.500 came out at {loudest:.3}");
    assert!((0.3..0.8).contains(&loudest), "untouched, the plugin should pass the tone on about as loud: {loudest}");
    drop(plugin);
    println!("VST3 let go of");
}

/// The same plugin with its own screen: shown for a few seconds in a
/// window on the side monitor (never the main one), with sound running
/// through it meanwhile, then closed and let go of.
#[test]
#[ignore]
fn a_plugins_own_screen_opens_on_this_pc() {
    let path = std::path::PathBuf::from(std::env::var("BREAKERBOX_VST3").expect("the plugin's file"));
    let mut plugin = Plugin::load(&path, 48_000.0, 480).expect("loaded");
    let controls = plugin.controls((900, -1000)).expect("its controls and screen");
    println!("VST3 {:?} has {} controls; its screen is {} by {} dots; showing: {}", plugin.name, controls.count(), controls.size.0, controls.size.1, controls.showing());
    assert!(controls.count() > 0 && controls.showing());
    controls.raise();
    // How long it stays open: `BREAKERBOX_VST3_SECONDS`, or five.
    let seconds: u64 = std::env::var("BREAKERBOX_VST3_SECONDS").ok().and_then(|seconds| seconds.parse().ok()).unwrap_or(5);
    let began = std::time::Instant::now();
    let mut turned = 0;
    while began.elapsed() < std::time::Duration::from_secs(seconds) && controls.showing() {
        breakerbox_vst3::Controls::pump();
        let mut sound = vec![0.1f32; 960];
        // What is turned on the screen goes to the sound half, as it will in the app.
        let now = controls.turned();
        turned += now.len();
        plugin.run_with(&mut sound, &now).expect("run");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    println!("VST3 {:.0} seconds with its screen open; {turned} turns of a control heard", began.elapsed().as_secs_f32());
    drop(controls);
    drop(plugin);
    println!("VST3 screen closed and let go of");
}

/// Lists the plugin's controls by name, then moves each one whose name
/// has `BREAKERBOX_VST3_CONTROL` in it to `BREAKERBOX_VST3_TO` (0 to 1)
/// and says how loud a tone comes out before and after. No window is
/// left open and nothing reaches a sound device.
#[test]
#[ignore]
fn a_control_moved_changes_the_sound_on_this_pc() {
    let path = std::path::PathBuf::from(std::env::var("BREAKERBOX_VST3").expect("the plugin's file"));
    let mut plugin = Plugin::load(&path, 48_000.0, 480).expect("loaded");
    let controls = plugin.controls((900, -1000)).expect("its controls");
    let list = controls.list();
    for (control, name, usual) in &list {
        println!("VST3 control {control}: {name:?} starts at {usual:.3}");
    }
    let mut turn = 0.0f32;
    let mut tone = |plugin: &mut Plugin, turned: &[(u32, f64)]| -> f32 {
        let mut loudest = 0.0f32;
        for round in 0..150 {
            let mut sound: Vec<f32> = (0..480)
                .flat_map(|_| {
                    turn += 1000.0 * std::f32::consts::TAU / 48_000.0;
                    [turn.sin() * 0.25; 2]
                })
                .collect();
            plugin.run_with(&mut sound, if round == 0 { turned } else { &[] }).expect("run");
            if round >= 100 {
                loudest = sound.iter().fold(loudest, |most, value| most.max(value.abs()));
            }
        }
        loudest
    };
    let before = tone(&mut plugin, &[]);
    if let (Ok(wanted), Ok(to)) = (std::env::var("BREAKERBOX_VST3_CONTROL"), std::env::var("BREAKERBOX_VST3_TO")) {
        let to: f64 = to.parse().expect("a number from 0 to 1");
        let moved: Vec<(u32, f64)> = list.iter().filter(|(_, name, _)| name.to_lowercase().contains(&wanted.to_lowercase())).map(|(control, _, _)| (*control, to)).collect();
        assert!(!moved.is_empty(), "no control is called anything like {wanted:?}");
        let after = tone(&mut plugin, &moved);
        println!("VST3 a 1 kHz tone at 0.250 came out at {before:.3}; with {} control(s) like {wanted:?} at {to}, at {after:.3}", moved.len());
        assert!((after - before).abs() > 0.02, "moving the control changed nothing: {before} then {after}");
    } else {
        println!("VST3 a 1 kHz tone at 0.250 came out at {before:.3}");
    }
    drop(controls);
}

/// A plugin's settings kept and given back: a control is moved, the
/// settings are read, the plugin is let go of and loaded afresh, and
/// with the settings given back it sounds as it did. No window, no
/// sound device.
#[test]
#[ignore]
fn settings_are_kept_and_given_back_on_this_pc() {
    let path = std::path::PathBuf::from(std::env::var("BREAKERBOX_VST3").expect("the plugin's file"));
    let tone = |plugin: &mut Plugin, turned: &[(u32, f64)]| -> f32 {
        let (mut turn, mut loudest) = (0.0f32, 0.0f32);
        for round in 0..150 {
            let mut sound: Vec<f32> = (0..480)
                .flat_map(|_| {
                    turn += 1000.0 * std::f32::consts::TAU / 48_000.0;
                    [turn.sin() * 0.25; 2]
                })
                .collect();
            plugin.run_with(&mut sound, if round == 0 { turned } else { &[] }).expect("run");
            if round >= 100 {
                loudest = sound.iter().fold(loudest, |most, value| most.max(value.abs()));
            }
        }
        loudest
    };
    let mut plugin = Plugin::load(&path, 48_000.0, 480).expect("loaded");
    let fresh = plugin.state();
    let gain = {
        let controls = plugin.controls((900, -1000)).expect("its controls");
        controls.list().into_iter().find(|(_, name, _)| name == "Output Gain").map(|(control, _, _)| control).expect("an Output Gain")
    };
    let (before, turned_down) = (tone(&mut plugin, &[]), tone(&mut plugin, &[(gain, 0.25)]));
    let kept = plugin.state();
    println!("VST3 settings are {} bytes fresh and {} bytes after a change; the tone came out at {before:.3}, then {turned_down:.3}", fresh.len(), kept.len());
    assert!(!kept.is_empty() && kept != fresh, "the settings don't show the change");
    drop(plugin);
    let mut again = Plugin::load(&path, 48_000.0, 480).expect("loaded again");
    let plain = tone(&mut again, &[]);
    assert!(again.set_state(&kept), "the plugin wouldn't take its own settings back");
    let restored = tone(&mut again, &[]);
    println!("VST3 loaded afresh the tone came out at {plain:.3}; with its settings given back, at {restored:.3}");
    assert!((restored - turned_down).abs() < 0.01 && (plain - before).abs() < 0.01);
}
