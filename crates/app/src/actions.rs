//! What a button can do: one list for controllers, Stream Decks and MIDI
//! gear. Keys and clicks go to Windows the way the live mouse buttons'
//! do; the rest is Breakerbox's own sound and lights. Each is kept by
//! name, so a list put in another order changes nothing.

use crate::micout::MicOut;
use crate::mouse_live::{Act, acts, send};
use crate::scenes::Scenes;
use breakerbox_core::{Lighting, Reply, Request};
use breakerbox_mouse::buttons::Job;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// How far one step goes, in percent.
const STEP: u8 = 5;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Nothing,
    /// A key, a click or a media key, as the mouse's buttons keep theirs.
    Press([u8; 4]),
    MuteMic,
    MuteChannel(String),
    /// A channel by name; no name is the main volume.
    Louder(String),
    Quieter(String),
    /// Follows a knob or a slider.
    Level(String),
    Clip(String),
    StopClips,
    Scene(String),
    LightsOff,
    /// Switches to a profile, by name.
    Profile(String),
    Brighter,
    Dimmer,
    Brightness,
    /// A program or a file.
    Open(String),
}

fn volume_of(channel: &str) -> &str {
    if channel.is_empty() { "Main volume" } else { channel }
}

impl Action {
    pub fn press(job: Job) -> Action {
        if job == Job::Nothing { Action::Nothing } else { Action::Press(job.bytes()) }
    }

    /// In words, for the page.
    pub fn says(&self) -> String {
        match self {
            Action::Nothing => "Nothing".into(),
            Action::Press(bytes) => Job::read(*bytes).says(),
            Action::MuteMic => "Mute microphone".into(),
            Action::MuteChannel(name) => format!("Mute {name}"),
            Action::Louder(name) => format!("{} up", volume_of(name)),
            Action::Quieter(name) => format!("{} down", volume_of(name)),
            Action::Level(name) => format!("{} level", volume_of(name)),
            Action::Clip(name) => format!("Play {name}"),
            Action::StopClips => "Stop all sounds".into(),
            Action::Scene(name) => format!("Lights: {name}"),
            Action::LightsOff => "Lights on or off".into(),
            Action::Profile(name) => format!("Profile: {name}"),
            Action::Brighter => "Lights brighter".into(),
            Action::Dimmer => "Lights dimmer".into(),
            Action::Brightness => "Light brightness".into(),
            Action::Open(path) => format!("Open {}", file_name(path)),
        }
    }

    /// The few words that fit on a key.
    pub fn label(&self) -> String {
        match self {
            Action::Nothing => String::new(),
            Action::MuteMic => "Mic".into(),
            Action::MuteChannel(name) | Action::Clip(name) | Action::Scene(name) | Action::Profile(name) => name.clone(),
            Action::Louder(name) => format!("{} +", if name.is_empty() { "Volume" } else { name }),
            Action::Quieter(name) => format!("{} -", if name.is_empty() { "Volume" } else { name }),
            Action::StopClips => "Stop".into(),
            Action::LightsOff => "Lights".into(),
            Action::Open(path) => file_name(path),
            other => other.says(),
        }
    }

    /// Whether it follows a value and not a press.
    pub fn follows(&self) -> bool {
        matches!(self, Action::Level(_) | Action::Brightness)
    }
}

fn file_name(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.strip_suffix(".exe").or_else(|| name.strip_suffix(".lnk")).unwrap_or(name).to_string()
}

/// What the actions act on.
pub trait World {
    fn sound(&self) -> Option<&dyn MicOut>;
    fn lighting(&self) -> Option<Lighting>;
    fn light(&self, lighting: Lighting);
    fn scenes(&self) -> Scenes;
    fn hand(&self, act: Act);
    fn open(&self, path: &str);
    fn profile(&self, name: &str);
}

/// The one on this PC.
pub struct Here {
    pub engine: Arc<crate::engine::Engine>,
    pub dir: std::path::PathBuf,
}

impl World for Here {
    fn sound(&self) -> Option<&dyn MicOut> {
        crate::micout::everywhere()
    }
    fn lighting(&self) -> Option<Lighting> {
        match self.engine.ask(Request::Cooling) {
            Reply::Cooling(cooling) => Some(cooling.lighting),
            _ => None,
        }
    }
    fn light(&self, lighting: Lighting) {
        self.engine.ask(Request::CoolingLights { lighting });
    }
    fn scenes(&self) -> Scenes {
        Scenes::load(&self.dir)
    }
    fn hand(&self, act: Act) {
        send(act);
    }
    fn profile(&self, name: &str) {
        crate::profiles::ask(name);
    }
    fn open(&self, path: &str) {
        // By way of Windows' own shell, so what opens doesn't get the
        // administrator's rights Breakerbox has.
        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
    }
}

