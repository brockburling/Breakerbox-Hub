//! The camera itself, as Windows' camera service sees it: a class it
//! can make, which gives a media source with one stream of pictures.
//! The pictures come from the block Breakerbox Hub writes into; with no
//! fresh one, a still with the camera's name is shown.

use crate::shared::{BLOCK_BYTES, Block, CLASS_ID, Format, nv12_bytes, nv12_resized, still};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_NOTIMPL, E_POINTER, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree, S_FALSE, S_OK};
use windows::Win32::Media::KernelStreaming::{IKsControl, IKsControl_Impl, KSCAMERAPROFILE_HighFrameRate, KSCAMERAPROFILE_Legacy, KSIDENTIFIER, PINNAME_VIDEO_CAPTURE};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::Win32::System::Memory::{CreateFileMappingW, FILE_MAP_ALL_ACCESS, MapViewOfFile, PAGE_READWRITE};
use windows::core::{BOOL, ComObject, GUID, HRESULT, HSTRING, IUnknown, IUnknownImpl, Interface, PCWSTR, PWSTR, Ref, Result, implement, s, w};

/// A Media Foundation object, which may be used from any thread.
pub(crate) struct Free<T>(pub(crate) T);
// SAFETY: Media Foundation's own objects (attribute stores, event
// queues, descriptors) are free-threaded.
unsafe impl<T> Send for Free<T> {}
unsafe impl<T> Sync for Free<T> {}

impl<T> std::ops::Deref for Free<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

pub(crate) fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

const NO_GUID: GUID = GUID::zeroed();

/// The block of memory pictures arrive in, made here: this side runs in
/// Windows' camera service, which may make things every session sees.
/// The signed-in user may read and write it. `None` if it can't be made;
/// the still is shown then. Made once: Windows' service keeps this
/// library, and makes the camera anew each time a program opens it.
fn block() -> Option<&'static Block> {
    static OURS: std::sync::OnceLock<Block> = std::sync::OnceLock::new();
    if OURS.get().is_none()
        // System, administrators, Windows' camera service, and whoever is
        // signed in. In a test run inside an ordinary program, the name
        // every session sees may be refused: one of the session's own then.
        && let Some(made) = make_block(&crate::shared::block_names(), w!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;LS)(A;;GA;;;IU)"))
    {
        let _ = OURS.set(made);
    }
    OURS.get()
}

/// The same where an ordinary program loads this library itself, as on
/// Windows 10: a block of the session's own, so that every program
/// using the camera, with administrator permission or without, has the
/// same one, and Breakerbox Hub too.
pub(crate) fn session_block() -> Option<&'static Block> {
    static OURS: std::sync::OnceLock<Option<Block>> = std::sync::OnceLock::new();
    OURS.get_or_init(|| {
        let names: Vec<String> = crate::shared::block_names().into_iter().filter(|name| name.starts_with("Local\\")).collect();
        // Open to programs without administrator permission even where
        // one with it was first; a program held on a tighter rein may
        // not say so, and makes it plain.
        make_block(&names, w!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;IU)S:(ML;;NW;;;ME)")).or_else(|| make_block(&names, w!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;IU)")))
    })
    .as_ref()
}

/// Makes the block, or joins the one there is, under the first of these
/// names Windows allows, with these rules on who may use it.
fn make_block(names: &[String], rules: PCWSTR) -> Option<Block> {
    // SAFETY: plain calls into Windows with zero-ended texts; the view
    // is kept for as long as the library is loaded, and is the size the
    // block needs.
    unsafe {
        let mut who = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rules, SDDL_REVISION_1, &mut who, None).ok()?;
        let rules = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: who.0, bInheritHandle: false.into() };
        let handle: Option<HANDLE> = names.iter().find_map(|name| CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&rules), PAGE_READWRITE, 0, BLOCK_BYTES as u32, &HSTRING::from(name.as_str())).ok());
        LocalFree(Some(HLOCAL(who.0)));
        let handle = handle?;
        let view = MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, BLOCK_BYTES);
        if view.Value.is_null() {
            return None;
        }
        let block = Block::at(view.Value.cast());
        block.start_afresh();
        Some(block)
    }
}

