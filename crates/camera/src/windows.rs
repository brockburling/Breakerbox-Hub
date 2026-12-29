//! Windows' own way to a camera's settings: the cameras are listed by
//! Media Foundation, and each one's settings are read and set through
//! the two long-standing control interfaces every webcam driver offers.

use crate::{Frame, Range, Setting, frame_from_bgrx, nv12_packed, pick_mode_at};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Media::MediaFoundation::{
    IMFMediaType, IMFSample, IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_VIDEO_NOMINAL_RANGE, MF_MT_YUV_MATRIX, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN,
    MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM, MFCreateMediaType, MFCreateSourceReaderFromMediaSource, MFMediaType_Video, MFVideoFormat_NV12, MFVideoFormat_RGB32,
};
use windows::Win32::Media::DirectShow::{IAMCameraControl, IAMVideoProcAmp};
use windows::Win32::Media::KernelStreaming::{IKsControl, IKsTopologyInfo, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0, KSP_NODE, KSPROPERTY_TYPE_GET, KSPROPERTY_TYPE_SET, KSPROPERTY_TYPE_TOPOLOGY};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFAttributes, IMFMediaSource, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK, MF_VERSION, MFCreateAttributes, MFEnumDeviceSources, MFSTARTUP_LITE, MFStartup,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree};
use windows::core::{GUID, Interface, PWSTR};

/// "Looked after by the camera", in both interfaces' flags.
const AUTO: i32 = 1;
const BY_HAND: i32 = 2;

pub struct Camera {
    pub name: String,
    /// Windows' own path for it, which holds the maker's and product's
    /// numbers ("vid_0fd9&pid_0078").
    pub path: String,
    source: IMFMediaSource,
}

fn said(what: &str, err: windows::core::Error) -> String {
    format!("{what}: {}", err.message())
}

fn text(activate: &IMFActivate, key: &GUID) -> String {
    let mut text = PWSTR::null();
    let mut length = 0u32;
    // SAFETY: Windows fills `text` with a string it allocated, freed below.
    unsafe {
        if activate.GetAllocatedString(key, &mut text, &mut length).is_err() || text.is_null() {
            return String::new();
        }
        let out = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const _));
        out
    }
}

/// Every camera Windows lists, by name and path, as other programs are
/// shown them. None is opened.
pub fn listed() -> Result<Vec<(String, String)>, String> {
    Ok(all()?.iter().map(|activate| (text(activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME), text(activate, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK))).collect())
}

/// Every camera Windows has. Each is opened for its settings only: its
/// picture isn't started, so its light stays off.
pub fn cameras() -> Result<Vec<Camera>, String> {
    let mut found = Vec::new();
    for activate in all()? {
        let name = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
        let path = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK);
        // SAFETY: a plain call into Windows on something it gave us.
        if let Ok(source) = unsafe { activate.ActivateObject::<IMFMediaSource>() } {
            found.push(Camera { name, path, source });
        }
    }
    Ok(found)
}

/// Windows' own list of cameras.
fn all() -> Result<Vec<IMFActivate>, String> {
    // SAFETY: plain calls into Windows; every pointer handed over lives
    // through its call, and the list Windows allocates is freed here.
    unsafe {
        // Already set up on this thread is fine.
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_LITE).map_err(|err| said("Windows' media part wouldn't start", err))?;
        let mut wanted: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut wanted, 1).map_err(|err| said("couldn't ask for cameras", err))?;
        let wanted = wanted.ok_or("couldn't ask for cameras")?;
        wanted.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID).map_err(|err| said("couldn't ask for cameras", err))?;
        let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        MFEnumDeviceSources(&wanted, &mut list, &mut count).map_err(|err| said("couldn't list the cameras", err))?;
        let mut found = Vec::new();
        for index in 0..count as usize {
            let Some(activate) = (*list.add(index)).take() else { continue };
            found.push(activate);
        }
        CoTaskMemFree(Some(list as *const _));
        Ok(found)
    }
}