/// Does it. `down` is a press or its end; `value` (0 to 1) comes from a
/// knob or a slider.
pub fn run(world: &dyn World, action: &Action, down: bool, value: Option<f32>) {
    if let Action::Press(bytes) = action {
        acts(Job::read(*bytes), down).into_iter().for_each(|act| world.hand(act));
        return;
    }
    let part = value.map(|value| (value.clamp(0.0, 1.0) * 100.0).round() as u8);
    match action {
        Action::Level(name) => {
            if let (Some(percent), Some(sound)) = (part, world.sound()) {
                level(sound, name, |_| percent);
            }
            return;
        }
        Action::Brightness => {
            if let (Some(percent), Some(lighting)) = (part, world.lighting()) {
                world.light(Lighting { brightness: percent, ..lighting });
            }
            return;
        }
        _ if !down => return,
        _ => {}
    }
    match action {
        Action::MuteMic => {
            if let Some(sound) = world.sound() {
                let mut set = sound.set();
                set.muted = !set.muted;
                sound.change(set);
            }
        }
        Action::MuteChannel(name) => {
            if let Some(sound) = world.sound() {
                let mut set = sound.set();
                if let Some(channel) = set.channels.iter_mut().find(|channel| channel.name == *name) {
                    channel.muted = !channel.muted;
                    sound.change(set);
                }
            }
        }
        Action::Louder(name) => {
            if let Some(sound) = world.sound() {
                level(sound, name, |now| now.saturating_add(STEP));
            }
        }
        Action::Quieter(name) => {
            if let Some(sound) = world.sound() {
                level(sound, name, |now| now.saturating_sub(STEP));
            }
        }
        Action::Clip(name) => {
            if let Some(sound) = world.sound()
                && let Some(place) = sound.set().clips.iter().position(|clip| clip.name == *name)
            {
                sound.play(place);
            }
        }
        Action::StopClips => {
            if let Some(sound) = world.sound() {
                sound.stop_clips();
            }
        }
        Action::Scene(name) => {
            if let (Some(now), Some(scene)) = (world.lighting(), world.scenes().all.into_iter().find(|scene| scene.name == *name)) {
                world.light(crate::scenes::applied(&scene.lighting, &now));
            }
        }
        Action::Profile(name) => world.profile(name),
        Action::LightsOff => {
            if let Some(now) = world.lighting() {
                world.light(Lighting { off: !now.off, ..now });
            }
        }
        Action::Brighter | Action::Dimmer => {
            if let Some(now) = world.lighting() {
                let brightness = if *action == Action::Brighter { now.brightness.saturating_add(STEP).min(100) } else { now.brightness.saturating_sub(STEP) };
                world.light(Lighting { brightness, ..now });
            }
        }
        Action::Open(path) => world.open(path),
        _ => {}
    }
}

/// Changes one channel's level, or the main volume. A channel goes to
/// 200 percent on the page; a button stops at 100, like Windows' own keys.
fn level(sound: &dyn MicOut, name: &str, to: impl Fn(u8) -> u8) {
    if name.is_empty() {
        let now = (sound.look().ears_level * 100.0).round() as u8;
        sound.ears_level(f32::from(to(now).min(100)) / 100.0);
        return;
    }
    let mut set = sound.set();
    if let Some(channel) = set.channels.iter_mut().find(|channel| channel.name == name) {
        let new = to(channel.level).min(channel.level.max(100));
        if new != channel.level {
            channel.level = new;
            sound.change(set);
        }
    }
}