/// Windows' own makers of a camera's profiles, looked up when they are
/// needed: only Windows 11's camera asks for them, and a program that
/// loads this library on Windows 10 has no use for their library.
fn sensor_profiles() -> Result<(IMFSensorProfileCollection, impl Fn(&GUID) -> Result<IMFSensorProfile>)> {
    type MakeAll = unsafe extern "system" fn(*mut *mut core::ffi::c_void) -> HRESULT;
    type MakeOne = unsafe extern "system" fn(*const GUID, u32, PCWSTR, *mut *mut core::ffi::c_void) -> HRESULT;
    // SAFETY: Windows' own library from Windows' own folder, by zero-ended
    // names; the addresses are given the types their header (mfidl.h)
    // gives them, and what comes back is owned once.
    unsafe {
        let library = LoadLibraryExW(w!("mfsensorgroup.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let find = |name| GetProcAddress(library, name).ok_or(windows::core::Error::from(E_NOTIMPL));
        let all = std::mem::transmute::<unsafe extern "system" fn() -> isize, MakeAll>(find(s!("MFCreateSensorProfileCollection"))?);
        let one = std::mem::transmute::<unsafe extern "system" fn() -> isize, MakeOne>(find(s!("MFCreateSensorProfile"))?);
        let mut made = std::ptr::null_mut();
        all(&mut made).ok()?;
        if made.is_null() {
            return Err(E_POINTER.into());
        }
        let profile = move |kind: &GUID| {
            let mut made = std::ptr::null_mut();
            one(kind, 0, PCWSTR::null(), &mut made).ok()?;
            if made.is_null() { Err(E_POINTER.into()) } else { Ok(IMFSensorProfile::from_raw(made)) }
        };
        Ok((IMFSensorProfileCollection::from_raw(made), profile))
    }
}

/// The size and smoothness the user chose in Breakerbox Hub, from the
/// small file the Hub leaves; the usual where there is none.
pub(crate) fn format() -> Format {
    let Some(shared) = std::env::var_os("ProgramData") else { return Format::default() };
    let file = std::path::Path::new(&shared).join(Format::FOLDER).join(Format::FILE);
    // A few bytes at most are looked at.
    match std::fs::read(file) {
        Ok(bytes) => Format::read(&String::from_utf8_lossy(&bytes[..bytes.len().min(32)])),
        Err(_) => Format::default(),
    }
}

/// Where the stream's pictures come from.
pub(crate) struct Pictures {
    format: Format,
    block: Option<&'static Block>,
    still: Vec<u8>,
    newest: Vec<u8>,
    sized: Vec<u8>,
    /// The number of the last picture from the Hub, and when it came.
    last: Option<(u32, Instant)>,
    sent: Instant,
}

impl Pictures {
    pub(crate) fn new(format: Format, block: Option<&'static Block>) -> Pictures {
        // What the block already holds is from before: a program opening
        // the camera isn't shown the last picture another one had.
        let last = block.and_then(|block| Some((block.number(), Instant::now().checked_sub(Duration::from_secs(5))?)));
        Pictures { format, block, still: still(format.wide, format.high), newest: Vec::new(), sized: vec![0; nv12_bytes(format.wide, format.high)], last, sent: Instant::now() }
    }

    /// Waits for the time to give the next picture. While the Hub is
    /// sending, that is when its next one arrives, so each is given
    /// once: going by a clock of its own, the camera would now and then
    /// give one twice and drop another, which shows as a stutter.
    /// Otherwise, and if the Hub is late, the clock decides.
    pub(crate) fn wait(&mut self) {
        let every = Duration::from_micros(1_000_000 / u64::from(self.format.per_second.max(1)));
        let live = self.last.filter(|(_, at)| at.elapsed() < Duration::from_millis(200)).map(|(number, _)| number);
        match (live, self.block) {
            (Some(number), Some(block)) => {
                // Never faster than the format says, by much.
                let least = (every * 3 / 5).saturating_sub(self.sent.elapsed());
                if !least.is_zero() {
                    std::thread::sleep(least);
                }
                while block.number() == number && self.sent.elapsed() < every * 3 / 2 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            _ => {
                let wait = every.saturating_sub(self.sent.elapsed());
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
            }
        }
        self.sent = Instant::now();
    }

    /// The picture to give now: the Hub's newest, or the still when the
    /// Hub has sent nothing new for a second.
    pub(crate) fn next(&mut self) -> &[u8] {
        let Some(block) = self.block else { return &self.still };
        block.asked();
        if let Some((wide, high, number)) = block.read(&mut self.newest)
            && self.last.is_none_or(|(last, _)| last != number)
        {
            let fits = nv12_resized(&self.newest, (wide, high), &mut self.sized, (self.format.wide, self.format.high));
            self.last = fits.then(|| (number, Instant::now()));
        }
        match self.last {
            Some((_, at)) if at.elapsed() < Duration::from_secs(1) => &self.sized,
            _ => &self.still,
        }
    }
}

fn picture_type(format: Format) -> Result<IMFMediaType> {
    let (wide, high, per_second) = (format.wide, format.high, format.per_second);
    // SAFETY: plain calls on a type just made.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(wide) << 32) | u64::from(high))?;
        kind.SetUINT32(&MF_MT_DEFAULT_STRIDE, wide)?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        // How the colors are kept: brightness from 16 to 235, and the
        // sums webcams use. Said outright, so nobody has to guess.
        kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT601.0 as u32)?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(per_second) << 32) | 1)?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        kind.SetUINT32(&MF_MT_AVG_BITRATE, wide * high * 12 * per_second)?;
        Ok(kind)
    }
}

