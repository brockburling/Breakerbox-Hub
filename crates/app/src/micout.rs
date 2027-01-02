//! Mic out: the microphone other programs pick, made by Breakerbox. The
//! real microphone is taken in, set to its loudness, joined by any
//! soundboard clips, and played into VB-CABLE's "CABLE Input"; other
//! programs record it from "CABLE Output". What the user should hear of
//! it (the clips, and their own voice if asked) goes to what they
//! listen on. Runs on a thread of its own for as long as the program.

use breakerbox_audio::effects::{Effect, What};
use std::path::{Path, PathBuf};

/// One soundboard clip: a WAV file, and how loud it plays.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct ClipSet {
    pub name: String,
    pub path: PathBuf,
    /// Percent, 0 to 200.
    pub level: u8,
    /// What pressing it does while it is already playing.
    #[serde(default)]
    pub press: Press,
    /// The part of it that is played, in thousandths of a second from
    /// its start: from here to there (0: to its end).
    #[serde(default)]
    pub start_ms: u32,
    #[serde(default)]
    pub end_ms: u32,
    /// How long it takes to come up to full and to die away, in thousandths of a second.
    #[serde(default)]
    pub fade_in_ms: u32,
    #[serde(default)]
    pub fade_out_ms: u32,
    /// The category it is filed under on the soundboard; none is "".
    #[serde(default)]
    pub category: String,
    /// Its tile's color and small picture, as a channel's.
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub icon: u8,
    /// The keys that play it from any program, if it has any.
    #[serde(default)]
    pub shortcut: Option<crate::hotkeys::Shortcut>,
    /// A picture of the user's own for its tile (a PNG or JPEG file), if it has one.
    #[serde(default)]
    pub picture: Option<PathBuf>,
}

impl ClipSet {
    /// A sound with nothing set: for filling in the rest of one.
    pub fn plain() -> ClipSet {
        ClipSet { name: String::new(), path: PathBuf::new(), level: 100, press: Press::default(), start_ms: 0, end_ms: 0, fade_in_ms: 0, fade_out_ms: 0, category: String::new(), color: 0, icon: 0, shortcut: None, picture: None }
    }

    /// Whether any of it is cut off or faded.
    pub fn shaped(&self) -> bool {
        self.start_ms > 0 || self.end_ms > 0 || self.fade_in_ms > 0 || self.fade_out_ms > 0
    }
}

/// What a press on a sound does.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Press {
    /// Plays it; pressed again while it plays, stops it early.
    Stop,
    /// Plays it; pressed again, starts it over.
    Restart,
    /// Every press plays it once more, over the last.
    #[default]
    Overlap,
    /// Plays it round and round until it is pressed again.
    Loop,
}

impl Press {
    pub fn all() -> [Press; 4] {
        [Press::Stop, Press::Restart, Press::Overlap, Press::Loop]
    }

    pub fn name(self) -> &'static str {
        match self {
            Press::Stop => "Stop",
            Press::Restart => "Restart",
            Press::Overlap => "Overlap",
            Press::Loop => "Loop",
        }
    }

    pub fn says(self) -> &'static str {
        match self {
            Press::Stop => "Press again to stop the sound early.",
            Press::Restart => "Press again to start the sound over.",
            Press::Overlap => "Each press plays the sound over the last one.",
            Press::Loop => "Repeats until you press again.",
        }
    }

    /// What a press comes to: whether what is playing of this sound is
    /// taken away first, and whether it is then played (afresh).
    pub fn pressed(self, playing: bool) -> (bool, bool) {
        match (self, playing) {
            (Press::Overlap, _) | (_, false) => (false, true),
            (Press::Restart, true) => (true, true),
            (Press::Stop | Press::Loop, true) => (true, false),
        }
    }
}

/// A channel: a speaker of Breakerbox's own that programs play into
/// ("Speakers (Game)" in Windows), mixed into what the user hears.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Channel {
    pub name: String,
    /// What Windows knows the device by: kept for as long as the
    /// channel keeps its name.
    pub serial: String,
    /// Percent, 0 to 200.
    pub level: u8,
    #[serde(default)]
    pub muted: bool,
    /// Whether other people hear it too, through Mic out.
    #[serde(default)]
    pub to_mic: bool,
    /// Whether it is what Windows plays into unless a program picks
    /// another output (one channel at most).
    #[serde(default)]
    pub usual: bool,
    /// The programs that play into it, by their files' names
    /// ("Discord.exe"): sent here whenever they are running.
    #[serde(default)]
    pub programs: Vec<String>,
    /// Whether it is left out of the Stream mix.
    #[serde(default)]
    pub off_stream: bool,
    /// The effects on its sound, in order.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// Which of the channel colors it has (0 to 5).
    #[serde(default)]
    pub color: u8,
    /// Whether every program with no channel of its own plays into
    /// this one (one channel at most).
    #[serde(default)]
    pub the_rest: bool,
    /// How loud it is in Mic out and in the Stream mix, beside its own
    /// level (percent, 0 to 200; 100 is as loud as the user hears it).
    #[serde(default = "hundred")]
    pub mic_level: u8,
    #[serde(default = "hundred")]
    pub stream_level: u8,
    /// A small picture beside its name: 0 is a plain dot.
    #[serde(default)]
    pub icon: u8,
    /// Whether it goes into the second mix, and how loud there.
    #[serde(default)]
    pub in_second: bool,
    #[serde(default = "hundred")]
    pub second_level: u8,
    /// The mixes of the user's own it is in, with its level and mute in each.
    #[serde(default)]
    pub in_mixes: Vec<InMix>,
    /// On a channel for games: a game added starts as loud as it comes,
    /// not turned down.
    #[serde(default)]
    pub games_start_full: bool,
    /// How loud a game added starts, in percent of its own volume in Windows.
    #[serde(default = "half")]
    pub games_start_at: u8,
    /// Kept out of screen shares: the people watching don't hear
    /// themselves back. With it on for any channel, what the user
    /// listens on is held for Breakerbox alone (`Set::listen_alone`).
    #[serde(default)]
    pub out_of_shares: bool,
}

/// A mix of the user's own: a named sum of channels that plays on the
/// outputs ticked for it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Mix {
    /// Its own number, which channels go by: never 0, never used twice.
    pub id: u32,
    pub name: String,
    /// The outputs it plays on, by Windows' own id for each.
    #[serde(default)]
    pub outputs: Vec<String>,
    /// Percent.
    #[serde(default = "hundred")]
    pub level: u8,
}

/// One row's place in one mix.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InMix {
    pub mix: u32,
    /// Percent.
    pub level: u8,
    pub muted: bool,
}

/// The channel a sound device of Windows' is, if it is one of
/// Breakerbox's own: Windows calls the device "Speakers (Game)", or
/// "Speakers (2- Game)" where it has seen the name before, and after
/// Breakerbox has renamed it "Game (Game)" or "Game (2- Game)".
pub fn channel_named<'a>(device: &str, channels: &'a [Channel]) -> Option<&'a Channel> {
    let plain = named_inside(device)?;
    channels.iter().find(|channel| channel.name == plain)
}

/// Some games' sound reaches a channel while Windows shows nothing for
/// the game itself. Of the programs on a channel (name, level, whether
/// its sound is running): the one that must be making what is heard,
/// where all of them read silent and only one is running.
pub fn unmeasured(on: &[(&str, f32, bool)]) -> Option<usize> {
    if on.iter().any(|(_, level, _)| *level >= 0.0005) {
        return None;
    }
    let first = on.iter().position(|(_, _, active)| *active)?;
    on.iter().all(|(name, _, active)| !active || *name == on[first].0).then_some(first)
}

/// The name inside a device's brackets, without Windows' own numbering
/// in front where there is one (digits, a dash, a space).
pub fn named_inside(device: &str) -> Option<&str> {
    let inside = device.strip_suffix(')')?.rsplit_once('(')?.1;
    Some(match inside.split_once("- ") {
        Some((number, rest)) if !number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit()) => rest,
        _ => inside,
    })
}

/// A program's name as it is kept, from what the user typed: "league of
/// legends" is "league of legends.exe". Nothing typed is nothing.
pub fn program_typed(typed: &str) -> Option<String> {
    let name = typed.trim().rsplit(['\\', '/']).next().unwrap_or_default().trim().trim_matches('"');
    if name.is_empty() {
        None
    } else if name.to_lowercase().ends_with(".exe") {
        Some(name.to_string())
    } else {
        Some(format!("{name}.exe"))
    }
}

/// Whether sound is coming from a stand-in: a microphone was chosen,
/// and another is being used because the chosen one was away.
pub fn standing_in(chosen: Option<&String>, using: Option<&String>) -> bool {
    chosen.is_some() && using.is_some() && chosen != using
}

/// Whether to go back to the chosen microphone: it is being stood in
/// for, and it is there again among the microphones `there` are.
pub fn back_again(chosen: Option<&String>, using: Option<&String>, there: &[String]) -> bool {
    standing_in(chosen, using) && chosen.is_some_and(|chosen| there.contains(chosen))
}

/// Which output to listen on: the chosen one, unless it is away (not in
/// `there`) or switched off; then the second choice; then, where the
/// user chose nothing or neither is there, `None`: Windows' own.
pub fn listen_choice<'a>(first: Option<&'a String>, second: Option<&'a String>, there: &[String], first_off: bool) -> Option<&'a String> {
    let here = |id: &&String| there.contains(id);
    first.filter(|id| !first_off && here(id)).or_else(|| second.filter(|_| first.is_some()).filter(here))
}

/// Whether a headset and a sound output are the same thing, going by
/// their names: Windows' name for the output holds a word of the
/// headset's model ("Arctis", "G733", "Cloud"), a maker's name apart.
pub fn same_headset(headset: &str, output: &str) -> bool {
    const SAY_LITTLE: [&str; 14] = ["steelseries", "logitech", "corsair", "hyperx", "razer", "wireless", "generation", "headset", "gaming", "audio", "stereo", "the", "pro", "max"];
    let output = output.to_lowercase();
    headset.split(|letter: char| !letter.is_alphanumeric()).map(str::to_lowercase).filter(|word| word.len() >= 3 && !SAY_LITTLE.contains(&word.as_str()) && word != "or").any(|word| output.contains(&word))
}

/// The sound of the user's own mixes for one stretch: each mix's number
/// and its sum (left, right, left, right).
pub type MixSums = Vec<(u32, Vec<f32>)>;

/// Empties the sums for a new stretch of `values` values: one for each
/// mix there is, in the mixes' order, each silent.
pub fn start_mixes(sums: &mut MixSums, mixes: &[Mix], values: usize) {
    sums.resize_with(mixes.len(), Default::default);
    for ((id, sum), mix) in sums.iter_mut().zip(mixes) {
        *id = mix.id;
        sum.clear();
        sum.resize(values, 0.0);
    }
}

/// Adds one row's sound, at the row's own loudness (`own`, as a share),
/// into every mix it is in and isn't muted in, at its level there.
pub fn into_mixes(sums: &mut MixSums, places: &[InMix], sound: &[f32], own: f32) {
    for place in places.iter().filter(|place| !place.muted) {
        let Some((_, sum)) = sums.iter_mut().find(|(id, _)| *id == place.mix) else { continue };
        let share = own * breakerbox_audio::mix::gain(place.level);
        for (mixed, value) in sum.iter_mut().zip(sound) {
            *mixed = (*mixed + value * share).clamp(-1.0, 1.0);
        }
    }
}

/// Each mix's own level put on its sum, and how loud each then is.
pub fn finish_mixes(sums: &mut MixSums, mixes: &[Mix]) -> Vec<(u32, f32)> {
    sums.iter_mut()
        .map(|(id, sum)| {
            let share = mixes.iter().find(|mix| mix.id == *id).map_or(0.0, |mix| breakerbox_audio::mix::gain(mix.level));
            let mut loudest = 0.0f32;
            for value in sum.iter_mut() {
                *value = (*value * share).clamp(-1.0, 1.0);
                loudest = loudest.max(value.abs());
            }
            (*id, loudest)
        })
        .collect()
}

/// How many mixes of the user's own there can be.
pub const MIXES_MOST: usize = 4;

fn half() -> u8 {
    50
}

fn hundred() -> u8 {
    100
}

/// Adds a soundboard category by the name typed, if it is a name and a
/// new one; gives back the name as kept.
pub fn add_category(set: &mut Set, typed: &str) -> Option<String> {
    let name = typed.trim();
    if name.is_empty() || set.clip_categories.iter().any(|has| has.eq_ignore_ascii_case(name)) {
        return None;
    }
    set.clip_categories.push(name.to_string());
    Some(name.to_string())
}

/// Renames the category at `place`; its sounds go with it. Refused for
/// no name or one another category has.
pub fn rename_category(set: &mut Set, place: usize, typed: &str) -> bool {
    let name = typed.trim();
    let taken = set.clip_categories.iter().enumerate().any(|(at, has)| at != place && has.eq_ignore_ascii_case(name));
    if name.is_empty() || taken || place >= set.clip_categories.len() {
        return false;
    }
    let old = std::mem::replace(&mut set.clip_categories[place], name.to_string());
    for clip in set.clips.iter_mut().filter(|clip| clip.category == old) {
        clip.category = name.to_string();
    }
    true
}

/// Takes the category at `place` away; its sounds stay, under no category.
pub fn remove_category(set: &mut Set, place: usize) {
    if place < set.clip_categories.len() {
        let old = set.clip_categories.remove(place);
        for clip in set.clips.iter_mut().filter(|clip| clip.category == old) {
            clip.category.clear();
        }
    }
}

/// A program's name as it is shown: "Discord.exe" is "Discord".
pub fn program_shown(file: &str) -> &str {
    file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file)
}

/// An app's name as a person would write it, from its file's name.
pub fn app_name(file: &str) -> String {
    const KNOWN: [(&str, &str); 8] = [("msedge", "Microsoft Edge"), ("obs64", "OBS Studio"), ("vlc", "VLC"), ("cs2", "Counter-Strike 2"), ("riotclientservices", "Riot Client Services"), ("lghub", "G HUB"), ("exefile", "EVE Online"), ("cod", "Call of Duty")];
    let plain = program_shown(file);
    // What some games' files end in says nothing to anyone.
    let plain = ["-Win64-Shipping", "-WinGDK-Shipping", "_x64", "_x86"].iter().find_map(|end| plain.strip_suffix(end)).unwrap_or(plain);
    if let Some((_, name)) = KNOWN.iter().find(|(has, _)| has.eq_ignore_ascii_case(plain)) {
        return name.to_string();
    }
    let letters: Vec<char> = plain.chars().collect();
    let mut name = String::new();
    for (at, letter) in letters.iter().enumerate() {
        // "EscapeFromTarkov": a word begins at a capital after a small letter.
        if at > 0 && letter.is_uppercase() && letters[at - 1].is_lowercase() {
            name.push(' ');
        }
        name.push(if *letter == '_' { ' ' } else { *letter });
    }
    // "firefox" as "Firefox".
    let mut rest = name.chars();
    match rest.next() {
        Some(first) if !name.chars().any(char::is_uppercase) => first.to_uppercase().chain(rest).collect(),
        _ => name,
    }
}

/// Puts a program on the channel at `place`, or takes it off (`on`
/// false). A program plays into one channel at most.
pub fn assign(channels: &mut [Channel], place: usize, program: &str, on: bool) {
    for (at, channel) in channels.iter_mut().enumerate() {
        channel.programs.retain(|has| !has.eq_ignore_ascii_case(program));
        if on && at == place {
            channel.programs.push(program.to_string());
        }
    }
}

/// The games put on a channel for games just now: each is turned down
/// the first time it plays there.
pub fn games_added(before: &[Channel], now: &[Channel]) -> Vec<String> {
    let had: Vec<&String> = before.iter().filter(|channel| channel.is_for_games()).flat_map(|channel| &channel.programs).collect();
    let on = now.iter().filter(|channel| channel.is_for_games() && !channel.games_start_full).flat_map(|channel| &channel.programs);
    on.filter(|game| !had.iter().any(|has| has.eq_ignore_ascii_case(game))).cloned().collect()
}

/// How loud a game is to start (0 to 1), going by the channel it is on.
/// `None` where games start as they come, or it is on no such channel.
pub fn starts_at(channels: &[Channel], game: &str) -> Option<f32> {
    channels.iter().find(|channel| channel.is_for_games() && !channel.games_start_full && channel.programs.iter().any(|has| has.eq_ignore_ascii_case(game))).map(|channel| f32::from(channel.games_start_at.min(100)) / 100.0)
}

/// Games waiting to be turned down (new-games.json): one may be added
/// long before it is next started.
mod new_games {
    use std::path::Path;
    const FILE: &str = "new-games.json";

    pub fn load(dir: &Path) -> Vec<String> {
        std::fs::read(dir.join(FILE)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(dir: &Path, games: &[String]) {
        if games.is_empty() {
            let _ = std::fs::remove_file(dir.join(FILE));
        } else if let Ok(bytes) = serde_json::to_vec_pretty(games) {
            let _ = std::fs::create_dir_all(dir).and_then(|()| breakerbox_core::write_whole(&dir.join(FILE), &bytes));
        }
    }
}

impl Channel {
    /// Whether it is where voice chat plays: by its picture, its name, or
    /// Discord being on it.
    pub fn is_for_chat(&self) -> bool {
        const BUBBLE: u8 = 3;
        self.icon == BUBBLE || icon_for(&self.name) == BUBBLE || self.programs.iter().any(|program| program.to_lowercase().starts_with("discord"))
    }

    /// Whether it is a channel for games: by its picture, or its name.
    pub fn is_for_games(&self) -> bool {
        const PAD: u8 = 1;
        self.icon == PAD || icon_for(&self.name) == PAD
    }

    /// A new channel of this name, with a serial of its own.
    pub fn new(name: &str) -> Channel {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos());
        Channel { name: name.trim().to_string(), serial: format!("BBX-{:012X}", stamp & 0xFFFF_FFFF_FFFF), level: 100, muted: false, to_mic: false, usual: false, programs: Vec::new(), off_stream: false, effects: Vec::new(), color: 0, the_rest: false, mic_level: 100, stream_level: 100, icon: icon_for(name), in_second: false, second_level: 100, in_mixes: Vec::new(), games_start_full: false, games_start_at: half(), out_of_shares: false }
    }
}

/// Gives the channel at `place` another name. To Windows it is then a
/// new device (with a serial of its own), so the name shown there
/// changes too. Says false when the name is taken.
pub fn rename(channels: &mut [Channel], place: usize, name: &str) -> bool {
    let others: Vec<Channel> = channels.iter().enumerate().filter(|(at, _)| *at != place).map(|(_, channel)| channel.clone()).collect();
    if name_taken(&others, name) || place >= channels.len() {
        return false;
    }
    let fresh = Channel::new(name);
    (channels[place].name, channels[place].serial) = (fresh.name, fresh.serial);
    true
}

/// Names a channel may not take: Windows would show two devices alike.
pub fn name_taken(channels: &[Channel], name: &str) -> bool {
    let name = name.trim();
    name.is_empty() || name.eq_ignore_ascii_case("Mic out") || channels.iter().any(|channel| channel.name.eq_ignore_ascii_case(name))
}

/// Where usbip-win2 keeps its command-line program, and where it comes from.
pub const USBIP: &str = r"C:\Program Files\USBip\usbip.exe";
pub const USBIP_SITE: &str = "https://github.com/vadimgrn/usbip-win2/releases";

/// What the user chose (micout.json).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Set {
    /// Breakerbox's microphone.
    pub on: bool,
    /// The channels, with a switch of their own. (A file from before 1.10 had one switch for both: see `load`.)
    #[serde(default)]
    pub channels_on: bool,
    /// The microphone, by Windows' own name for it. `None` is the one
    /// Windows uses itself (never the cable's own end).
    #[serde(default)]
    pub mic: Option<String>,
    /// Percent, 0 to 200.
    pub level: u8,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hear_self: bool,
    /// The effects on the voice, in the order it goes through them,
    /// and the one switch for all of them.
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default = "yes")]
    pub effects_on: bool,
    #[serde(default)]
    pub clips: Vec<ClipSet>,
    /// The soundboard's categories, made and named by the user, in their order.
    #[serde(default)]
    pub clip_categories: Vec<String>,
    /// Whether any of Breakerbox's own sound devices are wanted: the
    /// microphone, the channels or both. Follows from their two switches.
    #[serde(default)]
    pub own_devices: bool,
    #[serde(default)]
    pub channels: Vec<Channel>,
    /// What the user listens on, by Windows' own name for it. `None`
    /// is the output Windows uses itself.
    #[serde(default)]
    pub listen_on: Option<String>,
    /// What to listen on while the chosen output isn't there. `None`: whatever Windows uses then.
    #[serde(default)]
    pub listen_second: Option<String>,
    /// Also go to the second output while the chosen one is a wireless
    /// headset that is switched off (its receiver stays plugged in, so
    /// Windows doesn't notice).
    #[serde(default = "yes")]
    pub second_when_off: bool,
    /// Hold what the user listens on for Breakerbox alone, so a share
    /// of the whole screen doesn't hear what Breakerbox plays there.
    #[serde(default)]
    pub listen_alone: bool,
    /// What the microphone is called in Windows, in front of
    /// "(Breakerbox)": the user's own name for it, as a channel has.
    #[serde(default = "mic_named")]
    pub mic_name: String,
    /// Keep other programs on Breakerbox's microphone: Windows uses it
    /// for everything, and the plain one behind it is named "Unfiltered mic".
    #[serde(default = "yes")]
    pub guard: bool,
    /// The Stream mix: a second microphone of Breakerbox's own, for a
    /// recording or streaming program, carrying the voice, the
    /// soundboard and every channel not left out of it.
    #[serde(default)]
    pub stream: bool,
    /// EQ presets of the user's own, by name: offered beside the
    /// built-in ones, for the voice and for every channel.
    #[serde(default)]
    pub eq_saved: Vec<(String, What)>,
    /// A second mix, "Second mix": one more microphone for a recording
    /// program, with its own choice of channels. It always carries the
    /// voice and the soundboard.
    #[serde(default)]
    pub second_mix: bool,
    /// The mixes of the user's own.
    #[serde(default)]
    pub mixes: Vec<Mix>,
    /// The voice's and the soundboard's places in those mixes (channels carry their own).
    #[serde(default)]
    pub voice_in_mixes: Vec<InMix>,
    #[serde(default)]
    pub clips_in_mixes: Vec<InMix>,
}

impl Default for Set {
    fn default() -> Self {
        Set { on: false, channels_on: false, mic: None, level: 100, muted: false, hear_self: false, effects: starting_effects(), effects_on: true, listen_alone: false, mic_name: mic_named(), guard: true, clip_categories: Vec::new(), clips: Vec::new(), own_devices: false, channels: Vec::new(), listen_on: None, listen_second: None, second_when_off: true, stream: false, eq_saved: Vec::new(), second_mix: false, mixes: Vec::new(), voice_in_mixes: Vec::new(), clips_in_mixes: Vec::new() }
    }
}

