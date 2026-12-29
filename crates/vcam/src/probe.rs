//! For tests on a real PC: Breakerbox Camera made inside the calling
//! program (nothing registered, Windows' camera service not involved)
//! and read the way any program reads a camera.

use crate::shared::CLASS_ID;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Media::MediaFoundation::{IMFActivate, IMFMediaSource, IMFSample, IMFSourceReader, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MF_VERSION, MFCreateSourceReaderFromMediaSource, MFSTARTUP_LITE, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, IClassFactory};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::core::{GUID, Interface};

const PICTURE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// The camera, open for reading.
pub struct Probe {
    source: IMFMediaSource,
    reader: IMFSourceReader,
}

/// What a spell of reading saw.
#[derive(Debug)]
pub struct Seen {
    pub pictures: u32,
    /// How many of them were the still with the camera's name.
    pub stills: u32,
    pub bytes: usize,
    /// How many were the very picture given just before: each is a
    /// picture shown twice, which the eye sees as a stutter.
    pub repeats: u32,
    pub took: Duration,
    /// Processor time this whole program used meanwhile.
    pub worked: Duration,
}

fn worked() -> Duration {
    let (mut made, mut ended, mut inside, mut own) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: four places for Windows to write times into.
    unsafe {
        let _ = GetProcessTimes(GetCurrentProcess(), &mut made, &mut ended, &mut inside, &mut own);
    }
    let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Duration::from_nanos((ticks(inside) + ticks(own)) * 100)
}

impl Probe {
    pub fn open() -> Result<Probe, String> {
        let said = |what: &str, err: windows::core::Error| format!("{what}: {}", err.message());
        // SAFETY: plain calls into Windows and the library's own door,
        // with pointers that live through each call.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|err| said("Windows' media part", err))?;
            let mut factory = std::ptr::null_mut();
            crate::DllGetClassObject(&GUID::from_u128(CLASS_ID), &IClassFactory::IID, &mut factory).ok().map_err(|err| said("the class", err))?;
            let factory = IClassFactory::from_raw(factory);
            let activate: IMFActivate = factory.CreateInstance(None).map_err(|err| said("the camera's description", err))?;
            let source: IMFMediaSource = activate.ActivateObject().map_err(|err| said("the camera", err))?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, None).map_err(|err| said("a reader", err))?;
            Ok(Probe { source, reader })
        }
    }

    /// One picture's bytes.
    pub fn picture(&self) -> Result<Vec<u8>, String> {
        // SAFETY: the buffer is locked while it is copied.
        unsafe {
            let (mut flags, mut sample): (u32, Option<IMFSample>) = (0, None);
            self.reader.ReadSample(PICTURE, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(|err| err.message())?;
            let buffer = sample.ok_or("no picture")?.ConvertToContiguousBuffer().map_err(|err| err.message())?;
            let (mut bytes, mut length) = (std::ptr::null_mut(), 0u32);
            buffer.Lock(&mut bytes, None, Some(&mut length)).map_err(|err| err.message())?;
            let picture = std::slice::from_raw_parts(bytes, length as usize).to_vec();
            let _ = buffer.Unlock();
            Ok(picture)
        }
    }

    /// Reads for this long and says what came.
    pub fn watch(&self, long: Duration) -> Result<Seen, String> {
        let (began, before) = (Instant::now(), worked());
        let mut last: Option<u64> = None;
        let mut seen = Seen { pictures: 0, stills: 0, bytes: 0, repeats: 0, took: Duration::ZERO, worked: Duration::ZERO };
        while began.elapsed() < long {
            let picture = self.picture()?;
            seen.pictures += 1;
            seen.bytes = picture.len();
            // A camera's picture is never the same twice: its grain moves.
            let sum = picture.iter().step_by(97).fold(0u64, |sum, byte| sum.wrapping_mul(31).wrapping_add(u64::from(*byte)));
            if last.replace(sum) == Some(sum) {
                seen.repeats += 1;
            }
            // The still is dark in its top corner, with nothing else
            // that dark: a camera's picture hardly ever is exactly so.
            let dots = picture.len() * 2 / 3;
            if picture[..dots.min(4000)].iter().all(|bright| *bright == 28) {
                seen.stills += 1;
            }
        }
        (seen.took, seen.worked) = (began.elapsed(), worked().saturating_sub(before));
        Ok(seen)
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        // SAFETY: ours, told to finish.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }
}
