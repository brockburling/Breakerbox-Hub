//! Sound as numbers, wherever it runs: everything inside Breakerbox is
//! 48,000 frames a second, each frame a left and a right value from -1
//! to 1. Here are the pieces the mixer is made of: a clip read from a
//! WAV file, clips being played, loudness, and the mixing itself.

/// Frames a second, everywhere inside Breakerbox.
pub const RATE: u32 = 48_000;

/// Frames a second a sound file may have.
const RATES: std::ops::RangeInclusive<u32> = 4_000..=768_000;

/// How loud the loudest value in some sound is, 0 to 1.
pub fn peak(frames: &[f32]) -> f32 {
    frames.iter().fold(0.0f32, |most, value| most.max(value.abs())).min(1.0)
}

/// A slider's percent as what sound is multiplied by. 100 leaves it as
/// it is, 200 doubles it; the lower half fades faster than a straight
/// line would, the way loudness is heard.
pub fn gain(percent: u8) -> f32 {
    let part = f32::from(percent.min(200)) / 100.0;
    if part <= 1.0 { part * part } else { part }
}

/// A sound held ready to play: left and right values in turn, at `RATE`.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip(pub std::sync::Arc<Vec<f32>>);

impl Clip {
    pub fn seconds(&self) -> f32 {
        self.0.len() as f32 / 2.0 / RATE as f32
    }

    /// A WAV file's sound: whole numbers of 8, 16, 24 or 32 bits, or
    /// fractions of 32, with one channel or more (the first two are
    /// kept), at any rate (brought to `RATE` by drawing a line between
    /// neighbors). `Err` says what is wrong with the file.
    pub fn from_wav(bytes: &[u8]) -> Result<Clip, String> {
        let short = || "The file is cut short.".to_string();
        if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
            return Err("This isn't a WAV file.".to_string());
        }
        let (mut at, mut format, mut sound) = (12usize, None, None);
        while at + 8 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().map_err(|_| short())?) as usize;
            let body = bytes.get(at + 8..(at + 8 + size).min(bytes.len())).ok_or_else(short)?;
            match &bytes[at..at + 4] {
                b"fmt " => format = Some(body),
                b"data" => sound = Some(body),
                _ => {}
            }
            at += 8 + size + size % 2;
        }
        let (format, sound) = (format.ok_or("The file doesn't say how its sound is stored.")?, sound.ok_or("The file has no sound in it.")?);
        if format.len() < 16 {
            return Err(short());
        }
        let number = |at: usize| u16::from_le_bytes([format[at], format[at + 1]]);
        // 0xFFFE says "see further on" for the kind, which then sits at 24.
        let kind = if number(0) == 0xFFFE && format.len() >= 26 { number(24) } else { number(0) };
        let (channels, rate, bits) = (usize::from(number(2)), u32::from_le_bytes([format[4], format[5], format[6], format[7]]), usize::from(number(14)));
        if channels == 0 || !RATES.contains(&rate) || !matches!((kind, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
            return Err("This kind of WAV file isn't one Breakerbox Hub can play.".to_string());
        }
        let wide = bits / 8;
        let value = |sample: &[u8]| -> f32 {
            match (kind, wide) {
                (3, _) => f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]),
                (_, 1) => (f32::from(sample[0]) - 128.0) / 128.0,
                (_, 2) => f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32768.0,
                (_, 3) => (i32::from_le_bytes([0, sample[0], sample[1], sample[2]]) >> 8) as f32 / 8_388_608.0,
                _ => i32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]) as f32 / 2_147_483_648.0,
            }
        };
        // Left and right, as the file has them (one channel is both).
        let read: Vec<[f32; 2]> = sound.chunks_exact(wide * channels).map(|frame| [value(&frame[..wide]), value(&frame[if channels > 1 { wide } else { 0 }..][..wide])]).collect();
        Clip::at_rate(&read, rate)
    }

    /// Sound read at `rate` frames a second, brought to `RATE`.
    fn at_rate(read: &[[f32; 2]], rate: u32) -> Result<Clip, String> {
        if read.is_empty() || rate == 0 {
            return Err("The file has no sound in it.".to_string());
        }
        // (A file that claims a few frames a second would come out thousands of times its size.)
        if !RATES.contains(&rate) {
            return Err("This kind of sound file isn't one Breakerbox Hub can play.".to_string());
        }
        let frames = (read.len() as u64 * u64::from(RATE) / u64::from(rate)).max(1) as usize;
        let mut out = Vec::with_capacity(frames * 2);
        for frame in 0..frames {
            let place = frame as f64 * f64::from(rate) / f64::from(RATE);
            let (before, part) = ((place as usize).min(read.len() - 1), place.fract() as f32);
            let after = (before + 1).min(read.len() - 1);
            out.extend(read[before].iter().zip(read[after]).map(|(before, after)| before + (after - before) * part));
        }
        Ok(Clip(std::sync::Arc::new(out)))
    }

    /// A sound file of any kind Breakerbox reads: WAV by its own
    /// reader, and MP3, OGG and FLAC by the Symphonia project's. The
    /// first two channels are kept. `Err` says what is wrong.
    pub fn from_file(bytes: &[u8]) -> Result<Clip, String> {
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            return Clip::from_wav(bytes);
        }
        use symphonia::core::audio::SampleBuffer;
        use symphonia::core::errors::Error;
        let unknown = || "This isn't a sound file Breakerbox Hub can play (WAV, MP3, OGG or FLAC).".to_string();
        let stream = symphonia::core::io::MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes.to_vec())), Default::default());
        let probed = symphonia::default::get_probe().format(&Default::default(), stream, &Default::default(), &Default::default()).map_err(|_| unknown())?;
        let mut format = probed.format;
        let track = format.default_track().ok_or_else(unknown)?;
        let id = track.id;
        let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &Default::default()).map_err(|_| unknown())?;
        let (mut read, mut rate) = (Vec::<[f32; 2]>::new(), 0u32);
        // Until the file ends; a piece that can't be read is passed over.
        while let Ok(packet) = format.next_packet() {
            if packet.track_id() != id {
                continue;
            }
            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = *decoded.spec();
                    let channels = spec.channels.count().max(1);
                    rate = spec.rate;
                    let mut values = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    values.copy_interleaved_ref(decoded);
                    read.extend(values.samples().chunks_exact(channels).map(|frame| [frame[0], frame[usize::from(channels > 1)]]));
                }
                Err(Error::DecodeError(_)) => {}
                Err(_) => break,
            }
        }
        Clip::at_rate(&read, rate)
    }
}

