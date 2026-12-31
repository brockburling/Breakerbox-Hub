//! Other makers' effects (VST3 plugins) in Breakerbox's chains.
//!
//! A plugin lives on a thread of its own, the plugin host: it is loaded
//! there, its own screen is a window of that thread, and its settings
//! are read and kept there. Only its sound half goes elsewhere: the
//! thread the sound is on asks for it by the effect's number and runs
//! sound through it. So a plugin's screen never holds up Breakerbox's
//! window, and the sound never waits for a screen.
//!
//! A plugin's settings are its own bytes, kept as it writes them in
//! `plugins\<number>.state` in the settings folder.

use crate::micout::Set;
use breakerbox_audio::effects::{Effect, What};
use std::path::{Path, PathBuf};

/// How a plugin in a chain is doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub loading: bool,
    pub problem: Option<String>,
    /// How late it makes the sound, in thousandths of a second.
    pub late_ms: f32,
}

/// The plugins a set's chains ask for: each one's number and file.
pub fn wanted(set: &Set) -> Vec<(u32, String)> {
    let chains = std::iter::once(&set.effects).chain(set.channels.iter().map(|channel| &channel.effects));
    chains
        .flatten()
        .filter_map(|effect| match &effect.what {
            What::Plugin { id, file, .. } => Some((*id, file.clone())),
            _ => None,
        })
        .collect()
}

/// A number for a new plugin that no effect in `taken` has.
pub fn fresh(taken: &[Effect]) -> u32 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut id = (since.subsec_nanos() ^ since.as_secs() as u32) | 1;
    while taken.iter().any(|effect| matches!(&effect.what, What::Plugin { id: has, .. } if *has == id)) {
        id = id.wrapping_add(2);
    }
    id
}

/// The VST3 plugins under `dir`, as (name, file). A plugin is a file or
/// a folder whose name ends in `.vst3`; a folder that is one isn't
/// looked into.
fn found_in(dir: &Path, deeper: u8, into: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ends| ends.eq_ignore_ascii_case("vst3")) {
            if let Some(name) = path.file_stem() {
                into.push((name.to_string_lossy().into_owned(), path.to_string_lossy().into_owned()));
            }
        } else if deeper > 0 && path.is_dir() {
            found_in(&path, deeper - 1, into);
        }
    }
}

fn sorted(mut found: Vec<(String, String)>) -> Vec<(String, String)> {
    found.sort_by_key(|(name, _)| name.to_lowercase());
    found.dedup();
    found
}

/// Where Windows keeps VST3 plugins. Putting one there takes Windows'
/// permission.
fn folder() -> Option<PathBuf> {
    #[cfg(windows)]
    return breakerbox_install::common_files().ok().map(|common| common.join("VST3"));
    #[cfg(not(windows))]
    None
}

/// The VST3 plugins installed on this PC, where Windows keeps them
/// (`Common Files\VST3`), by name. Looked up afresh every few seconds.
pub fn found() -> Vec<(String, String)> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Found = Vec<(String, String)>;
    static LAST: Mutex<Option<(Instant, Found)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((when, found)) = last.as_ref()
        && when.elapsed() < Duration::from_secs(3)
    {
        return found.clone();
    }
    let mut found = Vec::new();
    if let Some(folder) = folder() {
        found_in(&folder, 3, &mut found);
    }
    let found = sorted(found);
    *last = Some((Instant::now(), found.clone()));
    found
}

/// A plugin's two halves' settings as one file: how long the sound
/// half's are, then those, then the controls half's.
fn pack(sound: &[u8], controls: &[u8]) -> Vec<u8> {
    let mut bytes = (sound.len() as u32).to_le_bytes().to_vec();
    bytes.extend_from_slice(sound);
    bytes.extend_from_slice(controls);
    bytes
}

fn unpack(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (long, rest) = bytes.split_first_chunk::<4>()?;
    let long = u32::from_le_bytes(*long) as usize;
    (long <= rest.len()).then(|| rest.split_at(long))
}

/// Says which plugins the chains now ask for: new ones are loaded, ones
/// no longer asked for are let go of (and their settings forgotten).
pub fn keep(set: &Set) {
    let wanted = wanted(set);
    #[cfg(windows)]
    host::keep(wanted);
    #[cfg(not(windows))]
    let _ = wanted;
}

/// Opens a plugin's own screen with its top left corner at `at` (in dots, on the whole desktop).
pub fn show(id: u32, at: (i32, i32)) {
    #[cfg(windows)]
    host::show(id, at);
    #[cfg(not(windows))]
    let _ = (id, at);
}