#[implement(IMFMediaStream2, IKsControl)]
struct Stream {
    queue: Free<IMFMediaEventQueue>,
    attributes: Free<IMFAttributes>,
    descriptor: Free<IMFStreamDescriptor>,
    state: Mutex<MF_STREAM_STATE>,
    /// The source this belongs to, while that one is running.
    source: Mutex<Option<Free<IMFMediaSource>>>,
    pictures: Mutex<Pictures>,
    format: Format,
}

impl Stream {
    fn new() -> Result<Stream> {
        let format = format();
        // SAFETY: plain calls on things just made.
        unsafe {
            let kind = picture_type(format)?;
            let descriptor = MFCreateStreamDescriptor(0, &[Some(kind.clone())])?;
            descriptor.GetMediaTypeHandler()?.SetCurrentMediaType(&kind)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            attributes.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
            attributes.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
            attributes.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
            attributes.SetUINT32(&MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES, MFFrameSourceTypes_Color.0 as u32)?;
            Ok(Stream {
                queue: Free(MFCreateEventQueue()?),
                attributes: Free(attributes),
                descriptor: Free(descriptor),
                state: Mutex::new(MF_STREAM_STATE_STOPPED),
                source: Mutex::new(None),
                pictures: Mutex::new(Pictures::new(format, block())),
                format,
            })
        }
    }

    fn start(&self, source: IMFMediaSource) -> Result<()> {
        *locked(&self.source) = Some(Free(source));
        *locked(&self.state) = MF_STREAM_STATE_RUNNING;
        // SAFETY: an event with nothing attached.
        unsafe { self.queue.QueueEventParamVar(MEStreamStarted.0 as u32, &NO_GUID, S_OK, &PROPVARIANT::default()) }
    }

    fn stop(&self) -> Result<()> {
        *locked(&self.state) = MF_STREAM_STATE_STOPPED;
        // SAFETY: an event with nothing attached.
        unsafe { self.queue.QueueEventParamVar(MEStreamStopped.0 as u32, &NO_GUID, S_OK, &PROPVARIANT::default()) }
    }

    fn shut(&self) {
        *locked(&self.source) = None;
        *locked(&self.state) = MF_STREAM_STATE_STOPPED;
        // SAFETY: the queue is ours.
        let _ = unsafe { self.queue.Shutdown() };
    }