/// The picture a new channel starts with, going by its name.
pub fn icon_for(name: &str) -> u8 {
    let name = name.to_lowercase();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    if has(&["chat", "discord", "voice", "call"]) {
        3
    } else if has(&["game"]) {
        1
    } else if has(&["music", "spotify"]) {
        2
    } else if has(&["browser", "firefox", "chrome", "web"]) {
        4
    } else if has(&["video", "movie", "stream"]) {
        5
    } else {
        0
    }
}

/// The microphone's name in Windows unless the user gives it another.
pub const MIC_NAME: &str = "Mic out";

fn mic_named() -> String {
    MIC_NAME.to_string()
}

/// A name for the microphone as it is kept, from what was typed: trimmed,
/// 24 letters at most, and the usual one where nothing was typed.
pub fn mic_name_from(typed: &str) -> String {
    let name: String = typed.trim().chars().filter(|letter| !matches!(letter, '(' | ')')).take(24).collect();
    if name.trim().is_empty() { mic_named() } else { name.trim().to_string() }
}

impl Set {
    /// The microphone as other programs list it: "Mic out (Breakerbox)".
    pub fn mic_shown(&self) -> String {
        format!("{} (Breakerbox)", if self.mic_name.trim().is_empty() { MIC_NAME } else { self.mic_name.trim() })
    }
}

fn yes() -> bool {
    true
}

/// The chain a voice starts with: the usual effects, all off, ready to
/// be switched on.
fn starting_effects() -> Vec<Effect> {
    What::all().into_iter().filter(|what| matches!(what, What::VoiceCleanup { .. } | What::Gate { .. } | What::Compressor { .. })).map(|what| Effect { on: false, what }).collect()
}

/// How the three effects were kept before there was a chain (to
/// 0.38): read once, so nobody's choices are lost.
#[derive(serde::Deserialize, Default)]
struct Before {
    #[serde(default)]
    low_cut: bool,
    #[serde(default)]
    gate: Option<u8>,
    #[serde(default)]
    compressor: Option<u8>,
    effects: Option<serde_json::Value>,
}

impl Before {
    /// The same effects, set the same, as a chain. Voice cleanup is
    /// put in front, off.
    fn as_chain(&self) -> Vec<Effect> {
        let mut chain = vec![Effect { on: false, what: What::VoiceCleanup { strength: 60 } }];
        if self.low_cut {
            chain.push(Effect { on: true, what: What::LowCut { hz: 90.0 } });
        }
        let part = |strength: u8| f32::from(strength.clamp(1, 100)) / 100.0;
        chain.push(Effect { on: self.gate.is_some(), what: What::Gate { threshold_db: -60.0 + 30.0 * part(self.gate.unwrap_or(50)), hold_ms: 200.0, release_ms: 150.0, ahead_ms: breakerbox_audio::effects::gate_ahead() } });
        let squeeze = part(self.compressor.unwrap_or(50));
        let (threshold_db, ratio) = (-12.0 - 12.0 * squeeze, 1.5 + 2.5 * squeeze);
        chain.push(Effect { on: self.compressor.is_some(), what: What::Compressor { threshold_db, ratio, attack_ms: 5.0, release_ms: 120.0, makeup_db: -threshold_db * (1.0 - 1.0 / ratio) * 0.5 } });
        chain
    }
}

impl Set {
    /// Adds a mix of the user's own and says its number. `None` when
    /// there are as many as there can be, or the name is empty or taken.
    pub fn add_mix(&mut self, name: &str) -> Option<u32> {
        let name = name.trim();
        if self.mixes.len() >= MIXES_MOST || name.is_empty() || self.mixes.iter().any(|mix| mix.name.eq_ignore_ascii_case(name)) {
            return None;
        }
        let id = self.mixes.iter().map(|mix| mix.id).max().unwrap_or(0) + 1;
        self.mixes.push(Mix { id, name: name.to_string(), outputs: Vec::new(), level: 100 });
        Some(id)
    }

    /// Gives a mix another name. False when the name is empty or another mix has it.
    #[allow(dead_code)] // The grid edits a mix's name in place; kept for a rename from elsewhere.
    pub fn rename_mix(&mut self, id: u32, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.mixes.iter().any(|mix| mix.id != id && mix.name.eq_ignore_ascii_case(name)) {
            return false;
        }
        self.mixes.iter_mut().find(|mix| mix.id == id).map(|mix| mix.name = name.to_string()).is_some()
    }

    /// Takes a mix away, and every row's place in it.
    pub fn remove_mix(&mut self, id: u32) {
        self.mixes.retain(|mix| mix.id != id);
        self.voice_in_mixes.retain(|has| has.mix != id);
        self.clips_in_mixes.retain(|has| has.mix != id);
        for channel in &mut self.channels {
            channel.in_mixes.retain(|has| has.mix != id);
        }
    }

    /// The fixed "Second mix" carried over as a first mix of the user's
    /// own: the channels that were ticked into it at their levels, with
    /// the voice and the soundboard (which it always carried), and no
    /// output yet. Nothing changes where there was no second mix or
    /// there are mixes already. Done when the settings are read (the
    /// design's step 6): the window no longer offers the second mix.
    pub fn carried(mut self) -> Set {
        if !self.second_mix || !self.mixes.is_empty() {
            return self;
        }
        let Some(id) = self.add_mix("Second mix") else { return self };
        let whole = InMix { mix: id, level: 100, muted: false };
        (self.voice_in_mixes, self.clips_in_mixes) = (vec![whole], vec![whole]);
        for channel in self.channels.iter_mut().filter(|channel| channel.in_second) {
            channel.in_mixes.push(InMix { mix: id, level: channel.second_level, muted: false });
        }
        self.second_mix = false;
        self
    }

    /// Up to 0.62 keeping the sound out of screen shares was one choice
    /// for everything: it goes to the voice chat's channel, or failing
    /// that the first.
    fn shares_carried(&mut self) {
        if self.listen_alone && !self.channels.iter().any(|channel| channel.out_of_shares) {
            let place = self.channels.iter().position(|channel| channel.programs.iter().any(|program| program.to_lowercase().starts_with("discord"))).or_else(|| self.channels.iter().position(Channel::is_for_chat)).unwrap_or(0);
            if let Some(channel) = self.channels.get_mut(place) {
                channel.out_of_shares = true;
            }
        }
        self.share_as_chosen();
    }

    /// What the channels' own choices come to for the output.
    pub fn share_as_chosen(&mut self) {
        self.listen_alone = self.channels.iter().any(|channel| channel.out_of_shares);
    }

    pub fn load(dir: &Path) -> Set {
        let file = dir.join("micout.json");
        // In another program's hands for a moment (a virus scanner, say): asked again, since without it everything would be off.
        let mut read = std::fs::read_to_string(&file);
        for _ in 0..10 {
            if read.is_ok() || !file.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
            read = std::fs::read_to_string(&file);
        }
        let text = match read {
            Ok(text) => text,
            Err(why) => {
                if file.exists() {
                    crate::log::say("sound", &format!("the sound settings couldn't be read, so everything starts off: {why}"));
                }
                return Set::default();
            }
        };
        let mut set = match serde_json::from_str::<Set>(&text) {
            Ok(set) => set,
            Err(why) => {
                // Kept beside it: the next change would write over it.
                let _ = std::fs::copy(&file, dir.join("micout.json.unread"));
                crate::log::say("sound", &format!("the sound settings weren't understood, so everything starts off: {why}"));
                return Set::default();
            }
        };
        // A file from before the chain: its three effects are carried over.
        if let Ok(before) = serde_json::from_str::<Before>(&text)
            && before.effects.is_none()
        {
            set.effects = before.as_chain();
        }
        // A file from when the microphone and the channels had one switch.
        if !text.contains("\"channels_on\"") {
            set.channels_on = set.on;
        }
        set.own_devices = set.on || set.channels_on;
        set.shares_carried();
        set.carried()
    }

    /// Written beside the old file, then swapped in.
    pub fn save(&self, dir: &Path) {
        let Ok(text) = serde_json::to_string_pretty(self) else { return };
        let part = dir.join("micout.json.part");
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(&part, dir.join("micout.json"));
        }
        crate::changes::ring();
    }
}

/// A clip's name, from its file's: "airhorn.wav" is "airhorn".
pub fn clip_name(path: &Path) -> String {
    path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).filter(|name| !name.is_empty()).unwrap_or_else(|| "Sound".to_string())
}

/// How things stand.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Now {
    /// The microphones there are to pick from: Windows' name for each,
    /// and the name shown.
    pub mics: Vec<(String, String)>,
    pub running: bool,
    pub problem: Option<String>,
    /// How loud the microphone and what goes out are, 0 to 1.
    pub mic_loud: f32,
    pub out_loud: f32,
    /// How many clips are playing.
    pub playing: usize,
    /// Each sound that is playing (by its place on the soundboard) and how far through it is, 0 to 1.
    pub playing_at: Vec<(usize, f32)>,
    /// How loud the microphone is as it comes in, before any effect.
    pub in_loud: f32,
    /// How loud the microphone is in each band (`effects::BANDS` of
    /// them), before any effect: a picture of the voice.
    pub voice_bands: Vec<f32>,
    /// How much each effect is turning the voice down right now, in dB.
    pub reduced: Vec<f32>,
    /// Why voice cleanup can't run, if it can't.
    pub voice_problem: Option<String>,
    /// Sound check: whether it is recording, how many seconds it has,
    /// and whether it is playing them back.
    pub check_recording: bool,
    pub check_seconds: f32,
    pub check_playing: bool,
    /// Whether usbip-win2 is installed: what Breakerbox's own devices need.
    pub usbip: bool,
    /// Whether Breakerbox's own devices are there right now.
    pub own_running: bool,
    /// How loud each channel is right now, 0 to 1.
    pub channel_loud: Vec<f32>,
    /// The real outputs there are to listen on: Windows' name for
    /// each, and the name shown.
    pub outs: Vec<(String, String)>,
    /// The programs playing sound right now, by their files' names.
    pub programs: Vec<String>,
    /// Every program running, playing sound or not, for adding one by name.
    pub running_programs: Vec<String>,
    /// The ones of those with a window of their own on screen: what a person would call open.
    pub open_programs: Vec<String>,
    /// For each channel, how much each of its effects is turning the
    /// sound down right now, in dB.
    pub channel_reduced: Vec<Vec<f32>>,
    /// How loud the Stream mix is right now, 0 to 1.
    pub stream_loud: f32,
    /// How loud each mix of the user's own is, by its number.
    pub mix_loud: Vec<(u32, f32)>,
    /// The chosen microphone is away and another stands in for it.
    pub mic_away: bool,
    /// The chosen output is away or switched off: the name of the one listened on meanwhile.
    pub ears_on: Option<String>,
    /// What plays into each channel right now, or did a moment ago: the
    /// channel's name, the program, and how loud it is (0 to 1). Only
    /// while the window is looking.
    pub heard: Vec<(String, String, f32)>,
    /// The programs recording from the plain microphone right now.
    pub on_raw: Vec<String>,
    /// How many times the sound going to Mic out has broken up (run
    /// out while a program was taking it) since Breakerbox started.
    pub mic_breaks: u32,
    /// The same for what the user listens to, since it was opened.
    pub ears_breaks: u32,
    /// What the user listens on is held for Breakerbox alone right now.
    pub ears_alone: bool,
    /// Why it couldn't be, when that was asked for.
    pub ears_note: Option<String>,
    /// The sounds whose shortcut Windows refused: another program has it.
    pub keys_refused: Vec<usize>,
    /// How loud what the user listens to is.
    pub ears_loud: f32,
    /// How loud what the user listens on is set in Windows (0 to 1), and whether it is muted there.
    pub ears_level: f32,
    pub ears_muted: bool,
    /// Each program's own volume in Windows (0 to 1), for the ones playing sound.
    pub program_levels: Vec<(String, f32)>,
}

/// Sound check: record a few words, then play them back through the
/// effects, over and over, while changing them. Only the user hears it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Record,
    Play,
    Stop,
}

/// The longest a sound check records.
pub const CHECK_SECONDS: f32 = 20.0;

pub trait MicOut {
    fn look(&self) -> Now;
    fn set(&self) -> Set;
    fn change(&self, set: Set);
    /// Plays a clip (by its place in the list), or stops them all.
    fn play(&self, clip: usize);
    fn stop_clips(&self);
    fn check(&self, ask: Check);
    /// Sets a program's own volume in Windows (0 to 1), by its file's name.
    fn program_level(&self, program: &str, level: f32);
    /// Sets how loud what the user listens on is, in Windows (0 to 1).
    fn ears_level(&self, level: f32);
    /// Before the program ends: Breakerbox's own devices are taken away
    /// properly (as a plug pulled, so Windows moves what was playing
    /// into them to its usual output), and this waits until that is done. Without
    /// it a game playing into a channel is left with a device that has
    /// gone dead under it (League froze so, 2026-12-26).
    fn shut(&self) {}
}

/// No sound at all: what a test run has.
pub struct NoMicOut;

impl MicOut for NoMicOut {
    fn look(&self) -> Now {
        Now::default()
    }
    fn set(&self) -> Set {
        Set::default()
    }
    fn change(&self, _: Set) {}
    fn play(&self, _: usize) {}
    fn stop_clips(&self) {}
    fn check(&self, _: Check) {}
    fn program_level(&self, _: &str, _: f32) {}
    fn ears_level(&self, _: f32) {}
}

/// A made-up one that does as it is told, for pictures and tests.
pub struct Sample(pub std::cell::RefCell<(Now, Set)>, Option<std::time::Instant>);

#[cfg(debug_assertions)]
impl Sample {
    /// For a film of the window: a few channels in use, and levels that move.
    pub fn filmed() -> Sample {
        let sample = Sample::default();
        {
            let mut both = sample.0.borrow_mut();
            let (now, set) = &mut *both;
            let on = |name: &str, color: u8, apps: &[&str]| Channel { color, programs: apps.iter().map(|app| app.to_string()).collect(), ..Channel::new(name) };
            set.channels = vec![on("Game", 0, &["steam.exe", "Star Drifter.exe", "Hollow Peak.exe"]), Channel { out_of_shares: true, ..on("Discord", 2, &["Discord.exe"]) }, Channel { level: 74, the_rest: true, ..on("Music", 1, &["Turntable.exe"]) }];
            set.effects.retain(|effect| !matches!(effect.what, What::Plugin { .. }));
            now.mics = vec![("wave".into(), "Microphone (Elgato Wave:3)".into())];
            (set.mic, set.listen_on) = (Some("wave".into()), Some("phones".into()));
            now.outs = vec![("phones".into(), "Headphones".into())];
            now.heard = vec![("Game".into(), "Star Drifter.exe".into(), 0.3), ("Discord".into(), "Discord.exe".into(), 0.2), ("Music".into(), "Turntable.exe".into(), 0.2), ("Music".into(), "firefox.exe".into(), 0.2)];
            now.running_programs = ["Star Drifter.exe", "Discord.exe", "firefox.exe", "steam.exe", "Turntable.exe"].map(str::to_string).to_vec();
            now.open_programs = now.running_programs.clone();
            now.programs = ["Star Drifter.exe", "Discord.exe", "firefox.exe", "Turntable.exe"].map(str::to_string).to_vec();
            now.program_levels = vec![("Star Drifter.exe".into(), 0.5), ("Discord.exe".into(), 1.0), ("firefox.exe".into(), 0.8), ("steam.exe".into(), 0.6), ("Turntable.exe".into(), 1.0)];
            (now.ears_level, now.ears_loud, now.ears_alone) = (0.51, 0.3, true);
            now.channel_loud = vec![0.3; 3];
        }
        Sample(sample.0, Some(std::time::Instant::now()))
    }
}

impl Default for Sample {
    fn default() -> Self {
        let now = Now { mics: vec![("wave".into(), "Mic In (Elgato Wave:3)".into()), ("headset".into(), "Headset Microphone".into())], running: true, problem: None, mic_loud: 0.42, out_loud: 0.5, playing: 0, in_loud: 0.45, usbip: true, own_running: true, channel_loud: vec![0.3, 0.0], stream_loud: 0.35, outs: vec![("fostex".into(), "Speakers (FOSTEX USB Audio HP-A4BL)".into())], programs: vec!["Discord.exe".into(), "chrome.exe".into()], heard: vec![("Game".into(), "EscapeFromTarkov.exe".into(), 0.3), ("Game".into(), "firefox.exe".into(), 0.1)], running_programs: vec!["EscapeFromTarkov.exe".into(), "Discord.exe".into()], program_levels: vec![("EscapeFromTarkov.exe".into(), 0.5), ("firefox.exe".into(), 1.0)], on_raw: std::env::var("BREAKERBOX_SHOTS_RAW").ok().into_iter().collect(), voice_bands: (0..breakerbox_audio::effects::BANDS).map(|place| 0.01 + 0.3 * (-(place as f32 - 9.0).powi(2) / 40.0).exp()).collect(), ..Now::default() };
        let mut effects: Vec<Effect> = What::all().into_iter().enumerate().map(|(place, what)| Effect { on: place != 1 && place < 5, what }).collect();
        effects.push(Effect { on: true, what: What::Plugin { id: 1, file: r"C:\Program Files\Common Files\VST3\TDR Nova.vst3".into(), name: "TDR Nova".into() } });
        let channels = vec![Channel { name: "Game".into(), serial: "A".into(), level: 100, muted: false, to_mic: false, usual: false, programs: vec!["EscapeFromTarkov.exe".into(), "League of Legends.exe".into(), "RiotClientServices.exe".into()], off_stream: false, effects: vec![Effect { on: true, what: What::all().remove(5) }], color: 0, the_rest: false, mic_level: 100, stream_level: 100, icon: 1, in_second: false, second_level: 100, in_mixes: Vec::new(), games_start_full: false, games_start_at: half(), out_of_shares: false }, Channel { name: "Music".into(), serial: "B".into(), level: 74, muted: false, to_mic: true, usual: false, programs: Vec::new(), off_stream: true, effects: Vec::new(), color: 1, the_rest: false, mic_level: 50, stream_level: 100, icon: 2, in_second: false, second_level: 100, in_mixes: Vec::new(), games_start_full: false, games_start_at: half(), out_of_shares: false }];
        let mut channels = channels;
        // (`BREAKERBOX_SHOTS_CHAT`: with a voice chat's channel, for a picture.)
        if std::env::var_os("BREAKERBOX_SHOTS_CHAT").is_some() {
            channels.push(Channel { programs: vec!["Discord.exe".into()], out_of_shares: true, color: 2, ..Channel::new("Discord") });
        }
        let mixes = vec![Mix { id: 1, name: "Recording".into(), outputs: vec!["fostex".into()], level: 100 }];
        let voice_in_mixes = vec![InMix { mix: 1, level: 100, muted: false }];
        let set = Set { on: true, channels_on: true, own_devices: true, stream: true, second_mix: false, mixes, voice_in_mixes, channels, effects, clips: vec![ClipSet { name: "Airhorn".into(), path: "airhorn.wav".into(), level: 80, press: Press::default(), ..ClipSet::plain() }], ..Set::default() };
        Sample(std::cell::RefCell::new((now, set)), None)
    }
}

impl MicOut for Sample {
    fn look(&self) -> Now {
        let mut now = self.0.borrow().0.clone();
        if let Some(began) = self.1 {
            // Levels that rise and fall like speech and music do.
            let time = began.elapsed().as_secs_f32();
            let moves = |pace: f32, from: f32| ((time * pace + from).sin() * 0.5 + (time * pace * 2.7 + from * 3.0).sin() * 0.3 + (time * pace * 6.1).sin() * 0.2).abs();
            let talking = if (time * 0.9).sin() > -0.55 { 0.15 + 0.45 * moves(3.1, 0.0) } else { 0.01 };
            (now.in_loud, now.mic_loud, now.out_loud) = (talking, talking, talking * 1.1);
            now.voice_bands.iter_mut().enumerate().for_each(|(place, band)| *band *= talking * 2.2 * (0.6 + 0.8 * moves(4.0, place as f32)));
            now.reduced = vec![talking * 6.0; self.0.borrow().1.effects.len()];
            now.channel_loud = (0..self.0.borrow().1.channels.len()).map(|place| 0.08 + 0.4 * moves(2.0 + place as f32 * 0.8, place as f32 * 2.0)).collect();
            for (channel, _, loud) in &mut now.heard {
                *loud = self.0.borrow().1.channels.iter().position(|has| has.name == *channel).and_then(|place| now.channel_loud.get(place).copied()).unwrap_or(0.0);
            }
            now.stream_loud = 0.2 + 0.3 * moves(2.4, 1.0);
            now.mix_loud = self.0.borrow().1.mixes.iter().map(|mix| (mix.id, 0.2 + 0.3 * moves(2.1, 2.0))).collect();
            now.ears_loud = 0.15 + 0.35 * moves(2.6, 0.5);
        }
        now
    }
    fn set(&self) -> Set {
        self.0.borrow().1.clone()
    }
    fn change(&self, set: Set) {
        let mut both = self.0.borrow_mut();
        both.0.running = set.on || set.channels_on;
        both.0.own_running = set.channels_on;
        both.0.channel_loud.resize(set.channels.len(), 0.0);
        // An app put on another channel plays there from then on.
        if self.1.is_some() {
            for (on, program, _) in &mut both.0.heard {
                if let Some(channel) = set.channels.iter().find(|channel| channel.programs.iter().any(|has| has.eq_ignore_ascii_case(program))) {
                    *on = channel.name.clone();
                }
            }
        }
        both.1 = set;
    }
    fn play(&self, _: usize) {
        self.0.borrow_mut().0.playing += 1;
    }
    fn stop_clips(&self) {
        self.0.borrow_mut().0.playing = 0;
    }
    fn check(&self, ask: Check) {
        let now = &mut self.0.borrow_mut().0;
        match ask {
            Check::Record => (now.check_recording, now.check_playing, now.check_seconds) = (true, false, 3.0),
            Check::Play => (now.check_recording, now.check_playing) = (false, now.check_seconds > 0.0),
            Check::Stop => (now.check_recording, now.check_playing) = (false, false),
        }
    }
    fn program_level(&self, program: &str, level: f32) {
        let mut both = self.0.borrow_mut();
        both.0.program_levels.retain(|(has, _)| !has.eq_ignore_ascii_case(program));
        both.0.program_levels.push((program.to_string(), level));
    }
    fn ears_level(&self, level: f32) {
        self.0.borrow_mut().0.ears_level = level;
    }
}

#[cfg(windows)]
pub use real::{everywhere, give_names_back, open};

#[cfg(windows)]
mod real {
    use super::{CHECK_SECONDS, Channel, Check, MicOut, Now, Set, USBIP};
    use breakerbox_usbsound::Server;
    use std::collections::VecDeque;
    use breakerbox_audio::mix::{Clip, Playing, RATE, Voice, gain, mix};
    use super::{Mix, MixSums, back_again, finish_mixes, into_mixes, standing_in, start_mixes};

    /// Which sound devices there are, for the thread the sound runs on:
    /// looked up on another, since asking Windows takes long enough to be
    /// heard as a gap. For something that is away and waited for.
    #[derive(Default)]
    struct Lookout {
        asked: Option<mpsc::Receiver<Vec<String>>>,
        last: Option<Instant>,
    }

