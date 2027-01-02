//! Sound in and out of Windows' devices, at Breakerbox's own rate and
//! shape (see `mix`): Windows turns each device's own format into it.

use crate::mix::RATE;
use crate::windows::Endpoint;
use windows::Win32::Media::Audio::{AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IAudioRenderClient, WAVEFORMATEX};
use windows::Win32::System::Com::CLSCTX_ALL;

/// Fractions, 32 bits.
const FLOATS: u16 = 3;
/// How much sound a device is asked to hold at most: a fifth of a second.
const HOLDS: i64 = 2_000_000;

fn said(what: &str, err: windows::core::Error) -> String {
    format!("{what}: {}", err.message())
}

fn opened(endpoint: &Endpoint) -> Result<IAudioClient, String> {
    let shape = WAVEFORMATEX { wFormatTag: FLOATS, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
    // SAFETY: plain calls into Windows; the shape lives through its call.
    unsafe {
        let client: IAudioClient = endpoint.device().Activate(CLSCTX_ALL, None).map_err(|err| said("the device couldn't be opened", err))?;
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, HOLDS, 0, &shape, None)
            .map_err(|err| said("the device wouldn't take Breakerbox's kind of sound", err))?;
        Ok(client)
    }
}

/// Everything a capture has since the last call, added to `into`.
fn taken(taker: &IAudioCaptureClient, into: &mut Vec<f32>) -> Result<(), String> {
    // SAFETY: Windows lends a buffer of `frames` frames of two
    // 32-bit fractions each until it is released; it is copied out
    // before that.
    unsafe {
        while taker.GetNextPacketSize().map_err(|err| said("recording stopped", err))? > 0 {
            let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
            taker.GetBuffer(&mut data, &mut frames, &mut flags, None, None).map_err(|err| said("recording stopped", err))?;
            // Bit 2 says "silence": the buffer isn't to be read.
            if flags & 2 != 0 || data.is_null() {
                into.resize(into.len() + frames as usize * 2, 0.0);
            } else {
                into.extend_from_slice(std::slice::from_raw_parts(data.cast::<f32>(), frames as usize * 2));
            }
            taker.ReleaseBuffer(frames).map_err(|err| said("recording stopped", err))?;
        }
    }
    Ok(())
}

/// Sound coming in from a device that records.
pub struct Capture {
    client: IAudioClient,
    taker: IAudioCaptureClient,
}

impl Capture {
    pub fn open(endpoint: &Endpoint) -> Result<Capture, String> {
        let client = opened(endpoint)?;
        // SAFETY: plain calls into Windows.
        unsafe {
            let taker: IAudioCaptureClient = client.GetService().map_err(|err| said("the device gave no way to record", err))?;
            client.Start().map_err(|err| said("recording couldn't start", err))?;
            Ok(Capture { client, taker })
        }
    }