    /// One picture as a sample, no sooner after the last than the
    /// camera's smoothness allows.
    fn sample(&self) -> Result<IMFSample> {
        let (bytes, per_second) = (nv12_bytes(self.format.wide, self.format.high), self.format.per_second);
        // SAFETY: the buffer is locked while it is written, and is as
        // long as one picture.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32)?;
            let mut into = std::ptr::null_mut();
            buffer.Lock(&mut into, None, None)?;
            {
                let mut pictures = locked(&self.pictures);
                pictures.wait();
                let picture = pictures.next();
                std::ptr::copy_nonoverlapping(picture.as_ptr(), into, bytes.min(picture.len()));
            }
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(MFGetSystemTime())?;
            sample.SetSampleDuration(10_000_000 / i64::from(per_second))?;
            Ok(sample)
        }
    }
}

impl IMFMediaEventGenerator_Impl for Stream_Impl {
    fn GetEvent(&self, flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.GetEvent(flags.0) }
    }
    fn BeginGetEvent(&self, callback: Ref<IMFAsyncCallback>, state: Ref<IUnknown>) -> Result<()> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.BeginGetEvent(callback.as_ref(), state.as_ref()) }
    }
    fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.EndGetEvent(result.as_ref()) }
    }
    fn QueueEvent(&self, kind: u32, extended: *const GUID, status: HRESULT, value: *const PROPVARIANT) -> Result<()> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.QueueEventParamVar(kind, extended, status, value) }
    }
}

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        locked(&self.source).as_ref().map(|source| source.0.clone()).ok_or(MF_E_SHUTDOWN.into())
    }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        Ok(self.descriptor.0.clone())
    }
    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        if *locked(&self.state) != MF_STREAM_STATE_RUNNING {
            return Err(MF_E_MEDIA_SOURCE_WRONGSTATE.into());
        }
        // Nothing in the picture work may bring Windows' service down.
        let sample = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.sample())).unwrap_or(Err(MF_E_MEDIA_SOURCE_WRONGSTATE.into()))?;
        // SAFETY: the token is handed back with the sample, as asked.
        unsafe {
            if let Some(token) = token.as_ref() {
                sample.SetUnknown(&MFSampleExtension_Token, token)?;
            }
            self.queue.QueueEventParamUnk(MEMediaSample.0 as u32, &NO_GUID, S_OK, &sample)
        }
    }
}

impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, value: MF_STREAM_STATE) -> Result<()> {
        if value == MF_STREAM_STATE_RUNNING {
            *locked(&self.state) = MF_STREAM_STATE_RUNNING;
            Ok(())
        } else {
            self.stop()
        }
    }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        Ok(*locked(&self.state))
    }
}

/// The camera has no settings of its own to ask after.
fn no_such_setting() -> Result<()> {
    // "The set isn't there", as Windows words a setting nobody has.
    Err(HRESULT(0x8007_0492_u32 as i32).into())
}

