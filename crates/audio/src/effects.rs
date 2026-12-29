//! Effects for a voice, Breakerbox's own, in a chain: any of them, in
//! any order, each switched on or off. Each works on sound as `mix` has
//! it (48,000 frames a second, left and right in turn) and keeps what
//! it needs from one stretch to the next.
//!
//! - Voice cleanup: an AI model that keeps a voice and takes the rest
//!   away (`voice`).
//! - Low cut: rumble and desk thumps out.
//! - Noise gate: silence between words.
//! - De-esser: harsh "s" and "ch" sounds softened.
//! - EQ: the voice's tone, shaped by hand.
//! - Compressor: loud and soft brought closer together.
//! - Limiter: nothing ever louder than a ceiling.
//! - Plugin: another maker's effect, lent to the chain from outside
//!   this crate (`Outside`, `lend_from`).
//!
//! The filters are the well-known two-pole ones from Robert
//! Bristow-Johnson's "Audio EQ Cookbook" (public formulas); the code is
//! Breakerbox's own.

use crate::mix::RATE;
use serde::{Deserialize, Serialize};

/// One effect in a chain.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Effect {
    pub on: bool,
    pub what: What,
}

/// One of the two bands a de-esser listens in: where, and how loud a
/// hiss has to be before it is turned down.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Sibilance {
    pub hz: f32,
    pub threshold_db: f32,
}

/// One of an EQ's three movable points: where, how much louder or
/// quieter, and how narrow (higher is narrower).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Bell {
    pub hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum What {
    /// Percent, 1 (weak: the room stays faintly there) to 100 (strong).
    VoiceCleanup { strength: u8 },
    LowCut { hz: f32 },
    Gate {
        threshold_db: f32,
        hold_ms: f32,
        release_ms: f32,
        /// How far ahead of a word it opens: the sound goes out this
        /// much late, so the gate is already open when the word arrives
        /// and its first sound isn't clipped.
        #[serde(default = "gate_ahead")]
        ahead_ms: f32,
    },
    DeEsser { ch: Sibilance, s: Sibilance, ratio: f32, attack_ms: f32, release_ms: f32 },
    /// A low cut (20 Hz is off), three points, a high cut (20,000 Hz is off).
    Eq { low_cut_hz: f32, bells: [Bell; 3], high_cut_hz: f32 },
    Compressor { threshold_db: f32, ratio: f32, attack_ms: f32, release_ms: f32, makeup_db: f32 },
    Limiter { ceiling_db: f32 },
    /// Another maker's effect: a number of its own (so its settings are
    /// found again), the file it comes from, and what it calls itself.
    Plugin { id: u32, file: String, name: String },
}

/// Something outside this crate that sound is run through where it
/// lies (left, right, left, right): a plugin.
pub trait Outside: Send {
    fn run(&mut self, sound: &mut [f32]);
}

/// Where chains ask for a plugin, by its effect's number. `None` while
/// it isn't ready (or never will be): the sound goes on untouched.
pub type Lender = std::sync::Arc<dyn Fn(u32) -> Option<Box<dyn Outside>> + Send + Sync>;

static LENDER: std::sync::OnceLock<Lender> = std::sync::OnceLock::new();

/// Says where every chain asks from now on. The first word stands.
pub fn lend_from(lender: Lender) {
    let _ = LENDER.set(lender);
}

impl What {
    /// Every effect there is, as it starts out, in the order a voice
    /// usually goes through them.
    pub fn all() -> Vec<What> {
        vec![
            What::VoiceCleanup { strength: 60 },
            What::LowCut { hz: 90.0 },
            What::Gate { threshold_db: -45.0, hold_ms: 200.0, release_ms: 150.0, ahead_ms: gate_ahead() },
            What::DeEsser { ch: Sibilance { hz: 4500.0, threshold_db: -32.0 }, s: Sibilance { hz: 8000.0, threshold_db: -36.0 }, ratio: 4.0, attack_ms: 10.0, release_ms: 100.0 },
            What::Eq { low_cut_hz: 20.0, bells: [Bell { hz: 150.0, gain_db: 0.0, q: 0.9 }, Bell { hz: 600.0, gain_db: 0.0, q: 0.9 }, Bell { hz: 3500.0, gain_db: 0.0, q: 0.9 }], high_cut_hz: 20_000.0 },
            What::Compressor { threshold_db: -18.0, ratio: 3.0, attack_ms: 5.0, release_ms: 120.0, makeup_db: 4.0 },
            What::Limiter { ceiling_db: -1.0 },
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            What::VoiceCleanup { .. } => "Voice cleanup",
            What::LowCut { .. } => "Low cut",
            What::Gate { .. } => "Noise gate",
            What::DeEsser { .. } => "De-esser",
            What::Eq { .. } => "EQ",
            What::Compressor { .. } => "Compressor",
            What::Limiter { .. } => "Limiter",
            What::Plugin { .. } => "Plugin",
        }
    }