    /// Everything recorded since the last call, added to `into` (left
    /// and right values in turn). Nothing new is no error.
    pub fn read(&mut self, into: &mut Vec<f32>) -> Result<(), String> {
        taken(&self.taker, into)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        // SAFETY: ours, told to stop.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// Sound going out to a device that plays.
pub struct Render {
    client: IAudioClient,
    giver: IAudioRenderClient,
    holds: u32,
    /// How the device wants each value written.
    kind: Kind,
    /// The next stretch, made to fit (see `Steady`), and how it is going.
    fitted: Vec<f32>,
    steady: Steady,
}

/// Keeps a little sound waiting in a device that plays, so a moment's
/// delay on a busy PC isn't heard. The clocks of what comes in and what
/// goes out also drift apart: with little left waiting, each stretch is
/// made one frame longer, with a lot, one shorter. Neither can be heard,
/// and the device never runs dry or overflows for it.
///
/// How much is kept waiting follows how busy the PC is: each time it
/// runs dry all the same, twice as much is kept from then on, up to
/// `CUSHION_MOST`; after a while without trouble it goes back down, a
/// thousandth of a second at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steady {
    /// Stretches written so far.
    written: u64,
    /// Times the device was found with nothing left, after the start.
    pub ran_dry: u32,
    /// How much is kept waiting now, and the stretches since it was changed.
    cushion: u32,
    calm: u32,
}

impl Default for Steady {
    fn default() -> Steady {
        Steady { written: 0, ran_dry: 0, cushion: CUSHION, calm: 0 }
    }
}

/// A hundredth of a second: what is put in front when nothing is waiting.
const CUSHION: u32 = 480;
/// The most that is kept waiting on a very busy PC: six hundredths.
const CUSHION_MOST: u32 = 2880;
/// Stretches without trouble before a little less is kept (some ten seconds).
const CALM: u32 = 1500;
/// Settling in: running dry in the first second isn't counted.
const SETTLING: u64 = 100;

/// What is kept waiting while the processor is full.
const CUSHION_BRACED: u32 = 1440;
/// Whether the processor is full right now, so more sound is kept in hand everywhere.
static BRACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Says that the processor is full, or that it no longer is.
pub fn brace(on: bool) {
    BRACED.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn braced() -> bool {
    BRACED.load(std::sync::atomic::Ordering::Relaxed)
}

impl Steady {
    /// While the processor is full (`braced`), more is kept in hand
    /// before anything has run dry: each stretch of `frames` is drawn
    /// out by less than a hundredth until there is enough.
    pub fn next_braced(&mut self, waiting: u32, holds: u32, frames: usize, braced: bool) -> (usize, isize) {
        let wanted = CUSHION_BRACED.min(holds / 3);
        if braced && self.cushion < wanted {
            (self.cushion, self.calm) = (wanted, 0);
        }
        let (silent, by) = self.next(waiting, holds);
        if braced && silent == 0 && waiting < self.cushion { (0, by.max((frames / 128).max(1) as isize)) } else { (silent, by) }
    }

    /// What to do with the next stretch, going by how much is waiting in
    /// a device that holds `holds`: how many silent frames go in front of
    /// it, and how many frames it is made longer (or shorter) by.
    pub fn next(&mut self, waiting: u32, holds: u32) -> (usize, isize) {
        self.written += 1;
        self.calm += 1;
        // A device that holds little can't be given much.
        let usual = CUSHION.min(holds / 3);
        let most = CUSHION_MOST.min((holds * 2 / 3).saturating_sub(CUSHION)).max(usual);
        if waiting == 0 {
            if self.written > SETTLING {
                self.ran_dry += 1;
                self.cushion *= 2;
            }
            (self.cushion, self.calm) = (self.cushion.clamp(usual, most), 0);
            return (self.cushion as usize, 0);
        }
        if self.calm >= CALM {
            (self.cushion, self.calm) = (self.cushion.saturating_sub(48).clamp(usual, most), 0);
        }
        // Steered up when three quarters of it have gone, and down when there is far more.
        let lots = (self.cushion + 1440).min(holds.saturating_sub(720));
        let by = if waiting < (self.cushion / 4).min(holds / 6) { 1 } else if waiting > lots { -1 } else { 0 };
        (0, by)
    }
}

/// Adds `sound` (left and right in turn) to `into` as `by` frames more
/// or fewer, drawn out evenly over the whole stretch.
pub fn stretched(sound: &[f32], by: isize, into: &mut Vec<f32>) {
    let frames = sound.len() / 2;
    let wanted = frames.saturating_add_signed(by);
    if by == 0 || frames < 16 || wanted < 2 {
        into.extend_from_slice(&sound[..frames * 2]);
        return;
    }
    let step = (frames - 1) as f32 / (wanted - 1) as f32;
    for frame in 0..wanted {
        let at = frame as f32 * step;
        let first = (at as usize).min(frames - 1);
        let (second, part) = ((first + 1).min(frames - 1), at - first as f32);
        for side in 0..2 {
            let (one, other) = (sound[first * 2 + side], sound[second * 2 + side]);
            into.push(one + (other - one) * part);
        }
    }
}

/// How a value is written for a device: Windows' own mixer takes
/// fractions; a device held alone takes what its maker built it for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Floats,
    /// Whole numbers of this many bytes (2, 3 or 4), lowest byte first.
    Whole(u8),
}

impl Kind {
    fn bytes(self) -> usize {
        match self {
            Kind::Floats => 4,
            Kind::Whole(bytes) => usize::from(bytes),
        }
    }