impl IKsControl_Impl for Stream_Impl {
    fn KsProperty(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
    fn KsMethod(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
    fn KsEvent(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
}

#[implement(IMFMediaSourceEx, IMFGetService, IKsControl)]
struct Source {
    queue: Free<IMFMediaEventQueue>,
    attributes: Free<IMFAttributes>,
    descriptor: Free<IMFPresentationDescriptor>,
    stream: ComObject<Stream>,
    /// Whether it has been started before, and whether it is shut.
    started: Mutex<bool>,
    shut: Mutex<bool>,
}

impl Source {
    fn new() -> Result<Source> {
        // SAFETY: plain calls on things just made.
        unsafe {
            let stream = ComObject::new(Stream::new()?);
            let descriptor = MFCreatePresentationDescriptor(Some(&[Some(stream.descriptor.0.clone())]))?;
            descriptor.SelectStream(0)?;
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            // What kinds of use the camera is for, as Windows asks of
            // every camera: ordinary, at up to its thirty a second.
            let (profiles, profile) = sensor_profiles()?;
            let ordinary = profile(&KSCAMERAPROFILE_Legacy)?;
            ordinary.AddProfileFilter(0, w!("((RES==;FRT<=30,1;SUT==))"))?;
            profiles.AddProfile(&ordinary)?;
            let fast = profile(&KSCAMERAPROFILE_HighFrameRate)?;
            fast.AddProfileFilter(0, w!("((RES==;FRT>=60,1;SUT==))"))?;
            profiles.AddProfile(&fast)?;
            attributes.SetUnknown(&MF_DEVICEMFT_SENSORPROFILE_COLLECTION, &profiles)?;
            Ok(Source { queue: Free(MFCreateEventQueue()?), attributes: Free(attributes), descriptor: Free(descriptor), stream, started: Mutex::new(false), shut: Mutex::new(false) })
        }
    }

    fn open(&self) -> Result<()> {
        if *locked(&self.shut) { Err(MF_E_SHUTDOWN.into()) } else { Ok(()) }
    }
}

impl IMFMediaEventGenerator_Impl for Source_Impl {
    fn GetEvent(&self, flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.GetEvent(flags.0) }
    }
    fn BeginGetEvent(&self, callback: Ref<IMFAsyncCallback>, state: Ref<IUnknown>) -> Result<()> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.BeginGetEvent(callback.as_ref(), state.as_ref()) }
    }
    fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.EndGetEvent(result.as_ref()) }
    }
    fn QueueEvent(&self, kind: u32, extended: *const GUID, status: HRESULT, value: *const PROPVARIANT) -> Result<()> {
        // SAFETY: passed on to the queue.
        unsafe { self.queue.QueueEventParamVar(kind, extended, status, value) }
    }
}

impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        self.open()?;
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }
    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        self.open()?;
        // SAFETY: a copy of ours, for the caller to keep.
        unsafe { self.descriptor.Clone() }
    }
    fn Start(&self, _: Ref<IMFPresentationDescriptor>, _: *const GUID, _: *const PROPVARIANT) -> Result<()> {
        self.open()?;
        let again = std::mem::replace(&mut *locked(&self.started), true);
        let stream: IUnknown = self.stream.to_interface();
        // SAFETY: events on our own queue, in the order Windows expects:
        // the stream, then the source, then the stream running.
        unsafe {
            self.queue.QueueEventParamUnk(if again { MEUpdatedStream.0 } else { MENewStream.0 } as u32, &NO_GUID, S_OK, &stream)?;
            self.queue.QueueEventParamVar(MESourceStarted.0 as u32, &NO_GUID, S_OK, &PROPVARIANT::default())?;
        }
        let ours: IMFMediaSourceEx = self.to_interface();
        self.stream.start(ours.cast()?)
    }
    fn Stop(&self) -> Result<()> {
        self.open()?;
        self.stream.stop()?;
        // SAFETY: an event on our own queue.
        unsafe { self.queue.QueueEventParamVar(MESourceStopped.0 as u32, &NO_GUID, S_OK, &PROPVARIANT::default()) }
    }
    fn Pause(&self) -> Result<()> {
        Err(MF_E_INVALID_STATE_TRANSITION.into())
    }
    fn Shutdown(&self) -> Result<()> {
        if !std::mem::replace(&mut *locked(&self.shut), true) {
            self.stream.shut();
            // SAFETY: the queue is ours.
            let _ = unsafe { self.queue.Shutdown() };
        }
        Ok(())
    }
}

impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        Ok(self.attributes.0.clone())
    }
    fn GetStreamAttributes(&self, stream: u32) -> Result<IMFAttributes> {
        if stream == 0 { Ok(self.stream.attributes.0.clone()) } else { Err(MF_E_INVALIDSTREAMNUMBER.into()) }
    }
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> {
        // Pictures are handed over in ordinary memory.
        Ok(())
    }
}

impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        if !object.is_null() {
            // SAFETY: the caller's own place for an answer.
            unsafe { *object = std::ptr::null_mut() };
        }
        Err(MF_E_UNSUPPORTED_SERVICE.into())
    }
}