impl Camera {
    /// How a setting stands, or `None` where this camera hasn't got it.
    pub fn range(&self, setting: Setting) -> Option<Range> {
        let (number, lens) = setting.number();
        let (mut lowest, mut highest, mut step, mut usual, mut flags, mut now, mut how) = (0, 0, 0, 0, 0, 0, 0);
        // SAFETY: every pointer is to a local that outlives the call.
        unsafe {
            if lens {
                let control = self.source.cast::<IAMCameraControl>().ok()?;
                control.GetRange(number, &mut lowest, &mut highest, &mut step, &mut usual, &mut flags).ok()?;
                control.Get(number, &mut now, &mut how).ok()?;
            } else {
                let control = self.source.cast::<IAMVideoProcAmp>().ok()?;
                control.GetRange(number, &mut lowest, &mut highest, &mut step, &mut usual, &mut flags).ok()?;
                control.Get(number, &mut now, &mut how).ok()?;
            }
        }
        Some(Range { lowest, highest, step, usual, can_auto: flags & AUTO != 0, now, auto: how & AUTO != 0 })
    }

    /// Waits until the camera answers. A camera Windows has let sleep
    /// takes most of a second to wake once it is opened, and until then
    /// says it has no settings at all (seen on the Facecam). `false`
    /// when nothing answered in time: a camera with no settings.
    pub fn wait_until_awake(&self, within: std::time::Duration) -> bool {
        let start = std::time::Instant::now();
        loop {
            if Setting::ALL.iter().any(|setting| self.range(*setting).is_some()) {
                return true;
            }
            if start.elapsed() >= within {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }

    /// For finding out why a setting can't be read: what each step says.
    pub fn asked(&self, setting: Setting) -> String {
        let (number, lens) = setting.number();
        let (mut lowest, mut highest, mut step, mut usual, mut flags) = (0, 0, 0, 0, 0);
        // SAFETY: every pointer is to a local that outlives the call.
        unsafe {
            if lens {
                match self.source.cast::<IAMCameraControl>() {
                    Err(err) => format!("no lens interface: {err:?}"),
                    Ok(control) => format!("range: {:?}", control.GetRange(number, &mut lowest, &mut highest, &mut step, &mut usual, &mut flags)),
                }
            } else {
                match self.source.cast::<IAMVideoProcAmp>() {
                    Err(err) => format!("no picture interface: {err:?}"),
                    Ok(control) => format!("range: {:?}", control.GetRange(number, &mut lowest, &mut highest, &mut step, &mut usual, &mut flags)),
                }
            }
        }
    }

    /// A picture setting by Windows' bare number, for ones `Setting`
    /// hasn't a name for. A read.
    pub fn raw_picture(&self, number: i32) -> Result<Range, String> {
        let (mut lowest, mut highest, mut step, mut usual, mut flags, mut now, mut how) = (0, 0, 0, 0, 0, 0, 0);
        // SAFETY: every pointer is to a local that outlives the call.
        unsafe {
            let control = self.source.cast::<IAMVideoProcAmp>().map_err(|err| said("no picture settings", err))?;
            control.GetRange(number, &mut lowest, &mut highest, &mut step, &mut usual, &mut flags).map_err(|err| said("range", err))?;
            control.Get(number, &mut now, &mut how).map_err(|err| said("value", err))?;
        }
        Ok(Range { lowest, highest, step, usual, can_auto: flags & AUTO != 0, now, auto: how & AUTO != 0 })
    }

    /// The parts the camera says it is made of: each one's kind, as
    /// Windows' identifier for it. A read.
    pub fn parts(&self) -> Result<Vec<GUID>, String> {
        // SAFETY: every pointer is to a local that outlives the call.
        unsafe {
            let parts = self.source.cast::<IKsTopologyInfo>().map_err(|err| said("the camera doesn't say what it is made of", err))?;
            let count = parts.NumNodes().map_err(|err| said("couldn't count its parts", err))?;
            (0..count).map(|index| parts.get_NodeType(index).map_err(|err| said("couldn't ask about a part", err))).collect()
        }
    }

    /// Reads a value from one of the camera's parts: `set` and `number`
    /// name it, `length` is how many bytes it has. A read.
    pub fn part_value(&self, part: u32, set: GUID, number: u32, length: usize) -> Result<Vec<u8>, String> {
        let ask = KSP_NODE { Property: KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: set, Id: number, Flags: KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_TOPOLOGY } } }, NodeId: part, Reserved: 0 };
        let mut value = vec![0u8; length];
        let mut got = 0u32;
        // SAFETY: `ask` and `value` outlive the call, and their sizes are
        // given as they are.
        unsafe {
            let control = self.source.cast::<IKsControl>().map_err(|err| said("no way to the camera's parts", err))?;
            control
                .KsProperty(&ask as *const KSP_NODE as *const KSIDENTIFIER, std::mem::size_of::<KSP_NODE>() as u32, value.as_mut_ptr().cast(), length as u32, &mut got)
                .map_err(|err| said("the camera refused", err))?;
        }
        value.truncate(got as usize);
        Ok(value)
    }

    /// Which of the camera's parts answers for a set of the maker's own
    /// settings, found by reading one of them (`probe`, one byte).
    pub fn own_part(&self, set: GUID, probe: u32) -> Option<u32> {
        let count = self.parts().ok()?.len() as u32;
        (0..count).find(|part| self.part_value(*part, set, probe, 1).is_ok())
    }

    /// Sets a picture setting by Windows' bare number, by hand.
    pub fn set_raw_picture(&self, number: i32, value: i32) -> Result<(), String> {
        // SAFETY: a plain call with values.
        unsafe {
            let control = self.source.cast::<IAMVideoProcAmp>().map_err(|err| said("no picture settings", err))?;
            control.Set(number, value, BY_HAND).map_err(|err| said("the camera refused", err))
        }
    }

    /// Writes a value to one of the camera's parts.
    pub fn set_part_value(&self, part: u32, set: GUID, number: u32, value: &[u8]) -> Result<(), String> {
        let ask = KSP_NODE { Property: KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: set, Id: number, Flags: KSPROPERTY_TYPE_SET | KSPROPERTY_TYPE_TOPOLOGY } } }, NodeId: part, Reserved: 0 };
        let mut value = value.to_vec();
        let mut done = 0u32;
        // SAFETY: `ask` and `value` outlive the call, and their sizes are
        // given as they are.
        unsafe {
            let control = self.source.cast::<IKsControl>().map_err(|err| said("no way to the camera's parts", err))?;
            control
                .KsProperty(&ask as *const KSP_NODE as *const KSIDENTIFIER, std::mem::size_of::<KSP_NODE>() as u32, value.as_mut_ptr().cast(), value.len() as u32, &mut done)
                .map_err(|err| said("the camera refused", err))
        }
    }

    /// Sets a setting by hand, or leaves it to the camera. Kept until
    /// the camera is unplugged, or longer where the camera stores it.
    pub fn set(&self, setting: Setting, value: i32, auto: bool) -> Result<(), String> {
        let (number, lens) = setting.number();
        let how = if auto { AUTO } else { BY_HAND };
        // SAFETY: plain calls with values.
        unsafe {
            if lens {
                let control = self.source.cast::<IAMCameraControl>().map_err(|err| said("this camera has no lens settings", err))?;
                control.Set(number, value, how).map_err(|err| said("the camera refused", err))
            } else {
                let control = self.source.cast::<IAMVideoProcAmp>().map_err(|err| said("this camera has no picture settings", err))?;
                control.Set(number, value, how).map_err(|err| said("the camera refused", err))
            }
        }
    }
}