    /// Writes `sound` the device's way into `into`, which is exactly as long as that takes.
    pub fn write(self, sound: &[f32], into: &mut [u8]) {
        let each = self.bytes();
        for (value, place) in sound.iter().zip(into.chunks_exact_mut(each)) {
            match self {
                Kind::Floats => place.copy_from_slice(&value.to_le_bytes()),
                Kind::Whole(_) => {
                    // The loudest a value may be is just under the top of 32 bits; its top bytes are kept.
                    let whole = (f64::from(value.clamp(-1.0, 1.0)) * 2_147_483_647.0) as i32;
                    place.copy_from_slice(&whole.to_le_bytes()[4 - each..]);
                }
            }
        }
    }
}

/// The shape asked of a device held alone: two sides at Breakerbox's
/// rate, `bytes` a value of which `bits` are used, fractions or whole numbers.
fn alone_shape(bytes: u16, bits: u16, floats: bool) -> windows::Win32::Media::Audio::WAVEFORMATEXTENSIBLE {
    use windows::Win32::Media::Audio::{WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0};
    // Windows' own numbers for "whole numbers" and "fractions".
    let kind = windows::core::GUID::from_u128(if floats { 0x00000003_0000_0010_8000_00aa00389b71 } else { 0x00000001_0000_0010_8000_00aa00389b71 });
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX { wFormatTag: 0xFFFE, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2 * u32::from(bytes), nBlockAlign: 2 * bytes, wBitsPerSample: bytes * 8, cbSize: 22 },
        Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: bits },
        // Left and right.
        dwChannelMask: 3,
        SubFormat: kind,
    }
}

impl Render {
    pub fn open(endpoint: &Endpoint) -> Result<Render, String> {
        let client = opened(endpoint)?;
        // SAFETY: plain calls into Windows.
        unsafe {
            let giver: IAudioRenderClient = client.GetService().map_err(|err| said("the device gave no way to play", err))?;
            let holds = client.GetBufferSize().map_err(|err| said("the device gave no way to play", err))?;
            client.Start().map_err(|err| said("playing couldn't start", err))?;
            Ok(Render { client, giver, holds, kind: Kind::Floats, fitted: Vec::new(), steady: Steady::default() })
        }
    }