impl IKsControl_Impl for Source_Impl {
    fn KsProperty(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
    fn KsMethod(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
    fn KsEvent(&self, _: *const KSIDENTIFIER, _: u32, _: *mut core::ffi::c_void, _: u32, _: *mut u32) -> Result<()> {
        no_such_setting()
    }
}

/// What Windows makes first: it holds the camera's description and
/// makes the source when asked.
#[implement(IMFActivate)]
struct Activate {
    store: Free<IMFAttributes>,
    source: Mutex<Option<ComObject<Source>>>,
}

impl Activate {
    fn new() -> Result<Activate> {
        // SAFETY: plain calls on a store just made.
        unsafe {
            let mut store = None;
            MFCreateAttributes(&mut store, 2)?;
            let store = store.ok_or(E_POINTER)?;
            store.SetUINT32(&MF_VIRTUALCAMERA_PROVIDE_ASSOCIATED_CAMERA_SOURCES, 1)?;
            store.SetGUID(&MFT_TRANSFORM_CLSID_Attribute, &GUID::from_u128(CLASS_ID))?;
            Ok(Activate { store: Free(store), source: Mutex::new(None) })
        }
    }
}

impl IMFActivate_Impl for Activate_Impl {
    fn ActivateObject(&self, kind: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        if object.is_null() || kind.is_null() {
            return Err(E_POINTER.into());
        }
        let mut source = locked(&self.source);
        if source.is_none() {
            *source = Some(ComObject::new(Source::new()?));
        }
        let unknown: IUnknown = source.as_ref().ok_or(E_POINTER)?.to_interface();
        // SAFETY: the caller's own place for an answer, checked above.
        unsafe { unknown.query(kind, object).ok() }
    }
    fn ShutdownObject(&self) -> Result<()> {
        if let Some(source) = locked(&self.source).take() {
            let source: IMFMediaSourceEx = source.to_interface();
            // SAFETY: our own source, told to finish.
            let _ = unsafe { source.Shutdown() };
        }
        Ok(())
    }
    fn DetachObject(&self) -> Result<()> {
        *locked(&self.source) = None;
        Ok(())
    }
}

// Everything about the description is kept by Windows' own store.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl IMFAttributes_Impl for Activate_Impl {
    fn GetItem(&self, key: *const GUID, value: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.store.GetItem(key, Some(value)) }
    }
    fn GetItemType(&self, key: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        unsafe { self.store.GetItemType(key) }
    }
    fn CompareItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<BOOL> {
        unsafe { self.store.CompareItem(key, value) }
    }
    fn Compare(&self, theirs: Ref<IMFAttributes>, how: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> {
        unsafe { self.store.Compare(theirs.as_ref(), how) }
    }
    fn GetUINT32(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.store.GetUINT32(key) }
    }
    fn GetUINT64(&self, key: *const GUID) -> Result<u64> {
        unsafe { self.store.GetUINT64(key) }
    }
    fn GetDouble(&self, key: *const GUID) -> Result<f64> {
        unsafe { self.store.GetDouble(key) }
    }
    fn GetGUID(&self, key: *const GUID) -> Result<GUID> {
        unsafe { self.store.GetGUID(key) }
    }
    fn GetStringLength(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.store.GetStringLength(key) }
    }
    fn GetString(&self, key: *const GUID, value: PWSTR, size: u32, length: *mut u32) -> Result<()> {
        if value.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { self.store.GetString(key, std::slice::from_raw_parts_mut(value.0, size as usize), Some(length)) }
    }
    fn GetAllocatedString(&self, key: *const GUID, value: *mut PWSTR, length: *mut u32) -> Result<()> {
        unsafe { self.store.GetAllocatedString(key, value, length) }
    }
    fn GetBlobSize(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.store.GetBlobSize(key) }
    }
    fn GetBlob(&self, key: *const GUID, buffer: *mut u8, size: u32, written: *mut u32) -> Result<()> {
        if buffer.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { self.store.GetBlob(key, std::slice::from_raw_parts_mut(buffer, size as usize), Some(written)) }
    }
    fn GetAllocatedBlob(&self, key: *const GUID, buffer: *mut *mut u8, size: *mut u32) -> Result<()> {
        unsafe { self.store.GetAllocatedBlob(key, buffer, size) }
    }
    fn GetUnknown(&self, key: *const GUID, kind: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        if kind.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        let unknown: IUnknown = unsafe { self.store.GetUnknown(key)? };
        unsafe { unknown.query(kind, object).ok() }
    }
    fn SetItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<()> {
        unsafe { self.store.SetItem(key, value) }
    }
    fn DeleteItem(&self, key: *const GUID) -> Result<()> {
        unsafe { self.store.DeleteItem(key) }
    }
    fn DeleteAllItems(&self) -> Result<()> {
        unsafe { self.store.DeleteAllItems() }
    }
    fn SetUINT32(&self, key: *const GUID, value: u32) -> Result<()> {
        unsafe { self.store.SetUINT32(key, value) }
    }
    fn SetUINT64(&self, key: *const GUID, value: u64) -> Result<()> {
        unsafe { self.store.SetUINT64(key, value) }
    }
    fn SetDouble(&self, key: *const GUID, value: f64) -> Result<()> {
        unsafe { self.store.SetDouble(key, value) }
    }
    fn SetGUID(&self, key: *const GUID, value: *const GUID) -> Result<()> {
        unsafe { self.store.SetGUID(key, value) }
    }
    fn SetString(&self, key: *const GUID, value: &PCWSTR) -> Result<()> {
        unsafe { self.store.SetString(key, *value) }
    }
    fn SetBlob(&self, key: *const GUID, buffer: *const u8, size: u32) -> Result<()> {
        if buffer.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { self.store.SetBlob(key, std::slice::from_raw_parts(buffer, size as usize)) }
    }
    fn SetUnknown(&self, key: *const GUID, unknown: Ref<IUnknown>) -> Result<()> {
        unsafe { self.store.SetUnknown(key, unknown.as_ref()) }
    }
    fn LockStore(&self) -> Result<()> {
        unsafe { self.store.LockStore() }
    }
    fn UnlockStore(&self) -> Result<()> {
        unsafe { self.store.UnlockStore() }
    }
    fn GetCount(&self) -> Result<u32> {
        unsafe { self.store.GetCount() }
    }
    fn GetItemByIndex(&self, index: u32, key: *mut GUID, value: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.store.GetItemByIndex(index, key, Some(value)) }
    }
    fn CopyAllItems(&self, into: Ref<IMFAttributes>) -> Result<()> {
        unsafe { self.store.CopyAllItems(into.as_ref()) }
    }
}