/// One picture, as the reader hands it on.
pub enum Taken<'a> {
    Rgba(Frame),
    /// The brightness of every dot, then the color of every two-by-two
    /// square, with no gaps between rows; and how its colors are kept.
    Nv12 { bytes: &'a [u8], wide: u32, high: u32, colors: crate::Yuv },
}

/// The camera's first picture stream, as the reader numbers it.
const PICTURE: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

/// A camera's picture being read, on a thread of its own, for as long as
/// this is kept. The camera's light is on meanwhile.
pub struct Preview {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// The size the camera is read at, and how many pictures a second.
    pub size: (u32, u32),
    pub per_second: u32,
    /// How the picture's colors are kept, as the camera and then
    /// Windows' reader say (Windows' own numbers; 0 where not said):
    /// the range of brightness (1 is 0 to 255, 2 is 16 to 235) and the
    /// kind of color sums (1 is the HD kind, 2 the older kind).
    pub colors: Colors,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Colors {
    pub camera_range: u32,
    pub camera_sums: u32,
    pub range: u32,
    pub sums: u32,
    /// The camera's own kind of picture at the size read, as four letters.
    pub kind: [u8; 4],
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Media Foundation's reader may be used from any thread.
struct Reader(IMFSourceReader);
// SAFETY: the source reader is free-threaded, and it is used by one
// thread at a time: made here, then handed whole to the reading thread.
unsafe impl Send for Reader {}

fn size_of(kind: &IMFMediaType) -> Option<(u32, u32)> {
    // SAFETY: a plain read of one of the type's values.
    let both = unsafe { kind.GetUINT64(&MF_MT_FRAME_SIZE) }.ok()?;
    Some(((both >> 32) as u32, both as u32))
}

/// How many pictures a second a type comes at, to the nearest whole one.
fn rate_of(kind: &IMFMediaType) -> u32 {
    // SAFETY: a plain read of one of the type's values.
    let both = unsafe { kind.GetUINT64(&MF_MT_FRAME_RATE) }.unwrap_or(0);
    let (over, under) = ((both >> 32) as u32, both as u32);
    (over + under / 2).checked_div(under).unwrap_or(0)
}

impl Camera {
    /// Starts reading the camera's picture (at the smallest size it has
    /// that is at least `most_wide` wide, then every few dots kept, and
    /// as near `per_second` pictures a second as it has), and hands each
    /// picture to `sink`. Nothing about the camera's settings is changed.
    pub fn preview(&self, most_wide: u32, per_second: u32, mut sink: impl FnMut(Frame) + Send + 'static) -> Result<Preview, String> {
        self.preview_as(false, most_wide, per_second, move |taken| {
            if let Taken::Rgba(frame) = taken {
                sink(frame);
            }
        })
    }

    /// The same, with a choice of how pictures are handed over: as red,
    /// green and blue (shrunk to `most_wide`), or, with `as_nv12`, as
    /// the camera's own kind of picture at full size, which costs far
    /// less where nothing needs the colors apart.
    pub fn preview_as(&self, as_nv12: bool, most_wide: u32, per_second: u32, sink: impl FnMut(Taken<'_>) + Send + 'static) -> Result<Preview, String> {
        // SAFETY: plain calls into Windows; every pointer handed over
        // lives through its call.
        unsafe {
            let mut wanted = None;
            MFCreateAttributes(&mut wanted, 2).map_err(|err| said("couldn't set up the picture", err))?;
            let wanted = wanted.ok_or("couldn't set up the picture")?;
            // Windows turns whatever the camera sends into plain dots.
            wanted.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).map_err(|err| said("couldn't set up the picture", err))?;
            // The camera itself stays open for its settings afterwards.
            wanted.SetUINT32(&MF_SOURCE_READER_DISCONNECT_MEDIASOURCE_ON_SHUTDOWN, 1).map_err(|err| said("couldn't set up the picture", err))?;
            let reader = MFCreateSourceReaderFromMediaSource(&self.source, &wanted).map_err(|err| said("the camera's picture couldn't be opened", err))?;
            let (mut modes, mut natives) = (Vec::new(), Vec::new());
            for place in 0..400 {
                let Ok(kind) = reader.GetNativeMediaType(PICTURE, place) else { break };
                modes.extend(size_of(&kind).map(|(wide, high)| (wide, high, rate_of(&kind))));
                natives.push(kind);
            }
            let picked = pick_mode_at(&modes, most_wide, per_second).ok_or("the camera has no picture sizes")?;
            let (wide, high, rate) = modes[picked];
            let said_of = |kind: &IMFMediaType| (kind.GetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE).unwrap_or(0), kind.GetUINT32(&MF_MT_YUV_MATRIX).unwrap_or(0));
            let native = natives.get(picked);
            let (camera_range, camera_sums) = native.map(said_of).unwrap_or_default();
            let four = native.and_then(|kind| kind.GetGUID(&MF_MT_SUBTYPE).ok()).map(|kind| kind.data1.to_le_bytes()).unwrap_or_default();
            let size = (wide, high);
            let plain = MFCreateMediaType().map_err(|err| said("couldn't set up the picture", err))?;
            plain.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|err| said("couldn't set up the picture", err))?;
            plain.SetGUID(&MF_MT_SUBTYPE, if as_nv12 { &MFVideoFormat_NV12 } else { &MFVideoFormat_RGB32 }).map_err(|err| said("couldn't set up the picture", err))?;
            plain.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(size.0) << 32) | u64::from(size.1)).map_err(|err| said("couldn't set up the picture", err))?;
            if rate > 0 {
                plain.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(rate) << 32) | 1).map_err(|err| said("couldn't set up the picture", err))?;
            }
            if as_nv12 {
                // Brightness kept from 16 to 235, as cameras and the
                // programs that show them expect. Windows may give the
                // whole range anyway: what it says is passed on.
                let _ = plain.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, 2);
            }
            reader.SetCurrentMediaType(PICTURE, None, &plain).map_err(|err| said("the camera wouldn't give a plain picture", err))?;
            let now = reader.GetCurrentMediaType(PICTURE).map_err(|err| said("the camera wouldn't give a plain picture", err))?;
            let reads_at = rate_of(&now);
            let (range, sums) = said_of(&now);
            let colors = Colors { camera_range, camera_sums, range, sums, kind: four };
            let kept = crate::Yuv { full: range == 1, hd: sums == 1 };
            // Pictures closer together than asked for are passed over
            // (a little slack, so one a hair early isn't lost).
            let between = std::time::Duration::from_micros(1_000_000 / u64::from(per_second.max(1)) * 4 / 5);
            let (wide, high) = size_of(&now).unwrap_or(size);
            // Bytes a row; below zero, bottom row first.
            let stride = now.GetUINT32(&MF_MT_DEFAULT_STRIDE).map(|stride| stride as i32).unwrap_or(wide as i32 * if as_nv12 { 1 } else { 4 });
            let stop = Arc::new(AtomicBool::new(false));
            let (stopped, reader) = (stop.clone(), Reader(reader));
            let thread = std::thread::Builder::new()
                .name("camera picture".into())
                .spawn(move || {
                    let (reader, mut sink) = (reader, sink);
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    let mut last = std::time::Instant::now() - between;
                    let mut spare = Vec::new();
                    while !stopped.load(Ordering::SeqCst) {
                        let (mut flags, mut sample): (u32, Option<IMFSample>) = (0, None);
                        if reader.0.ReadSample(PICTURE, 0, None, Some(&mut flags), None, Some(&mut sample)).is_err() {
                            break;
                        }
                        // Every picture is taken off the camera; only
                        // some are worked on.
                        let Some(sample) = sample else { continue };
                        if last.elapsed() < between {
                            continue;
                        }
                        let Ok(buffer) = sample.ConvertToContiguousBuffer() else { continue };
                        let (mut bytes, mut length) = (std::ptr::null_mut(), 0u32);
                        if buffer.Lock(&mut bytes, None, Some(&mut length)).is_ok() {
                            if !bytes.is_null() {
                                let got = std::slice::from_raw_parts(bytes, length as usize);
                                if !as_nv12 {
                                    if let Some(frame) = frame_from_bgrx(got, wide, high, stride, most_wide) {
                                        last = std::time::Instant::now();
                                        sink(Taken::Rgba(frame));
                                    }
                                } else if let Some(packed) = nv12_packed(got, wide, high, stride.unsigned_abs(), &mut spare) {
                                    last = std::time::Instant::now();
                                    sink(Taken::Nv12 { bytes: packed, wide, high, colors: kept });
                                }
                            }
                            let _ = buffer.Unlock();
                        }
                    }
                })
                .map_err(|err| format!("couldn't start reading the picture: {err}"))?;
            Ok(Preview { stop, thread: Some(thread), size: (wide, high), per_second: reads_at, colors })
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: the source is let go of as Media Foundation asks.
        unsafe {
            let _ = self.source.Shutdown();
        }
    }
}