    /// What to call this one: a plugin by its own name.
    pub fn title(&self) -> &str {
        match self {
            What::Plugin { name, .. } => name,
            _ => self.name(),
        }
    }

    /// What it is for, in a line.
    pub fn says(&self) -> &'static str {
        match self {
            What::VoiceCleanup { .. } => "AI that keeps your voice and removes the room: fans, keys, traffic.",
            What::LowCut { .. } => "Takes out rumble and desk thumps.",
            What::Gate { .. } => "Silence between words: anything quieter than the threshold is shut out.",
            What::DeEsser { .. } => "Softens harsh \"s\" and \"ch\" sounds.",
            What::Eq { .. } => "Makes the low, middle and high sounds louder or quieter.",
            What::Compressor { .. } => "Brings loud and soft closer together, for a fuller voice.",
            What::Limiter { .. } => "Stops anything from going louder than the ceiling.",
            What::Plugin { .. } => "A VST3 effect installed on this PC, set on its own screen.",
        }
    }

    /// Whether this is the same kind of effect as another, whatever
    /// each is set to.
    pub fn same_kind(&self, other: &What) -> bool {
        if let (What::Plugin { id, .. }, What::Plugin { id: other, .. }) = (self, other) {
            return id == other;
        }
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    /// How much louder or quieter (in dB) a steady tone at `hz` comes
    /// out: the curve an EQ or a low cut draws. 0 for the others.
    pub fn curve_db(&self, hz: f32) -> f32 {
        let filters = match self {
            What::LowCut { hz } => vec![Filter::high_pass(*hz)],
            What::Eq { .. } => eq_filters(self),
            _ => Vec::new(),
        };
        filters.iter().map(|filter| 20.0 * filter.gain_at(hz).max(1e-6).log10()).sum()
    }
}

/// EQ settings to start from, by name: a flat one, and a few shapes
/// that suit a spoken voice.
pub fn eq_presets() -> Vec<(&'static str, What)> {
    let eq = |low_cut_hz: f32, bells: [(f32, f32, f32); 3], high_cut_hz: f32| What::Eq { low_cut_hz, bells: bells.map(|(hz, gain_db, q)| Bell { hz, gain_db, q }), high_cut_hz };
    vec![
        ("Flat", eq(20.0, [(150.0, 0.0, 0.9), (600.0, 0.0, 0.9), (3500.0, 0.0, 0.9)], 20_000.0)),
        ("Warm", eq(60.0, [(150.0, 3.0, 0.9), (400.0, -2.0, 1.0), (3500.0, 1.0, 0.9)], 20_000.0)),
        ("Clear", eq(90.0, [(200.0, -2.0, 0.9), (3000.0, 3.0, 0.9), (8000.0, 2.0, 0.8)], 20_000.0)),
        ("Radio", eq(120.0, [(180.0, 4.0, 1.0), (500.0, -3.0, 1.2), (4000.0, 4.0, 0.9)], 14_000.0)),
        ("Less boom", eq(100.0, [(150.0, -4.0, 0.9), (600.0, 0.0, 0.9), (3500.0, 1.5, 0.9)], 20_000.0)),
    ]
}

/// How much of a value is kept per frame for something that should
/// take about `milliseconds` to settle.
fn per_frame(milliseconds: f32) -> f32 {
    (-1.0 / (milliseconds.max(0.01) / 1000.0 * RATE as f32)).exp()
}

fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn to_db(loud: f32) -> f32 {
    20.0 * loud.max(1e-6).log10()
}

/// A two-pole filter, with its memory for each side.
#[derive(Clone, Copy, Debug, Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    memory: [[f32; 2]; 2],
}

impl Filter {
    fn made(b: [f32; 3], a: [f32; 3]) -> Filter {
        Filter { b: [b[0] / a[0], b[1] / a[0], b[2] / a[0]], a: [a[1] / a[0], a[2] / a[0]], memory: [[0.0; 2]; 2] }
    }