#[implement(IClassFactory)]
struct Factory {
    /// Windows 10's kind of camera, rather than Windows 11's.
    show: bool,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, kind: *const GUID, object: *mut *mut core::ffi::c_void) -> Result<()> {
        if object.is_null() || kind.is_null() {
            return Err(E_POINTER.into());
        }
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let made: IUnknown = if self.show { crate::show::make() } else { ComObject::new(Activate::new()?).to_interface() };
        // SAFETY: the caller's own place for an answer, checked above.
        unsafe { made.query(kind, object).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

/// Windows asks the library for the thing that makes its class.
///
/// # Safety
/// Called by Windows (or a test standing in for it) with pointers that
/// are its own to give.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(class: *const GUID, kind: *const GUID, object: *mut *mut core::ffi::c_void) -> HRESULT {
    if class.is_null() || kind.is_null() || object.is_null() {
        return E_POINTER;
    }
    // SAFETY: checked above; the answer goes where the caller said.
    unsafe {
        *object = std::ptr::null_mut();
        let show = *class == GUID::from_u128(crate::show::SHOW_ID);
        if !show && *class != GUID::from_u128(CLASS_ID) {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let made = std::panic::catch_unwind(|| {
            let factory: IUnknown = ComObject::new(Factory { show }).to_interface();
            factory.query(kind, object)
        });
        made.unwrap_or(E_NOTIMPL)
    }
}

/// The library stays loaded for as long as Windows' service runs: the
/// picture block lives in it.
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}