/// A clip being played: how far it has got, and how loud.
pub struct Playing {
    pub clip: Clip,
    pub at: usize,
    pub gain: f32,
    /// Which sound this is, for whoever started it to find it again.
    pub tag: usize,
    /// Starts over when it ends, until it is taken away.
    pub again: bool,
    /// The part of the clip that is played: from this value up to that
    /// one (0 for "to the end"). `at` starts at `from`.
    pub from: usize,
    pub to: usize,
    /// How many values it takes to come up to full at the start of that
    /// part, and to die away at its end.
    pub fade_in: usize,
    pub fade_out: usize,
}

impl Playing {
    /// A whole clip from its start, once, with no fades.
    pub fn whole(clip: Clip, gain: f32, tag: usize) -> Playing {
        Playing { clip, at: 0, gain, tag, again: false, from: 0, to: 0, fade_in: 0, fade_out: 0 }
    }

    /// Where the part played ends.
    fn end(&self) -> usize {
        let whole = self.clip.0.len();
        if self.to == 0 || self.to > whole || self.to <= self.from { whole } else { self.to }
    }

    /// How loud the value at `at` is, from the fades alone: 0 to 1.
    fn faded(&self, at: usize, end: usize) -> f32 {
        let rising = if self.fade_in == 0 { 1.0 } else { (at.saturating_sub(self.from) as f32 / self.fade_in as f32).min(1.0) };
        let falling = if self.fade_out == 0 { 1.0 } else { (end.saturating_sub(at) as f32 / self.fade_out as f32).min(1.0) };
        rising * falling
    }
}

/// How the microphone is treated: how loud, whether it is muted, and
/// whether the user hears their own voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voice {
    pub gain: f32,
    pub muted: bool,
    pub hear_self: bool,
}

/// What comes of one stretch of mixing.
pub struct Mixed {
    /// How loud the microphone was after its slider, and how loud what
    /// went to other programs was.
    pub mic: f32,
    pub out: f32,
}

