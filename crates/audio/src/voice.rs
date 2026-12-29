//! Voice cleanup: an AI model that keeps a voice and takes the room
//! away (fans, keys, traffic). The model is DeepFilterNet 3, an open
//! one (MIT or Apache-2.0, by Hendrik Schröter and others), run on the
//! processor by the `deep-filter-rt` crate, which carries the model
//! inside it: nothing is downloaded and nothing leaves the PC.
//!
//! It works on a hundredth of a second at a time and looks a little
//! ahead, so a cleaned voice comes out about four hundredths of a
//! second late.

use deep_filter_rt::tract::DfTract;
use ndarray::Array2;
use std::collections::VecDeque;

pub struct Cleanup {
    model: DfTract,
    /// A hundredth of a second being collected, and the same cleaned.
    noisy: Array2<f32>,
    clean: Array2<f32>,
    filled: usize,
    /// Cleaned sound waiting to go out.
    ready: VecDeque<f32>,
    strength: u8,
}

/// How many dB the model may take away at most, for a strength in
/// percent: gentle at the weak end, no limit at the strong end.
pub fn limit_db(strength: u8) -> f32 {
    let part = f32::from(strength.clamp(1, 100)) / 100.0;
    if strength >= 100 { 100.0 } else { 6.0 + 42.0 * part }
}

impl Cleanup {
    /// Sets the model up, which takes a moment (a fraction of a second).
    pub fn new() -> Result<Cleanup, String> {
        // Whatever goes wrong inside the model's own code, sound must go on.
        let model = std::panic::catch_unwind(DfTract::default).map_err(|_| "Voice cleanup couldn't start.".to_string())?;
        if model.ch != 1 {
            return Err("Voice cleanup couldn't start.".to_string());
        }
        let hop = model.hop_size;
        Ok(Cleanup { model, noisy: Array2::zeros((1, hop)), clean: Array2::zeros((1, hop)), filled: 0, ready: VecDeque::with_capacity(hop * 2), strength: 0 })
    }

    /// How late a cleaned voice comes out, in frames.
    pub fn delay(&self) -> usize {
        self.model.delay() + self.model.hop_size - 1
    }

    /// Cleans `sound` (left and right values in turn) in place. The
    /// voice comes out the same on both sides.
    pub fn run(&mut self, sound: &mut [f32], strength: u8) {
        if strength != self.strength {
            self.model.set_atten_lim(limit_db(strength));
            self.strength = strength;
        }
        let hop = self.noisy.ncols();
        for frame in sound.as_chunks_mut::<2>().0 {
            self.noisy[[0, self.filled]] = (frame[0] + frame[1]) * 0.5;
            self.filled += 1;
            if self.filled == hop {
                self.filled = 0;
                match self.model.process(self.noisy.view(), self.clean.view_mut()) {
                    Ok(_) => self.ready.extend(self.clean.iter().copied()),
                    // A stretch the model couldn't do goes out as it came.
                    Err(_) => self.ready.extend(self.noisy.iter().copied()),
                }
            }
            let out = self.ready.pop_front().unwrap_or(0.0);
            *frame = [out, out];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix::RATE;

    fn loudness(sound: &[f32]) -> f32 {
        (sound.iter().map(|value| value * value).sum::<f32>() / sound.len().max(1) as f32).sqrt()
    }

    /// Hiss, the same every time.
    fn hiss(frames: usize, loud: f32) -> Vec<f32> {
        let mut seed = 1u32;
        (0..frames)
            .flat_map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                [((seed >> 8) as f32 / 8_388_608.0 - 1.0) * loud; 2]
            })
            .collect()
    }

    #[test]
    fn steady_hiss_is_taken_away_more_the_stronger_it_is_set() {
        let noise = hiss(RATE as usize * 2, 0.05);
        let left = |strength: u8| {
            let mut cleanup = Cleanup::new().expect("the model");
            let mut sound = noise.clone();
            // In pieces of odd sizes, the way sound arrives.
            for piece in sound.chunks_mut(2 * 441) {
                cleanup.run(piece, strength);
            }
            loudness(&sound[sound.len() / 2..])
        };
        let (before, weak, strong) = (loudness(&noise), left(1), left(100));
        assert!(strong < before * 0.05, "strong left {strong} of {before}");
        assert!(weak > strong * 3.0 && weak < before, "weak left {weak}, strong {strong}, of {before}");
    }

    #[test]
    fn it_says_how_late_it_is_and_the_limit_grows_with_the_strength() {
        let cleanup = Cleanup::new().expect("the model");
        assert!((RATE as usize / 50..RATE as usize / 20).contains(&cleanup.delay()), "{} frames late", cleanup.delay());
        assert!(limit_db(1) < limit_db(50) && limit_db(50) < limit_db(99) && limit_db(100) == 100.0);
    }
}