/// Whether what an action switches is off right now (a mute that is on,
/// lights that are out), for a key's picture.
pub fn is_off(world: &dyn World, action: &Action) -> bool {
    match action {
        Action::MuteMic => world.sound().is_some_and(|sound| sound.set().muted),
        Action::MuteChannel(name) => world.sound().is_some_and(|sound| sound.set().channels.iter().any(|channel| channel.name == *name && channel.muted)),
        Action::LightsOff => world.lighting().is_some_and(|lighting| lighting.off),
        _ => false,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::micout::{Channel, ClipSet, Sample};
    use std::cell::RefCell;

    /// A made-up PC that notes what was done.
    #[derive(Default)]
    pub struct Noted {
        pub sound: Sample,
        pub lighting: RefCell<Lighting>,
        pub scenes: Scenes,
        pub acts: RefCell<Vec<Act>>,
        pub opened: RefCell<Vec<String>>,
    }

    impl World for Noted {
        fn sound(&self) -> Option<&dyn MicOut> {
            Some(&self.sound)
        }
        fn lighting(&self) -> Option<Lighting> {
            Some(self.lighting.borrow().clone())
        }
        fn light(&self, lighting: Lighting) {
            *self.lighting.borrow_mut() = lighting;
        }
        fn scenes(&self) -> Scenes {
            self.scenes.clone()
        }
        fn hand(&self, act: Act) {
            self.acts.borrow_mut().push(act);
        }
        fn profile(&self, name: &str) {
            self.opened.borrow_mut().push(format!("profile {name}"));
        }
        fn open(&self, path: &str) {
            self.opened.borrow_mut().push(path.to_string());
        }
    }

    fn press(world: &Noted, action: Action) {
        run(world, &action, true, None);
        run(world, &action, false, None);
    }

    #[test]
    fn sound_actions_go_by_name_and_stop_at_their_ends() {
        let world = Noted::default();
        let mut set = world.sound.set();
        set.channels = vec![Channel { level: 97, ..Channel::new("Music") }, Channel { level: 150, ..Channel::new("Game") }];
        set.clips = vec![ClipSet { name: "Horn".into(), ..ClipSet::plain() }];
        world.sound.change(set);
        press(&world, Action::MuteMic);
        press(&world, Action::MuteChannel("Game".into()));
        press(&world, Action::Louder("Music".into()));
        press(&world, Action::Louder("Game".into()));
        let set = world.sound.set();
        assert_eq!((set.muted, set.channels[1].muted, set.channels[0].level, set.channels[1].level), (true, true, 100, 150), "a channel already past 100 isn't turned down by turning it up");
        assert!(is_off(&world, &Action::MuteMic) && is_off(&world, &Action::MuteChannel("Game".into())) && !is_off(&world, &Action::MuteChannel("Music".into())));
        run(&world, &Action::Level("Music".into()), true, Some(0.25));
        press(&world, Action::Quieter("Music".into()));
        press(&world, Action::MuteMic);
        // One that has been removed since does nothing.
        press(&world, Action::MuteChannel("Gone".into()));
        press(&world, Action::Clip("Gone".into()));
        let set = world.sound.set();
        assert_eq!((set.channels[0].level, set.muted), (20, false));
    }

    #[test]
    fn lights_keys_and_programs_do_as_they_say() {
        let mut world = Noted::default();
        world.scenes.keep("Red", &Lighting { all: [255, 0, 0], brightness: 60, ..Lighting::default() });
        press(&world, Action::Scene("Red".into()));
        press(&world, Action::Brighter);
        assert_eq!((world.lighting.borrow().all, world.lighting.borrow().brightness), ([255, 0, 0], 65));
        press(&world, Action::LightsOff);
        assert!(world.lighting.borrow().off && is_off(&world, &Action::LightsOff));
        run(&world, &Action::Brightness, true, Some(1.0));
        assert_eq!(world.lighting.borrow().brightness, 100);
        press(&world, Action::press(Job::Key { held: 1, key: 6 }));
        assert_eq!(*world.acts.borrow(), [Act::Key(0x1D, true), Act::Key(0x2E, true), Act::Key(0x2E, false), Act::Key(0x1D, false)]);
        press(&world, Action::Open(r"C:\Games\Thing.exe".into()));
        assert_eq!((world.opened.borrow().len(), Action::Open(r"C:\Games\Thing.exe".into()).says()), (1, "Open Thing".to_string()));
    }

    #[test]
    fn an_action_is_kept_and_read_back() {
        for action in [Action::Nothing, Action::press(Job::Media(0xE2)), Action::Louder(String::new()), Action::Scene("Night".into())] {
            let text = serde_json::to_string(&action).unwrap();
            assert_eq!(serde_json::from_str::<Action>(&text).unwrap(), action);
        }
        assert_eq!((Action::Louder(String::new()).says(), Action::press(Job::Nothing)), ("Main volume up".to_string(), Action::Nothing));
    }
}