    /// (cosine, alpha) of the cookbook, for a place and a narrowness.
    fn turn(hz: f32, q: f32) -> (f32, f32) {
        let w = std::f32::consts::TAU * hz.clamp(10.0, RATE as f32 * 0.45) / RATE as f32;
        (w.cos(), w.sin() / (2.0 * q.max(0.1)))
    }

    fn high_pass(hz: f32) -> Filter {
        let (cos, alpha) = Filter::turn(hz, std::f32::consts::FRAC_1_SQRT_2);
        Filter::made([(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    fn low_pass(hz: f32) -> Filter {
        let (cos, alpha) = Filter::turn(hz, std::f32::consts::FRAC_1_SQRT_2);
        Filter::made([(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// A bump or a dip around one place.
    fn bell(bell: Bell) -> Filter {
        let (cos, alpha) = Filter::turn(bell.hz, bell.q);
        let a = 10f32.powf(bell.gain_db / 40.0);
        Filter::made([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a])
    }

    /// Only what is around one place, at its own loudness there.
    fn band(hz: f32, q: f32) -> Filter {
        let (cos, alpha) = Filter::turn(hz, q);
        Filter::made([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
    }

    /// The same filter with new numbers, keeping its memory so nothing clicks.
    fn retuned(&mut self, new: Filter) {
        (self.b, self.a) = (new.b, new.a);
    }

    fn run(&mut self, side: usize, value: f32) -> f32 {
        let memory = &mut self.memory[side];
        let out = self.b[0] * value + memory[0];
        memory[0] = self.b[1] * value - self.a[0] * out + memory[1];
        memory[1] = self.b[2] * value - self.a[1] * out;
        // Numbers too small to hear are dropped: they slow a processor down.
        if memory[0].abs() < 1e-20 {
            memory[0] = 0.0;
        }
        if memory[1].abs() < 1e-20 {
            memory[1] = 0.0;
        }
        out
    }

    /// How much a steady tone at `hz` is multiplied by.
    fn gain_at(&self, hz: f32) -> f32 {
        let w = std::f32::consts::TAU * hz / RATE as f32;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let top = ((self.b[0] + self.b[1] * c1 + self.b[2] * c2).powi(2) + (self.b[1] * s1 + self.b[2] * s2).powi(2)).sqrt();
        let bottom = ((1.0 + self.a[0] * c1 + self.a[1] * c2).powi(2) + (self.a[0] * s1 + self.a[1] * s2).powi(2)).sqrt();
        top / bottom.max(1e-9)
    }
}

/// An EQ's filters, leaving out the parts that are set to do nothing.
fn eq_filters(what: &What) -> Vec<Filter> {
    let What::Eq { low_cut_hz, bells, high_cut_hz } = what else { return Vec::new() };
    let mut filters = Vec::new();
    if *low_cut_hz > 21.0 {
        filters.push(Filter::high_pass(*low_cut_hz));
    }
    filters.extend(bells.iter().filter(|bell| bell.gain_db.abs() > 0.05).map(|bell| Filter::bell(*bell)));
    if *high_cut_hz < 19_900.0 {
        filters.push(Filter::low_pass(*high_cut_hz));
    }
    filters
}

/// How far ahead a gate opens unless told otherwise, in thousandths of a second.
pub fn gate_ahead() -> f32 {
    10.0
}

/// What one effect remembers between stretches of sound.
enum Memory {
    Cleanup(Option<Box<crate::voice::Cleanup>>),
    Filters(Vec<Filter>),
    /// How loud lately, how open (0 to 1), frames it stays open yet,
    /// and the sound held back so the gate can open ahead of it.
    Gate { heard: f32, open: f32, held: u32, late: std::collections::VecDeque<[f32; 2]> },
    /// Each band's filter, and how loud each has lately been.
    DeEsser { bands: [Filter; 2], heard: [f32; 2] },
    Compressor { heard: f32 },
    Limiter { gain: f32 },
    /// The plugin, once it has been lent.
    Outside(Option<Box<dyn Outside>>),
}

struct Slot {
    was: What,
    memory: Memory,
}

impl Slot {
    fn new(what: &What) -> Slot {
        let memory = match what {
            What::VoiceCleanup { .. } => Memory::Cleanup(None),
            What::LowCut { hz } => Memory::Filters(vec![Filter::high_pass(*hz)]),
            What::Eq { .. } => Memory::Filters(eq_filters(what)),
            What::Gate { .. } => Memory::Gate { heard: 0.0, open: 0.0, held: 0, late: Default::default() },
            What::DeEsser { ch, s, .. } => Memory::DeEsser { bands: [Filter::band(ch.hz, 2.0), Filter::band(s.hz, 2.0)], heard: [0.0; 2] },
            What::Compressor { .. } => Memory::Compressor { heard: 0.0 },
            What::Limiter { .. } => Memory::Limiter { gain: 1.0 },
            What::Plugin { .. } => Memory::Outside(None),
        };
        Slot { was: what.clone(), memory }
    }

    /// Takes on new settings of the same kind, keeping what it remembers.
    fn retune(&mut self, what: &What) {
        match (&mut self.memory, what) {
            (Memory::Filters(filters), What::LowCut { hz }) => filters[0].retuned(Filter::high_pass(*hz)),
            (Memory::Filters(filters), What::Eq { .. }) => {
                let new = eq_filters(what);
                if new.len() == filters.len() {
                    filters.iter_mut().zip(new).for_each(|(filter, new)| filter.retuned(new));
                } else {
                    *filters = new;
                }
            }
            (Memory::DeEsser { bands, .. }, What::DeEsser { ch, s, .. }) => {
                bands[0].retuned(Filter::band(ch.hz, 2.0));
                bands[1].retuned(Filter::band(s.hz, 2.0));
            }
            _ => {}
        }
        self.was = what.clone();
    }
}

/// How many bands a sound is heard in for a picture of it.
pub const BANDS: usize = 28;

/// Where a band listens: from 80 Hz to 16 kHz, evenly spaced to the ear.
pub fn band_hz(place: usize) -> f32 {
    80.0 * 200f32.powf(place.min(BANDS - 1) as f32 / (BANDS - 1) as f32)
}

/// How loud a sound is in each band right now, for drawing behind an
/// effect's settings. It only listens: the sound isn't changed.
pub struct Bands {
    filters: Vec<Filter>,
    loud: Vec<f32>,
}

impl Default for Bands {
    fn default() -> Self {
        Bands { filters: (0..BANDS).map(|place| Filter::band(band_hz(place), 5.0)).collect(), loud: vec![0.0; BANDS] }
    }
}

impl Bands {
    /// `sound` is left, right, left, right. Each band's loudness jumps
    /// up at once and falls away over a few rounds.
    pub fn run(&mut self, sound: &[f32]) {
        for (filter, loud) in self.filters.iter_mut().zip(self.loud.iter_mut()) {
            let mut peak = 0.0f32;
            for pair in sound.as_chunks::<2>().0 {
                peak = peak.max(filter.run(0, (pair[0] + pair[1]) / 2.0).abs());
            }
            *loud = peak.max(*loud * 0.85);
        }
    }

    /// 0 to 1 for each band, lowest first.
    pub fn loud(&self) -> &[f32] {
        &self.loud
    }
}

/// A chain of effects at work.
#[derive(Default)]
pub struct Chain {
    slots: Vec<Slot>,
    /// How much each effect turned the sound down at most during the
    /// last stretch, in dB (0 for effects that don't, or that are off).
    reduced: Vec<f32>,
    /// Why voice cleanup can't run, if it can't.
    problem: Option<String>,
}

impl Chain {
    pub fn reduced(&self) -> &[f32] {
        &self.reduced
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Runs `sound` (left and right values in turn) through the effects
    /// that are on, in their order, in place.
    pub fn run(&mut self, sound: &mut [f32], effects: &[Effect]) {
        // The same effects as last time keep their memory; a changed
        // list starts afresh from the first place that differs.
        let same = self.slots.iter().zip(effects).take_while(|(slot, effect)| slot.was.same_kind(&effect.what)).count();
        self.slots.truncate(same);
        self.slots.extend(effects[same..].iter().map(|effect| Slot::new(&effect.what)));
        self.reduced.clear();
        self.reduced.resize(effects.len(), 0.0);
        for ((slot, effect), reduced) in self.slots.iter_mut().zip(effects).zip(&mut self.reduced) {
            if slot.was != effect.what {
                slot.retune(&effect.what);
            }
            if !effect.on {
                // Off: an AI model that isn't wanted is let go.
                if let Memory::Cleanup(model) = &mut slot.memory {
                    *model = None;
                }
                continue;
            }
            let frames = sound.as_chunks_mut::<2>().0;
            match (&mut slot.memory, &effect.what) {
                (Memory::Cleanup(model), What::VoiceCleanup { strength }) => {
                    if model.is_none() && self.problem.is_none() {
                        match crate::voice::Cleanup::new() {
                            Ok(new) => *model = Some(Box::new(new)),
                            Err(why) => self.problem = Some(why),
                        }
                    }
                    if let Some(model) = model {
                        model.run(sound, *strength);
                    }
                }
                (Memory::Filters(filters), _) => {
                    for frame in frames {
                        for filter in filters.iter_mut() {
                            frame[0] = filter.run(0, frame[0]);
                            frame[1] = filter.run(1, frame[1]);
                        }
                    }
                }
                (Memory::Gate { heard, open, held, late }, What::Gate { threshold_db, hold_ms, release_ms, ahead_ms }) => {
                    // Opens at the threshold, and only shuts once the
                    // sound is a little under it, so it doesn't flutter.
                    let (opens_at, shuts_at) = (from_db(*threshold_db), from_db(*threshold_db - 3.0));
                    let (fall, opening, closing) = (per_frame(10.0), per_frame(2.0), per_frame(*release_ms));
                    let ahead = (ahead_ms.clamp(0.0, 50.0) / 1000.0 * RATE as f32) as usize;
                    // What comes out is this much older than what is listened to, so it stays open that much longer too.
                    let hold = (hold_ms.max(0.0) / 1000.0 * RATE as f32) as u32 + ahead as u32;
                    for frame in frames {
                        *heard = frame[0].abs().max(frame[1].abs()).max(*heard * fall);
                        // Listened to now, sent out a little later.
                        late.push_back(*frame);
                        while late.len() > ahead + 1 {
                            late.pop_front();
                        }
                        *frame = if late.len() > ahead { late.pop_front().unwrap_or_default() } else { [0.0; 2] };
                        if *heard >= opens_at {
                            *held = hold.max(1);
                        } else if *heard < shuts_at || *held == 0 {
                            *held = held.saturating_sub(1);
                        }
                        let target = if *held > 0 { 1.0 } else { 0.0 };
                        *open = target + (*open - target) * if target > *open { opening } else { closing };
                        frame[0] *= *open;
                        frame[1] *= *open;
                    }
                    *reduced = (-to_db(*open)).clamp(0.0, 60.0);
                }
                (Memory::DeEsser { bands, heard }, What::DeEsser { ch, s, ratio, attack_ms, release_ms }) => {
                    let (rise, fall) = (per_frame(*attack_ms), per_frame(*release_ms));
                    let part = 1.0 - 1.0 / ratio.max(1.0);
                    for frame in frames {
                        for ((band, heard), set) in bands.iter_mut().zip(heard.iter_mut()).zip([ch, s]) {
                            // What is in the band; when it is too loud, some of it is taken back out.
                            let hiss = [band.run(0, frame[0]), band.run(1, frame[1])];
                            let loud = hiss[0].abs().max(hiss[1].abs());
                            *heard = loud + (*heard - loud) * if loud > *heard { rise } else { fall };
                            let cut_db = ((to_db(*heard) - set.threshold_db).max(0.0) * part).min(18.0);
                            let take = 1.0 - from_db(-cut_db);
                            frame[0] -= hiss[0] * take;
                            frame[1] -= hiss[1] * take;
                            *reduced = reduced.max(cut_db);
                        }
                    }
                }
                (Memory::Compressor { heard }, What::Compressor { threshold_db, ratio, attack_ms, release_ms, makeup_db }) => {
                    let (rise, fall) = (per_frame(*attack_ms), per_frame(*release_ms));
                    let (part, makeup) = (1.0 - 1.0 / ratio.max(1.0), from_db(*makeup_db));
                    for frame in frames {
                        let loud = frame[0].abs().max(frame[1].abs());
                        *heard = loud + (*heard - loud) * if loud > *heard { rise } else { fall };
                        let cut_db = (to_db(*heard) - threshold_db).max(0.0) * part;
                        let gain = from_db(-cut_db) * makeup;
                        frame[0] *= gain;
                        frame[1] *= gain;
                        *reduced = reduced.max(cut_db);
                    }
                }
                (Memory::Limiter { gain }, What::Limiter { ceiling_db }) => {
                    let (ceiling, back) = (from_db(ceiling_db.min(0.0)), per_frame(80.0));
                    for frame in frames {
                        // Down at once for a peak, back up gently after it.
                        let loud = frame[0].abs().max(frame[1].abs());
                        let wanted = if loud > ceiling { ceiling / loud } else { 1.0 };
                        *gain = if wanted < *gain { wanted } else { wanted + (*gain - wanted) * back };
                        frame[0] = (frame[0] * *gain).clamp(-ceiling, ceiling);
                        frame[1] = (frame[1] * *gain).clamp(-ceiling, ceiling);
                        *reduced = reduced.max(-to_db(*gain));
                    }
                }
                (Memory::Outside(lent), What::Plugin { id, .. }) => {
                    if lent.is_none() {
                        *lent = LENDER.get().and_then(|lender| lender(*id));
                    }
                    if let Some(lent) = lent {
                        lent.run(sound);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_is_heard_in_its_own_band_and_hardly_in_far_ones() {
        let mut bands = Bands::default();
        let tone: Vec<f32> = (0..4800).flat_map(|frame| [(frame as f32 * std::f32::consts::TAU * 6000.0 / RATE as f32).sin() * 0.5; 2]).collect();
        bands.run(&tone);
        let loudest = (0..BANDS).max_by(|a, b| bands.loud()[*a].total_cmp(&bands.loud()[*b])).unwrap();
        assert!((band_hz(loudest) / 6000.0).log2().abs() < 0.2, "loudest at {}", band_hz(loudest));
        assert!(bands.loud()[loudest] > 0.3 && bands.loud()[0] < 0.02, "{:?}", bands.loud());
        // Silence lets it fall away.
        for _ in 0..60 {
            bands.run(&[0.0; 960]);
        }
        assert!(bands.loud().iter().all(|loud| *loud < 0.001));
        assert!((band_hz(0) - 80.0).abs() < 0.5 && (band_hz(BANDS - 1) - 16_000.0).abs() < 5.0);
    }
    use crate::mix::peak;

    /// A second of a tone, both sides, at a loudness.
    fn tone(hz: f32, loud: f32) -> Vec<f32> {
        (0..RATE).flat_map(|at| [(at as f32 * hz * std::f32::consts::TAU / RATE as f32).sin() * loud; 2]).collect()
    }

    /// How loud the last half second is: after an effect has settled.
    fn settled(sound: &[f32]) -> f32 {
        peak(&sound[sound.len() / 2..])
    }

    fn on(what: What) -> Vec<Effect> {
        vec![Effect { on: true, what }]
    }

    /// The effect of this name as it starts out.
    fn fresh(name: &str) -> What {
        What::all().into_iter().find(|what| what.name() == name).expect("an effect of that name")
    }

    fn through(effects: &[Effect], mut sound: Vec<f32>) -> Vec<f32> {
        Chain::default().run(&mut sound, effects);
        sound
    }

    #[test]
    fn with_nothing_on_sound_is_left_as_it_is() {
        let sound = tone(440.0, 0.3);
        assert_eq!(through(&[], sound.clone()), sound);
        // Everything in the chain, all of it switched off.
        let off: Vec<Effect> = What::all().into_iter().map(|what| Effect { on: false, what }).collect();
        let mut chain = Chain::default();
        let mut same = sound.clone();
        chain.run(&mut same, &off);
        assert_eq!(same, sound);
        assert_eq!(chain.reduced(), vec![0.0; off.len()]);
    }

    #[test]
    fn every_effect_has_a_name_and_a_line_of_its_own() {
        let all = What::all();
        let names: std::collections::BTreeSet<&str> = all.iter().map(What::name).collect();
        assert_eq!(names.len(), all.len());
        assert!(all.iter().all(|what| what.says().ends_with('.')));
        assert!(all[0].same_kind(&What::VoiceCleanup { strength: 1 }) && !all[0].same_kind(&all[1]));
    }

    #[test]
    fn the_low_cut_takes_out_rumble_and_leaves_a_voice() {
        let cut = on(fresh("Low cut"));
        assert!(settled(&through(&cut, tone(20.0, 0.5))) < 0.05);
        assert!(settled(&through(&cut, tone(300.0, 0.5))) > 0.45);
    }

    #[test]
    fn a_gate_that_opens_ahead_lets_a_words_first_sound_through_whole() {
        // Quiet, then a voice at full strength from its very first frame.
        let first_of = |ahead_ms: f32| {
            let gate = on(What::Gate { threshold_db: -45.0, hold_ms: 200.0, release_ms: 100.0, ahead_ms });
            let mut chain = Chain::default();
            let mut sound = vec![0.0; RATE as usize / 5];
            let starts = sound.len();
            sound.extend(std::iter::repeat_n(0.3, RATE as usize / 5));
            chain.run(&mut sound, &gate);
            // The word comes out `ahead` late: its first frame, where it lands.
            sound[starts + (ahead_ms / 1000.0 * RATE as f32) as usize * 2]
        };
        assert!(first_of(0.0) < 0.05, "with nothing ahead the first frame is clipped: {}", first_of(0.0));
        assert!(first_of(10.0) > 0.29, "opened ahead, the first frame is whole: {}", first_of(10.0));
        // Kept from before it was there: read as the usual.
        let old: What = serde_json::from_str(r#"{"Gate":{"threshold_db":-40.0,"hold_ms":200.0,"release_ms":150.0}}"#).expect("an older gate");
        assert!(matches!(old, What::Gate { ahead_ms, .. } if ahead_ms == gate_ahead()));
    }

    #[test]
    fn the_gate_shuts_on_room_noise_and_opens_for_a_voice() {
        let gate = on(What::Gate { threshold_db: -45.0, hold_ms: 200.0, release_ms: 100.0, ahead_ms: 0.0 });
        let mut chain = Chain::default();
        let mut noise = tone(1000.0, 0.002);
        chain.run(&mut noise, &gate);
        assert!(settled(&noise) < 0.0001, "noise left at {}", settled(&noise));
        assert!(chain.reduced()[0] > 40.0, "a shut gate says how much it holds back: {:?}", chain.reduced());
        let mut voice = tone(300.0, 0.3);
        chain.run(&mut voice, &gate);
        assert!((settled(&voice) - 0.3).abs() < 0.01, "voice at {}", settled(&voice));
        assert!(chain.reduced()[0] < 0.1);
        // It stays open through the short gaps between words.
        let mut gap: Vec<f32> = tone(1000.0, 0.002)[..RATE as usize / 5].to_vec();
        chain.run(&mut gap, &gate);
        assert!(peak(&gap) > 0.0015, "the gate shut in a short gap");
        // A higher threshold shuts out louder noise: the same sound, gated or not by where it is set.
        let loud_room = tone(1000.0, 0.02);
        assert!(settled(&through(&gate, loud_room.clone())) > 0.015);
        assert!(settled(&through(&on(What::Gate { threshold_db: -25.0, hold_ms: 200.0, release_ms: 100.0, ahead_ms: 0.0 }), loud_room)) < 0.001);
    }

    #[test]
    fn the_compressor_brings_loud_and_soft_closer_together() {
        let squeeze = on(What::Compressor { threshold_db: -24.0, ratio: 4.0, attack_ms: 5.0, release_ms: 120.0, makeup_db: 9.0 });
        let (loud, soft) = (settled(&through(&squeeze, tone(300.0, 0.9))), settled(&through(&squeeze, tone(300.0, 0.03))));
        assert!(loud / soft < 12.0, "still {} apart", loud / soft);
        assert!(soft > 0.03 && loud <= 1.0, "soft {soft}, loud {loud}");
        let mut chain = Chain::default();
        chain.run(&mut tone(300.0, 0.9), &squeeze);
        assert!(chain.reduced()[0] > 10.0);
    }

    #[test]
    fn the_de_esser_softens_a_loud_hiss_and_leaves_the_rest_of_a_voice() {
        let soften = on(fresh("De-esser"));
        let hiss = settled(&through(&soften, tone(8000.0, 0.3)));
        assert!(hiss < 0.12, "a loud hiss left at {hiss}");
        // A quiet hiss is under the threshold, and a voice's body is nowhere near the bands.
        let quiet = tone(8000.0, 0.005);
        assert_eq!(through(&soften, quiet.clone()), quiet);
        assert!((settled(&through(&soften, tone(300.0, 0.5))) - 0.5).abs() < 0.02);
    }

    #[test]
    fn the_eq_lifts_and_lowers_where_its_points_are_and_draws_what_it_does() {
        let shaped = What::Eq { low_cut_hz: 80.0, bells: [Bell { hz: 150.0, gain_db: 6.0, q: 0.9 }, Bell { hz: 600.0, gain_db: 0.0, q: 0.9 }, Bell { hz: 3500.0, gain_db: -6.0, q: 0.9 }], high_cut_hz: 20_000.0 };
        let run = on(shaped.clone());
        let at = |hz: f32| settled(&through(&run, tone(hz, 0.25)));
        assert!((at(150.0) / 0.25 - 2.0).abs() < 0.15, "150 Hz at {}", at(150.0));
        assert!((at(3500.0) / 0.25 - 0.5).abs() < 0.05, "3500 Hz at {}", at(3500.0));
        assert!((at(900.0) / 0.25 - 1.0).abs() < 0.1 && at(25.0) < 0.05);
        // The curve says the same as the sound does.
        assert!((shaped.curve_db(150.0) - 6.0).abs() < 0.8 && (shaped.curve_db(3500.0) + 6.0).abs() < 0.3 && shaped.curve_db(25.0) < -12.0);
        // Set flat, it does nothing at all.
        let flat = fresh("EQ");
        assert!((0..40).all(|step| flat.curve_db(20.0 * 1.19f32.powi(step)).abs() < 0.001));
        let sound = tone(440.0, 0.3);
        assert_eq!(through(&on(flat), sound.clone()), sound);
    }

    #[test]
    fn the_eq_presets_are_eqs_with_names_of_their_own_and_stay_on_the_graph() {
        let presets = eq_presets();
        let names: std::collections::BTreeSet<&str> = presets.iter().map(|(name, _)| *name).collect();
        assert_eq!(names.len(), presets.len());
        assert_eq!(presets[0].1, fresh("EQ"), "Flat is the EQ as it starts out");
        for (name, what) in &presets {
            assert!(matches!(what, What::Eq { .. }), "{name}");
            // Between the two cuts nothing leaves the graph's 12 dB either way.
            assert!((0..30).all(|step| what.curve_db(200.0 * 1.14f32.powi(step)).abs() < 12.0), "{name}");
        }
    }

    #[test]
    fn the_limiter_keeps_everything_under_its_ceiling() {
        let limit = on(What::Limiter { ceiling_db: -6.0 });
        let out = through(&limit, tone(300.0, 0.9));
        assert!(peak(&out) <= 0.502, "over the ceiling: {}", peak(&out));
        let quiet = tone(300.0, 0.2);
        assert_eq!(through(&limit, quiet.clone()), quiet);
    }

    #[test]
    fn a_changed_setting_keeps_the_sound_whole_and_a_changed_list_starts_afresh() {
        let mut chain = Chain::default();
        let mut effects = on(What::LowCut { hz: 90.0 });
        let mut first = tone(300.0, 0.4);
        chain.run(&mut first, &effects);
        // The same effect retuned mid-sound: no jump bigger than the tone's own steps.
        effects[0].what = What::LowCut { hz: 120.0 };
        let mut second = tone(300.0, 0.4);
        chain.run(&mut second, &effects);
        let jump = (second[0] - first[first.len() - 2]).abs();
        assert!(jump < 0.05, "a click of {jump} where the setting changed");
        // Another effect put in front: both run, in order.
        effects.insert(0, Effect { on: true, what: What::Limiter { ceiling_db: -20.0 } });
        let mut third = tone(300.0, 0.4);
        chain.run(&mut third, &effects);
        assert!(settled(&third) <= 0.101 && chain.reduced().len() == 2);
    }

    #[test]
    fn a_plugin_in_a_chain_is_asked_for_by_its_number_and_run_once_it_is_lent() {
        struct Halves;
        impl Outside for Halves {
            fn run(&mut self, sound: &mut [f32]) {
                sound.iter_mut().for_each(|value| *value *= 0.5);
            }
        }
        // Number 7 is ready; number 8 never is.
        lend_from(std::sync::Arc::new(|id| (id == 7).then(|| Box::new(Halves) as Box<dyn Outside>)));
        let plugin = |id: u32, on: bool| Effect { on, what: What::Plugin { id, file: "C:\\Plugins\\Halves.vst3".into(), name: "Halves".into() } };
        let run = |effects: &[Effect]| {
            let (mut chain, mut sound) = (Chain::default(), vec![0.4f32; 64]);
            chain.run(&mut sound, effects);
            sound[0]
        };
        assert!((run(&[plugin(7, true)]) - 0.2).abs() < 1e-6);
        assert!((run(&[plugin(7, true), plugin(7, true)]) - 0.1).abs() < 1e-6);
        assert!((run(&[plugin(7, false)]) - 0.4).abs() < 1e-6, "switched off, it is left out");
        assert!((run(&[plugin(8, true)]) - 0.4).abs() < 1e-6, "one that isn't ready lets the sound through");
        // Two plugins are different effects; one plugin is the same whatever else changes.
        assert!(!plugin(7, true).what.same_kind(&plugin(8, true).what) && plugin(7, true).what.same_kind(&plugin(7, false).what));
        assert_eq!((plugin(7, true).what.title(), plugin(7, true).what.name(), What::Limiter { ceiling_db: -1.0 }.title()), ("Halves", "Plugin", "Limiter"));
        // Kept in a settings file and read back.
        let kept = serde_json::to_string(&plugin(7, true)).expect("written");
        assert_eq!(serde_json::from_str::<Effect>(&kept).expect("read"), plugin(7, true));
    }
}