    /// Opens the device for Breakerbox alone ("exclusive"): the sound
    /// goes straight to the device, around Windows' own mixer, so a
    /// recording of what the PC plays (a screen share) doesn't hear it.
    /// While it is held no other program can play on the device.
    /// Refused when the device doesn't take two sides at Breakerbox's
    /// rate in any usual way, or isn't allowed to be held alone.
    pub fn open_alone(endpoint: &Endpoint) -> Result<Render, String> {
        use windows::Win32::Media::Audio::AUDCLNT_SHAREMODE_EXCLUSIVE;
        // SAFETY: plain calls into Windows; each shape lives through its calls.
        unsafe {
            let mut client: IAudioClient = endpoint.device().Activate(CLSCTX_ALL, None).map_err(|err| said("the device couldn't be opened", err))?;
            // The ways a device may take sound, best first.
            let ways = [(4u16, 32u16, true, Kind::Floats), (4, 32, false, Kind::Whole(4)), (4, 24, false, Kind::Whole(4)), (3, 24, false, Kind::Whole(3)), (2, 16, false, Kind::Whole(2))];
            let found = ways.into_iter().find_map(|(bytes, bits, floats, kind)| {
                let shape = alone_shape(bytes, bits, floats);
                client.IsFormatSupported(AUDCLNT_SHAREMODE_EXCLUSIVE, std::ptr::from_ref(&shape).cast(), None).is_ok().then_some((shape, kind))
            });
            let (shape, kind) = found.ok_or("the device doesn't take sound at 48,000 a second on its own")?;
            // Room for a tenth of a second, so a busy PC has some to fall
            // back on (how much of it is used is up to `Steady`). A device
            // that won't have that gets three of its own rounds, and at
            // least three hundredths of a second.
            let mut round = 0i64;
            let _ = client.GetDevicePeriod(Some(&mut round), None);
            let open = |client: &IAudioClient, holds: i64| client.Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, 0, holds, 0, std::ptr::from_ref(&shape).cast(), None);
            if open(&client, 1_000_000).is_err() {
                // One that said no has to be asked afresh.
                client = endpoint.device().Activate(CLSCTX_ALL, None).map_err(|err| said("the device couldn't be opened", err))?;
                open(&client, (round * 3).clamp(300_000, HOLDS)).map_err(|err| said("the device couldn't be held alone", err))?;
            }
            let giver: IAudioRenderClient = client.GetService().map_err(|err| said("the device gave no way to play", err))?;
            let holds = client.GetBufferSize().map_err(|err| said("the device gave no way to play", err))?;
            client.Start().map_err(|err| said("playing couldn't start", err))?;
            Ok(Render { client, giver, holds, kind, fitted: Vec::new(), steady: Steady::default() })
        }
    }

    /// How the device is written to.
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// How many frames are waiting in the device to be played.
    pub fn waiting(&self) -> Result<u32, String> {
        // SAFETY: a plain call into Windows.
        unsafe { self.client.GetCurrentPadding().map_err(|err| said("playing stopped", err)) }
    }

    /// Hands the device the next stretch of a sound that goes on and on,
    /// keeping a little waiting in it (see `Steady`). For live sound;
    /// `write` hands it over exactly as it is.
    pub fn play(&mut self, sound: &[f32]) -> Result<usize, String> {
        if sound.len() < 2 {
            return Ok(0);
        }
        let (silent, by) = self.steady.next_braced(self.waiting()?, self.holds, sound.len() / 2, braced());
        let mut fitted = std::mem::take(&mut self.fitted);
        fitted.clear();
        fitted.resize(silent * 2, 0.0);
        stretched(sound, by, &mut fitted);
        let done = self.write(&fitted);
        self.fitted = fitted;
        done
    }

    /// Times it ran out of sound while playing, since it was opened.
    pub fn ran_dry(&self) -> u32 {
        self.steady.ran_dry
    }

    /// Hands the device sound to play (left and right values in turn),
    /// as much of it as the device has room for. Says how many frames
    /// it took.
    pub fn write(&mut self, sound: &[f32]) -> Result<usize, String> {
        let room = self.holds.saturating_sub(self.waiting()?) as usize;
        let frames = (sound.len() / 2).min(room);
        if frames == 0 {
            return Ok(0);
        }
        // SAFETY: Windows lends room for `frames` frames of two values
        // each, of the size the device was opened with, which is what
        // is written.
        unsafe {
            let data = self.giver.GetBuffer(frames as u32).map_err(|err| said("playing stopped", err))?;
            self.kind.write(&sound[..frames * 2], std::slice::from_raw_parts_mut(data, frames * 2 * self.kind.bytes()));
            self.giver.ReleaseBuffer(frames as u32, 0).map_err(|err| said("playing stopped", err))?;
        }
        Ok(frames)
    }
}

impl Drop for Render {
    fn drop(&mut self) {
        // SAFETY: ours, told to stop.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

/// The sound one program is playing (with any programs it started),
/// taken straight from Windows without a made-up device in between.
/// Windows 10 from its 2004 version on.
pub struct AppCapture {
    client: IAudioClient,
    taker: IAudioCaptureClient,
}

/// Told by Windows when it has the way in ready.
#[windows::core::implement(windows::Win32::Media::Audio::IActivateAudioInterfaceCompletionHandler)]
struct Ready(std::sync::Mutex<std::sync::mpsc::Sender<()>>);

impl windows::Win32::Media::Audio::IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: windows::core::Ref<windows::Win32::Media::Audio::IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).send(());
        Ok(())
    }
}