/// Gives one plugin the settings another has right now: the same
/// plugin in two chains, set alike. The one given to may be at work
/// already, or about to be loaded.
pub fn copy_settings(from: u32, to: u32) {
    #[cfg(windows)]
    host::copy_settings(from, to);
    #[cfg(not(windows))]
    let _ = (from, to);
}

/// How a plugin is doing, once it has been asked for.
pub fn status(id: u32) -> Option<Status> {
    #[cfg(windows)]
    return host::status(id);
    #[cfg(not(windows))]
    {
        let _ = id;
        None
    }
}

#[cfg(windows)]
mod host {
    use super::{Status, pack, unpack};
    use breakerbox_audio::effects::Outside;
    use breakerbox_vst3::{Controls, Plugin, Sound};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock, mpsc};
    use std::time::{Duration, Instant};

    /// The most sound a plugin is given at a time, in frames.
    const MOST_FRAMES: usize = 1024;
    /// How long after the last turn of a control the settings are kept.
    const KEEP_AFTER: Duration = Duration::from_millis(700);
    /// How often an open screen's settings are looked at for changes nobody told of (a preset picked on it).
    const LOOK_EVERY: Duration = Duration::from_secs(5);

    enum Tell {
        Keep(Vec<(u32, String)>),
        Show(u32, (i32, i32)),
        Copy(u32, u32),
    }

    /// A plugin's sound half and what goes with it to the thread the sound is on.
    struct Half {
        sound: Sound,
        /// Controls turned on its screen since the last round of sound.
        turned: Mutex<Vec<(u32, f64)>>,
        problem: Mutex<Option<String>>,
        stopped: AtomicBool,
    }

    struct Lent(Arc<Half>);

    impl Outside for Lent {
        fn run(&mut self, sound: &mut [f32]) {
            if self.0.stopped.load(Ordering::Relaxed) {
                return;
            }
            let turned = std::mem::take(&mut *open(&self.0.turned));
            if let Err(why) = self.0.sound.run_with(sound, &turned) {
                // It is left out from here on: the sound goes through as it comes.
                *open(&self.0.problem) = Some(why);
                self.0.stopped.store(true, Ordering::Relaxed);
            }
        }
    }

    #[derive(Default)]
    struct Shared {
        status: HashMap<u32, Status>,
        halves: HashMap<u32, Arc<Half>>,
    }

    struct Host {
        tell: Mutex<mpsc::Sender<Tell>>,
        shared: Arc<Mutex<Shared>>,
        /// What was last asked for, so the same isn't said twice.
        last: Mutex<Vec<(u32, String)>>,
    }

    static HOST: OnceLock<Host> = OnceLock::new();

    fn open<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
        lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One plugin at work. The screen goes before the plugin.
    struct Loaded {
        controls: Option<Controls>,
        plugin: Plugin,
        file: String,
        half: Arc<Half>,
        /// When a control was last turned, while that isn't kept yet.
        turned_at: Option<Instant>,
        was_showing: bool,
        looked: Instant,
        /// The settings file as it stands, and the controls half's part of it.
        kept: Vec<u8>,
        controls_kept: Vec<u8>,
    }

    fn state_file(id: u32) -> PathBuf {
        breakerbox_core::settings_dir().join("plugins").join(format!("{id}.state"))
    }

    impl Loaded {
        /// Writes the settings down if they have changed.
        fn keep(&mut self, id: u32) {
            if let Some(controls) = &self.controls {
                self.controls_kept = controls.state();
            }
            let bytes = pack(&self.plugin.state(), &self.controls_kept);
            if bytes != self.kept {
                let file = state_file(id);
                if let Some(dir) = file.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if breakerbox_core::write_whole(&file, &bytes).is_ok() {
                    self.kept = bytes;
                }
            }
        }
    }

    /// Why a plugin isn't loaded, going by where it is. The settings file
    /// says which one, and any program can write in that: one from
    /// anywhere else would run with the permission Windows gave Breakerbox.
    pub(super) fn refused(file: &str) -> Option<String> {
        let allowed = super::folder().is_some_and(|folder| breakerbox_core::within(Path::new(file), &folder));
        (!allowed).then(|| r"Only plugins in Common Files\VST3 are loaded. Install this one there.".to_string())
    }

    fn load(id: u32, file: &str) -> Result<Loaded, String> {
        if let Some(why) = refused(file) {
            return Err(why);
        }
        let mut plugin = Plugin::load(Path::new(file), f64::from(breakerbox_audio::mix::RATE), MOST_FRAMES)?;
        let kept = std::fs::read(state_file(id)).unwrap_or_default();
        let mut controls_kept = Vec::new();
        if let Some((sound, controls)) = unpack(&kept) {
            plugin.set_state(sound);
            controls_kept = controls.to_vec();
        }
        let half = Arc::new(Half { sound: plugin.sound(), turned: Mutex::default(), problem: Mutex::default(), stopped: AtomicBool::new(false) });
        Ok(Loaded { controls: None, plugin, file: file.to_string(), half, turned_at: None, was_showing: false, looked: Instant::now(), kept, controls_kept })
    }

    fn run(told: mpsc::Receiver<Tell>, shared: Arc<Mutex<Shared>>) {
        let mut loaded: HashMap<u32, Loaded> = HashMap::new();
        // Plugins that wouldn't load, by file: not tried over and over.
        let mut failed: HashMap<u32, String> = HashMap::new();
        loop {
            // Awake often only while a plugin's screen is open or a change is waiting to be kept: otherwise a word from the window wakes it.
            let busy = loaded.values().any(|has| has.was_showing || has.turned_at.is_some());
            let wait = if busy { Duration::from_millis(15) } else { Duration::from_secs(2) };
            match told.recv_timeout(wait) {
                Ok(Tell::Keep(wanted)) => {
                    let gone: Vec<u32> = loaded.iter().filter(|(id, has)| !wanted.iter().any(|(wanted, file)| wanted == *id && *file == has.file)).map(|(id, _)| *id).collect();
                    for id in gone {
                        open(&shared).halves.remove(&id);
                        drop(loaded.remove(&id));
                        let _ = std::fs::remove_file(state_file(id));
                    }
                    failed.retain(|id, file| wanted.iter().any(|(wanted, of)| wanted == id && of == file));
                    open(&shared).status.retain(|id, _| wanted.iter().any(|(wanted, _)| wanted == id));
                    for (id, file) in wanted {
                        if loaded.contains_key(&id) || failed.contains_key(&id) {
                            continue;
                        }
                        open(&shared).status.insert(id, Status { loading: true, ..Status::default() });
                        let status = match load(id, &file) {
                            Ok(new) => {
                                let late_ms = new.plugin.latency() as f32 * 1000.0 / breakerbox_audio::mix::RATE as f32;
                                open(&shared).halves.insert(id, new.half.clone());
                                loaded.insert(id, new);
                                Status { late_ms, ..Status::default() }
                            }
                            Err(why) => {
                                failed.insert(id, file);
                                Status { problem: Some(why), ..Status::default() }
                            }
                        };
                        open(&shared).status.insert(id, status);
                    }
                }
                Ok(Tell::Show(id, at)) => {
                    if let Some(has) = loaded.get_mut(&id) {
                        match &has.controls {
                            Some(controls) => controls.show(at),
                            None => match has.plugin.controls(at) {
                                Ok(controls) => {
                                    if !has.controls_kept.is_empty() {
                                        controls.set_state(&has.controls_kept);
                                    }
                                    controls.show(at);
                                    has.controls = Some(controls);
                                }
                                Err(why) => {
                                    open(&shared).status.entry(id).or_default().problem = Some(why);
                                }
                            },
                        }
                    }
                }
                Ok(Tell::Copy(from, to)) => {
                    // The settings as they are this moment, where the plugin is at work; as last kept otherwise.
                    let bytes = match loaded.get_mut(&from) {
                        Some(has) => {
                            has.keep(from);
                            has.kept.clone()
                        }
                        None => std::fs::read(state_file(from)).unwrap_or_default(),
                    };
                    if !bytes.is_empty() && from != to {
                        let file = state_file(to);
                        if let Some(dir) = file.parent() {
                            let _ = std::fs::create_dir_all(dir);
                        }
                        let _ = breakerbox_core::write_whole(&file, &bytes);
                        // At work already: it takes them now, and its screen shows them.
                        if let (Some(target), Some((sound, controls))) = (loaded.get_mut(&to), unpack(&bytes)) {
                            target.plugin.set_state(sound);
                            if let Some(screen) = &target.controls {
                                screen.follow(sound);
                                if !controls.is_empty() {
                                    screen.set_state(controls);
                                }
                            }
                            target.controls_kept = controls.to_vec();
                            target.kept = bytes.clone();
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            Controls::pump();
            for (id, has) in &mut loaded {
                let showing = has.controls.as_ref().is_some_and(Controls::showing);
                if let Some(controls) = &has.controls {
                    let turned = controls.turned();
                    if !turned.is_empty() {
                        open(&has.half.turned).extend(turned);
                        has.turned_at = Some(Instant::now());
                    }
                }
                // Kept a moment after the last turn, when the screen is closed, and now and then while it is open.
                let settled = has.turned_at.is_some_and(|at| at.elapsed() >= KEEP_AFTER);
                let closed = has.was_showing && !showing;
                if settled || closed || (showing && has.looked.elapsed() >= LOOK_EVERY) {
                    has.keep(*id);
                    has.turned_at = None;
                    has.looked = Instant::now();
                }
                has.was_showing = showing;
                if let Some(why) = open(&has.half.problem).take() {
                    open(&shared).status.entry(*id).or_default().problem = Some(why);
                }
            }
        }
    }

    fn host() -> &'static Host {
        HOST.get_or_init(|| {
            let (tell, told) = mpsc::channel();
            let shared = Arc::new(Mutex::new(Shared::default()));
            let (for_thread, for_chains) = (shared.clone(), shared.clone());
            breakerbox_audio::effects::lend_from(Arc::new(move |id| open(&for_chains).halves.get(&id).map(|half| Box::new(Lent(half.clone())) as Box<dyn Outside>)));
            let _ = std::thread::Builder::new().name("plugin host".into()).spawn(move || run(told, for_thread));
            Host { tell: Mutex::new(tell), shared, last: Mutex::default() }
        })
    }

    pub(super) fn keep(wanted: Vec<(u32, String)>) {
        // No plugins, and never any: no thread for them either.
        if wanted.is_empty() && HOST.get().is_none() {
            return;
        }
        let host = host();
        let mut last = open(&host.last);
        if *last != wanted {
            *last = wanted.clone();
            let _ = open(&host.tell).send(Tell::Keep(wanted));
        }
    }

    pub(super) fn copy_settings(from: u32, to: u32) {
        if let Some(host) = HOST.get() {
            let _ = open(&host.tell).send(Tell::Copy(from, to));
        }
    }

    pub(super) fn show(id: u32, at: (i32, i32)) {
        if let Some(host) = HOST.get() {
            let _ = open(&host.tell).send(Tell::Show(id, at));
        }
    }

    pub(super) fn status(id: u32) -> Option<Status> {
        open(&HOST.get()?.shared).status.get(&id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn a_plugin_from_anywhere_else_is_not_loaded() {
        let folder = folder().expect("Windows has a folder for plugins");
        assert!(folder.ends_with(r"Common Files\VST3"), "{folder:?}");
        let climbing = folder.join(r"..\..\..\Users\Public\Reverb.vst3");
        for file in [r"C:\Users\Public\Reverb.vst3".to_string(), climbing.to_string_lossy().into_owned()] {
            assert!(host::refused(&file).is_some_and(|why| why.contains("Common Files")), "{file}");
        }
        assert_eq!(host::refused(&folder.join(r"Maker\Reverb.vst3").to_string_lossy()), None);
    }

    fn plugin(id: u32, file: &str) -> Effect {
        Effect { on: true, what: What::Plugin { id, file: file.into(), name: "Some".into() } }
    }

    #[test]
    fn the_plugins_asked_for_are_the_microphones_and_every_channels() {
        let mut set = Set { effects: vec![plugin(3, "a.vst3"), Effect { on: true, what: What::LowCut { hz: 90.0 } }], ..Set::default() };
        let mut channel = crate::micout::Channel::new("Game");
        channel.effects = vec![plugin(9, "b.vst3")];
        set.channels.push(channel);
        assert_eq!(wanted(&set), [(3, "a.vst3".to_string()), (9, "b.vst3".to_string())]);
        assert!(wanted(&Set::default()).is_empty());
        // A new one's number is none of those in its chain, and never nothing.
        let new = fresh(&set.effects);
        assert!(new != 0 && new != 3);
    }

    #[test]
    fn plugins_are_found_by_how_their_names_end_and_a_plugins_folder_isnt_looked_into() {
        let dir = std::env::temp_dir().join(format!("breakerbox-plugins-{}", std::process::id()));
        let inside = dir.join("Maker").join("Bundle.vst3").join("Contents").join("x86_64-win");
        std::fs::create_dir_all(&inside).expect("folders");
        for file in [dir.join("zeta.VST3"), dir.join("Maker").join("Alpha.vst3"), inside.join("Bundle.vst3"), dir.join("notes.txt")] {
            std::fs::write(file, b"").expect("a file");
        }
        let mut found = Vec::new();
        found_in(&dir, 3, &mut found);
        let names: Vec<String> = sorted(found).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["Alpha", "Bundle", "zeta"]);
        let mut shallow = Vec::new();
        found_in(&dir, 0, &mut shallow);
        assert_eq!(shallow.len(), 1, "no deeper than asked");
    }

    #[test]
    fn a_plugins_two_sets_of_settings_go_into_one_file_and_come_back_out() {
        assert_eq!(unpack(&pack(b"sound", b"screen")), Some((&b"sound"[..], &b"screen"[..])));
        assert_eq!(unpack(&pack(b"", b"")), Some((&b""[..], &b""[..])));
        // A file cut short, or not one of ours, is left alone.
        assert_eq!(unpack(&[9, 0, 0, 0, 1, 2]), None);
        assert_eq!(unpack(&[1, 2]), None);
    }

    /// The whole way on this PC, with no microphone: the plugin named by
    /// `BREAKERBOX_VST3` is asked for as an effect, loaded by the plugin
    /// host, lent to a chain on this thread and given a tone; its screen
    /// is opened at `BREAKERBOX_SHOTS_AT` for six seconds, long enough
    /// for its settings to be written down; then it is let go of, its
    /// settings are forgotten and the chain lets the sound through again.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn a_plugin_works_in_a_chain_on_this_pc() {
        use breakerbox_audio::effects::Chain;
        use std::time::{Duration, Instant};
        let file = std::env::var("BREAKERBOX_VST3").expect("the plugin's file");
        let at: Vec<i32> = std::env::var("BREAKERBOX_SHOTS_AT").unwrap_or_else(|_| "900,-1000".into()).split(',').filter_map(|part| part.trim().parse().ok()).collect();
        let effects = vec![plugin(41, &file)];
        keep(&Set { effects: effects.clone(), ..Set::default() });
        let began = Instant::now();
        while status(41).is_none_or(|status| status.loading) {
            assert!(began.elapsed() < Duration::from_secs(20), "the plugin never finished loading");
            std::thread::sleep(Duration::from_millis(20));
        }
        let now = status(41).expect("a status");
        println!("plugin host: loaded in {:.1} s; {now:?}", began.elapsed().as_secs_f32());
        assert_eq!(now.problem, None);
        let mut chain = Chain::default();
        let mut turn = 0.0f32;
        let mut tone = |chain: &mut Chain, effects: &[Effect]| -> f32 {
            let mut loudest = 0.0f32;
            for round in 0..150 {
                let mut sound: Vec<f32> = (0..480)
                    .flat_map(|_| {
                        turn += 1000.0 * std::f32::consts::TAU / 48_000.0;
                        [turn.sin() * 0.25; 2]
                    })
                    .collect();
                chain.run(&mut sound, effects);
                if round >= 100 {
                    loudest = sound.iter().fold(loudest, |most, value| most.max(value.abs()));
                }
            }
            loudest
        };
        let through = tone(&mut chain, &effects);
        println!("plugin host: a 0.250 tone through the chain came out at {through:.3}");
        assert!(through > 0.05 && through < 1.0);
        show(41, (at[0], at[1]));
        let opened = Instant::now();
        while opened.elapsed() < Duration::from_secs(6) {
            tone(&mut chain, &effects);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(status(41).and_then(|status| status.problem), None);
        let kept = breakerbox_core::settings_dir().join("plugins").join("41.state");
        let bytes = std::fs::read(&kept).expect("its settings, written down while its screen was open");
        let (sound, controls) = unpack(&bytes).expect("both halves' settings");
        println!("plugin host: settings kept in {}: {} bytes for the sound half, {} for the controls half", kept.display(), sound.len(), controls.len());
        assert!(!sound.is_empty());
        // Let go of: the chain that still holds its sound half lets the sound through.
        keep(&Set::default());
        let began = Instant::now();
        while status(41).is_some() {
            assert!(began.elapsed() < Duration::from_secs(10), "the plugin was never let go of");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(300));
        let after = tone(&mut chain, &effects);
        println!("plugin host: let go of; the tone now comes out at {after:.3}");
        assert!((after - 0.25).abs() < 0.01 && !kept.exists());
    }
}