/// Mixes one stretch of sound. `mic` is the microphone as it came (it
/// may be empty: no microphone). Into `to_others` goes what other
/// programs hear as the microphone: the microphone at its loudness
/// (nothing when muted) and the clips. Into `to_ears` goes what the user
/// hears from Breakerbox: the clips, and their own voice if they asked
/// to hear it. Both are as long as `frames` asks for. Clips that have
/// played out are dropped.
pub fn mix(frames: usize, mic: &[f32], voice: Voice, clips: &mut Vec<Playing>, to_others: &mut Vec<f32>, to_ears: &mut Vec<f32>) -> Mixed {
    let Voice { gain: mic_gain, muted, hear_self } = voice;
    to_others.clear();
    to_others.resize(frames * 2, 0.0);
    to_ears.clear();
    to_ears.resize(frames * 2, 0.0);
    if !muted {
        for (place, value) in mic.iter().take(frames * 2).enumerate() {
            to_others[place] = value * mic_gain;
        }
    }
    let mic_loud = peak(to_others);
    if hear_self {
        to_ears.copy_from_slice(to_others);
    }
    for playing in clips.iter_mut() {
        // One that goes round starts over within the stretch, with no gap.
        let end = playing.end();
        let mut filled = 0;
        while filled < frames * 2 {
            let from = playing.at.min(end);
            let take = (end - from).min(frames * 2 - filled);
            for place in 0..take {
                let value = playing.clip.0[from + place] * playing.gain * playing.faded(from + place, end);
                to_others[filled + place] += value;
                to_ears[filled + place] += value;
            }
            playing.at = from + take;
            filled += take;
            if playing.at >= end {
                if !playing.again || end <= playing.from.min(end) {
                    break;
                }
                playing.at = playing.from.min(end);
            }
        }
    }
    clips.retain(|playing| playing.at < playing.end());
    // Never past what a device can take: louder would crackle.
    for value in to_others.iter_mut().chain(to_ears.iter_mut()) {
        *value = value.clamp(-1.0, 1.0);
    }
    Mixed { mic: mic_loud, out: peak(to_others) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(kind: u16, channels: u16, rate: u32, bits: u16, sound: &[u8]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend(rate.to_le_bytes());
        bytes.extend((rate * u32::from(channels) * u32::from(bits) / 8).to_le_bytes());
        bytes.extend((channels * bits / 8).to_le_bytes());
        bytes.extend(bits.to_le_bytes());
        bytes.extend(b"LIST\x03\0\0\0abc\0data");
        bytes.extend((sound.len() as u32).to_le_bytes());
        bytes.extend(sound);
        bytes
    }

    #[test]
    fn a_wav_file_is_read_whatever_its_numbers_and_brought_to_one_rate() {
        // Two frames of 16 bits in stereo at Breakerbox's own rate: as they are.
        let sound: Vec<u8> = [16384i16, -16384, 32767, 0].iter().flat_map(|value| value.to_le_bytes()).collect();
        let clip = Clip::from_wav(&wav(1, 2, 48_000, 16, &sound)).unwrap();
        assert_eq!(clip.0.len(), 4);
        assert!((clip.0[0] - 0.5).abs() < 0.001 && (clip.0[1] + 0.5).abs() < 0.001 && clip.0[2] > 0.999 && clip.0[3] == 0.0);
        // One channel at half the rate: both ears, twice as many frames,
        // the new ones halfway between their neighbors.
        let sound: Vec<u8> = [0i16, 16384].iter().flat_map(|value| value.to_le_bytes()).collect();
        let clip = Clip::from_wav(&wav(1, 1, 24_000, 16, &sound)).unwrap();
        assert_eq!(clip.0.len(), 8);
        assert!((clip.0[2] - 0.25).abs() < 0.001 && clip.0[2] == clip.0[3], "{:?}", clip.0);
        // Fractions, 8 bits and 24 bits.
        let clip = Clip::from_wav(&wav(3, 1, 48_000, 32, &0.25f32.to_le_bytes())).unwrap();
        assert_eq!(*clip.0, [0.25, 0.25]);
        assert_eq!(*Clip::from_wav(&wav(1, 1, 48_000, 8, &[128, 255])).unwrap().0, [0.0, 0.0, 127.0 / 128.0, 127.0 / 128.0]);
        assert_eq!(*Clip::from_wav(&wav(1, 1, 48_000, 24, &[0, 0, 0xC0])).unwrap().0, [-0.5, -0.5]);
        assert!((Clip::from_wav(&wav(1, 2, 48_000, 16, &vec![0; 48_000 * 4])).unwrap().seconds() - 1.0).abs() < 0.001);
    }

    #[test]
    fn a_sound_file_of_any_kind_goes_to_the_reader_for_its_kind() {
        // A WAV file is read as before.
        let file = wav(1, 1, RATE, 16, &[0, 0x40, 0, 0xC0]);
        assert_eq!(Clip::from_file(&file).expect("a WAV").0, Clip::from_wav(&file).expect("a WAV").0);
        // Something that is no sound file at all says so, and nothing breaks.
        let Err(why) = Clip::from_file(b"this is not a sound file, however long it goes on for") else { panic!("taken for a sound file") };
        assert!(why.contains("MP3"), "{why}");
        assert!(Clip::from_file(&[]).is_err());
    }

    #[test]
    fn a_file_that_isnt_a_playable_wav_says_so() {
        assert_eq!(Clip::from_wav(b"ID3 not a wav at all"), Err("This isn't a WAV file.".to_string()));
        // One frame a second: brought to Breakerbox's rate it would be 48,000 times its size.
        assert!(Clip::from_wav(&wav(1, 1, 1, 8, &[128; 64])).is_err());
        assert!(Clip::from_wav(&wav(85, 2, 44_100, 16, &[0; 8])).is_err_and(|why| why.contains("can play")));
        assert_eq!(Clip::from_wav(&wav(1, 2, 48_000, 16, &[])), Err("The file has no sound in it.".to_string()));
    }

    #[test]
    fn the_slider_fades_gently_and_can_boost() {
        assert_eq!([0, 50, 100, 150, 200, 255].map(gain), [0.0, 0.25, 1.0, 1.5, 2.0, 2.0]);
        assert_eq!(peak(&[0.1, -0.7, 0.3]), 0.7);
    }

    #[test]
    fn others_hear_the_microphone_and_the_clips_and_the_user_hears_the_clips() {
        let clip = Clip(std::sync::Arc::new(vec![0.5; 6]));
        let mut clips = vec![Playing::whole(clip, 0.5, 0)];
        let (mut others, mut ears) = (Vec::new(), Vec::new());
        let mixed = mix(2, &[0.2, 0.2, 0.2, 0.2], Voice { gain: 1.0, muted: false, hear_self: false }, &mut clips, &mut others, &mut ears);
        assert_eq!((others.clone(), ears.clone()), (vec![0.45; 4], vec![0.25; 4]));
        assert!((mixed.mic - 0.2).abs() < 1e-6 && (mixed.out - 0.45).abs() < 1e-6);
        // Muted: the clip still goes out. The clip ends partway and is dropped.
        mix(2, &[0.2; 4], Voice { gain: 1.0, muted: true, hear_self: true }, &mut clips, &mut others, &mut ears);
        assert_eq!((others.clone(), ears.clone()), (vec![0.25, 0.25, 0.0, 0.0], vec![0.25, 0.25, 0.0, 0.0]));
        assert!(clips.is_empty());
        // Hearing yourself, and never louder than a device can take.
        mix(1, &[0.9, -0.9], Voice { gain: 2.0, muted: false, hear_self: true }, &mut clips, &mut others, &mut ears);
        assert_eq!((others.clone(), ears.clone()), (vec![1.0, -1.0], vec![1.0, -1.0]));
        // No microphone at all: silence, at the length asked for.
        mix(3, &[], Voice { gain: 1.0, muted: false, hear_self: false }, &mut clips, &mut others, &mut ears);
        assert_eq!(others, vec![0.0; 6]);
    }

    #[test]
    fn a_sound_that_goes_round_starts_over_with_no_gap_and_never_ends() {
        // Three frames long, asked for five frames at a time.
        let clip = Clip(std::sync::Arc::new(vec![0.1, 0.1, 0.2, 0.2, 0.3, 0.3]));
        let mut clips = vec![Playing { again: true, ..Playing::whole(clip, 1.0, 4) }];
        let (mut others, mut ears) = (Vec::new(), Vec::new());
        mix(5, &[0.0; 10], Voice { gain: 1.0, muted: true, hear_self: false }, &mut clips, &mut others, &mut ears);
        let lefts: Vec<f32> = others.iter().step_by(2).copied().collect();
        assert!(lefts.iter().zip([0.1, 0.2, 0.3, 0.1, 0.2]).all(|(got, want)| (got - want).abs() < 1e-6), "{lefts:?}");
        assert_eq!((clips.len(), clips[0].at, clips[0].tag), (1, 4, 4), "still playing, two frames into its second round");
    }

    #[test]
    fn only_the_part_asked_for_is_played_and_it_fades_in_and_out() {
        // Ten frames, all at full. Frames 2 to 8 are played, two frames to come up and two to die away.
        let clip = Clip(std::sync::Arc::new(vec![1.0; 20]));
        let mut clips = vec![Playing { at: 4, from: 4, to: 16, fade_in: 4, fade_out: 4, ..Playing::whole(clip, 1.0, 0) }];
        let (mut others, mut ears) = (Vec::new(), Vec::new());
        mix(10, &[0.0; 20], Voice { gain: 1.0, muted: true, hear_self: false }, &mut clips, &mut others, &mut ears);
        let lefts: Vec<f32> = others.iter().step_by(2).map(|value| (value * 100.0).round() / 100.0).collect();
        assert_eq!(lefts, [0.0, 0.5, 1.0, 1.0, 1.0, 0.5, 0.0, 0.0, 0.0, 0.0], "six frames, up over two and down over two, then nothing");
        assert!(clips.is_empty(), "it ended where its part ends");
    }
}