impl AppCapture {
    /// `process` is the program's number in Windows.
    pub fn open(process: u32) -> Result<AppCapture, String> {
        use windows::Win32::Media::Audio::{
            AUDCLNT_STREAMFLAGS_LOOPBACK, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, ActivateAudioInterfaceAsync,
            IActivateAudioInterfaceCompletionHandler, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        };
        use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
        use windows::Win32::System::Com::{BLOB, COINIT_MULTITHREADED, CoInitializeEx};
        use windows::Win32::System::Variant::VT_BLOB;
        use windows::core::Interface;
        let mut wanted = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: process, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } },
        };
        // Handed over the way Windows asks for it: as a lump of bytes.
        // Never cleared the usual way: that would hand Windows `wanted`
        // to free, which is ours and not Windows' to free.
        let lump = std::mem::ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 { blob: BLOB { cbSize: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: std::ptr::from_mut(&mut wanted).cast() } },
                }),
            },
        });
        let (done, told) = std::sync::mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Ready(std::sync::Mutex::new(done)).into();
        let shape = WAVEFORMATEX { wFormatTag: FLOATS, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 8, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
        // SAFETY: plain calls into Windows; `wanted` and `lump` live until
        // Windows has answered, which is waited for here.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let asked = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*lump), &handler).map_err(|err| said("Windows wouldn't listen to that program", err))?;
            told.recv_timeout(std::time::Duration::from_secs(5)).map_err(|_| "Windows didn't answer about that program.".to_string())?;
            let (mut how, mut given) = (windows::core::HRESULT(0), None);
            asked.GetActivateResult(&mut how, &mut given).map_err(|err| said("Windows wouldn't listen to that program", err))?;
            how.ok().map_err(|err| said("Windows wouldn't listen to that program", err))?;
            let client: IAudioClient = given.ok_or("Windows gave no way to listen to that program.")?.cast().map_err(|err| said("Windows gave no way to listen to that program", err))?;
            client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, HOLDS, 0, &shape, None)
                .map_err(|err| said("that program's sound couldn't be taken in Breakerbox's kind", err))?;
            let taker: IAudioCaptureClient = client.GetService().map_err(|err| said("that program's sound couldn't be taken", err))?;
            client.Start().map_err(|err| said("listening to that program couldn't start", err))?;
            Ok(AppCapture { client, taker })
        }
    }

    /// Everything the program has played since the last call, added to
    /// `into`. Nothing new is no error (a silent program sends nothing).
    pub fn read(&mut self, into: &mut Vec<f32>) -> Result<(), String> {
        taken(&self.taker, into)
    }
}

impl Drop for AppCapture {
    fn drop(&mut self) {
        // SAFETY: ours, told to stop.
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CALM, CUSHION, CUSHION_MOST, Kind, Steady, stretched};

    #[test]
    fn a_full_processor_has_more_kept_in_hand_before_anything_ran_dry() {
        let mut steady = Steady::default();
        // Ten milliseconds in, ten out, starting with the usual little in hand.
        let mut waiting = 480i64;
        for _ in 0..500 {
            let (silent, by) = steady.next_braced(waiting as u32, 9600, 480, true);
            waiting += silent as i64 + by as i64;
        }
        assert!(waiting >= 1440 && steady.ran_dry == 0, "{waiting}");
        // Calm again: nothing is added, and it stays steady.
        assert_eq!(steady.next_braced(1440, 9600, 480, false), (0, 0));
    }

    #[test]
    fn a_stretch_is_made_a_frame_longer_or_shorter_without_a_jump() {
        let sound: Vec<f32> = (0..480).flat_map(|at| [at as f32, -(at as f32)]).collect();
        for by in [-1isize, 0, 1] {
            let mut into = vec![9.0, 9.0];
            stretched(&sound, by, &mut into);
            assert_eq!(into.len(), 2 + (480 + by) as usize * 2, "added to what is there");
            assert!(into[2] == 0.0 && (into[into.len() - 2] - 479.0).abs() < 0.01 && (into[into.len() - 1] + 479.0).abs() < 0.01, "it begins and ends as it did");
            assert!(into[2..].chunks(2).zip(into[4..].chunks(2)).all(|(one, next)| (0.9..1.1).contains(&(next[0] - one[0]))), "even all the way");
        }
    }