    impl Lookout {
        /// How long between two looks.
        const EVERY: Duration = Duration::from_secs(3);

        /// The ids of the devices there are, once each look is done; a new
        /// one is begun every few seconds for as long as this is called.
        fn look(&mut self) -> Option<Vec<String>> {
            self.look_by(|| endpoints().unwrap_or_default().into_iter().map(|endpoint| endpoint.id).collect())
        }

        fn look_by(&mut self, looks: impl FnOnce() -> Vec<String> + Send + 'static) -> Option<Vec<String>> {
            if let Some(told) = &self.asked {
                return match told.try_recv() {
                    Err(mpsc::TryRecvError::Empty) => None,
                    done => {
                        self.asked = None;
                        done.ok()
                    }
                };
            }
            if self.last.is_none_or(|at| at.elapsed() >= Self::EVERY) {
                self.last = Some(Instant::now());
                let (tell, told) = mpsc::channel();
                let begun = std::thread::Builder::new().name("sound devices".into()).spawn(move || {
                    let _ = tell.send(looks());
                });
                self.asked = begun.is_ok().then_some(told);
            }
            None
        }
    }

    /// The outputs the user's own mixes play on, while they are open:
    /// each by Windows' id for it. An output that couldn't be opened is
    /// kept as `None`, and tried again once it is there.
    #[derive(Default)]
    pub(super) struct MixOuts {
        open: Vec<(String, Option<Render>)>,
        lookout: Lookout,
    }

    impl MixOuts {

        /// Plays each mix's sum on every output ticked for it. Outputs
        /// nothing plays on any more are let go of. Says how many frames
        /// went out in all.
        pub(super) fn play(&mut self, sums: &MixSums, mixes: &[Mix]) -> usize {
            let wanted = |id: &String| mixes.iter().any(|mix| mix.outputs.contains(id));
            self.open.retain(|(id, _)| wanted(id));
            // The ones that wouldn't open are tried again when they are there.
            let there = if self.open.iter().any(|(_, player)| player.is_none()) { self.lookout.look().unwrap_or_default() } else { Vec::new() };
            let mut frames = 0;
            for mix in mixes {
                let Some((_, sum)) = sums.iter().find(|(id, _)| *id == mix.id) else { continue };
                for output in &mix.outputs {
                    let (place, new) = match self.open.iter().position(|(id, _)| id == output) {
                        Some(place) => (place, false),
                        None => {
                            self.open.push((output.clone(), None));
                            (self.open.len() - 1, true)
                        }
                    };
                    let (_, player) = &mut self.open[place];
                    if player.is_none() && (new || there.contains(output)) {
                        *player = endpoints().ok().and_then(|found| found.into_iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.id == *output)).and_then(|endpoint| Render::open(&endpoint).ok());
                    }
                    // An output that went away is let go of and looked for again.
                    match player.as_mut().map(|player| player.play(sum)) {
                        Some(Ok(took)) => frames += took,
                        Some(Err(_)) => *player = None,
                        None => {}
                    }
                }
            }
            frames
        }
    }
    use breakerbox_audio::stream::{Capture, Render};
    use breakerbox_audio::{Endpoint, Flow, endpoints};
    use crate::guard::{Names, RAW_MIC, is_our_mic_name};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    // A change of settings is what is mostly asked: boxing it would buy nothing.
    #[allow(clippy::large_enum_variant)]
    enum Ask {
        Change(Set),
        Play(usize),
        /// A sound's file has been read, on another thread: play it now
        /// if it is still the one at that place.
        Loaded(usize, PathBuf, Result<Clip, String>),
        StopClips,
        Check(Check),
        /// The window is looking: nothing to do but be awake for it.
        Look,
        ProgramLevel(String, f32),
        EarsLevel(f32),
        /// The program is ending: let everything go, in order, and say when it is done.
        Stop(Sender<()>),
    }

    struct Real {
        /// The soundboard's shortcuts, asked of Windows while Mic out is on.
        keys: crate::hotkeys::Keys,
        asks: Sender<Ask>,
        now: Arc<Mutex<Now>>,
        set: Arc<Mutex<Set>>,
        /// When the window last looked, and when the thread was last told so.
        looked: Mutex<(Instant, Instant)>,
    }

    /// The same sound for the parts that run beside the window: controllers and Stream Decks.
    static EVERYWHERE: std::sync::OnceLock<Real> = std::sync::OnceLock::new();

    /// The sound, from any thread. `None` in a test run.
    pub fn everywhere() -> Option<&'static dyn MicOut> {
        EVERYWHERE.get().map(|real| real as &dyn MicOut)
    }

    impl MicOut for Real {
        fn look(&self) -> Now {
            // The thread dozes while off and unwatched: a look wakes it,
            // told at most twice a second.
            let mut looked = self.looked.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            looked.0 = Instant::now();
            if looked.1.elapsed() >= Duration::from_millis(500) {
                looked.1 = Instant::now();
                let _ = self.asks.send(Ask::Look);
            }
            drop(looked);
            let mut now = self.now.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            now.keys_refused = self.keys.refused();
            now
        }
        fn set(&self) -> Set {
            self.set.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
        }
        fn change(&self, mut set: Set) {
            set.own_devices = set.on || set.channels_on;
            let was = std::mem::replace(&mut *self.set.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), set.clone());
            // Written down, so that one nobody remembers switching can be traced.
            if was.on != set.on {
                crate::log::say("sound", &format!("the microphone was switched {} {}", if set.on { "on" } else { "off" }, asked_by()));
            }
            if was.channels_on != set.channels_on {
                crate::log::say("sound", &format!("the channels were switched {} {}", if set.channels_on { "on" } else { "off" }, asked_by()));
            }
            if was.muted != set.muted {
                crate::log::say("sound", &format!("the microphone was {} {}", if set.muted { "muted" } else { "unmuted" }, asked_by()));
            }
            crate::plugins::keep(&set);
            self.keys.want(shortcuts_of(&set));
            let _ = self.asks.send(Ask::Change(set));
        }
        fn play(&self, clip: usize) {
            let _ = self.asks.send(Ask::Play(clip));
        }
        fn stop_clips(&self) {
            let _ = self.asks.send(Ask::StopClips);
        }
        fn check(&self, ask: Check) {
            let _ = self.asks.send(Ask::Check(ask));
        }
        fn program_level(&self, program: &str, level: f32) {
            let _ = self.asks.send(Ask::ProgramLevel(program.to_string(), level));
        }
        fn ears_level(&self, level: f32) {
            let _ = self.asks.send(Ask::EarsLevel(level));
        }
        fn shut(&self) {
            let (done, told) = mpsc::channel();
            if self.asks.send(Ask::Stop(done)).is_ok() {
                // Giving programs back and taking the devices away takes a second or two.
                let _ = told.recv_timeout(Duration::from_secs(10));
            }
        }
    }

    /// Where a change came from: the window is the program's first thread, anything else says its name.
    fn asked_by() -> String {
        match std::thread::current().name() {
            None | Some("main") => "in the window".to_string(),
            Some(name) => format!("by {name}"),
        }
    }

    /// The shortcuts a set asks for: none while Mic out is off, when no sound could play.
    fn shortcuts_of(set: &Set) -> Vec<(usize, crate::hotkeys::Shortcut)> {
        set.clips.iter().enumerate().filter(|_| set.on || set.channels_on).filter_map(|(place, clip)| Some((place, clip.shortcut?))).collect()
    }

    /// A sound from the soundboard about to play, as it is set there.
    fn playing_of(chosen: &super::ClipSet, clip: Clip, place: usize) -> Playing {
        // Thousandths of a second to values: left and right for each frame.
        let values = |ms: u32| ms as usize * RATE as usize / 1000 * 2;
        let from = values(chosen.start_ms).min(clip.0.len());
        Playing { at: from, from, to: values(chosen.end_ms), fade_in: values(chosen.fade_in_ms), fade_out: values(chosen.fade_out_ms), again: chosen.press == super::Press::Loop, ..Playing::whole(clip, gain(chosen.level), place) }
    }

    /// The devices in use while Mic out runs.
    struct Open {
        mic: Option<Capture>,
        ears: Option<Render>,
        /// Which microphone, so a change of choice is noticed.
        mic_id: Option<String>,
        /// Why the microphone isn't there, where it failed.
        mic_problem: Option<String>,
        /// Which output is listened on.
        ears_id: Option<String>,
        /// Held for Breakerbox alone; or why it couldn't be.
        ears_alone: bool,
        ears_note: Option<String>,
    }

    /// A made-up device, not a real microphone or what the user listens
    /// on: VB-CABLE's own ends, and Wave Link's.
    fn is_cable(endpoint: &Endpoint) -> bool {
        endpoint.name.contains("VB-Audio") || endpoint.name.contains("(Breakerbox") || endpoint.name.contains("Elgato") && endpoint.name.contains("Virtual")
    }

    /// Sound waiting between two clocks that don't quite agree (a
    /// device's and the mixer's): kept around a few hundredths of a
    /// second deep. Left and right values in turn.
    ///
    /// How deep follows how busy the PC is, as `Steady` does for what is
    /// played: run dry by a hold-up (it goes on within a moment, so nobody
    /// stopped playing), it is kept twice as deep from then on, and goes
    /// back down after a while without trouble.
    type Ring = Arc<Mutex<Pool>>;
    struct Pool {
        sound: VecDeque<i16>,
        starts: usize,
        /// When it last ran dry, until more comes.
        dry: Option<Instant>,
        /// Values given since `starts` was changed.
        calm: usize,
    }
    impl Default for Pool {
        fn default() -> Pool {
            Pool { sound: VecDeque::new(), starts: RING_STARTS, dry: None, calm: 0 }
        }
    }
    /// A ring starts giving sound once it holds this much, and is cut
    /// back when it holds too much (frames times two).
    const RING_STARTS: usize = 960 * 2;
    const RING_STARTS_MOST: usize = 3840 * 2;
    /// What it is kept at while the processor is full, before anything
    /// has gone wrong: six hundredths of a second. Measured with a thread
    /// for each of the processor's and no rest, as a build is: what came
    /// by way of usbip-win2 was up to 41 thousandths late (its thread in
    /// Windows' core has no priority, and Windows lets nobody give it one).
    const RING_BRACED: usize = 2880 * 2;
    const RING_OVER: usize = 2880 * 2;
    /// Sound that goes on within this was held up, not stopped.
    const HELD_UP: Duration = Duration::from_millis(300);
    /// Ten seconds without trouble: kept a thousandth of a second less deep.
    const RING_CALM: usize = 480_000 * 2;
    /// This much deeper than it starts at, a ring is steered shallower; with less than
    /// this left after a stretch, it is steered deeper.
    const RING_DEEP: usize = 1440 * 2;
    const RING_NEARLY_DRY: usize = 96 * 2;

    fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// For the thread the sound runs on: what another thread told, or
    /// telling it, unless it has it in hand right now. That thread may be
    /// waiting its turn on a busy PC, and the sound can't wait with it;
    /// it is looked at again a moment later.
    fn glimpse<T: Clone>(from: &Mutex<T>, into: &mut T) {
        if let Ok(has) = from.try_lock() {
            into.clone_from(&has);
        }
    }
    fn leave<T>(at: &Mutex<T>, what: T) {
        if let Ok(mut at) = at.try_lock() {
            *at = what;
        }
    }

    /// Times a channel's sound (or the microphone's) came too late and went on after.
    static HOLD_UPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    /// Times Mic out's sound ran out while a program was taking it.
    static BREAKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// What fills a stretch of sound for one of Breakerbox's own microphones.
    type Feed = Box<dyn FnMut(&mut [i16]) + Send>;

    /// What Windows calls for Mic out's next stretch of sound, counting
    /// each time the sound runs out.
    fn mic_feed(ring: Ring) -> Feed {
        let mut flowing = false;
        Box::new(move |sound: &mut [i16]| {
            let was = flowing;
            ring_pull(&ring, &mut flowing, sound);
            if was && !flowing {
                BREAKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        })
    }

    /// Adds to a ring, dropping the oldest sound when it runs over.
    fn ring_push(ring: &Ring, sound: impl Iterator<Item = i16>) {
        let mut ring = held(ring);
        let braced = breakerbox_audio::stream::braced();
        if braced && ring.starts < RING_BRACED {
            (ring.starts, ring.calm) = (RING_BRACED, 0);
        }
        let before = ring.sound.len();
        ring.sound.extend(sound);
        if ring.sound.len() > before && ring.dry.take().is_some_and(|at| at.elapsed() < HELD_UP) {
            (ring.starts, ring.calm) = ((ring.starts * 2).min(RING_STARTS_MOST), 0);
            HOLD_UPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        if ring.sound.len() > ring.starts + RING_OVER {
            let over = ring.sound.len() - ring.starts;
            ring.sound.drain(..over - over % 2);
        }
    }

    /// Takes `into.len()` values from a ring, silence where it has run
    /// dry. `flowing` remembers whether it has filled up enough to start.
    ///
    /// The two clocks drift apart slowly, so the ring is steered: when
    /// it has grown deep, one frame (a 48,000th of a second) is left
    /// out of this stretch; when it is about to run dry, one frame is
    /// played twice. Neither can be heard, and the ring never has to
    /// jump.
    fn ring_pull(ring: &Ring, flowing: &mut bool, into: &mut [i16]) {
        let mut ring = held(ring);
        if !*flowing && ring.sound.len() >= ring.starts {
            *flowing = true;
        }
        if *flowing {
            ring.calm += into.len();
            if ring.calm >= RING_CALM {
                (ring.starts, ring.calm) = ((ring.starts - 48 * 2).max(RING_STARTS), 0);
            }
            if ring.sound.len() > ring.starts + RING_DEEP {
                ring.sound.drain(..2);
            }
        }
        // Just enough for this stretch and almost nothing after it: one frame is made to last twice as long.
        // Filling up for a full processor: this stretch is drawn out by
        // less than a hundredth, which can't be heard, until there is enough.
        let more = into.len() / 2 / 128;
        if *flowing && more > 0 && breakerbox_audio::stream::braced() && ring.sound.len() < ring.starts && ring.sound.len() >= into.len() {
            let (frames, short) = (into.len() / 2, into.len() / 2 - more);
            for frame in 0..frames {
                let at = frame as f32 * (short - 1) as f32 / (frames - 1) as f32;
                let (first, part) = (at as usize, at.fract());
                let second = (first + 1).min(short - 1);
                for side in 0..2 {
                    let (one, other) = (f32::from(ring.sound[first * 2 + side]), f32::from(ring.sound[second * 2 + side]));
                    into[frame * 2 + side] = (one + (other - one) * part) as i16;
                }
            }
            ring.sound.drain(..short * 2);
            return;
        }
        let stretched = *flowing && into.len() >= 4 && ring.sound.len() >= into.len() - 2 && ring.sound.len() < into.len() + RING_NEARLY_DRY;
        let taken = if stretched { into.len() - 2 } else { into.len() };
        for value in into[..taken].iter_mut() {
            *value = if *flowing { ring.sound.pop_front().unwrap_or(0) } else { 0 };
        }
        if stretched {
            into.copy_within(taken - 2..taken, taken);
        }
        if ring.sound.is_empty() {
            if *flowing {
                ring.dry = Some(Instant::now());
            }
            *flowing = false;
        }
    }

    #[cfg(test)]
    mod ring_tests {
        use super::*;

        #[test]
        fn devices_are_looked_up_on_another_thread_and_not_all_the_time() {
            let mut lookout = Lookout::default();
            // The first call only begins the look: the sound isn't held up by it.
            let began = Instant::now();
            assert_eq!(lookout.look_by(|| {
                std::thread::sleep(Duration::from_millis(120));
                vec!["mic".to_string()]
            }), None);
            assert!(began.elapsed() < Duration::from_millis(100), "the thread the sound runs on waited");
            let found = loop {
                if let Some(found) = lookout.look_by(|| panic!("a second look while the first is under way")) {
                    break found;
                }
                assert!(began.elapsed() < Duration::from_secs(10), "the look never came back");
                std::thread::sleep(Duration::from_millis(5));
            };
            assert_eq!(found, ["mic"]);
            // Not looked again until a few seconds have gone by.
            if began.elapsed() < Lookout::EVERY {
                assert_eq!(lookout.look_by(|| panic!("looked again at once")), None);
                assert!(lookout.asked.is_none());
            }
        }

        #[test]
        fn a_sound_starts_and_ends_where_it_was_cut() {
            let clip = Clip(Arc::new(vec![0.5; RATE as usize * 2]));
            let chosen = super::super::ClipSet { start_ms: 250, end_ms: 750, fade_in_ms: 10, press: super::super::Press::Loop, ..super::super::ClipSet::plain() };
            let playing = playing_of(&chosen, clip.clone(), 4);
            assert_eq!((playing.at, playing.from, playing.to, playing.fade_in, playing.tag, playing.again), (24_000, 24_000, 72_000, 960, 4, true));
            // A start past its end is its end: nothing to play, and nothing out of reach.
            let late = playing_of(&super::super::ClipSet { start_ms: 60_000, ..super::super::ClipSet::plain() }, clip, 0);
            assert_eq!(late.at, RATE as usize * 2);
        }

        fn filled(frames: usize) -> Ring {
            let ring: Ring = Arc::default();
            ring_push(&ring, (0..frames as i16).flat_map(|frame| [frame, frame]));
            ring
        }

        #[test]
        fn a_ring_waits_until_it_has_enough_then_gives_sound_in_order() {
            let ring = filled(100);
            let (mut flowing, mut out) = (false, [7i16; 8]);
            ring_pull(&ring, &mut flowing, &mut out);
            assert!(!flowing && out == [0; 8], "it started with too little");
            ring_push(&ring, (100..1200).flat_map(|frame| [frame, frame]));
            ring_pull(&ring, &mut flowing, &mut out);
            assert!(flowing && out == [0, 0, 1, 1, 2, 2, 3, 3]);
        }

        #[test]
        fn a_deep_ring_leaves_one_frame_out_and_a_nearly_dry_one_plays_one_twice() {
            // Deep: the oldest frame is skipped, nothing else.
            let ring = filled((RING_STARTS + RING_DEEP) / 2 + 10);
            let (mut flowing, mut out) = (true, [0i16; 8]);
            ring_pull(&ring, &mut flowing, &mut out);
            assert_eq!(out, [1, 1, 2, 2, 3, 3, 4, 4]);
            // Nearly dry: the last frame of the stretch is played twice, and one frame stays for next time.
            let ring = filled(5);
            ring_pull(&ring, &mut flowing, &mut out);
            assert_eq!(out, [0, 0, 1, 1, 2, 2, 2, 2]);
            assert!(flowing && held(&ring).sound.len() == 4);
            // Far too much at once (a stall): cut back in one go, as before.
            let ring = filled((RING_STARTS + RING_OVER) / 2 + 100);
            assert_eq!(held(&ring).sound.len(), RING_STARTS);
        }

        #[test]
        fn a_ring_held_up_is_kept_deeper_and_one_that_was_stopped_isnt() {
            let ring = filled(960);
            let (mut flowing, mut out) = (false, [0i16; 960 * 2]);
            ring_pull(&ring, &mut flowing, &mut [0i16; 1000 * 2]);
            assert!(!flowing, "given all it had");
            ring_push(&ring, [1i16; 960 * 2].into_iter());
            assert_eq!(held(&ring).starts, RING_STARTS * 2, "it went on at once: a hold-up");
            ring_pull(&ring, &mut flowing, &mut out);
            assert!(!flowing && out == [0; 960 * 2], "it fills up further first");
            // Nobody playing for a while isn't a hold-up.
            held(&ring).dry = Instant::now().checked_sub(HELD_UP * 2);
            ring_push(&ring, [1i16; 960 * 2].into_iter());
            assert_eq!(held(&ring).starts, RING_STARTS * 2);
            // Ten quiet seconds at a time it comes back down.
            for _ in 0..500 * 25 {
                ring_pull(&ring, &mut flowing, &mut out);
                ring_push(&ring, [1i16; 960 * 2].into_iter());
            }
            assert!(flowing && held(&ring).starts == RING_STARTS, "{}", held(&ring).starts);
        }
    }

    /// How busy the processor is, looked at twice a second: near full,
    /// more sound is kept in hand before any has gone missing. Skips are
    /// written down with how busy it was.
    #[derive(Default)]
    struct Load {
        looked: Option<Instant>,
        /// Windows' counts of idle and of all processor time.
        was: (u64, u64),
        busy: f32,
        /// Full the last time at.
        full: Option<Instant>,
        skips: [u32; 3],
        told: Option<Instant>,
    }

    impl Load {
        fn look(&mut self, skips: [u32; 3]) {
            if self.looked.is_some_and(|at| at.elapsed() < Duration::from_millis(500)) {
                return;
            }
            self.looked = Some(Instant::now());
            let now = crate::platform::processor_time();
            let (idle, all) = (now.0.saturating_sub(self.was.0), now.1.saturating_sub(self.was.1));
            if self.was.1 > 0 && all > 0 {
                self.busy = 1.0 - idle as f32 / all as f32;
            }
            self.was = now;
            // (A friend's PC skipped at 52 to 78 % as well, in the middle of games:
            // the whole processor's share hides one busy part of it.)
            if self.busy > 0.5 {
                self.full = Some(Instant::now());
            }
            // Kept up for a while after: a game loading goes up and down.
            breakerbox_audio::stream::brace(self.full.is_some_and(|at| at.elapsed() < Duration::from_secs(120)));
            if skips != self.skips && self.told.is_none_or(|at| at.elapsed() > Duration::from_secs(30)) {
                let new = |place: usize| skips[place].saturating_sub(self.skips[place]);
                crate::log::say("sound", &format!("skipped: output {}, microphone {}, arriving late {} (processor {:.0} % busy)", new(0), new(1), new(2), self.busy * 100.0));
                (self.skips, self.told) = (skips, Some(Instant::now()));
            }
        }
    }

    /// Runs usbip-win2's own program with these words, without a window, and gives back what it said.
    fn usbip(words: &[&str]) -> String {
        use std::os::windows::process::CommandExt;
        // No console window may flash up.
        const NO_WINDOW: u32 = 0x0800_0000;
        match std::process::Command::new(USBIP).args(words).creation_flags(NO_WINDOW).output() {
            Ok(output) => format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)),
            Err(why) => format!("usbip couldn't be started: {why}"),
        }
    }

    /// Whether a device is one of Breakerbox's own channels, by its name.
    fn is_channel(endpoint: &Endpoint, channels: &[Channel]) -> bool {
        super::channel_named(&endpoint.name, channels).is_some()
    }

    /// What the router is told, and what it tells: each channel's name
    /// with the programs that should play into it and whether it takes
    /// every program with no channel of its own, the programs playing
    /// sound right now, and when to stop.
    #[derive(Default)]
    struct Routes {
        wanted: Mutex<Vec<(String, Vec<String>, bool)>>,
        playing: Mutex<Vec<String>>,
        running: Mutex<Vec<String>>,
        open: Mutex<Vec<String>>,
        /// Each playing program's own volume in Windows, and the ones asked for.
        program_levels: Mutex<Vec<(String, f32)>>,
        program_asks: Mutex<Vec<(String, f32)>>,
        /// What the user listens on (Windows' name for it): how loud it
        /// is set there and whether muted, and a level asked for.
        ears: Mutex<Option<String>>,
        ears_level: Mutex<(f32, bool)>,
        ears_ask: Mutex<Option<f32>>,
        /// How much of the sound that setting lets through, in
        /// thousandths and one more (0: not known yet). Held alone, an
        /// output isn't turned down by Windows, so Breakerbox does it.
        ears_gain: std::sync::atomic::AtomicU32,
        /// The user's name for the microphone, as Windows should show it.
        mic_name: Mutex<String>,
        /// Whether programs are kept on Breakerbox's microphone, the
        /// plain one it is made from (Windows' name for it), and who is
        /// recording from that one all the same.
        guard: std::sync::atomic::AtomicBool,
        raw_mic: Mutex<Option<String>>,
        on_raw: Mutex<Vec<String>>,
        /// What plays into each channel, and whether anyone is looking.
        heard: Mutex<Vec<(String, String, f32)>>,
        watched: std::sync::atomic::AtomicBool,
        /// The games to be turned down once they play on their channel,
        /// and how loud each is to start.
        new_games: Arc<Mutex<Vec<String>>>,
        starts: Mutex<Vec<(String, f32)>>,
        /// Windows' three usual microphones from before Breakerbox's came.
        real_mics: Mutex<[Option<String>; 3]>,
        dir: PathBuf,
        stop: std::sync::atomic::AtomicBool,
    }

    /// Gives Breakerbox's own devices their names in Windows: the
    /// microphone the user's name for it ("Mic out" unless they chose
    /// another) in front of "(Breakerbox)", and each channel its own
    /// ("Game") where Windows would say "Speakers". The devices
    /// themselves are the same, so programs that picked one keep it.
    /// Says whether the microphone and every channel were there to name.
    fn name_devices(found: &[Endpoint], mic: &str, channels: &[String]) -> bool {
        let shown = format!("{mic} (Breakerbox)");
        let mut mic_there = false;
        for endpoint in found.iter().filter(|endpoint| endpoint.flow == Flow::Records && endpoint.name.ends_with("(Breakerbox)")) {
            mic_there = true;
            if endpoint.name != shown {
                let _ = endpoint.rename(mic);
            }
        }
        // Windows' own effects (Voice Clarity on the microphone) stay off
        // everything of Breakerbox's: its sound is already as the user set it.
        for endpoint in found.iter().filter(|endpoint| endpoint.name.ends_with("(Breakerbox)") || endpoint.name.ends_with("(Breakerbox Hub)") || (endpoint.flow == Flow::Plays && super::named_inside(&endpoint.name).is_some_and(|inside| channels.iter().any(|name| name == inside)))) {
            if endpoint.windows_effects() != Some(false) {
                let _ = endpoint.windows_effects_off();
            }
        }
        let mut seen = 0;
        for endpoint in found.iter().filter(|endpoint| endpoint.flow == Flow::Plays) {
            let Some(channel) = super::named_inside(&endpoint.name).and_then(|inside| channels.iter().find(|name| *name == inside)) else { continue };
            seen += 1;
            if endpoint.name.starts_with("Speakers (") {
                let _ = endpoint.rename(channel);
            }
        }
        mic_there && seen >= channels.len()
    }

    /// On the user's PC, with their yes, while another copy of Breakerbox
    /// has its microphone up: Windows is given that one, the plain one is
    /// named, a change by hand is put right, and all of it is given back.
    #[cfg(test)]
    mod guarding {
        use super::*;

        #[test]
        #[ignore]
        fn microphones_are_guarded_and_given_back_on_this_pc() {
            assert_eq!(std::env::var("BREAKERBOX_MIC_GUARD").as_deref(), Ok("yes"));
            let dir = std::env::temp_dir().join(format!("breakerbox-pc-mics-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let named = || endpoints().unwrap().into_iter().filter(|endpoint| endpoint.flow == Flow::Records).map(|endpoint| (endpoint.name, endpoint.default)).collect::<Vec<_>>();
            let found = endpoints().unwrap();
            let before = (named(), breakerbox_audio::usual(Flow::Records).unwrap());
            println!("BEFORE {before:?}");
            let own = found.iter().find(|endpoint| is_own_mic(endpoint)).expect("Breakerbox running with its microphone on").id.clone();
            let raw = found.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.contains("Wave:3")).expect("the Wave:3").id.clone();
            let routes = Routes { guard: true.into(), raw_mic: Mutex::new(Some(raw.clone())), real_mics: Mutex::new(before.1.clone()), dir: dir.clone(), ..Routes::default() };
            assert!(guard_mics(&routes, &found));
            std::thread::sleep(Duration::from_millis(500));
            println!("GUARDED {:?} on the raw one: {:?} kept {:?}", named(), held(&routes.on_raw), Names::load(&dir, "mic"));
            let all_ours = || breakerbox_audio::usual(Flow::Records).unwrap().iter().all(|id| *id == Some(own.clone()));
            let guarded = (all_ours(), named().iter().any(|(name, _)| name == "Unfiltered mic (Elgato Wave:3)"));
            // Changed by hand, for all three.
            for choice in 0..3 {
                breakerbox_audio::set_usual(&raw, choice).unwrap();
            }
            let taken = !all_ours();
            guard_mics(&routes, &endpoints().unwrap());
            let again = all_ours();
            println!("BY HAND taken {taken}, put right {again}");
            let_mics_go(&routes);
            std::thread::sleep(Duration::from_millis(500));
            // Where Windows was on Breakerbox's before, that is what it has now too.
            let after = (named(), breakerbox_audio::usual(Flow::Records).unwrap());
            println!("AFTER {after:?} kept {:?}", Names::load(&dir, "mic"));
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(after, before);
            assert_eq!((guarded, taken, again), ((true, true), true, true));
        }
    }

    /// Whether a device is Breakerbox's own microphone (and not one of its mixes).
    fn is_own_mic(endpoint: &Endpoint) -> bool {
        endpoint.flow == Flow::Records && endpoint.name.ends_with("(Breakerbox)")
    }

    /// Gives every plain microphone the name it had, all but the one with
    /// the id `but`. One that isn't plugged in keeps its line for later.
    fn give_mics_back(dir: &Path, found: &[Endpoint], but: Option<&String>) {
        let mut names = Names::load(dir, "mic");
        let had = names.clone();
        names.0.retain(|id, before| {
            if Some(id) == but {
                return true;
            }
            match found.iter().find(|endpoint| endpoint.id == *id) {
                Some(endpoint) if endpoint.own_name().is_some_and(|name| is_our_mic_name(&name)) => endpoint.rename(before).is_err(),
                Some(_) => false,
                None => true,
            }
        });
        if names != had {
            names.save(dir, "mic");
        }
    }

    /// One look at the microphones while programs are to be kept on
    /// Breakerbox's: Windows' three usual ones are it, the plain one is
    /// named for what it is, and who records from the plain one is
    /// noted. Says whether Breakerbox's microphone was there.
    fn guard_mics(routes: &Routes, found: &[Endpoint]) -> bool {
        let Some(own) = found.iter().find(|endpoint| is_own_mic(endpoint)) else { return false };
        if let Ok(now) = breakerbox_audio::usual(Flow::Records) {
            for (choice, id) in now.iter().enumerate() {
                if id.as_ref() != Some(&own.id) {
                    let _ = breakerbox_audio::set_usual(&own.id, choice);
                }
            }
        }
        let raw = held(&routes.raw_mic).clone();
        give_mics_back(&routes.dir, found, raw.as_ref());
        let Some(raw) = raw.and_then(|id| found.iter().find(|endpoint| endpoint.id == id)) else {
            held(&routes.on_raw).clear();
            return true;
        };
        if let Some(name) = raw.own_name().filter(|name| !is_our_mic_name(name)) {
            // The old name is kept first: without that, it stays as it is.
            let mut names = Names::load(&routes.dir, "mic");
            names.0.insert(raw.id.clone(), name);
            if names.save(&routes.dir, "mic") {
                let _ = raw.rename(RAW_MIC);
            }
        }
        let running = breakerbox_audio::programs_running().unwrap_or_default();
        // Windows' own parts (its sound settings, its listening for a wake word) aren't programs to move.
        const WINDOWS: [&str; 4] = ["svchost.exe", "audiodg.exe", "SystemSettings.exe", "explorer.exe"];
        let mut on_raw: Vec<String> = raw
            .listeners()
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, recording)| *recording)
            .filter_map(|(number, _)| running.iter().find(|(has, _)| *has == number).map(|(_, name)| name.clone()))
            .filter(|name| !name.starts_with("Breakerbox") && !WINDOWS.iter().any(|windows| windows.eq_ignore_ascii_case(name)))
            .collect();
        on_raw.sort();
        on_raw.dedup();
        *held(&routes.on_raw) = on_raw;
        true
    }

    /// Windows' usual microphones as they were, and the plain ones' names.
    fn let_mics_go(routes: &Routes) {
        let found = endpoints().unwrap_or_default();
        held(&routes.on_raw).clear();
        if let (Some(own), Ok(now)) = (found.iter().find(|endpoint| is_own_mic(endpoint)), breakerbox_audio::usual(Flow::Records)) {
            let before = held(&routes.real_mics).clone();
            for (choice, id) in before.iter().enumerate() {
                // Only where it is still Breakerbox's: the user may have picked another since.
                if let Some(id) = id
                    && *id != own.id
                    && now[choice].as_ref() == Some(&own.id)
                {
                    let _ = breakerbox_audio::set_usual(id, choice);
                }
            }
        }
        give_mics_back(&routes.dir, &found, None);
    }

    /// Which of the programs sent to a channel have that channel open.
    fn on_channels(sent: &[(u32, String)]) -> Vec<u32> {
        if sent.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<u32> = endpoints()
            .unwrap_or_default()
            .iter()
            .filter(|endpoint| sent.iter().any(|(_, id)| *id == endpoint.id))
            .flat_map(|endpoint| endpoint.listeners().unwrap_or_default())
            .map(|(number, _)| number)
            .filter(|number| sent.iter().any(|(has, _)| has == number))
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Sends programs to their channels, on a thread of its own (asking
    /// Windows about programs and devices is too slow for the thread
    /// the sound runs on): every two seconds, each program that should
    /// play into a channel and doesn't yet is pointed at it, and each
    /// that no longer should is given back to Windows' usual output.
    /// When it stops, Windows keeps each program's channel for next time.
    /// The programs to offer for a channel, of the ones running: those
    /// with a window of their own, and every one. Never Breakerbox.
    fn offered(mut running: Vec<(u32, String)>) -> (Vec<String>, Vec<String>) {
        running.retain(|(_, name)| !name.starts_with("Breakerbox"));
        let named = |mut names: Vec<String>| {
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
            names
        };
        let windowed = crate::platform::programs_with_windows();
        let open = running.iter().filter(|(number, _)| windowed.contains(number)).map(|(_, name)| name.clone()).collect();
        (named(open), named(running.into_iter().map(|(_, name)| name).collect()))
    }

    fn route(routes: &Routes) {
        use std::sync::atomic::Ordering;
        // Each program sent somewhere: its number, and the output's id.
        let mut sent: Vec<(u32, String)> = Vec::new();
        // Programs on no channel that have been looked at for a leftover choice in Windows.
        let mut cleared: Vec<u32> = Vec::new();
        let me = std::process::id();
        let mut ears: Option<Endpoint> = None;
        // The names last given to Breakerbox's own devices, and how many
        // times they were looked for since: a device takes a few seconds
        // to come up, and is named once it is there.
        let (mut named, mut tries): (Option<(String, Vec<String>)>, u32) = (None, 0);
        let mut guarding = false;
        let mut hurried = 0u32;
        // What was heard on each channel: which, the program, how loud, and when it last made a sound.
        let mut heard: Vec<(String, String, f32, Instant)> = Vec::new();
        // Programs whose icon has been looked for.
        let mut pictured: Vec<String> = Vec::new();
        'running: loop {
            let wanted = held(&routes.wanted).clone();
            // Windows' sound devices, asked for once a round at most: on a PC
            // with many of them (another mixer's virtual ones, say) the asking
            // was most of what this thread did.
            let mut listed: Option<Vec<Endpoint>> = None;
            let names = (held(&routes.mic_name).clone(), wanted.iter().map(|(name, _, _)| name.clone()).collect::<Vec<String>>());
            if named.as_ref() != Some(&names) && !names.0.is_empty() {
                tries += 1;
                // Given up on after a minute: a channel that never came up.
                if name_devices(listed.get_or_insert_with(|| endpoints().unwrap_or_default()), &names.0, &names.1) || tries > 120 {
                    (named, tries) = (Some(names), 0);
                }
            }
            // Programs kept on Breakerbox's microphone, or let go of again.
            let mut mic_to_come = false;
            if routes.guard.load(Ordering::Relaxed) {
                guarding = true;
                mic_to_come = !guard_mics(routes, listed.get_or_insert_with(|| endpoints().unwrap_or_default()));
            } else if std::mem::take(&mut guarding) {
                let_mics_go(routes);
            }
            let mut playing = breakerbox_audio::programs_playing().unwrap_or_default();
            // A program the user put on a channel by name is sent there
            // whether or not Windows lists its sound yet.
            let running = breakerbox_audio::programs_running().unwrap_or_default();
            for (number, name) in &running {
                let chosen = wanted.iter().any(|(_, programs, _)| programs.iter().any(|has| has.eq_ignore_ascii_case(name)));
                if chosen && !playing.iter().any(|(has, _)| has == number) {
                    playing.push((*number, name.clone()));
                }
            }
            let name_of: std::collections::HashMap<u32, String> = running.iter().cloned().collect();
            (*held(&routes.open), *held(&routes.running)) = offered(running);
            // Breakerbox itself is never offered, whichever copy of it is running.
            let playing: Vec<(u32, String)> = playing.into_iter().filter(|(_, name)| !name.starts_with("Breakerbox")).collect();
            let mut names: Vec<String> = playing.iter().filter(|(number, _)| *number != me).map(|(_, name)| name.clone()).collect();
            names.sort_by_key(|name| name.to_lowercase());
            names.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
            *held(&routes.playing) = names;
            // Each channel's own name in Windows, only looked up when there is something to send.
            let outputs = if !wanted.is_empty() { listed.take().unwrap_or_else(|| endpoints().unwrap_or_default()) } else { Vec::new() };
            // While the window looks: each program's sound on each channel, to
            // be read ten times a second, and the icons of new ones.
            let watched = routes.watched.load(Ordering::Relaxed);
            let mut meters: Vec<(String, String, breakerbox_audio::Session)> = Vec::new();
            // And all that goes through each channel, for programs Windows has no level of their own for.
            let mut wholes: Vec<(String, breakerbox_audio::Meter)> = Vec::new();
            for output in outputs.iter().filter(|endpoint| watched && endpoint.flow == Flow::Plays) {
                let channel = super::named_inside(&output.name).and_then(|inside| wanted.iter().find(|(channel, _, _)| channel == inside));
                wholes.extend(channel.and_then(|(channel, _, _)| Some((channel.clone(), output.meter()?))));
                for session in output.sessions().unwrap_or_default() {
                    let Some(name) = name_of.get(&session.process).filter(|name| session.process != me && !name.starts_with("Breakerbox")) else { continue };
                    if let Some(file) = session.file.as_ref().filter(|_| !pictured.contains(name)) {
                        pictured.push(name.clone());
                        crate::appicons::learn(name, file);
                    }
                    if let Some((channel, _, _)) = channel {
                        meters.push((channel.clone(), name.clone(), session));
                    }
                }
            }
            // Breakerbox's own channels among them, by id.
            let ours: Vec<&String> = outputs.iter().filter(|endpoint| endpoint.flow == Flow::Plays && super::named_inside(&endpoint.name).is_some_and(|inside| wanted.iter().any(|(channel, _, _)| channel == inside))).map(|endpoint| &endpoint.id).collect();
            let chosen = |program: &str| wanted.iter().any(|(_, programs, the_rest)| *the_rest || programs.iter().any(|has| has.eq_ignore_ascii_case(program)));
            let goal = |program: &str| {
                // Its own channel, or else the one that takes the rest.
                let (channel, _, _) = wanted.iter().find(|(_, programs, _)| programs.iter().any(|has| has.eq_ignore_ascii_case(program))).or_else(|| wanted.iter().find(|(_, _, the_rest)| *the_rest))?;
                outputs.iter().find(|endpoint| endpoint.flow == Flow::Plays && super::named_inside(&endpoint.name) == Some(channel.as_str())).map(|endpoint| endpoint.id.clone())
            };
            for (number, name) in playing.iter().filter(|(number, _)| *number != me) {
                let now = sent.iter().position(|(has, _)| has == number);
                match (goal(name), now) {
                    (Some(id), Some(at)) if sent[at].1 == id => {}
                    (Some(id), at) => {
                        // Already there by Windows' own memory of it (a game started
                        // again): telling Windows again would move its sound for
                        // nothing, and the sound drops out for a moment when moved.
                        let there = [breakerbox_audio::program_output(*number), breakerbox_audio::program_voice_output(*number)].iter().all(|has| has.as_ref().is_some_and(|has| has.eq_ignore_ascii_case(&id)));
                        if there || breakerbox_audio::set_program_output(*number, Some(&id)).is_ok() {
                            if let Some(at) = at {
                                sent.remove(at);
                            }
                            sent.push((*number, id));
                        }
                    }
                    // Still on a channel, but Windows didn't list that channel just now
                    // (the list failed, or the device is coming back up): left where it
                    // is. Taken off and put back two seconds later, its sound would drop
                    // out twice, and a program that doesn't open its sound again stays silent.
                    (None, Some(_)) if chosen(name) => {}
                    (None, Some(at)) => {
                        let _ = breakerbox_audio::set_program_output(*number, None);
                        sent.remove(at);
                    }
                    // On no channel in Breakerbox, but Windows still remembers one of
                    // Breakerbox's for it (from a time it was on a channel, or went with
                    // "everything else"): Windows is told to forget, once, so the two agree.
                    (None, None) if !chosen(name) && !cleared.contains(number) => {
                        cleared.push(*number);
                        if [breakerbox_audio::program_output(*number), breakerbox_audio::program_voice_output(*number)].iter().flatten().any(|has| ours.iter().any(|id| id.eq_ignore_ascii_case(has))) {
                            let _ = breakerbox_audio::set_program_output(*number, None);
                        }
                    }
                    (None, _) => {}
                }
            }
            cleared.retain(|number| playing.iter().any(|(has, _)| has == number));
            // Programs that have ended are forgotten.
            sent.retain(|(number, _)| playing.iter().any(|(has, _)| has == number));
            // Each one's own volume in Windows, by name (the first of a program with several).
            let mut levels: Vec<(String, f32)> = Vec::new();
            for (number, level, muted) in breakerbox_audio::program_levels().unwrap_or_default() {
                if let Some((_, name)) = playing.iter().find(|(has, _)| *has == number)
                    && !levels.iter().any(|(has, _)| has.eq_ignore_ascii_case(name))
                {
                    levels.push((name.clone(), if muted { 0.0 } else { level }));
                }
            }
            *held(&routes.program_levels) = levels;
            // A game just put on its channel: turned down once its
            // sound is there, where it is louder. Once only: from then on
            // its volume is the user's.
            let new_games = held(&routes.new_games).clone();
            for game in &new_games {
                let numbers: Vec<u32> = playing.iter().filter(|(_, name)| name.eq_ignore_ascii_case(game)).map(|(number, _)| *number).collect();
                let Some(channel) = goal(game).filter(|_| !numbers.is_empty()).and_then(|id| outputs.iter().find(|endpoint| endpoint.id == id)) else { continue };
                let Some(start) = held(&routes.starts).iter().find(|(has, _)| has.eq_ignore_ascii_case(game)).map(|(_, start)| *start) else { continue };
                if !channel.listeners().unwrap_or_default().iter().any(|(number, _)| numbers.contains(number)) {
                    continue;
                }
                let loudest = breakerbox_audio::program_levels().unwrap_or_default().iter().filter(|(number, _, _)| numbers.contains(number)).map(|(_, level, _)| *level).fold(0.0f32, f32::max);
                if loudest <= start || breakerbox_audio::set_program_level(&numbers, start).is_ok() {
                    let mut left = held(&routes.new_games);
                    left.retain(|has| !has.eq_ignore_ascii_case(game));
                    super::new_games::save(&routes.dir, &left);
                }
            }
            // One of them running but not heard yet is looked at more often, for its first two minutes.
            let awaited = playing.iter().any(|(_, name)| held(&routes.new_games).iter().any(|game| game.eq_ignore_ascii_case(name)));
            hurried = if awaited { hurried + 1 } else { 0 };
            let hurry = awaited && hurried < 240;
            for tick in 0..20 {
                if routes.stop.load(Ordering::Relaxed) {
                    break 'running;
                }
                // Its microphone still coming up, or the switch just turned: not left for two seconds.
                if ((mic_to_come || hurry) && tick == 4) || routes.guard.load(Ordering::Relaxed) != guarding {
                    continue 'running;
                }
                // The window has just been opened: what plays is looked up at once.
                if routes.watched.load(Ordering::Relaxed) && !watched {
                    continue 'running;
                }
                if watched {
                    /// Shown for this long after its last sound, so it doesn't flicker in and out.
                    const LINGERS: Duration = Duration::from_secs(6);
                    for (_, _, loud, _) in &mut heard {
                        *loud *= 0.75;
                    }
                    let mut levels: Vec<f32> = meters.iter().map(|(_, _, session)| session.loud()).collect();
                    for (channel, whole) in &wholes {
                        let on: Vec<usize> = (0..meters.len()).filter(|at| meters[*at].0 == *channel).collect();
                        if let Some(at) = super::unmeasured(&on.iter().map(|at| (meters[*at].1.as_str(), levels[*at], meters[*at].2.active())).collect::<Vec<_>>()) {
                            levels[on[at]] = whole.loud();
                        }
                    }
                    for ((channel, program, _), now) in meters.iter().zip(levels) {
                        if now < 0.0005 {
                            continue;
                        }
                        match heard.iter_mut().find(|(on, has, _, _)| on == channel && has == program) {
                            Some((_, _, loud, at)) => (*loud, *at) = (loud.max(now), Instant::now()),
                            None => heard.push((channel.clone(), program.clone(), now, Instant::now())),
                        }
                    }
                    heard.retain(|(_, _, _, at)| at.elapsed() < LINGERS);
                    *held(&routes.heard) = heard.iter().map(|(channel, program, loud, _)| (channel.clone(), program.clone(), if *loud < 0.001 { 0.0 } else { *loud })).collect();
                }
                // A program with a channel of its own that has just started is
                // sent there within half a second, before it makes a sound where
                // it can: moved later, its sound would drop out for a moment.
                if tick % 5 == 4 {
                    let fresh = breakerbox_audio::programs_running().unwrap_or_default().into_iter().any(|(number, name)| {
                        number != me && !sent.iter().any(|(has, _)| *has == number) && !playing.iter().any(|(has, _)| *has == number) && wanted.iter().any(|(_, programs, _)| programs.iter().any(|has| has.eq_ignore_ascii_case(&name)))
                    });
                    if fresh {
                        continue 'running;
                    }
                }
                // Volumes asked for are set at once.
                for (program, level) in std::mem::take(&mut *held(&routes.program_asks)) {
                    let numbers: Vec<u32> = playing.iter().filter(|(_, name)| name.eq_ignore_ascii_case(&program)).map(|(number, _)| *number).collect();
                    let _ = breakerbox_audio::set_program_level(&numbers, level);
                    let mut levels = held(&routes.program_levels);
                    levels.retain(|(has, _)| !has.eq_ignore_ascii_case(&program));
                    levels.push((program, level));
                }
                // What the user listens on: found again when it changes, set
                // where asked, and read, so Windows' own volume keys are followed.
                let wanted = held(&routes.ears).clone();
                if wanted != ears.as_ref().map(|endpoint| endpoint.id.clone()) {
                    ears = wanted.and_then(|id| endpoints().ok()?.into_iter().find(|endpoint| endpoint.id == id));
                }
                if let Some(endpoint) = &ears {
                    let asked = held(&routes.ears_ask).take();
                    if let Some(level) = asked {
                        let _ = endpoint.set_level(level.clamp(0.0, 1.0));
                    }
                    // Read ten times a second while the window shows the slider, and three times a second otherwise:
                    // Windows' volume keys are still followed, at a third of the asking.
                    if (watched || asked.is_some() || tick % 3 == 0)
                        && let Ok(level) = endpoint.level()
                    {
                        *held(&routes.ears_level) = (level.now, level.muted);
                        let through = if level.muted { 0.0 } else { 10f32.powf(level.now_db.min(0.0) / 20.0) };
                        routes.ears_gain.store((through * 1000.0) as u32 + 1, Ordering::Relaxed);
                    }
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        if guarding {
            let_mics_go(routes);
        }
        // A program that is playing is moved to Windows' usual output while
        // its channel is still there. Some programs don't live through the
        // output being pulled away under them (Jellyfin's app closed at
        // every update). Breakerbox sends them back when it is next open.
        for number in on_channels(&sent) {
            let _ = breakerbox_audio::set_program_output(number, None);
        }
        for _ in 0..15 {
            if on_channels(&sent).is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // No other program is given back at the end: each one's channel stays
        // in Windows' own sound settings, so it is remembered for next
        // time. While Breakerbox's devices are away, Windows plays those
        // programs on its usual output by itself.
    }

    /// One of Breakerbox's own devices while it is there.
    struct Attached {
        serial: String,
        place: String,
        /// The port usbip-win2 gave it, when it said.
        port: Option<String>,
        ring: Ring,
        flowing: bool,
        /// A channel's effects at work.
        effects: breakerbox_audio::effects::Chain,
    }

    /// Breakerbox's own devices: the server they live in, Mic out, and the channels.
    struct Own {
        server: Server,
        /// Breakerbox's microphone, while it is switched on.
        mic: Option<Attached>,
        /// Since when the microphone, and the channels, have been on their way out.
        mic_going: Option<Instant>,
        channels_going: Option<Instant>,
        /// The Stream mix, while it is wanted.
        stream: Option<Attached>,
        channels: Vec<Attached>,
        /// Windows' usual devices as they were, put back for a few
        /// seconds after a device is added (Windows switches to a new
        /// device by itself).
        usual: [[Option<String>; 3]; 2],
        watch_until: Option<Instant>,
        /// The channel Windows is to play into (by serial), that
        /// channel's own name in Windows once it is known, and when to
        /// look for it next.
        plays_into: Option<String>,
        plays_into_id: Option<String>,
        look_at: Option<Instant>,
        /// The router, and its thread.
        routes: Arc<Routes>,
        router: Option<std::thread::JoinHandle<()>>,
    }

    impl Own {
        fn start(dir: &Path, guard: bool, raw_mic: Option<String>, new_games: Arc<Mutex<Vec<String>>>) -> Result<Own, String> {
            let server = Server::listen_with(breakerbox_usbsound::wire::PORT, breakerbox_audio::sound_thread).map_err(|_| "Breakerbox's own devices couldn't start: another program has their port (3240).".to_string())?;
            let usual = [breakerbox_audio::usual(Flow::Plays).unwrap_or_default(), breakerbox_audio::usual(Flow::Records).unwrap_or_default()];
            let routes = Arc::new(Routes { new_games, guard: guard.into(), raw_mic: Mutex::new(raw_mic), real_mics: Mutex::new(usual[1].clone()), dir: dir.to_path_buf(), ..Routes::default() });
            let mut own = Own { stream: None, mic: None, mic_going: None, channels_going: None, server, channels: Vec::new(), usual, watch_until: None, plays_into: None, plays_into_id: None, look_at: None, routes, router: None };
            let routes = own.routes.clone();
            own.router = std::thread::Builder::new().name("mic out: programs".into()).spawn(move || route(&routes)).ok();
            Ok(own)
        }

        /// Breakerbox's microphone, added or taken away, with the channels left alone.
        fn settle_mic(&mut self, wanted: bool) -> Result<(), String> {
            match (wanted, self.mic.take()) {
                (true, None) => {
                    // What Windows records from now is what it goes back to afterwards.
                    if self.watch_until.is_none_or(|until| Instant::now() > until)
                        && let Ok(now) = breakerbox_audio::usual(Flow::Records)
                    {
                        self.usual[1] = now.clone();
                        *held(&self.routes.real_mics) = now;
                    }
                    let ring: Ring = Arc::default();
                    let place = self.server.add_microphone("Mic out", "BREAKERBOX-0002", mic_feed(ring.clone()));
                    match self.attach(&place) {
                        Ok(port) => self.mic = Some(Attached { serial: String::new(), place, port, ring, flowing: false, effects: Default::default() }),
                        Err(why) => {
                            self.server.remove(&place);
                            return Err(why);
                        }
                    }
                }
                (false, Some(there)) => {
                    Own::detach(&there);
                    self.server.remove(&there.place);
                }
                (_, has) => self.mic = has,
            }
            Ok(())
        }

        /// Whether what was switched off has had its moment: programs are
        /// moved off a device by the other thread before the device goes.
        fn has_gone(since: &mut Option<Instant>, off: bool) -> bool {
            if !off {
                *since = None;
                return false;
            }
            since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3)
        }

        /// Has usbip-win2 attach the device at `place`. `Ok(None)` when
        /// it had already taken the device back by itself.
        fn attach(&mut self, place: &str) -> Result<Option<String>, String> {
            self.watch_until = Some(Instant::now() + Duration::from_secs(4));
            // usbip-win2 keeps asking for a device it lost: give it a moment to.
            std::thread::sleep(Duration::from_millis(150));
            if self.server.seen_of(place).is_some_and(|seen| seen.attached) {
                return Ok(None);
            }
            let said = usbip(&["attach", "-r", "127.0.0.1", "-b", place]);
            let port = said.split("port").nth(1).map(|rest| rest.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).filter(|port| !port.is_empty());
            if port.is_none() && !self.server.seen_of(place).is_some_and(|seen| seen.attached) {
                return Err(format!("usbip-win2 couldn't add the device: {}", said.trim()));
            }
            Ok(port)
        }

        fn detach(device: &Attached) {
            // (Without a number, taking it off the server's list unplugs it.
            // "Detach all" here would take every other device along.)
            if let Some(port) = &device.port {
                usbip(&["detach", "-p", port]);
            }
        }

        /// The places of the devices Windows should have and doesn't.
        fn lost(&self) -> Vec<String> {
            self.channels.iter().chain(&self.stream).chain(&self.mic).filter(|device| !self.server.seen_of(&device.place).is_some_and(|seen| seen.attached)).map(|device| device.place.clone()).collect()
        }

        fn attach_lost(&mut self, places: &[String]) -> Result<(), String> {
            for place in places {
                let port = self.attach(place)?;
                if let Some(device) = self.channels.iter_mut().chain(&mut self.stream).chain(&mut self.mic).find(|device| device.place == *place) {
                    device.port = port;
                }
            }
            Ok(())
        }

        /// Adds the Stream mix, or takes it away.
        fn settle_stream(&mut self, wanted: bool) -> Result<(), String> {
            let has = self.stream.take();
            self.stream = self.settle_mix(wanted, has, "Stream mix", "BREAKERBOX-S002")?;
            Ok(())
        }


        /// One more microphone carrying a mix: made, kept, or taken away.
        fn settle_mix(&mut self, wanted: bool, has: Option<Attached>, name: &str, serial: &str) -> Result<Option<Attached>, String> {
            match (wanted, has) {
                (true, Some(there)) => Ok(Some(there)),
                (false, Some(there)) => {
                    Own::detach(&there);
                    self.server.remove(&there.place);
                    Ok(None)
                }
                (true, None) => {
                    let ring: Ring = Arc::default();
                    let theirs = ring.clone();
                    let mut flowing = false;
                    let place = self.server.add_microphone(name, serial, Box::new(move |sound: &mut [i16]| ring_pull(&theirs, &mut flowing, sound)));
                    match self.attach(&place) {
                        Ok(port) => Ok(Some(Attached { serial: String::new(), place, port, ring, flowing: false, effects: Default::default() })),
                        Err(why) => {
                            self.server.remove(&place);
                            Err(why)
                        }
                    }
                }
                (false, None) => Ok(None),
            }
        }

        /// Brings the channels in line with what is wanted: new ones
        /// added, ones no longer wanted (or renamed) taken away.
        fn settle(&mut self, wanted: &[Channel]) -> Result<(), String> {
            let gone: Vec<Attached> = self.channels.extract_if(.., |has| !wanted.iter().any(|channel| channel.serial == has.serial)).collect();
            for device in gone {
                Own::detach(&device);
                self.server.remove(&device.place);
            }
            for channel in wanted {
                if self.channels.iter().any(|has| has.serial == channel.serial) {
                    continue;
                }
                let ring: Ring = Arc::default();
                let theirs = ring.clone();
                let place = self.server.add_speaker(&channel.name, &channel.serial, Box::new(move |sound: &[i16]| ring_push(&theirs, sound.iter().copied())));
                // What Windows uses now is what it should still use afterwards.
                if self.watch_until.is_none_or(|until| Instant::now() > until) {
                    let now = [breakerbox_audio::usual(Flow::Plays).unwrap_or_default(), breakerbox_audio::usual(Flow::Records).unwrap_or_default()];
                    // While Windows plays into a channel, the real output from before is still the one to remember.
                    let real = self.usual[0].clone();
                    self.usual = now;
                    if self.plays_into_id.is_some() {
                        (self.usual[0][0], self.usual[0][1]) = (real[0].clone(), real[1].clone());
                    }
                }
                match self.attach(&place) {
                    Ok(port) => self.channels.push(Attached { serial: channel.serial.clone(), place, port, ring, flowing: false, effects: Default::default() }),
                    Err(why) => {
                        self.server.remove(&place);
                        return Err(why);
                    }
                }
            }
            // In the order asked for, so levels line up with their channels.
            self.channels.sort_by_key(|has| wanted.iter().position(|channel| channel.serial == has.serial));
            Ok(())
        }

        /// Puts Windows' usual devices back where it has switched them
        /// to a device just added, and sees to it that Windows plays
        /// into the channel chosen for that, if one is.
        fn keep_usual(&mut self, wanted: &[Channel]) {
            let chosen = wanted.iter().find(|channel| channel.usual).map(|channel| channel.serial.clone());
            if chosen != self.plays_into {
                // Another channel, or none: back to the real output first.
                if self.plays_into_id.take().is_some() {
                    for (choice, id) in self.usual[0].iter().enumerate().take(2) {
                        if let Some(id) = id {
                            let _ = breakerbox_audio::set_usual(id, choice);
                        }
                    }
                }
                self.plays_into = chosen;
                self.look_at = self.plays_into.as_ref().map(|_| Instant::now() + Duration::from_millis(1500));
            }
            // The channel's own name in Windows, looked up once it has had time to appear.
            if self.look_at.is_some_and(|at| Instant::now() >= at) {
                let name = wanted.iter().find(|channel| Some(&channel.serial) == self.plays_into.as_ref()).map(|channel| format!("({})", channel.name));
                let found = name.and_then(|name| endpoints().ok()?.into_iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains(&name))).map(|endpoint| endpoint.id);
                match found {
                    Some(id) => {
                        for choice in 0..2 {
                            let _ = breakerbox_audio::set_usual(&id, choice);
                        }
                        (self.plays_into_id, self.look_at) = (Some(id), None);
                    }
                    None => self.look_at = Some(Instant::now() + Duration::from_secs(2)),
                }
            }
            if self.watch_until.is_none_or(|until| Instant::now() > until) {
                self.watch_until = None;
                return;
            }
            // Programs kept on Breakerbox's microphone: that is what Windows is to use, seen to by the other thread.
            let guarded = self.routes.guard.load(std::sync::atomic::Ordering::Relaxed);
            for (flow, was) in [Flow::Plays, Flow::Records].into_iter().zip(&self.usual).filter(|(flow, _)| *flow == Flow::Plays || !guarded) {
                let Ok(now) = breakerbox_audio::usual(flow) else { continue };
                for choice in 0..3 {
                    // What Windows should be using: the chosen channel for what it plays, or else what it used before.
                    let goal = if flow == Flow::Plays && choice < 2 && self.plays_into_id.is_some() { &self.plays_into_id } else { &was[choice] };
                    if let (true, Some(id)) = (&now[choice] != goal, goal) {
                        let _ = breakerbox_audio::set_usual(id, choice);
                    }
                }
            }
        }
    }

    impl Drop for Own {
        /// Detached properly: usbip-win2 would otherwise keep asking for them.
        fn drop(&mut self) {
            // Windows plays into the real output again: programs are moved there next.
            if self.plays_into_id.is_some() {
                for (choice, id) in self.usual[0].iter().enumerate().take(2) {
                    if let Some(id) = id {
                        let _ = breakerbox_audio::set_usual(id, choice);
                    }
                }
            }
            // The thread that sends programs to channels stops then.
            self.routes.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            if let Some(router) = self.router.take() {
                let _ = router.join();
            }
            // A moment for those programs to move over before their device goes.
            std::thread::sleep(Duration::from_millis(400));
            let every = || self.channels.iter().chain(&self.stream).chain(&self.mic);
            if every().any(|device| device.port.is_none()) {
                usbip(&["detach", "--all"]);
            } else {
                every().for_each(Own::detach);
            }
        }
    }

    /// How long a microphone that failed is left alone before the next
    /// try: a blink at first, half a minute at most (looking for it can
    /// be heard as a tiny gap in what plays).
    fn mic_wait(tries: u32) -> Duration {
        Duration::from_millis((300u64 << tries.min(7)).min(30_000))
    }

    fn open_all(set: &Set, found: &[Endpoint], last_ears: Option<&String>, last_mic: Option<&String>) -> Result<Open, String> {
        // Devices already there take their names now; ones that come
        // up after this are named by the thread that sends programs.
        let names: Vec<String> = set.channels.iter().map(|channel| channel.name.clone()).collect();
        name_devices(found, set.mic_shown().trim_end_matches(" (Breakerbox)"), &names);
        // (A microphone that can't be used takes nothing else with it: the
        // channels play on, and it is tried again.)
        let (mic, mic_id, mic_problem) = match if set.on { open_mic(set, found, last_mic) } else { Ok((None, None)) } {
            Ok((mic, mic_id)) => (mic, mic_id, None),
            Err(why) => (None, None, Some(why)),
        };
        let (ears, ears_id, ears_alone, ears_note) = open_ears(set, found, last_ears, first_is_off(set, first_in(set, found)));
        Ok(Open { mic, ears, mic_id, mic_problem, ears_id, ears_alone, ears_note })
    }

    /// Opens the microphone the voice comes from, where there is one.
    fn open_mic(set: &Set, found: &[Endpoint], last_mic: Option<&String>) -> Result<(Option<Capture>, Option<String>), String> {
        // The chosen microphone, or Windows' own, or any: never the cable's own end.
        let mics = || found.iter().filter(|endpoint| endpoint.flow == Flow::Records && !is_cable(endpoint));
        // (While Windows' own is Breakerbox's, it is the one from before.)
        let mic = set.mic.as_ref().and_then(|id| mics().find(|endpoint| endpoint.id == *id)).or_else(|| last_mic.filter(|_| set.guard && set.mic.is_none()).and_then(|id| mics().find(|endpoint| endpoint.id == *id))).or_else(|| mics().find(|endpoint| endpoint.default)).or_else(|| mics().next());
        let mic_id = mic.map(|endpoint| endpoint.id.clone());
        let mic = mic.map(Capture::open).transpose().map_err(|why| format!("The microphone couldn't be used: {why}"))?;
        Ok((mic, mic_id))
    }

    /// The real outputs: never the cable's own end or one of Breakerbox's channels.
    fn real_outs<'a>(set: &'a Set, found: &'a [Endpoint]) -> impl Iterator<Item = &'a Endpoint> {
        found.iter().filter(|endpoint| endpoint.flow == Flow::Plays && !is_cable(endpoint) && !is_channel(endpoint, &set.channels))
    }

    /// Whether the chosen output is a wireless headset that says it is
    /// switched off, where the user wants the second output used then.
    /// `first`: Windows' name for the chosen output.
    fn first_is_off(set: &Set, first: Option<&str>) -> bool {
        if !set.second_when_off || set.listen_second.is_none() {
            return false;
        }
        let Some(first) = first else { return false };
        crate::headset::look().is_some_and(|headset| headset.battery == Some(breakerbox_gear::headset::Battery::Away) && super::same_headset(&headset.name, first))
    }

    /// Windows' name for the output the user chose, among the devices there are.
    fn first_in<'a>(set: &Set, found: &'a [Endpoint]) -> Option<&'a str> {
        found.iter().find(|endpoint| Some(&endpoint.id) == set.listen_on.as_ref()).map(|endpoint| endpoint.name.as_str())
    }

    /// Opens what the user listens on: the output they chose; while
    /// that is away or switched off (`first_off`), their second choice;
    /// or else the one listened on before, or Windows' own choice. Mic
    /// out works without. With it: which one it is, whether it is held
    /// for Breakerbox alone, and why not where that was asked for.
    fn open_ears(set: &Set, found: &[Endpoint], last_ears: Option<&String>, first_off: bool) -> (Option<Render>, Option<String>, bool, Option<String>) {
        let there: Vec<String> = real_outs(set, found).map(|endpoint| endpoint.id.clone()).collect();
        // (One that is switched off is no stand-in for itself.)
        let on = |endpoint: &&Endpoint| !(first_off && Some(&endpoint.id) == set.listen_on.as_ref());
        let ears = super::listen_choice(set.listen_on.as_ref(), set.listen_second.as_ref(), &there, first_off)
            .or(last_ears)
            .and_then(|id| real_outs(set, found).filter(on).find(|endpoint| endpoint.id == *id))
            .or_else(|| real_outs(set, found).filter(on).find(|endpoint| endpoint.default))
            .or_else(|| real_outs(set, found).find(on))
            .or_else(|| real_outs(set, found).next());
        let ears_id = ears.map(|endpoint| endpoint.id.clone());
        // Held alone where that is asked for and the device allows it; the usual way otherwise.
        let (mut ears_alone, mut ears_note) = (false, None);
        let ears = ears.and_then(|endpoint| {
            if set.listen_alone && set.own_devices {
                match Render::open_alone(endpoint) {
                    Ok(alone) => {
                        ears_alone = true;
                        return Some(alone);
                    }
                    Err(why) => ears_note = Some(why),
                }
            }
            Render::open(endpoint).ok()
        });
        (ears, ears_id, ears_alone, ears_note)
    }

    /// Mic out, on a thread of its own for as long as the program runs.
    /// As Breakerbox is uninstalled: every plain microphone has its own name again.
    pub fn give_names_back(dir: &Path) {
        if !Names::load(dir, "mic").0.is_empty() {
            give_mics_back(dir, &endpoints().unwrap_or_default(), None);
        }
    }

    pub fn open(dir: PathBuf) -> Box<dyn MicOut> {
        let first = Set::load(&dir);
        // Plugins in its chains are loaded while the rest starts.
        crate::plugins::keep(&first);
        let (asks, asked) = mpsc::channel::<Ask>();
        let now = Arc::new(Mutex::new(Now::default()));
        let set = Arc::new(Mutex::new(first.clone()));
        let told = now.clone();
        let back = asks.clone();
        // Left from a time it was cut short: with nothing to guard, the names go back now.
        if !(first.on && first.guard) && !Names::load(&dir, "mic").0.is_empty() {
            give_mics_back(&dir, &endpoints().unwrap_or_default(), None);
        }
        std::thread::Builder::new()
            .name("mic out".into())
            .spawn(move || {
                // Live sound: Windows runs this thread on time, game or no game.
                breakerbox_audio::sound_thread();
                let mut set = first;
                let mut open: Option<Open> = None;
                let mut clips: Vec<Playing> = Vec::new();
                let mut effects = breakerbox_audio::effects::Chain::default();
                let mut loaded: Vec<(PathBuf, Clip)> = Vec::new();
                // Sounds whose file is being read right now, on a thread of
                // its own: each plays once that is done, unless it is stopped first.
                let mut loading: Vec<(usize, PathBuf)> = Vec::new();
                let (mut heard, mut others, mut ears) = (Vec::new(), Vec::new(), Vec::new());
                let mut state = Now::default();
                let (mut looked, mut clock) = (None::<Instant>, Instant::now());
                // Sound check: what was recorded (as it came from the
                // microphone), whether more is being added, and where
                // playing it back has got to.
                let (mut check, mut check_recording, mut check_at) = (Vec::<f32>::new(), false, None::<usize>);
                // Listens to the voice as it comes in, for the picture behind the effects' graphs.
                let mut voice_bands = breakerbox_audio::effects::Bands::default();
                let mut unsaved = None::<Instant>;
                // Files are written by another thread: on a busy disk that takes longer than sound can wait.
                let (saves, saved) = mpsc::channel::<Set>();
                let folder = dir.clone();
                let mut saver = std::thread::Builder::new().name("sound settings".into()).spawn(move || saved.into_iter().for_each(|set| set.save(&folder))).ok();
                let mut saves = saver.is_some().then_some(saves);
                let mut load = Load::default();
                // Breakerbox's own devices, while they are wanted, and
                // each channel's sound for the stretch being mixed.
                let mut own: Option<Own> = None;
                let (mut from_channel, mut turn) = (Vec::<i16>::new(), 0u32);
                let mut own_failed = None::<Instant>;
                let mut lookout = Lookout::default();
                // The same for what the user listens on, and when that was last looked into.
                let (mut ears_lookout, mut ears_checked, mut ears_again) = (Lookout::default(), Instant::now(), false);
                // The devices there were when what is listened on was last opened.
                let mut ears_there = None::<Vec<String>>;
                // A microphone that failed: when it is tried again, how often it has been, and when it last gave sound.
                let (mut mic_again, mut mic_tries, mut mic_flowed, mut mic_opened) = (None::<Instant>, 0u32, Instant::now(), Instant::now());
                let mut devices_checked = Instant::now();
                let mut apps_listed = None::<Instant>;
                let mut last_look = Instant::now();
                let mut for_stream = Vec::<f32>::new();
                // The user's own mixes, summed for the stretch at hand.
                let mut own_mixes = MixSums::new();
                let mut mix_outs = MixOuts::default();
                let mut channel_sound = Vec::<f32>::new();
                // The real output last listened on: kept to while Windows plays into a channel.
                let mut last_ears = None::<String>;
                // The plain microphone last used, the same way: after being cut short, the one still named for it.
                let new_games: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(super::new_games::load(&dir)));
                let mut last_mic = Names::load(&dir, "mic").0.into_keys().next();
                loop {
                    // Asleep between looks while off; awake every few
                    // thousandths of a second while sound is flowing.
                    // Off and with nobody looking (in the tray, or on another
                    // page), it sleeps until it is asked something.
                    let watched = last_look.elapsed() < Duration::from_secs(3);
                    let next = if open.is_some() {
                        // Waiting for word is only as fine as Windows' own tick (some
                        // 15 thousandths of a second); a sleep is much finer.
                        let look = |asked: &mpsc::Receiver<Ask>| {
                            asked.try_recv().map_err(|why| match why {
                                mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout,
                                mpsc::TryRecvError::Disconnected => mpsc::RecvTimeoutError::Disconnected,
                            })
                        };
                        match look(&asked) {
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                std::thread::sleep(Duration::from_millis(3));
                                look(&asked)
                            }
                            word => word,
                        }
                    } else {
                        asked.recv_timeout(if watched || set.own_devices { Duration::from_millis(250) } else { Duration::from_secs(60) })
                    };
                    let ask = match next {
                        Ok(ask) => Some(ask),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            if unsaved.is_some() {
                                set.save(&dir);
                            }
                            return;
                        }
                    };
                    if unsaved.is_some_and(|at| at.elapsed() > Duration::from_millis(400)) {
                        match &saves {
                            Some(saves) => drop(saves.send(set.clone())),
                            None => set.save(&dir),
                        }
                        unsaved = None;
                    }
                    load.look([state.ears_breaks, BREAKS.load(std::sync::atomic::Ordering::Relaxed), HOLD_UPS.load(std::sync::atomic::Ordering::Relaxed)]);
                    match ask {
                        Some(Ask::Change(wanted)) => {
                            // Another microphone, or off: the devices are let go.
                            if !wanted.own_devices || wanted.own_devices != set.own_devices || wanted.listen_on != set.listen_on || wanted.listen_alone != set.listen_alone || wanted.mic_name != set.mic_name {
                                open = None;
                            }
                            // The microphone switched, or another one picked: only it changes, and what plays goes on.
                            if (wanted.on, &wanted.mic) != (set.on, &set.mic) {
                                if let Some(devices) = open.as_mut() {
                                    (devices.mic, devices.mic_id, clock) = (None, None, Instant::now());
                                }
                                (mic_again, mic_tries, state.problem) = (wanted.on.then(Instant::now), 0, None);
                            }
                            // Another second choice: what is listened on is looked into anew.
                            ears_again |= wanted.listen_second != set.listen_second || wanted.second_when_off != set.second_when_off;
                            // Kept once it has stood for a moment: a slider
                            // being dragged asks many times a second.
                            unsaved = Some(Instant::now());
                            let added = super::games_added(&set.channels, &wanted.channels);
                            let mut waiting = held(&new_games);
                            let had = waiting.clone();
                            waiting.retain(|game| super::starts_at(&wanted.channels, game).is_some());
                            waiting.extend(added);
                            if *waiting != had {
                                super::new_games::save(&dir, &waiting);
                            }
                            drop(waiting);
                            set = wanted;
                            // Sounds taken off the soundboard aren't kept in memory.
                            loaded.retain(|(path, _)| set.clips.iter().any(|clip| clip.path == *path));
                            looked = None;
                        }
                        Some(Ask::Play(place)) => {
                            let (stop, play) = set.clips.get(place).map_or((false, false), |chosen| chosen.press.pressed(clips.iter().any(|playing| playing.tag == place) || loading.iter().any(|(at, _)| *at == place)));
                            if stop {
                                clips.retain(|playing| playing.tag != place);
                                loading.retain(|(at, _)| *at != place);
                            }
                            if let Some(chosen) = set.clips.get(place).filter(|_| play) {
                                match loaded.iter().find(|(path, _)| *path == chosen.path) {
                                    Some((_, clip)) => clips.push(playing_of(chosen, clip.clone(), place)),
                                    // The first time: read on a thread of its own, since a long
                                    // file takes long enough to be heard as a gap in everything else.
                                    None if !loading.iter().any(|(at, _)| *at == place) => {
                                        let (path, name, back) = (chosen.path.clone(), chosen.name.clone(), back.clone());
                                        let begun = std::thread::Builder::new().name("reading a sound".into()).spawn(move || {
                                            let clip = std::fs::read(&path).map_err(|err| format!("{name} couldn't be read: {err}.")).and_then(|bytes| Clip::from_file(&bytes));
                                            let _ = back.send(Ask::Loaded(place, path, clip));
                                        });
                                        if begun.is_ok() {
                                            loading.push((place, chosen.path.clone()));
                                        }
                                    }
                                    None => {}
                                }
                            }
                        }
                        Some(Ask::Loaded(place, path, clip)) => {
                            // Not there any more: it was stopped before it began.
                            let waited = loading.iter().position(|(at, has)| *at == place && *has == path).map(|at| loading.remove(at)).is_some();
                            match clip {
                                Ok(clip) => {
                                    if !loaded.iter().any(|(has, _)| *has == path) {
                                        loaded.push((path.clone(), clip.clone()));
                                    }
                                    if let Some(chosen) = set.clips.get(place).filter(|chosen| waited && chosen.path == path) {
                                        clips.push(playing_of(chosen, clip, place));
                                    }
                                }
                                Err(why) => state.problem = Some(why),
                            }
                        }
                        Some(Ask::Stop(done)) => {
                            // Whatever is still being written is written first.
                            drop(saves.take());
                            if let Some(saver) = saver.take() {
                                let _ = saver.join();
                            }
                            if unsaved.is_some() {
                                set.save(&dir);
                            }
                            // What the user listens on is let go first, so the
                            // programs given back to it can play there at once;
                            // then the programs, then the devices.
                            drop(open.take());
                            drop(own.take());
                            let _ = done.send(());
                            return;
                        }
                        Some(Ask::StopClips) => {
                            clips.clear();
                            loading.clear();
                        }
                        Some(Ask::ProgramLevel(program, level)) => {
                            if let Some(own) = own.as_ref() {
                                held(&own.routes.program_asks).push((program, level));
                            }
                        }
                        Some(Ask::EarsLevel(level)) => {
                            if let Some(own) = own.as_ref() {
                                *held(&own.routes.ears_ask) = Some(level);
                            }
                        }
                        Some(Ask::Look) => last_look = Instant::now(),
                        Some(Ask::Check(Check::Record)) => {
                            check.clear();
                            (check_recording, check_at) = (open.is_some(), None);
                        }
                        Some(Ask::Check(Check::Play)) => (check_recording, check_at) = (false, (!check.is_empty()).then_some(0)),
                        Some(Ask::Check(Check::Stop)) => (check_recording, check_at) = (false, None),
                        None => {}
                    }
                    // The devices there are, looked at now and then, but
                    // never while sound is flowing: asking Windows for
                    // them takes long enough to be heard as a gap.
                    // On a stand-in because the chosen microphone went away (a
                    // cable bumped): it is looked for every few seconds and
                    // gone back to when it returns. Everything set for the
                    // voice is Breakerbox's own and stays as it was throughout.
                    let using = open.as_ref().and_then(|devices| devices.mic_id.as_ref());
                    state.mic_away = standing_in(set.mic.as_ref(), using);
                    if state.mic_away
                        && let Some(there) = lookout.look()
                        && back_again(set.mic.as_ref(), using, &there)
                    {
                        (open, looked) = (None, None);
                    }
                    // What is listened on: on the second choice while the chosen
                    // output is away or switched off, and back on the chosen one
                    // when it returns. One that went away is opened again.
                    let lost = open.as_ref().is_some_and(|devices| devices.ears.is_none());
                    if open.is_some() && (ears_again || ears_checked.elapsed() >= Duration::from_millis(if lost { 300 } else { 1000 })) {
                        ears_checked = Instant::now();
                        crate::headset::closely(set.listen_on.is_some() && set.listen_second.is_some() && set.second_when_off);
                        let using = open.as_ref().and_then(|devices| devices.ears_id.as_ref());
                        let standing = !lost && set.listen_on.is_some() && using != set.listen_on.as_ref();
                        // (Whether it is switched off is only asked while it is the one listened on, or stood in for.)
                        let first_off = first_is_off(&set, state.outs.iter().find(|(id, _)| Some(id) == set.listen_on.as_ref()).map(|(_, name)| name.as_str()));
                        let mut again = std::mem::take(&mut ears_again) || (!lost && !standing && first_off);
                        if !lost {
                            ears_there = None;
                        }
                        if (lost || standing) && let Some(mut there) = ears_lookout.look() {
                            there.sort_unstable();
                            // With nothing to listen on, another try is only worth it once the devices there are have changed.
                            again |= (lost && ears_there.as_ref() != Some(&there)) || (!first_off && set.listen_on.as_ref().is_some_and(|id| there.contains(id)));
                            ears_there = Some(there);
                        }
                        if again && let (Some(devices), Ok(found)) = (open.as_mut(), endpoints()) {
                            let before = devices.ears_id.clone();
                            // Let go of first: held alone, it couldn't be opened a second time.
                            devices.ears = None;
                            let (ears, id, alone, note) = open_ears(&set, &found, last_ears.as_ref(), first_is_off(&set, first_in(&set, &found)));
                            (devices.ears, devices.ears_alone) = (ears, alone);
                            (state.ears_alone, state.ears_note) = (alone, note);
                            state.outs = real_outs(&set, &found).map(|endpoint| (endpoint.id.clone(), endpoint.name.clone())).collect();
                            if devices.ears.is_some() {
                                devices.ears_id = id;
                            }
                            if devices.ears_id != before || lost {
                                let name = devices.ears_id.as_ref().filter(|_| devices.ears.is_some()).and_then(|id| found.iter().find(|endpoint| endpoint.id == *id)).map_or("nothing", |endpoint| endpoint.name.as_str());
                                crate::log::say("sound", &format!("now listening on {name}{}", if first_off { " (the headset is switched off)" } else { "" }));
                            }
                        }
                        state.ears_on = open
                            .as_ref()
                            .filter(|devices| devices.ears.is_some() && set.listen_on.is_some() && devices.ears_id != set.listen_on)
                            .and_then(|devices| devices.ears_id.as_ref())
                            .and_then(|id| state.outs.iter().find(|(has, _)| has == id))
                            .map(|(_, name)| name.clone());
                    }
                    if open.is_none() {
                        state.ears_on = None;
                    }
                    if open.is_none() && looked.is_none_or(|at| at.elapsed() > Duration::from_secs(3)) {
                        looked = Some(Instant::now());
                        match endpoints() {
                            Ok(found) => {
                                let names = Names::load(&dir, "mic");
                                state.usbip = std::path::Path::new(USBIP).is_file();
                                state.outs = found.iter().filter(|endpoint| endpoint.flow == Flow::Plays && !is_cable(endpoint) && !is_channel(endpoint, &set.channels)).map(|endpoint| (endpoint.id.clone(), endpoint.name.clone())).collect();
                                state.mics = found.iter().filter(|endpoint| endpoint.flow == Flow::Records && !is_cable(endpoint)).map(|endpoint| (endpoint.id.clone(), crate::guard::known_as(&endpoint.name, names.0.get(&endpoint.id)))).collect();
                                if set.own_devices && open.is_none() {
                                    match open_all(&set, &found, last_ears.as_ref(), last_mic.as_ref()) {
                                        Ok(opened) => {
                                            let named = |id: &Option<String>| id.as_ref().and_then(|id| found.iter().find(|endpoint| endpoint.id == *id)).map_or("none", |endpoint| endpoint.name.as_str());
                                            crate::log::say("sound", &format!("on: microphone {}, listening on {}", named(&opened.mic_id), named(&opened.ears_id)));
                                            last_ears = opened.ears_id.clone().or(last_ears);
                                            last_mic = opened.mic_id.clone().or(last_mic);
                                            (state.ears_alone, state.ears_note) = (opened.ears_alone, opened.ears_note.clone());
                                            mic_opened = Instant::now();
                                            (mic_again, mic_flowed) = (opened.mic_problem.as_ref().map(|_| Instant::now() + mic_wait(mic_tries)), Instant::now());
                                            state.problem = opened.mic_problem.clone();
                                            (open, clock) = (Some(opened), Instant::now());
                                        }
                                        Err(why) => state.problem = Some(why),
                                    }
                                }
                            }
                            Err(why) => state.problem = Some(why),
                        }
                    }
                    // Breakerbox's own devices: there while Mic out is on
                        // and they are wanted, and their channels as chosen.
                    // Once there they stay for as long as they are switched on,
                    // whatever happens to the real microphone or output: a
                    // device that goes away under Discord or a game is one it
                    // gives up for another, and doesn't come back to.
                    let wants_own = set.own_devices && state.usbip && (open.is_some() || own.is_some());
                    // After a failure, tried again every few seconds, not at once.
                    let may_try = own_failed.is_none_or(|at: Instant| at.elapsed() > Duration::from_secs(5));
                    if !wants_own {
                        (own, own_failed) = (None, None);
                    } else if own.is_none() && may_try {
                        match Own::start(&dir, set.guard && set.on, open.as_ref().and_then(|open| open.mic_id.clone()), new_games.clone()) {
                            Ok(started) => (own, own_failed) = (Some(started), None),
                            Err(why) => (state.problem, own_failed) = (Some(why), Some(Instant::now())),
                        }
                    }
                    if let Some(devices) = own.as_mut() {
                        // None while the channels are switched off: programs are let go of first, then the devices go.
                        let channels: &[Channel] = if set.channels_on { &set.channels } else { &[] };
                        let wait = !set.channels_on && !devices.channels.is_empty() && !Own::has_gone(&mut devices.channels_going, true);
                        if set.channels_on {
                            devices.channels_going = None;
                        }
                        // The same for the microphone: Windows is given its own back first.
                        let mic_gone = Own::has_gone(&mut devices.mic_going, !set.on && devices.mic.is_some());
                        if may_try && (set.on && devices.mic.is_none() || mic_gone) {
                            match devices.settle_mic(set.on) {
                                Ok(()) => own_failed = None,
                                Err(why) => (state.problem, own_failed) = (Some(why), Some(Instant::now())),
                            }
                        }
                        let differs = !wait && devices.channels.len() != channels.len() || devices.channels.iter().zip(channels).any(|(has, wanted)| has.serial != wanted.serial);
                        if devices.stream.is_some() != set.stream && may_try {
                            match devices.settle_stream(set.stream) {
                                Ok(()) => own_failed = None,
                                Err(why) => (state.problem, own_failed) = (Some(why), Some(Instant::now())),
                            }
                        }
                        if differs && may_try {
                            match devices.settle(channels) {
                                Ok(()) => own_failed = None,
                                Err(why) => (state.problem, own_failed) = (Some(why), Some(Instant::now())),
                            }
                        }
                        // One Windows has lost (its driver let go of it) is given to Windows again.
                        if devices_checked.elapsed() >= Duration::from_secs(10) {
                            devices_checked = Instant::now();
                            let lost = devices.lost();
                            if !lost.is_empty() {
                                let went = devices.attach_lost(&lost);
                                crate::log::say("sound", &format!("Windows had lost {} of Breakerbox's sound devices: {}", lost.len(), went.as_ref().err().map_or("added again", |why| why.as_str())));
                            }
                        }
                        turn = turn.wrapping_add(1);
                        if turn.is_multiple_of(5) {
                            devices.routes.guard.store(set.guard && set.on, std::sync::atomic::Ordering::Relaxed);
                            if let Some(mic) = open.as_ref().and_then(|open| open.mic_id.as_ref()) {
                                leave(&devices.routes.raw_mic, Some(mic.clone()));
                            }
                            glimpse(&devices.routes.on_raw, &mut state.on_raw);
                            devices.routes.watched.store(watched, std::sync::atomic::Ordering::Relaxed);
                            glimpse(&devices.routes.heard, &mut state.heard);
                            devices.keep_usual(channels);
                            if turn.is_multiple_of(50)
                                && let Ok(waiting) = new_games.try_lock()
                            {
                                leave(&devices.routes.starts, waiting.iter().filter_map(|game| Some((game.clone(), super::starts_at(&set.channels, game)?))).collect());
                            }
                            leave(&devices.routes.mic_name, set.mic_shown().trim_end_matches(" (Breakerbox)").to_string());
                            leave(&devices.routes.wanted, channels.iter().map(|channel| (channel.name.clone(), channel.programs.clone(), channel.the_rest)).collect());
                            glimpse(&devices.routes.playing, &mut state.programs);
                            glimpse(&devices.routes.running, &mut state.running_programs);
                            glimpse(&devices.routes.open, &mut state.open_programs);
                            glimpse(&devices.routes.program_levels, &mut state.program_levels);
                            let mut ears_level = (state.ears_level, state.ears_muted);
                            glimpse(&devices.routes.ears_level, &mut ears_level);
                            (state.ears_level, state.ears_muted) = ears_level;
                            leave(&devices.routes.ears, open.as_ref().and_then(|open| open.ears_id.clone()));
                        }
                    }
                    state.own_running = own.is_some() && set.channels_on;
                    // With the microphone and channels off, nothing else keeps the
                    // list of apps to add: it would stay as it was when they went off.
                    if own.is_none() && open.is_none() && watched && apps_listed.is_none_or(|at: Instant| at.elapsed() > Duration::from_secs(3)) {
                        apps_listed = Some(Instant::now());
                        let mut playing: Vec<String> = breakerbox_audio::programs_playing().unwrap_or_default().into_iter().map(|(_, name)| name).filter(|name| !name.starts_with("Breakerbox")).collect();
                        playing.sort_by_key(|name| name.to_lowercase());
                        playing.dedup_by(|one, other| one.eq_ignore_ascii_case(other));
                        state.programs = playing;
                        (state.open_programs, state.running_programs) = offered(breakerbox_audio::programs_running().unwrap_or_default());
                    }
                    if own.is_none() {
                        state.heard.clear();
                        state.on_raw.clear();
                    }
                    state.channel_loud.resize(set.channels.len(), 0.0);
                    state.channel_reduced.resize(set.channels.len(), Vec::new());
                    if let Some(devices) = open.as_mut() {
                        heard.clear();
                        // Tried again on its own: what is listened on and the channels play on meanwhile.
                        if set.on && devices.mic.is_none() && mic_again.is_some_and(|at| Instant::now() >= at) {
                            match endpoints().and_then(|found| open_mic(&set, &found, last_mic.as_ref())) {
                                Ok((mic, id)) => {
                                    crate::log::say("sound", if mic.is_some() { "the microphone is back" } else { "no microphone is there" });
                                    last_mic = id.clone().or(last_mic);
                                    // (None there at all: looked for again all the same.)
                                    mic_again = mic.is_none().then(|| Instant::now() + mic_wait(mic_tries));
                                    (devices.mic, devices.mic_id, state.problem) = (mic, id, None);
                                    (mic_flowed, mic_opened) = (Instant::now(), Instant::now());
                                }
                                Err(why) => {
                                    (state.problem, mic_again) = (Some(why), Some(Instant::now() + mic_wait(mic_tries)));
                                }
                            }
                            mic_tries += 1;
                        }
                        let flowed = match devices.mic.as_mut() {
                            Some(mic) => match mic.read(&mut heard) {
                                // A microphone gives sound all the time, silence too: one that has stopped is gone.
                                Ok(()) if heard.is_empty() && mic_flowed.elapsed() > Duration::from_secs(2) => Err("it stopped sending sound".to_string()),
                                Ok(()) => {
                                    if !heard.is_empty() {
                                        mic_flowed = Instant::now();
                                    }
                                    Ok(heard.len() / 2)
                                }
                                Err(why) => Err(why),
                            },
                            // No microphone: time itself says how much sound is due.
                            None => {
                                let due = (clock.elapsed().as_secs_f64() * f64::from(RATE)) as usize;
                                clock += Duration::from_secs_f64(due as f64 / f64::from(RATE));
                                Ok(due)
                            }
                        };
                        // The microphone went away: only that is let go, and it is tried again in a moment.
                        let flowed = flowed.or_else(|why| {
                            crate::log::say("sound", &format!("the microphone was let go: {why}"));
                            (devices.mic, devices.mic_id, clock) = (None, None, Instant::now());
                            // One that had worked for a while starts over; one that keeps failing is left alone for longer.
                            if mic_opened.elapsed() > Duration::from_secs(60) {
                                mic_tries = 0;
                            }
                            mic_again = Some(Instant::now() + mic_wait(mic_tries));
                            state.problem = Some(format!("Your microphone went away: {why}. Trying again."));
                            Ok::<usize, String>(0)
                        });
                        // (Nothing inside can fail any more; it stays in this shape for the next thing that can.)
                        #[allow(clippy::bind_instead_of_map)]
                        let done = flowed.and_then(|frames| {
                            if frames == 0 {
                                return Ok(());
                            }
                            state.in_loud = breakerbox_audio::mix::peak(&heard).max(state.in_loud * 0.9);
                            voice_bands.run(&heard);
                            state.voice_bands = voice_bands.loud().to_vec();
                            if check_recording {
                                check.extend_from_slice(&heard);
                                check_recording = check.len() < (CHECK_SECONDS * RATE as f32) as usize * 2;
                            }
                            // A sound check playing takes the microphone's
                            // place, round and round, for the user alone.
                            if let Some(at) = check_at.as_mut() {
                                heard.clear();
                                heard.extend((0..frames * 2).map(|place| check[(*at + place) % check.len()]));
                                *at = (*at + frames * 2) % check.len();
                            }
                            // The voice's effects first: clips join after
                            // them, so they aren't gated or squeezed.
                            effects.run(&mut heard, if set.effects_on { &set.effects } else { &[] });
                            for (shown, new) in state.reduced.iter_mut().zip(effects.reduced()) {
                                *shown = new.max(*shown * 0.85);
                            }
                            state.voice_problem = effects.problem().map(str::to_string);
                            let checking = check_at.is_some();
                            let mixed = mix(frames, &heard, Voice { gain: gain(set.level), muted: set.muted || checking, hear_self: set.hear_self && !checking }, &mut clips, &mut others, &mut ears);
                            if checking {
                                for (ear, value) in ears.iter_mut().zip(&heard) {
                                    *ear = (*ear + value * gain(set.level)).clamp(-1.0, 1.0);
                                }
                            }
                            // The bars fall back gently between loud moments.
                            state.mic_loud = mixed.mic.max(state.mic_loud * 0.9);
                            state.out_loud = mixed.out.max(state.out_loud * 0.9);
                            // The channels: each into what the user hears, and
                            // into Mic out where it is sent there.
                            if let Some(own) = own.as_mut() {
                                // The Stream mix starts from the voice and the soundboard.
                                for_stream.clear();
                                if own.stream.is_some() {
                                    for_stream.extend_from_slice(&others);
                                }
                                // The user's own mixes: the voice and the
                                // soundboard go in together for now, at the
                                // voice's place in each. (They play nowhere
                                // yet: the design's step 3.)
                                start_mixes(&mut own_mixes, &set.mixes, others.len());
                                into_mixes(&mut own_mixes, &set.voice_in_mixes, &others, 1.0);
                                for (place, has) in own.channels.iter_mut().enumerate() {
                                    let Some(channel) = set.channels.iter().find(|channel| channel.serial == has.serial) else { continue };
                                    from_channel.clear();
                                    from_channel.resize(frames * 2, 0);
                                    ring_pull(&has.ring, &mut has.flowing, &mut from_channel);
                                    // Its own effects first, then its slider.
                                    channel_sound.clear();
                                    channel_sound.extend(from_channel.iter().map(|value| f32::from(*value) / 32768.0));
                                    if !channel.effects.is_empty() {
                                        has.effects.run(&mut channel_sound, &channel.effects);
                                    }
                                    if let Some(shown) = state.channel_reduced.get_mut(place) {
                                        shown.resize(channel.effects.len(), 0.0);
                                        for (shown, new) in shown.iter_mut().zip(has.effects.reduced()) {
                                            *shown = new.max(*shown * 0.85);
                                        }
                                    }
                                    let loud = if channel.muted { 0.0 } else { gain(channel.level) };
                                    let (to_mic, to_stream) = (gain(channel.mic_level), gain(channel.stream_level));
                                    let mut most = 0.0f32;
                                    for (at, value) in channel_sound.iter().enumerate() {
                                        let value = *value * loud;
                                        most = most.max(value.abs());
                                        ears[at] = (ears[at] + value).clamp(-1.0, 1.0);
                                        if channel.to_mic {
                                            others[at] = (others[at] + value * to_mic).clamp(-1.0, 1.0);
                                        }
                                        if !channel.off_stream
                                            && let Some(mixed) = for_stream.get_mut(at)
                                        {
                                            *mixed = (*mixed + value * to_stream).clamp(-1.0, 1.0);
                                        }
                                    }
                                    if let Some(shown) = state.channel_loud.get_mut(place) {
                                        *shown = most.max(*shown * 0.9);
                                    }
                                    into_mixes(&mut own_mixes, &channel.in_mixes, &channel_sound, loud);
                                }
                                // Each mix's bar jumps up at once and falls back gently.
                                let before = std::mem::take(&mut state.mix_loud);
                                let finished = finish_mixes(&mut own_mixes, &set.mixes);
                                mix_outs.play(&own_mixes, &set.mixes);
                                state.mix_loud = finished.into_iter().map(|(id, loud)| (id, loud.max(before.iter().find(|(was, _)| *was == id).map_or(0.0, |(_, was)| was * 0.9)))).collect();
                                state.out_loud = breakerbox_audio::mix::peak(&others).max(state.out_loud);
                                if let Some(mic) = &own.mic {
                                    ring_push(&mic.ring, others.iter().map(|value| (value * 32767.0) as i16));
                                }
                                state.mic_breaks = BREAKS.load(std::sync::atomic::Ordering::Relaxed);
                                if let Some(stream) = &own.stream {
                                    ring_push(&stream.ring, for_stream.iter().map(|value| (value * 32767.0) as i16));
                                }
                                state.stream_loud = breakerbox_audio::mix::peak(&for_stream).max(state.stream_loud * 0.9);
                            }
                            // Held alone, the output isn't turned down by Windows: its
                            // volume there is applied here, so it is as loud as it is set.
                            if devices.ears_alone
                                && let Some(known) = own.as_ref().map(|own| own.routes.ears_gain.load(std::sync::atomic::Ordering::Relaxed)).filter(|known| *known > 0)
                            {
                                let through = (known - 1) as f32 / 1000.0;
                                ears.iter_mut().for_each(|value| *value *= through);
                            }
                            state.ears_breaks = devices.ears.as_ref().map_or(0, Render::ran_dry);
                            state.ears_loud = breakerbox_audio::mix::peak(&ears).max(state.ears_loud * 0.9);
                            if let Some(listening) = devices.ears.as_mut() {
                                // What the user listens on going away isn't Mic out's trouble.
                                if listening.play(&ears).is_err() {
                                    devices.ears = None;
                                }
                            }
                            Ok(())
                        });
                        // A device that went away: let go, and opened again at the next look.
                        if let Err(why) = done {
                            crate::log::say("sound", &format!("the devices were let go: {why}"));
                            (open, state.problem, looked) = (None, Some(why), None);
                        }
                    } else {
                        (state.mic_loud, state.out_loud, state.in_loud) = (0.0, 0.0, 0.0);
                        state.voice_bands.clear();
                        clips.clear();
                        (check_recording, check_at) = (false, None);
                    }
                    state.reduced.resize(set.effects.len(), 0.0);
                    (state.check_recording, state.check_playing, state.check_seconds) = (check_recording, check_at.is_some(), check.len() as f32 / 2.0 / RATE as f32);
                    state.running = open.is_some();
                    if let Some(problem) = &state.problem {
                        crate::log::stands("sound", problem);
                    }
                    crate::platform::SOUND_FLOWS.store(state.running, std::sync::atomic::Ordering::Relaxed);
                    state.playing = clips.len();
                    state.playing_at = clips
                        .iter()
                        .map(|playing| {
                            // The part of it that is played: from its start mark to its end mark, or to its end.
                            let end = if playing.to == 0 { playing.clip.0.len() } else { playing.to.min(playing.clip.0.len()) };
                            let whole = end.saturating_sub(playing.from).max(1);
                            (playing.tag, (playing.at.saturating_sub(playing.from) as f32 / whole as f32).clamp(0.0, 1.0))
                        })
                        .collect();
                    if open.is_some() {
                        // Told again in a few thousandths of a second if the window has it in hand.
                        leave(&told, state.clone());
                    } else {
                        *held(&told) = state.clone();
                    }
                }
            })
            .ok();
        let presses = asks.clone();
        let keys = crate::hotkeys::Keys::start(move |place| {
            let _ = presses.send(Ask::Play(place));
        });
        keys.want(shortcuts_of(&set.lock().unwrap_or_else(|poisoned| poisoned.into_inner())));
        let _ = EVERYWHERE.set(Real { keys: keys.clone(), asks: asks.clone(), now: now.clone(), set: set.clone(), looked: Mutex::new((Instant::now(), Instant::now())) });
        Box::new(Real { keys, asks, now, set, looked: Mutex::new((Instant::now(), Instant::now())) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_is_kept_and_a_clip_is_named_after_its_file() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-micout-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(Set::load(&dir), Set::default());
        let set = Set { on: true, channels_on: false, mic: Some("wave".into()), level: 140, muted: true, hear_self: true, effects: vec![Effect { on: true, what: What::LowCut { hz: 120.0 } }], effects_on: false, listen_alone: false, mic_name: mic_named(), guard: true, clip_categories: Vec::new(), clips: vec![ClipSet { name: clip_name(Path::new(r"C:\Sounds\Air horn.wav")), path: r"C:\Sounds\Air horn.wav".into(), level: 60, press: Press::default(), ..ClipSet::plain() }], own_devices: true, channels: Vec::new(), listen_on: None, listen_second: None, second_when_off: true, stream: false, eq_saved: vec![("Mine".to_string(), breakerbox_audio::effects::eq_presets().remove(1).1)], second_mix: false, mixes: Vec::new(), voice_in_mixes: Vec::new(), clips_in_mixes: Vec::new() };
        set.save(&dir);
        assert_eq!(Set::load(&dir), set);
        assert_eq!(clip_name(Path::new("sounds/Air horn.wav")), "Air horn");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_when_there_was_one_switch_turns_both_on_and_a_new_one_keeps_them_apart() {
        let dir = std::env::temp_dir().join(format!("breakerbox-two-switches-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("micout.json"), r#"{"on":true,"level":100}"#).expect("the old file");
        let old = Set::load(&dir);
        assert!(old.on && old.channels_on && old.own_devices);
        Set { on: false, ..old }.save(&dir);
        let now = Set::load(&dir);
        assert!(!now.on && now.channels_on && now.own_devices, "the channels stay on without the microphone");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn effects_chosen_before_there_was_a_chain_are_carried_over() {
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-micout-before-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        std::fs::write(dir.join("micout.json"), r#"{"on":true,"mic":null,"level":120,"muted":false,"hear_self":true,"low_cut":true,"gate":50,"compressor":null,"clips":[]}"#).expect("the old file");
        let set = Set::load(&dir);
        assert!(set.on && set.level == 120 && set.hear_self && set.effects_on, "a file from before the switch has its effects on");
        let names: Vec<(&str, bool)> = set.effects.iter().map(|effect| (effect.what.name(), effect.on)).collect();
        assert_eq!(names, [("Voice cleanup", false), ("Low cut", true), ("Noise gate", true), ("Compressor", false)]);
        assert!(matches!(set.effects[2].what, What::Gate { threshold_db, .. } if (threshold_db + 45.0).abs() < 0.01));
        // Saved as a chain, it is read back as saved: an emptied chain stays empty.
        let emptied = Set { effects: Vec::new(), ..set };
        emptied.save(&dir);
        assert_eq!(Set::load(&dir), emptied);
        // A new user starts with the usual effects, all off.
        assert_eq!(Set::default().effects.iter().map(|effect| (effect.what.name(), effect.on)).collect::<Vec<_>>(), [("Voice cleanup", false), ("Noise gate", false), ("Compressor", false)]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_game_windows_shows_no_level_for_is_known_by_being_the_only_one_playing() {
        assert_eq!(unmeasured(&[("Launcher.exe", 0.0, false), ("Game.exe", 0.0, true), ("Game.exe", 0.0, true)]), Some(1));
        assert_eq!(unmeasured(&[("Game.exe", 0.0, true), ("Other.exe", 0.2, true)]), None, "the other is what is heard");
        assert_eq!(unmeasured(&[("Game.exe", 0.0, true), ("Other.exe", 0.0, true)]), None, "it could be either");
        assert_eq!(unmeasured(&[("Game.exe", 0.0, false)]), None);
    }

    #[test]
    fn a_channel_gets_a_serial_of_its_own_and_a_name_nothing_else_has() {
        let (game, music) = (Channel::new(" Game "), Channel::new("Music"));
        assert_eq!((game.name.as_str(), game.level, game.to_mic), ("Game", 100, false));
        assert!(game.serial.starts_with("BBX-") && game.serial.len() == 16);
        let channels = vec![game, music];
        assert!(name_taken(&channels, "game") && name_taken(&channels, "Mic out") && name_taken(&channels, "  ") && !name_taken(&channels, "Discord"));
        // Kept in the file with everything else.
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-micout-channels-{}", std::process::id()));
        let set = Set { on: true, channels_on: true, own_devices: true, channels, ..Set::default() };
        set.save(&dir);
        assert_eq!(Set::load(&dir), set);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_renamed_channel_keeps_everything_but_its_name_and_serial() {
        let mut channels = vec![Channel::new("Game"), Channel::new("Music")];
        (channels[0].level, channels[0].programs) = (60, vec!["game.exe".to_string()]);
        let serial = channels[0].serial.clone();
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(!rename(&mut channels, 0, "music") && !rename(&mut channels, 0, " ") && !rename(&mut channels, 5, "Chat"));
        assert!(rename(&mut channels, 0, "Shooter"));
        assert_eq!((channels[0].name.as_str(), channels[0].level, channels[0].programs.len()), ("Shooter", 60, 1));
        // A channel from a file written before these existed is as loud in each mix as the user hears it.
        let old: Channel = serde_json::from_str(r#"{"name":"Game","serial":"A","level":80}"#).expect("an old channel");
        assert_eq!((old.mic_level, old.stream_level, old.to_mic, old.off_stream), (100, 100, false, false));
        assert_ne!(channels[0].serial, serial);
        // Its own name, typed again, is no clash.
        assert!(rename(&mut channels, 0, "Shooter"));
    }

    #[test]
    fn keeping_chat_out_of_shares_moves_to_the_chat_channel() {
        let mut set = Set { listen_alone: true, channels: vec![Channel::new("Game"), Channel::new("Friends"), Channel::new("Game chat")], ..Set::default() };
        assert_eq!(set.channels.iter().map(Channel::is_for_chat).collect::<Vec<_>>(), [false, false, true]);
        // Discord sits on a channel of another name: that is the one.
        assign(&mut set.channels, 1, "Discord.exe", true);
        assert!(set.channels[1].is_for_chat());
        set.shares_carried();
        assert_eq!((set.channels.iter().map(|channel| channel.out_of_shares).collect::<Vec<_>>(), set.listen_alone), (vec![false, true, false], true));
        // Switched off there, or the channel removed, the output is shared again.
        set.channels.remove(1);
        set.share_as_chosen();
        assert!(!set.listen_alone);
        // A choice made with no channel left can't be shown anywhere: it is dropped.
        let mut bare = Set { listen_alone: true, ..Set::default() };
        bare.shares_carried();
        assert!(!bare.listen_alone);
    }

    #[test]
    fn an_apps_name_reads_the_way_a_person_would_write_it() {
        for (file, name) in [("EscapeFromTarkov.exe", "Escape From Tarkov"), ("RiotClientServices.exe", "Riot Client Services"), ("League of Legends.exe", "League of Legends"), ("firefox.exe", "Firefox"), ("VALORANT-Win64-Shipping.exe", "VALORANT"), ("obs64.exe", "OBS Studio"), ("Discord.exe", "Discord"), ("my_game.exe", "My game"), ("LGHUB.exe", "G HUB"), ("", "")] {
            assert_eq!(app_name(file), name, "{file}");
        }
    }

    #[test]
    fn a_game_added_to_a_game_channel_is_to_be_turned_down_once() {
        let mut channels = vec![Channel::new("Game"), Channel::new("Music"), Channel::new("Game chat")];
        assert_eq!(channels.iter().map(Channel::is_for_games).collect::<Vec<_>>(), [true, false, false]);
        let before = channels.clone();
        assign(&mut channels, 0, "Loud.exe", true);
        assign(&mut channels, 1, "Player.exe", true);
        assert_eq!(games_added(&before, &channels), ["Loud.exe"]);
        assert!(games_added(&channels, &channels).is_empty(), "nothing new");
        // Renamed, the channel keeps its games: none of them is new.
        let before = channels.clone();
        rename(&mut channels, 0, "Shooters");
        assert!(channels[0].is_for_games() && games_added(&before, &channels).is_empty());
        // Moved over from another channel, it is; with the choice off, nothing is.
        let before = channels.clone();
        assign(&mut channels, 0, "Player.exe", true);
        assert_eq!(games_added(&before, &channels), ["Player.exe"]);
        assert_eq!((starts_at(&channels, "loud.EXE"), starts_at(&channels, "Nowhere.exe")), (Some(0.5), None));
        channels[0].games_start_at = 30;
        assert_eq!(starts_at(&channels, "Loud.exe"), Some(0.3));
        channels[0].games_start_full = true;
        assert_eq!(starts_at(&channels, "Loud.exe"), None);
        assert!(games_added(&before, &channels).is_empty());
        let dir = std::env::temp_dir().join(format!("breakerbox-unit-games-{}", std::process::id()));
        new_games::save(&dir, &["Loud.exe".to_string()]);
        assert_eq!(new_games::load(&dir), ["Loud.exe"]);
        new_games::save(&dir, &[]);
        assert!(new_games::load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_plays_into_one_channel_at_most() {
        let mut channels = vec![Channel::new("Game"), Channel::new("Music")];
        assign(&mut channels, 0, "Spotify.exe", true);
        assign(&mut channels, 1, "spotify.exe", true);
        assert_eq!((channels[0].programs.len(), channels[1].programs.clone()), (0, vec!["spotify.exe".to_string()]));
        assign(&mut channels, 1, "Spotify.exe", false);
        assert!(channels[1].programs.is_empty());
        assert_eq!((program_shown("Discord.exe"), program_shown("game")), ("Discord", "game"));
    }

    #[test]
    fn the_made_up_one_does_as_it_is_told() {
        let sample = Sample::default();
        assert!(sample.look().running);
        sample.change(Set { on: false, ..sample.set() });
        assert!(sample.look().own_running, "the channels have a switch of their own");
        sample.change(Set { channels_on: false, ..sample.set() });
        assert!(!sample.look().running);
        sample.play(0);
        assert_eq!(sample.look().playing, 1);
        sample.stop_clips();
        assert_eq!(sample.look().playing, 0);
    }

    /// Adds Breakerbox's own devices to Windows for the length of the
    /// test, so only with `BREAKERBOX_USB_SOUND=yes`: Mic out runs with
    /// settings of its own (in a folder of the test's) on its own
    /// devices, with channels Game and Music. A soft tone is played into
    /// Game (heard softly on what the user listens on) and has to show
    /// on Game's level, stay out of Mic out until Game is sent to the
    /// mic, and then arrive there. Windows' usual devices have to be the
    /// same afterwards, and the devices gone.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn own_devices_carry_sound_on_this_pc() {
        use breakerbox_audio::mix::peak;
        use breakerbox_audio::stream::{Capture, Render};
        use breakerbox_audio::{Flow, endpoints, usual};
        use std::time::{Duration, Instant};
        assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds sound devices to Windows while it runs: the user's yes is needed");
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-own-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let usual_before = [usual(Flow::Plays).expect("outputs"), usual(Flow::Records).expect("microphones")];
        let before: Vec<String> = endpoints().expect("the sound devices").into_iter().map(|endpoint| endpoint.id).collect();
        let channel = |name: &str, serial: &str, to_mic: bool| Channel { name: name.into(), serial: serial.into(), level: 100, muted: false, to_mic, usual: false, programs: Vec::new(), off_stream: name == "Music", effects: Vec::new(), color: 0, the_rest: false, mic_level: 100, stream_level: 100, icon: 0, in_second: false, second_level: 100, in_mixes: Vec::new(), games_start_full: false, games_start_at: half(), out_of_shares: false };
        let micout = open(dir.clone());
        let set = Set { on: true, channels_on: true, muted: true, own_devices: true, stream: true, second_mix: false, channels: vec![channel("Game", "BREAKERBOX-P003", false), channel("Music", "BREAKERBOX-P004", false)], effects: Vec::new(), ..Set::default() };
        micout.change(set.clone());
        let began = Instant::now();
        let new = loop {
            assert!(began.elapsed() < Duration::from_secs(40), "the devices didn't come up: {:?}", micout.look());
            std::thread::sleep(Duration::from_millis(250));
            let new: Vec<_> = endpoints().expect("the sound devices").into_iter().filter(|endpoint| !before.contains(&endpoint.id)).collect();
            // Mic out, the Stream mix, Game and Music.
            if micout.look().own_running && new.len() >= 4 {
                break new;
            }
        };
        println!("OWN up after {:.1} s: {:?}; problem {:?}", began.elapsed().as_secs_f64(), new.iter().map(|endpoint| &endpoint.name).collect::<Vec<_>>(), micout.look().problem);
        // Windows' switching settles within a few seconds of the last device.
        std::thread::sleep(Duration::from_secs(4));
        let usual_with = [usual(Flow::Plays).expect("outputs"), usual(Flow::Records).expect("microphones")];
        println!("OWN outputs with them attached: {}", if usual_with[0] == usual_before[0] { "as before" } else { "NOT as before" });
        let names = || endpoints().expect("the sound devices").into_iter().filter(|endpoint| endpoint.flow == Flow::Records).map(|endpoint| endpoint.name).collect::<Vec<_>>();
        println!("OWN microphones while on: {:?}", names());
        let own_mic = new.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.ends_with("(Breakerbox)")).map(|endpoint| endpoint.id.clone());
        println!("OWN Windows' three microphones are Breakerbox's: {}", usual_with[1].iter().all(|id| *id == own_mic));
        assert!(usual_with[1].iter().all(|id| *id == own_mic), "Windows isn't using Breakerbox's microphone: {usual_with:?}");
        assert!(names().iter().any(|name| name.starts_with("Unfiltered mic (")), "the plain one isn't named for what it is");
        // Taken away by hand: put back within a few seconds.
        if let Some(plain) = &usual_before[1][0] {
            breakerbox_audio::set_usual(plain, 0).expect("set");
            std::thread::sleep(Duration::from_secs(4));
            println!("OWN changed by hand, 4 s later it is Breakerbox's again: {}", usual(Flow::Records).expect("microphones")[0] == own_mic);
        }
        let game = new.iter().find(|endpoint| endpoint.flow == Flow::Plays && endpoint.name.contains("Game")).expect("Speakers (Game)");
        let mic = new.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.contains("Mic out")).expect("Mic out (Breakerbox)");
        // The Stream mix carries Game whether or not Game is sent to the mic.
        let stream = new.iter().find(|endpoint| endpoint.flow == Flow::Records && endpoint.name.contains("Stream")).expect("the Stream mix");
        let mut at_stream = Capture::open(stream).expect("recording from the Stream mix");
        let mut streamed = Vec::new();
        let mut render = Render::open(game).expect("playing into Game");
        let mut capture = Capture::open(mic).expect("recording from Mic out");
        let (mut turn, mut heard) = (0.0f32, Vec::new());
        // Plays the tone for a while; says how loud Game showed and how loud Mic out was.
        let mut play = |seconds: f32| -> (f32, f32, f32) {
            let (from, mut shown) = (Instant::now(), 0.0f32);
            heard.clear();
            streamed.clear();
            while from.elapsed().as_secs_f32() < seconds {
                if render.waiting().expect("playing") < 480 {
                    let tone: Vec<f32> = (0..480)
                        .flat_map(|_| {
                            turn += 440.0 * std::f32::consts::TAU / 48_000.0;
                            [turn.sin() * 0.05; 2]
                        })
                        .collect();
                    render.write(&tone).expect("playing");
                }
                std::thread::sleep(Duration::from_millis(2));
                capture.read(&mut heard).expect("recording");
                at_stream.read(&mut streamed).expect("recording");
                shown = shown.max(micout.look().channel_loud.first().copied().unwrap_or(0.0));
            }
            (shown, peak(&heard[heard.len() / 2..]), peak(&streamed[streamed.len() / 2..]))
        };
        let (shown, at_mic, in_stream) = play(1.5);
        println!("OWN tone into Game: its level showed {shown:.3}, Mic out heard {at_mic:.4} (Game isn't sent to the mic)");
        println!("OWN the Stream mix heard {in_stream:.4}");
        assert!((0.02..0.1).contains(&in_stream), "the Stream mix should carry Game: {in_stream}");
        micout.change(Set { channels: vec![channel("Game", "BREAKERBOX-P003", true), channel("Music", "BREAKERBOX-P004", false)], ..set.clone() });
        let (shown_sent, at_mic_sent, _) = play(1.5);
        println!("OWN the same with Game sent to the mic: level {shown_sent:.3}, Mic out heard {at_mic_sent:.4}");
        println!("OWN now: {:?}", micout.look());
        drop(render);
        drop(capture);
        micout.change(Set { on: false, ..set });
        let gone = Instant::now();
        let mut still = true;
        while gone.elapsed() < Duration::from_secs(12) && still {
            std::thread::sleep(Duration::from_millis(250));
            still = endpoints().expect("the sound devices").iter().any(|endpoint| !before.contains(&endpoint.id));
        }
        let usual_after = [usual(Flow::Plays).expect("outputs"), usual(Flow::Records).expect("microphones")];
        println!("OWN switched off: devices {} after {:.1} s; usual devices {}", if still { "STILL there" } else { "gone" }, gone.elapsed().as_secs_f64(), if usual_after == usual_before { "as before" } else { "NOT as before" });
        println!("OWN microphones afterwards: {:?}", names());
        assert!(!names().iter().any(|name| name.starts_with("Unfiltered mic (")), "the plain microphone kept the other name");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!still, "a device stayed after Mic out was switched off");
        assert!(usual_after == usual_before, "Windows' usual devices aren't what they were");
        assert!(shown > 0.02 && at_mic < 0.005, "the tone should show on Game and stay out of Mic out: {shown} {at_mic}");
        assert!((0.02..0.1).contains(&at_mic_sent), "sent to the mic, the tone should arrive there: {at_mic_sent}");
    }

    #[test]
    fn mixes_of_the_users_own_are_added_named_and_taken_away() {
        let mut set = Set { channels: vec![Channel::new("Game"), Channel::new("Music")], ..Set::default() };
        let first = set.add_mix(" Recording ").expect("a first mix");
        assert_eq!((first, set.mixes[0].name.as_str(), set.mixes[0].level, set.mixes[0].outputs.len()), (1, "Recording", 100, 0));
        assert_eq!(set.add_mix("recording"), None, "the name is taken, whatever its case");
        assert_eq!(set.add_mix("  "), None);
        let second = set.add_mix("Headphones").expect("a second");
        assert!(set.rename_mix(second, "Stream room") && !set.rename_mix(second, "Recording") && !set.rename_mix(99, "Nobody"));
        for name in ["Three", "Four"] {
            set.add_mix(name).expect("room for four");
        }
        assert_eq!(set.add_mix("Five"), None, "no more than four");
        set.channels[1].in_mixes = vec![InMix { mix: first, level: 80, muted: true }, InMix { mix: second, level: 100, muted: false }];
        set.voice_in_mixes = vec![InMix { mix: first, level: 100, muted: false }];
        set.remove_mix(first);
        assert_eq!(set.mixes.iter().map(|mix| mix.id).collect::<Vec<_>>(), [2, 3, 4]);
        assert_eq!((set.channels[1].in_mixes.len(), set.voice_in_mixes.len()), (1, 0), "its places go with it");
        assert_eq!(set.add_mix("Again"), Some(5), "a new mix gets a number above every one there");
        // Kept in the settings file and read back; a file from before mixes reads as none.
        let text = serde_json::to_string(&set).expect("written");
        assert_eq!(serde_json::from_str::<Set>(&text).expect("read"), set);
        let old = serde_json::to_string(&Set::default()).expect("written").replace(",\"mixes\":[]", "");
        assert!(serde_json::from_str::<Set>(&old).expect("an old file").mixes.is_empty());
    }

    #[test]
    fn the_fixed_second_mix_becomes_a_first_mix_of_the_users_own() {
        let mut game = Channel::new("Game");
        (game.in_second, game.second_level) = (true, 60);
        let set = Set { second_mix: true, channels: vec![game, Channel::new("Music")], ..Set::default() }.carried();
        assert_eq!((set.second_mix, set.mixes.len(), set.mixes[0].name.as_str(), set.mixes[0].outputs.len()), (false, 1, "Second mix", 0));
        assert_eq!(set.channels[0].in_mixes, [InMix { mix: 1, level: 60, muted: false }]);
        assert!(set.channels[1].in_mixes.is_empty(), "Music wasn't ticked into it");
        assert_eq!((set.voice_in_mixes.len(), set.clips_in_mixes.len()), (1, 1), "it always carried the voice and the soundboard");
        // Done once: a second time changes nothing, and neither does a set with no second mix.
        assert_eq!(set.clone().carried(), set);
        assert_eq!(Set::default().carried(), Set::default());
    }

    #[test]
    fn each_row_is_summed_into_the_mixes_it_is_in_at_its_level_there() {
        let mixes = vec![Mix { id: 1, name: "A".into(), outputs: Vec::new(), level: 100 }, Mix { id: 4, name: "B".into(), outputs: Vec::new(), level: 50 }];
        let mut sums: MixSums = vec![(9, vec![0.7; 3])];
        start_mixes(&mut sums, &mixes, 4);
        assert_eq!(sums, vec![(1, vec![0.0; 4]), (4, vec![0.0; 4])], "one silent sum for each mix, whatever was there");
        let voice = [0.2f32; 4];
        let game = [0.4f32; 4];
        // The voice in both; Game in the second only, muted in the first, at half its own loudness; a mix that isn't there is passed over.
        into_mixes(&mut sums, &[InMix { mix: 1, level: 100, muted: false }, InMix { mix: 4, level: 100, muted: false }], &voice, 1.0);
        into_mixes(&mut sums, &[InMix { mix: 1, level: 100, muted: true }, InMix { mix: 4, level: 100, muted: false }, InMix { mix: 77, level: 100, muted: false }], &game, 0.5);
        assert!((sums[0].1[0] - 0.2).abs() < 1e-6 && (sums[1].1[0] - 0.4).abs() < 1e-6, "{sums:?}");
        // Each mix's own level: the second is at 50 %, a quarter by the sliders' curve.
        let loud = finish_mixes(&mut sums, &mixes);
        assert!((loud[0].1 - 0.2).abs() < 1e-6 && (loud[1].1 - 0.1).abs() < 1e-6, "{loud:?}");
        assert_eq!((loud[0].0, loud[1].0), (1, 4));
        // Never louder than full.
        let mut full: MixSums = Vec::new();
        start_mixes(&mut full, &mixes[..1], 2);
        for _ in 0..5 {
            into_mixes(&mut full, &[InMix { mix: 1, level: 100, muted: false }], &[0.9, -0.9], 1.0);
        }
        assert_eq!(full[0].1, [1.0, -1.0]);
    }

    /// PLAYS A TONE on the output whose name holds `BREAKERBOX_MIX_OUTPUT`
    /// (say "FOSTEX"), so it needs `BREAKERBOX_MIX_TONE=yes` and the
    /// user's yes: a mix of the user's own with that output ticked is
    /// given a quiet 440 Hz tone for three seconds, at the pace sound
    /// really flows, through the same player the app uses.
    #[cfg(windows)]
    #[test]
    #[ignore = "plays a tone on a real output"]
    fn a_mix_plays_on_a_real_output_on_this_pc() {
        use std::time::{Duration, Instant};
        assert_eq!(std::env::var("BREAKERBOX_MIX_TONE").as_deref(), Ok("yes"), "not agreed to");
        let wanted = std::env::var("BREAKERBOX_MIX_OUTPUT").expect("part of the output's name");
        let output = breakerbox_audio::endpoints().expect("outputs").into_iter().find(|endpoint| endpoint.flow == breakerbox_audio::Flow::Plays && endpoint.name.contains(&wanted)).expect("that output");
        println!("MIX playing on {}", output.name);
        let mixes = vec![Mix { id: 1, name: "Test".into(), outputs: vec![output.id.clone()], level: 100 }];
        let place = [InMix { mix: 1, level: 100, muted: false }];
        let (mut sums, mut outs) = (MixSums::new(), real::MixOuts::default());
        let (mut turn, mut sent, mut given) = (0.0f32, 0usize, 0usize);
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(3) {
            // As much as has come due since the start, in stretches of 480 frames.
            while given < (began.elapsed().as_secs_f32() * 48_000.0) as usize {
                let tone: Vec<f32> = (0..480)
                    .flat_map(|_| {
                        turn += 440.0 * std::f32::consts::TAU / 48_000.0;
                        [turn.sin() * 0.1; 2]
                    })
                    .collect();
                start_mixes(&mut sums, &mixes, tone.len());
                into_mixes(&mut sums, &place, &tone, 1.0);
                finish_mixes(&mut sums, &mixes);
                sent += outs.play(&sums, &mixes);
                given += 480;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("MIX gave {given} frames in three seconds; the output took {sent}");
        assert!(sent > 48_000 * 2, "the output took too little: {sent} of {given}");
        // With the output unticked it is let go of and nothing more goes out.
        let none = vec![Mix { outputs: Vec::new(), ..mixes[0].clone() }];
        assert_eq!(outs.play(&sums, &none), 0);
    }

    /// Lists this PC's outputs, and no more, unless two are named: then
    /// it PLAYS A VERY QUIET TONE on both at once (parts of their names
    /// in `BREAKERBOX_MIX_OUTPUT` and `BREAKERBOX_MIX_SECOND`, with
    /// `BREAKERBOX_MIX_TONE=yes` and the user's yes) for
    /// `BREAKERBOX_MIX_SECONDS`, and says every ten seconds how much each
    /// has taken of what was given: two outputs run on two clocks, and
    /// this is how far apart they come.
    #[cfg(windows)]
    #[test]
    #[ignore = "lists outputs; plays a tone on two of them when they are named"]
    fn a_mix_on_two_outputs_on_this_pc() {
        use std::time::{Duration, Instant};
        let outputs: Vec<breakerbox_audio::Endpoint> = breakerbox_audio::endpoints().expect("outputs").into_iter().filter(|endpoint| endpoint.flow == breakerbox_audio::Flow::Plays).collect();
        for output in &outputs {
            println!("OUTPUT {}{}", output.name, if output.default { " (Windows' usual one)" } else { "" });
        }
        let (Ok(first), Ok(second)) = (std::env::var("BREAKERBOX_MIX_OUTPUT"), std::env::var("BREAKERBOX_MIX_SECOND")) else { return };
        assert_eq!(std::env::var("BREAKERBOX_MIX_TONE").as_deref(), Ok("yes"), "not agreed to");
        let seconds: u64 = std::env::var("BREAKERBOX_MIX_SECONDS").ok().and_then(|seconds| seconds.parse().ok()).unwrap_or(60);
        let named = |part: &str| outputs.iter().find(|output| output.name.contains(part)).unwrap_or_else(|| panic!("no output named {part}"));
        let both = [named(&first), named(&second)];
        // One mix for each output, given the same sound, so each one's count is its own.
        let mixes: Vec<Vec<Mix>> = both.iter().map(|output| vec![Mix { id: 1, name: "Test".into(), outputs: vec![output.id.clone()], level: 100 }]).collect();
        let place = [InMix { mix: 1, level: 100, muted: false }];
        let mut outs = [real::MixOuts::default(), real::MixOuts::default()];
        let (mut sums, mut turn, mut given, mut took) = (MixSums::new(), 0.0f32, 0usize, [0usize; 2]);
        let (began, mut said) = (Instant::now(), 0u64);
        while began.elapsed() < Duration::from_secs(seconds) {
            while given < (began.elapsed().as_secs_f64() * 48_000.0) as usize {
                let tone: Vec<f32> = (0..480)
                    .flat_map(|_| {
                        turn += 440.0 * std::f32::consts::TAU / 48_000.0;
                        [turn.sin() * 0.02; 2]
                    })
                    .collect();
                start_mixes(&mut sums, &mixes[0], tone.len());
                into_mixes(&mut sums, &place, &tone, 1.0);
                finish_mixes(&mut sums, &mixes[0]);
                for (place, outs) in outs.iter_mut().enumerate() {
                    took[place] += outs.play(&sums, &mixes[place]);
                }
                given += 480;
            }
            if began.elapsed().as_secs() / 10 > said {
                said = began.elapsed().as_secs() / 10;
                println!("TWO after {} s: given {given}; {} took {} ({} short); {} took {} ({} short)", said * 10, both[0].name, took[0], given - took[0], both[1].name, took[1], given - took[1]);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        println!("TWO at the end: given {given}; took {} and {}", took[0], took[1]);
        assert!(took.iter().all(|took| *took * 100 >= given * 98), "an output took under 98 % of the sound");
    }

    #[test]
    fn the_second_output_stands_in_while_the_first_is_away_or_switched_off() {
        let (phones, speakers, screen) = ("phones".to_string(), "speakers".to_string(), "screen".to_string());
        let all = [phones.clone(), speakers.clone(), screen.clone()];
        assert_eq!(listen_choice(Some(&phones), Some(&speakers), &all, false), Some(&phones));
        assert_eq!(listen_choice(Some(&phones), Some(&speakers), &all[1..], false), Some(&speakers), "unplugged");
        assert_eq!(listen_choice(Some(&phones), Some(&speakers), &all, true), Some(&speakers), "switched off");
        // Neither there, or nothing chosen: Windows' own.
        assert_eq!(listen_choice(Some(&phones), Some(&speakers), &all[2..], false), None);
        assert_eq!(listen_choice(Some(&phones), None, &all[1..], false), None);
        assert_eq!(listen_choice(None, Some(&speakers), &all, false), None);
        // A headset and its output are matched by the model's name, not the maker's.
        assert!(same_headset("SteelSeries Arctis Nova 7", "Headphones (Arctis Nova 7 Game)"));
        assert!(same_headset("Logitech G633, G635, G733, G933 or G935", "Speakers (G733 Gaming Headset)"));
        assert!(same_headset("HyperX Cloud II Wireless", "Speakers (HyperX Cloud II Wireless)"));
        assert!(!same_headset("SteelSeries Arctis Nova 7", "Speakers (SteelSeries Sonar - Gaming)") && !same_headset("Corsair Void or HS70", "Speakers (Realtek(R) Audio)"));
        assert!(!same_headset("Logitech G PRO", "Speakers (Logitech G560 Gaming Speaker)"), "PRO alone says too little");
    }

    #[test]
    fn a_chosen_microphone_that_went_away_is_gone_back_to_when_it_returns() {
        let (wave, headset) = ("wave".to_string(), "headset".to_string());
        // Chosen and in use: nothing to do. None chosen: whatever Windows gives is right.
        assert!(!standing_in(Some(&wave), Some(&wave)) && !standing_in(None, Some(&headset)) && !standing_in(Some(&wave), None));
        // The chosen one bumped loose: the headset stands in, and nothing is gone back to while it is still away.
        assert!(standing_in(Some(&wave), Some(&headset)));
        assert!(!back_again(Some(&wave), Some(&headset), std::slice::from_ref(&headset)));
        // Plugged in again: back to it.
        assert!(back_again(Some(&wave), Some(&headset), &[headset.clone(), wave.clone()]));
        assert!(!back_again(Some(&wave), Some(&wave), &[headset.clone(), wave.clone()]), "already on it");
    }

    #[test]
    fn a_press_on_a_sound_does_what_its_way_of_playing_says() {
        // (taken away first, then played)
        for press in Press::all() {
            assert_eq!(press.pressed(false), (false, true), "{press:?}: nothing playing, so it plays");
        }
        assert_eq!(Press::Stop.pressed(true), (true, false));
        assert_eq!(Press::Restart.pressed(true), (true, true));
        assert_eq!(Press::Overlap.pressed(true), (false, true));
        assert_eq!(Press::Loop.pressed(true), (true, false));
        // A sound kept before there were ways of playing overlaps, as it always did.
        let old: ClipSet = serde_json::from_str(r#"{"name":"Airhorn","path":"a.wav","level":80}"#).expect("an old sound");
        assert_eq!(old.press, Press::Overlap);
    }

    #[test]
    fn a_channels_device_is_known_whatever_windows_has_made_of_its_name() {
        let channels = vec![Channel::new("Game"), Channel::new("Game chat")];
        let of = |device: &str| channel_named(device, &channels).map(|channel| channel.name.as_str());
        assert_eq!(of("Speakers (Game)"), Some("Game"));
        assert_eq!(of("Speakers (2- Game)"), Some("Game"), "numbered by Windows");
        assert_eq!(of("Game (2- Game)"), Some("Game"), "renamed by Breakerbox");
        assert_eq!(of("Game chat (Game chat)"), Some("Game chat"));
        // Other makers' devices, whatever they are called.
        assert_eq!(of("Speakers (FOSTEX USB Audio HP-A4BL)"), None);
        assert_eq!(of("Game (Elgato Virtual Audio)"), None);
        assert_eq!(of("Speakers (USB - Game)"), None, "a dash that isn't Windows' numbering");
        assert_eq!(of("Game"), None);
    }

    #[test]
    fn a_program_typed_by_hand_is_kept_as_its_files_name() {
        assert_eq!(program_typed(" League of Legends "), Some("League of Legends.exe".to_string()));
        assert_eq!(program_typed("eft.EXE"), Some("eft.EXE".to_string()));
        assert_eq!(program_typed(r#""C:\Riot Games\League of Legends\Game\League of Legends.exe""#), Some("League of Legends.exe".to_string()));
        assert_eq!(program_typed("   "), None);
    }

    #[test]
    fn soundboard_categories_are_made_renamed_and_removed_with_their_sounds_kept() {
        let mut set = Set { clips: vec![ClipSet { name: "Airhorn".into(), ..ClipSet::plain() }, ClipSet { name: "Drum".into(), ..ClipSet::plain() }], ..Set::default() };
        assert_eq!(add_category(&mut set, " Memes "), Some("Memes".to_string()));
        assert_eq!(add_category(&mut set, "memes"), None, "the same name again");
        assert_eq!(add_category(&mut set, "  "), None);
        assert_eq!(add_category(&mut set, "Music"), Some("Music".to_string()));
        set.clips[0].category = "Memes".into();
        assert!(!rename_category(&mut set, 0, "music"), "another category's name");
        assert!(rename_category(&mut set, 0, "Funny"));
        assert_eq!((set.clip_categories.clone(), set.clips[0].category.as_str()), (vec!["Funny".to_string(), "Music".to_string()], "Funny"));
        remove_category(&mut set, 0);
        assert_eq!((set.clip_categories.len(), set.clips.len(), set.clips[0].category.as_str()), (1, 2, ""));
        // Kept from before categories: read with none.
        let old: ClipSet = serde_json::from_str(r#"{"name":"a","path":"a.wav","level":100}"#).expect("an older sound");
        assert_eq!((old.category.as_str(), old.color, old.icon), ("", 0, 0));
    }

    #[test]
    fn the_microphone_goes_by_the_users_name_for_it_in_windows() {
        assert_eq!(Set::default().mic_shown(), "Mic out (Breakerbox)");
        assert_eq!(mic_name_from("  Alex's mic  "), "Alex's mic");
        assert_eq!(mic_name_from("   "), "Mic out");
        assert_eq!(mic_name_from("Studio (main)"), "Studio main", "brackets are Windows' own");
        assert_eq!(mic_name_from(&"x".repeat(40)).len(), 24);
        let named = Set { mic_name: "Studio".into(), ..Set::default() };
        assert_eq!(named.mic_shown(), "Studio (Breakerbox)");
        // A file from before there was a name reads with the usual one.
        let mut written = serde_json::to_value(&named).expect("written");
        written.as_object_mut().expect("a set").remove("mic_name");
        let old: Set = serde_json::from_value(written).expect("an older file");
        assert_eq!(old.mic_name, "Mic out");
    }

    /// What Breakerbox asks Windows every two seconds for as long as it
    /// runs, a few hundred times over: none of it may leave memory behind.
    /// Only reads.
    #[cfg(windows)]
    #[test]
    #[ignore = "asks this PC's Windows about its sound devices"]
    fn asking_again_and_again_costs_no_memory_on_this_pc() {
        use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        let own = || {
            // SAFETY: Windows fills a struct of the size it is told.
            unsafe {
                let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
                counters.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
                K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS, counters.cb);
                counters.PrivateUsage
            }
        };
        const TIMES: usize = 400;
        type Asked = (&'static str, fn());
        let all: [Asked; 6] = [
            ("the devices", || drop(breakerbox_audio::endpoints())),
            ("the usual ones", || drop(breakerbox_audio::usual(breakerbox_audio::Flow::Records))),
            ("what plays", || drop(breakerbox_audio::programs_playing())),
            ("their volumes", || drop(breakerbox_audio::program_levels())),
            ("what runs", || drop(breakerbox_audio::programs_running())),
            ("windows on screen", || drop(crate::platform::programs_with_windows())),
        ];
        let mut grew = Vec::new();
        for (what, ask) in all {
            // The first round fills what Windows keeps for next time; what is lost is lost in every one.
            let rounds = [0; 4].map(|_: u8| {
                let before = own();
                for _ in 0..TIMES {
                    ask();
                }
                own().saturating_sub(before) / TIMES
            });
            println!("MEMORY left by asking for {what}: {rounds:?} bytes each time");
            grew.push((what, rounds.into_iter().skip(1).min().unwrap_or_default()));
        }
        assert!(grew.iter().all(|(_, each)| *each < 100), "{grew:?}");
    }

    /// Adds Breakerbox's own devices to Windows for the length of the
    /// test, so only with `BREAKERBOX_USB_SOUND=yes`: switches the
    /// microphone on under a name of the user's own, looks for it in
    /// Windows under that name, then gives it its usual name back (Windows
    /// remembers a device's name) and switches off. No sound is played.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn the_microphone_takes_the_users_name_on_this_pc() {
        use breakerbox_audio::{Flow, endpoints};
        assert_eq!(std::env::var("BREAKERBOX_USB_SOUND").as_deref(), Ok("yes"), "this adds sound devices: the user's yes is needed");
        let dir = std::env::temp_dir().join(format!("breakerbox-pc-mic-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let micout = open(dir.clone());
        let named = |wanted: &str| endpoints().expect("the sound devices").into_iter().any(|endpoint| endpoint.flow == Flow::Records && endpoint.name == wanted);
        let waited = |wanted: &str| {
            let began = std::time::Instant::now();
            while began.elapsed() < std::time::Duration::from_secs(30) {
                if named(wanted) {
                    return Some(began.elapsed().as_secs_f32());
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            None
        };
        let set = Set { on: true, channels_on: true, muted: true, own_devices: true, mic_name: "Studio".into(), ..Set::default() };
        micout.change(set.clone());
        let renamed = waited("Studio (Breakerbox)");
        println!("NAMED Studio (Breakerbox) after {renamed:?} s");
        for endpoint in endpoints().expect("the sound devices").into_iter().filter(|endpoint| endpoint.name.contains("(Breakerbox")) {
            println!("NAMED effects of Windows' own on {:?}: {:?}", endpoint.name, endpoint.windows_effects());
        }
        // Back to its usual name, whatever happened.
        micout.change(Set { mic_name: MIC_NAME.into(), ..set.clone() });
        let back = waited("Mic out (Breakerbox)");
        println!("NAMED Mic out (Breakerbox) again after {back:?} s");
        micout.change(Set { on: false, ..set });
        micout.shut();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(renamed.is_some() && back.is_some(), "renamed {renamed:?}, back {back:?}");
    }
}