    /// A device played on for ten minutes with its clock a little fast,
    /// then a little slow, and the PC held up now and then.
    #[test]
    fn a_device_neither_runs_dry_nor_fills_up_as_the_clocks_drift() {
        for (drift, holds) in [(1.0003, 9600), (0.9997, 9600), (1.0003, 4800), (0.9997, 4800), (1.0003, 1440), (0.9997, 1440)] {
            let mut steady = Steady::default();
            let (mut waiting, mut most) = (0.0f64, 0.0f64);
            for _ in 0..60_000 {
                let (silent, by) = steady.next(waiting as u32, holds);
                waiting = (waiting + silent as f64 + (480 + by) as f64).min(f64::from(holds));
                most = most.max(waiting);
                waiting = (waiting - 480.0 * drift).max(0.0);
            }
            assert_eq!(steady.ran_dry, 0, "clock at {drift}");
            assert!(most < f64::from(holds), "it filled up at {drift}, {holds}");
        }
    }

    #[test]
    fn a_device_that_ran_dry_gets_its_cushion_back_and_it_is_counted() {
        let mut steady = Steady::default();
        assert_eq!(steady.next(0, 9600), (CUSHION as usize, 0));
        assert_eq!(steady.ran_dry, 0, "only starting");
        for _ in 0..200 {
            assert_eq!(steady.next(600, 9600), (0, 0));
        }
        assert_eq!((steady.next(0, 9600), steady.ran_dry), ((CUSHION as usize * 2, 0), 1), "and more of it");
        // More each time, up to the most; a small device gets what fits.
        assert_eq!([steady.next(0, 9600).0, steady.next(0, 9600).0, steady.next(0, 9600).0], [CUSHION as usize * 4, CUSHION_MOST as usize, CUSHION_MOST as usize]);
        assert_eq!(steady.next(0, 1440).0, 480);
        // Quiet again: back to the usual in time.
        let mut steady = Steady { cushion: CUSHION_MOST, ..Steady::default() };
        for _ in 0..CALM * 60 {
            steady.next(2000, 9600);
        }
        assert_eq!(steady.cushion, CUSHION);
    }

    /// A full processor: every so often nothing is brought for 15 to 45
    /// thousandths of a second, then all of it at once.
    #[test]
    fn on_a_busy_pc_the_sound_breaks_a_few_times_and_then_no_more() {
        let mut steady = Steady::default();
        let (mut waiting, mut behind, mut late) = (0i64, 0i64, 0u32);
        let mut dry_after_ten_seconds = 0;
        for tick in 0..60_000u32 {
            // Each tick is a thousandth of a second: 48 frames played, 48 come in.
            if waiting > 0 && waiting < 48 || waiting == 0 && tick > 0 {
                dry_after_ten_seconds += u32::from(tick > 10_000);
            }
            waiting = (waiting - 48).max(0);
            behind += 48;
            if tick % 400 == 0 {
                late = 15 + tick / 400 % 4 * 10;
            }
            if late > 0 {
                late -= 1;
            } else if tick % 4 == 0 {
                let (silent, by) = steady.next(waiting as u32, 9600);
                waiting = (waiting + silent as i64 + behind + by as i64).min(9600);
                behind = 0;
            }
        }
        assert_eq!(dry_after_ten_seconds, 0, "{steady:?}");
        assert!(steady.ran_dry <= 4, "{steady:?}");
    }

    #[test]
    fn sound_is_written_the_way_each_kind_of_device_takes_it() {
        let sound = [0.0f32, 1.0, -1.0, 0.5, 2.0];
        let written = |kind: Kind, each: usize| {
            let mut bytes = vec![0u8; sound.len() * each];
            kind.write(&sound, &mut bytes);
            bytes
        };
        let floats = written(Kind::Floats, 4);
        assert_eq!(&floats[4..8], &1.0f32.to_le_bytes());
        // 16 bits: nothing, the top, the bottom, half, and too loud held at the top.
        let short: Vec<i16> = written(Kind::Whole(2), 2).as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
        assert_eq!(short, [0, 32767, -32768, 16383, 32767]);
        let three = written(Kind::Whole(3), 3);
        assert_eq!((&three[3..6], three.len()), (&[0xFF, 0xFF, 0x7F][..], 15));
        let whole: Vec<i32> = written(Kind::Whole(4), 4).as_chunks::<4>().0.iter().map(|four| i32::from_le_bytes(*four)).collect();
        assert_eq!((whole[1], whole[2]), (2_147_483_647, -2_147_483_647));
    }
}
