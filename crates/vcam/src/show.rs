//! The camera as Windows 10 can have it. Windows 10 has no way of adding
//! a camera to its own camera service, so there Breakerbox Camera is a
//! DirectShow one: a library that the program using the camera (Discord,
//! OBS, a browser) loads itself. The pictures are the same ones, from
//! the same block.

use crate::com::{Free, Pictures, format, locked, session_block};
use crate::shared::{Format, Shape, Write, as_written, as_written_bytes};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, E_UNEXPECTED, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::BITMAPINFOHEADER;
use windows::Win32::Media::DirectShow::*;
use windows::Win32::Media::IReferenceClock;
use windows::Win32::Media::KernelStreaming::{IKsPropertySet, IKsPropertySet_Impl};
use windows::Win32::Media::MediaFoundation::{
    AM_MEDIA_TYPE, AMPROPSETID_Pin, CLSID_FilterMapper2, CLSID_MemoryAllocator, CLSID_VideoInputDeviceCategory, FORMAT_VideoInfo, MEDIASUBTYPE_I420, MEDIASUBTYPE_NV12, MEDIASUBTYPE_YUY2, MEDIATYPE_Video, PIN_CATEGORY_CAPTURE, VIDEOINFOHEADER,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, IPersist_Impl};
use windows::core::{ComObject, GUID, HRESULT, HSTRING, IUnknown, IUnknownImpl, Interface, OutRef, PCWSTR, PWSTR, Ref, Result, Weak, implement};

/// The class Windows 10's programs know Breakerbox Camera by.
pub const SHOW_ID: u128 = 0x2C9E4B17_6A53_4F0D_8B1E_5D7A90C3F264;
pub const SHOW_ID_TEXT: &str = "{2C9E4B17-6A53-4F0D-8B1E-5D7A90C3F264}";

const PIN_NAME: &str = "Capture";
/// The bytes a picture's description takes.
const TOLD: usize = std::mem::size_of::<VIDEOINFOHEADER>();
/// 100-nanosecond steps in a second, which DirectShow counts time in.
const SECOND: i64 = 10_000_000;

fn kind_of(how: Write) -> GUID {
    match how {
        Write::Nv12 => MEDIASUBTYPE_NV12,
        Write::Yuy2 => MEDIASUBTYPE_YUY2,
        Write::I420 => MEDIASUBTYPE_I420,
    }
}

/// Room for a text of Windows' own to give away.
fn given_text(text: &str) -> Result<PWSTR> {
    let letters: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: as many bytes are asked for as are written.
    unsafe {
        let room = CoTaskMemAlloc(letters.len() * 2).cast::<u16>();
        if room.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        std::ptr::copy_nonoverlapping(letters.as_ptr(), room, letters.len());
        Ok(PWSTR(room))
    }
}

fn name_in(room: &mut [u16; 128], text: &str) {
    room.fill(0);
    for (to, letter) in room.iter_mut().take(127).zip(text.encode_utf16()) {
        *to = letter;
    }
}

/// A shape as DirectShow describes it.
fn header(shape: Shape) -> VIDEOINFOHEADER {
    let bytes = as_written_bytes(shape) as u32;
    let mut told = VIDEOINFOHEADER { AvgTimePerFrame: SECOND / i64::from(shape.per_second.max(1)), dwBitRate: bytes.saturating_mul(8).saturating_mul(shape.per_second), ..Default::default() };
    told.bmiHeader = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: shape.wide as i32,
        biHeight: shape.high as i32,
        biPlanes: 1,
        biBitCount: if shape.how == Write::Yuy2 { 16 } else { 12 },
        // The kind's four letters are the first four bytes of its number.
        biCompression: kind_of(shape.how).data1,
        biSizeImage: bytes,
        ..Default::default()
    };
    told
}

/// Fills in a type for the caller, who lets go of the part it points at.
///
/// # Safety
/// `into` must be room for a type. What was in it isn't let go of.
unsafe fn describe(shape: Shape, into: *mut AM_MEDIA_TYPE) -> Result<()> {
    // SAFETY: the room asked for is as big as what goes in it.
    unsafe {
        let room = CoTaskMemAlloc(TOLD);
        if room.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        room.cast::<VIDEOINFOHEADER>().write_unaligned(header(shape));
        into.write(AM_MEDIA_TYPE {
            majortype: MEDIATYPE_Video,
            subtype: kind_of(shape.how),
            bFixedSizeSamples: true.into(),
            bTemporalCompression: false.into(),
            lSampleSize: as_written_bytes(shape) as u32,
            formattype: FORMAT_VideoInfo,
            pUnk: ManuallyDrop::new(None),
            cbFormat: TOLD as u32,
            pbFormat: room.cast(),
        });
        Ok(())
    }
}

/// A type given away whole.
fn given(shape: Shape) -> Result<*mut AM_MEDIA_TYPE> {
    // SAFETY: room for one type, given back if it can't be filled.
    unsafe {
        let room = CoTaskMemAlloc(std::mem::size_of::<AM_MEDIA_TYPE>()).cast::<AM_MEDIA_TYPE>();
        if room.is_null() {
            return Err(E_OUTOFMEMORY.into());
        }
        if let Err(err) = describe(shape, room) {
            CoTaskMemFree(Some(room.cast()));
            return Err(err);
        }
        Ok(room)
    }
}

/// Lets go of what a type points at.
///
/// # Safety
/// The type must be whole, and not used again.
unsafe fn let_go(kind: &mut AM_MEDIA_TYPE) {
    // SAFETY: both were made for this type, and are only let go of once.
    unsafe {
        CoTaskMemFree(Some(kind.pbFormat.cast()));
        kind.pbFormat = std::ptr::null_mut();
        kind.cbFormat = 0;
        ManuallyDrop::drop(&mut kind.pUnk);
        kind.pUnk = ManuallyDrop::new(None);
    }
}

/// Which of the shapes offered a type means, if any. The smoothness may
/// be any from 1 to 60 a second.
///
/// # Safety
/// `kind` must be null or a type whose description is as long as it says.
unsafe fn shape_of(kind: *const AM_MEDIA_TYPE, offered: &[Shape]) -> Option<Shape> {
    // SAFETY: only read when it is there and long enough.
    unsafe {
        let kind = kind.as_ref()?;
        if kind.majortype != MEDIATYPE_Video || kind.formattype != FORMAT_VideoInfo || kind.pbFormat.is_null() || (kind.cbFormat as usize) < TOLD {
            return None;
        }
        let told = kind.pbFormat.cast::<VIDEOINFOHEADER>().read_unaligned();
        let shape = offered.iter().find(|shape| kind.subtype == kind_of(shape.how) && told.bmiHeader.biWidth == shape.wide as i32 && told.bmiHeader.biHeight.unsigned_abs() == shape.high)?;
        let per_second = if told.AvgTimePerFrame > 0 { ((SECOND + told.AvgTimePerFrame / 2) / told.AvgTimePerFrame).clamp(1, 60) as u32 } else { shape.per_second };
        Some(Shape { per_second, ..*shape })
    }
}

/// What the pin is connected to.
struct Joined {
    other: Free<IPin>,
    into: Free<IMemInputPin>,
    room: Free<IMemAllocator>,
    shape: Shape,
}

/// The thread that hands pictures on, and the way to end it.
struct Running {
    stop: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

/// When the graph started, by its own clock.
struct Clock {
    clock: Option<Free<IReferenceClock>>,
    started: Option<i64>,
}

/// What the filter and its one pin both need.
struct Inside {
    offered: Vec<Shape>,
    /// The one the program asked for, which is then the only one shown.
    asked: Mutex<Option<Shape>>,
    joined: Mutex<Option<Joined>>,
    running: Mutex<Option<Running>>,
    state: Mutex<FILTER_STATE>,
    clock: Arc<Mutex<Clock>>,
}

impl Inside {
    fn shapes(&self) -> Vec<Shape> {
        match *locked(&self.asked) {
            Some(shape) => vec![shape],
            None => self.offered.clone(),
        }
    }

    fn stopped(&self) -> bool {
        *locked(&self.state) == State_Stopped
    }

    /// Starts handing pictures on, if connected and not doing so yet.
    fn start(&self) -> Result<()> {
        let mut running = locked(&self.running);
        if running.is_some() {
            return Ok(());
        }
        let joined = locked(&self.joined);
        let Some(joined) = joined.as_ref() else { return Ok(()) };
        // SAFETY: ours to ask, as the pin that hands pictures on.
        unsafe { joined.room.Commit()? };
        let stop = Arc::new(AtomicBool::new(false));
        let (into, room, shape) = (Free(joined.into.0.clone()), Free(joined.room.0.clone()), joined.shape);
        let (told, clock) = (Arc::clone(&stop), Arc::clone(&self.clock));
        let thread = std::thread::Builder::new().name("breakerbox camera".into()).spawn(move || hand_on(&into, &room, shape, &told, &clock)).map_err(|_| windows::core::Error::from(E_FAIL))?;
        *running = Some(Running { stop, thread });
        Ok(())
    }

    fn stop(&self) {
        let running = locked(&self.running).take();
        if let Some(running) = &running {
            running.stop.store(true, Ordering::SeqCst);
        }
        // Lets the thread go if it is waiting for room.
        if let Some(joined) = locked(&self.joined).as_ref() {
            // SAFETY: ours to ask.
            unsafe {
                let _ = joined.room.Decommit();
            }
        }
        if let Some(running) = running
            && running.thread.thread().id() != std::thread::current().id()
        {
            let _ = running.thread.join();
        }
    }
}

impl Drop for Inside {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Hands one picture after another to the program until told to stop.
fn hand_on(into: &Free<IMemInputPin>, room: &Free<IMemAllocator>, shape: Shape, stop: &AtomicBool, clock: &Mutex<Clock>) {
    let mut pictures = Pictures::new(Format { wide: shape.wide, high: shape.high, per_second: shape.per_second }, session_block());
    let (every, bytes) = (SECOND / i64::from(shape.per_second.max(1)), as_written_bytes(shape));
    let mut last: Option<i64> = None;
    // SAFETY: COM calls on objects kept for as long as the thread runs,
    // and a buffer checked for its size before it is written.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        while !stop.load(Ordering::SeqCst) {
            pictures.wait();
            let mut sample = None;
            if room.GetBuffer(&mut sample, None, None, 0).is_err() {
                // Told to stop, or none free just now.
                if !stop.load(Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                continue;
            }
            let Some(sample) = sample else { continue };
            // A type hung on it asks for another shape; only the agreed
            // one was ever said yes to, so it is that one again.
            if let Ok(kind) = sample.GetMediaType()
                && !kind.is_null()
            {
                let_go(&mut *kind);
                CoTaskMemFree(Some(kind.cast()));
            }
            let Ok(place) = sample.GetPointer() else { continue };
            if place.is_null() || (sample.GetSize().max(0) as usize) < bytes {
                break;
            }
            as_written(pictures.next(), shape, std::slice::from_raw_parts_mut(place, bytes));
            let now = {
                let clock = locked(clock);
                match (&clock.clock, clock.started) {
                    (Some(clock), Some(started)) => clock.GetTime().map(|now| now - started).ok(),
                    _ => None,
                }
            };
            // Never the same time twice, nor back in time.
            let start = match (now, last) {
                (Some(now), Some(last)) => now.max(last + 1),
                (Some(now), None) => now.max(0),
                (None, Some(last)) => last + every,
                (None, None) => 0,
            };
            let _ = sample.SetActualDataLength(bytes as i32);
            let _ = sample.SetTime(Some(&start), Some(&(start + every)));
            let _ = sample.SetSyncPoint(true);
            let _ = sample.SetDiscontinuity(last.is_none());
            last = Some(start);
            // Refused: the program has stopped, or has gone wrong. Tried
            // again until told to stop, since it may only have paused.
            if into.Receive(&sample).is_err() && !stop.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
    }
}

#[implement(IBaseFilter, IAMFilterMiscFlags)]
struct Camera {
    inside: Arc<Inside>,
    pin: ComObject<Pin>,
    /// The graph this is in, which keeps the filter and so isn't kept.
    graph: AtomicUsize,
    name: Mutex<String>,
}

impl Camera {
    fn make() -> ComObject<Camera> {
        let inside = Arc::new(Inside {
            offered: Shape::offered(format()),
            asked: Mutex::new(None),
            joined: Mutex::new(None),
            running: Mutex::new(None),
            state: Mutex::new(State_Stopped),
            clock: Arc::new(Mutex::new(Clock { clock: None, started: None })),
        });
        let pin = ComObject::new(Pin { inside: Arc::clone(&inside), filter: Mutex::new(None), graph: AtomicUsize::new(0) });
        let camera = ComObject::new(Camera { inside, pin: pin.clone(), graph: AtomicUsize::new(0), name: Mutex::new(String::new()) });
        let filter: IBaseFilter = camera.to_interface();
        *locked(&pin.filter) = filter.downgrade().ok().map(Free);
        camera
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.inside.stop();
    }
}

impl IPersist_Impl for Camera_Impl {
    fn GetClassID(&self) -> Result<GUID> {
        Ok(GUID::from_u128(SHOW_ID))
    }
}

impl IMediaFilter_Impl for Camera_Impl {
    fn Stop(&self) -> Result<()> {
        self.inside.stop();
        *locked(&self.inside.state) = State_Stopped;
        locked(&self.inside.clock).started = None;
        Ok(())
    }
    fn Pause(&self) -> Result<()> {
        self.inside.start()?;
        *locked(&self.inside.state) = State_Paused;
        locked(&self.inside.clock).started = None;
        Ok(())
    }
    fn Run(&self, start: i64) -> Result<()> {
        self.inside.start()?;
        *locked(&self.inside.state) = State_Running;
        locked(&self.inside.clock).started = Some(start);
        Ok(())
    }
    fn GetState(&self, _: u32) -> Result<FILTER_STATE> {
        Ok(*locked(&self.inside.state))
    }
    fn SetSyncSource(&self, clock: Ref<IReferenceClock>) -> Result<()> {
        let before = std::mem::replace(&mut locked(&self.inside.clock).clock, clock.cloned().map(Free));
        drop(before);
        Ok(())
    }
    fn GetSyncSource(&self) -> Result<IReferenceClock> {
        locked(&self.inside.clock).clock.as_ref().map(|clock| clock.0.clone()).ok_or_else(|| E_FAIL.into())
    }
}

impl IBaseFilter_Impl for Camera_Impl {
    fn EnumPins(&self) -> Result<IEnumPins> {
        Ok(Pins { pin: self.pin.clone(), at: AtomicUsize::new(0) }.into())
    }
    fn FindPin(&self, id: &PCWSTR) -> Result<IPin> {
        // SAFETY: a zero-ended text, as the call promises.
        if !id.is_null() && unsafe { id.to_string() }.is_ok_and(|id| id == PIN_NAME) { Ok(self.pin.to_interface()) } else { Err(VFW_E_NOT_FOUND.into()) }
    }
    fn QueryFilterInfo(&self, info: *mut FILTER_INFO) -> Result<()> {
        if info.is_null() {
            return Err(E_POINTER.into());
        }
        let graph = self.graph.load(Ordering::SeqCst) as *mut core::ffi::c_void;
        let mut told = FILTER_INFO::default();
        name_in(&mut told.achName, &locked(&self.name));
        // SAFETY: the graph is there for as long as the filter is in it,
        // and the caller lets go of the one it is given.
        unsafe {
            told.pGraph = ManuallyDrop::new(IFilterGraph::from_raw_borrowed(&graph).cloned());
            info.write(told);
        }
        Ok(())
    }
    fn JoinFilterGraph(&self, graph: Ref<IFilterGraph>, name: &PCWSTR) -> Result<()> {
        let place = graph.as_ref().map_or(0, |graph| graph.as_raw() as usize);
        self.graph.store(place, Ordering::SeqCst);
        self.pin.graph.store(place, Ordering::SeqCst);
        // SAFETY: null or a zero-ended text.
        *locked(&self.name) = if name.is_null() { String::new() } else { unsafe { name.to_string() }.unwrap_or_default() };
        Ok(())
    }
    fn QueryVendorInfo(&self) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }
}

impl IAMFilterMiscFlags_Impl for Camera_Impl {
    fn GetMiscFlags(&self) -> u32 {
        AM_FILTER_MISC_FLAGS_IS_SOURCE.0 as u32
    }
}

#[implement(IPin, IAMStreamConfig, IKsPropertySet)]
struct Pin {
    inside: Arc<Inside>,
    filter: Mutex<Option<Free<Weak<IBaseFilter>>>>,
    graph: AtomicUsize,
}

impl Pin_Impl {
    /// Tries one shape with the other side: whether it takes it, and
    /// then where the pictures are to be put.
    fn join(&self, other: &IPin, shape: Shape) -> Result<()> {
        let own: IPin = self.to_interface();
        let mut kind = AM_MEDIA_TYPE::default();
        // SAFETY: COM calls with types and places that live through them.
        unsafe {
            describe(shape, &mut kind)?;
            let taken = other.ReceiveConnection(&own, &kind);
            let_go(&mut kind);
            taken?;
            let agreed = (|| {
                let into: IMemInputPin = other.cast()?;
                let wanted = into.GetAllocatorRequirements().unwrap_or_default();
                let asked = ALLOCATOR_PROPERTIES { cBuffers: wanted.cBuffers.clamp(3, 16), cbBuffer: wanted.cbBuffer.max(as_written_bytes(shape) as i32), cbAlign: wanted.cbAlign.max(1), cbPrefix: wanted.cbPrefix.max(0) };
                let settle = |room: IMemAllocator| -> Result<IMemAllocator> {
                    let got = room.SetProperties(&asked)?;
                    if (got.cbBuffer as usize) < as_written_bytes(shape) || got.cBuffers < 1 {
                        return Err(E_FAIL.into());
                    }
                    into.NotifyAllocator(&room, false)?;
                    Ok(room)
                };
                // The program's own place for pictures, or Windows'.
                let room = into.GetAllocator().and_then(settle).or_else(|_| CoCreateInstance(&CLSID_MemoryAllocator, None, CLSCTX_INPROC_SERVER).and_then(settle))?;
                Ok(Joined { other: Free(other.clone()), into: Free(into), room: Free(room), shape })
            })();
            match agreed {
                Ok(joined) => {
                    *locked(&self.inside.joined) = Some(joined);
                    Ok(())
                }
                Err(err) => {
                    let _ = other.Disconnect();
                    Err(err)
                }
            }
        }
    }
}

impl IPin_Impl for Pin_Impl {
    fn Connect(&self, other: Ref<IPin>, kind: *const AM_MEDIA_TYPE) -> Result<()> {
        let other = other.ok()?;
        if locked(&self.inside.joined).is_some() {
            return Err(VFW_E_ALREADY_CONNECTED.into());
        }
        if !self.inside.stopped() {
            return Err(VFW_E_NOT_STOPPED.into());
        }
        // SAFETY: null or a type, as the call promises.
        let asked = unsafe { kind.as_ref() };
        let shapes = match asked {
            // Every part of it said: that one or none.
            Some(asked) if asked.formattype != GUID::zeroed() => unsafe { shape_of(asked, &self.inside.shapes()) }.into_iter().collect(),
            // Some of it left open: the ones that fit the rest.
            Some(asked) => {
                let fits = |wanted: GUID, own: GUID| wanted == GUID::zeroed() || wanted == own;
                self.inside.shapes().into_iter().filter(|shape| fits(asked.majortype, MEDIATYPE_Video) && fits(asked.subtype, kind_of(shape.how))).collect()
            }
            None => self.inside.shapes(),
        };
        let none: windows::core::Error = if asked.is_some() { VFW_E_TYPE_NOT_ACCEPTED.into() } else { VFW_E_NO_ACCEPTABLE_TYPES.into() };
        shapes.into_iter().find_map(|shape| self.join(other, shape).ok()).ok_or(none)
    }
    fn ReceiveConnection(&self, _: Ref<IPin>, _: *const AM_MEDIA_TYPE) -> Result<()> {
        // This side only ever gives pictures.
        Err(E_UNEXPECTED.into())
    }
    fn Disconnect(&self) -> Result<()> {
        if !self.inside.stopped() {
            return Err(VFW_E_NOT_STOPPED.into());
        }
        let joined = locked(&self.inside.joined).take();
        drop(joined);
        Ok(())
    }
    fn ConnectedTo(&self) -> Result<IPin> {
        locked(&self.inside.joined).as_ref().map(|joined| joined.other.0.clone()).ok_or_else(|| VFW_E_NOT_CONNECTED.into())
    }
    fn ConnectionMediaType(&self, kind: *mut AM_MEDIA_TYPE) -> Result<()> {
        if kind.is_null() {
            return Err(E_POINTER.into());
        }
        let shape = locked(&self.inside.joined).as_ref().map(|joined| joined.shape);
        // SAFETY: the caller's own room for a type.
        unsafe {
            match shape {
                Some(shape) => describe(shape, kind),
                None => {
                    kind.write(AM_MEDIA_TYPE::default());
                    Err(VFW_E_NOT_CONNECTED.into())
                }
            }
        }
    }
    fn QueryPinInfo(&self, info: *mut PIN_INFO) -> Result<()> {
        if info.is_null() {
            return Err(E_POINTER.into());
        }
        let mut told = PIN_INFO { dir: PINDIR_OUTPUT, ..Default::default() };
        told.pFilter = ManuallyDrop::new(locked(&self.filter).as_ref().and_then(|filter| filter.upgrade()));
        name_in(&mut told.achName, PIN_NAME);
        // SAFETY: the caller's own room, checked above.
        unsafe { info.write(told) };
        Ok(())
    }
    fn QueryDirection(&self) -> Result<PIN_DIRECTION> {
        Ok(PINDIR_OUTPUT)
    }
    fn QueryId(&self) -> Result<PWSTR> {
        given_text(PIN_NAME)
    }
    fn QueryAccept(&self, kind: *const AM_MEDIA_TYPE) -> HRESULT {
        // While connected, only the shape agreed on.
        let joined = locked(&self.inside.joined).as_ref().map(|joined| joined.shape);
        let shapes = joined.map_or_else(|| self.inside.offered.clone(), |shape| vec![shape]);
        // SAFETY: null or a type, as the call promises.
        if unsafe { shape_of(kind, &shapes) }.is_some() { S_OK } else { S_FALSE }
    }
    fn EnumMediaTypes(&self) -> Result<IEnumMediaTypes> {
        Ok(Kinds { shapes: self.inside.shapes(), at: AtomicUsize::new(0) }.into())
    }
    fn QueryInternalConnections(&self, _: OutRef<IPin>, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn EndOfStream(&self) -> Result<()> {
        Err(E_UNEXPECTED.into())
    }
    fn BeginFlush(&self) -> Result<()> {
        Err(E_UNEXPECTED.into())
    }
    fn EndFlush(&self) -> Result<()> {
        Err(E_UNEXPECTED.into())
    }
    fn NewSegment(&self, _: i64, _: i64, _: f64) -> Result<()> {
        Ok(())
    }
}

impl IAMStreamConfig_Impl for Pin_Impl {
    fn SetFormat(&self, kind: *const AM_MEDIA_TYPE) -> Result<()> {
        if !self.inside.stopped() {
            return Err(VFW_E_NOT_STOPPED.into());
        }
        if kind.is_null() {
            *locked(&self.inside.asked) = None;
            return Ok(());
        }
        // SAFETY: a type, as the call promises.
        let shape = unsafe { shape_of(kind, &self.inside.offered) }.ok_or(VFW_E_INVALIDMEDIATYPE)?;
        *locked(&self.inside.asked) = Some(shape);
        // Already connected in another shape: connected again in this.
        let joined = locked(&self.inside.joined).as_ref().map(|joined| joined.shape);
        let graph = self.graph.load(Ordering::SeqCst) as *mut core::ffi::c_void;
        if joined.is_some_and(|joined| joined != shape) {
            let own: IPin = self.to_interface();
            // SAFETY: the graph is there for as long as the filter is in it.
            unsafe {
                if let Some(graph) = IFilterGraph::from_raw_borrowed(&graph) {
                    graph.Reconnect(&own)?;
                }
            }
        }
        Ok(())
    }
    fn GetFormat(&self) -> Result<*mut AM_MEDIA_TYPE> {
        let joined = locked(&self.inside.joined).as_ref().map(|joined| joined.shape);
        given(joined.or(self.inside.shapes().first().copied()).ok_or(E_FAIL)?)
    }
    fn GetNumberOfCapabilities(&self, count: *mut i32, size: *mut i32) -> Result<()> {
        if count.is_null() || size.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked above.
        unsafe {
            *count = self.inside.offered.len() as i32;
            *size = std::mem::size_of::<VIDEO_STREAM_CONFIG_CAPS>() as i32;
        }
        Ok(())
    }
    fn GetStreamCaps(&self, index: i32, kind: *mut *mut AM_MEDIA_TYPE, caps: *mut u8) -> Result<()> {
        if kind.is_null() || caps.is_null() {
            return Err(E_POINTER.into());
        }
        if index < 0 {
            return Err(E_INVALIDARG.into());
        }
        let Some(shape) = self.inside.offered.get(index as usize).copied() else { return Err(windows::core::Error::from_hresult(S_FALSE)) };
        let size = windows::Win32::Foundation::SIZE { cx: shape.wide as i32, cy: shape.high as i32 };
        let bits = as_written_bytes(shape) as i64 * 8;
        let told = VIDEO_STREAM_CONFIG_CAPS {
            guid: FORMAT_VideoInfo,
            InputSize: size,
            MinCroppingSize: size,
            MaxCroppingSize: size,
            CropGranularityX: 1,
            CropGranularityY: 1,
            CropAlignX: 1,
            CropAlignY: 1,
            MinOutputSize: size,
            MaxOutputSize: size,
            OutputGranularityX: 1,
            OutputGranularityY: 1,
            MinFrameInterval: SECOND / i64::from(shape.per_second.max(1)),
            MaxFrameInterval: SECOND,
            MinBitsPerSecond: bits.min(i64::from(i32::MAX)) as i32,
            MaxBitsPerSecond: (bits * i64::from(shape.per_second)).min(i64::from(i32::MAX)) as i32,
            ..Default::default()
        };
        // SAFETY: the caller's own room, as big as it was told.
        unsafe {
            *kind = given(shape)?;
            caps.cast::<VIDEO_STREAM_CONFIG_CAPS>().write_unaligned(told);
        }
        Ok(())
    }
}

impl IKsPropertySet_Impl for Pin_Impl {
    fn Set(&self, _: *const GUID, _: u32, _: *const core::ffi::c_void, _: u32, _: *const core::ffi::c_void, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    /// The one thing programs ask a camera's pin: that it is one.
    fn Get(&self, set: *const GUID, which: u32, _: *const core::ffi::c_void, _: u32, into: *mut core::ffi::c_void, room: u32, written: *mut u32) -> Result<()> {
        self.QuerySupported(set, which)?;
        let size = std::mem::size_of::<GUID>() as u32;
        if into.is_null() && written.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: written where the caller said, once there is room.
        unsafe {
            if !written.is_null() {
                *written = size;
            }
            if into.is_null() {
                return Ok(());
            }
            if room < size {
                return Err(E_UNEXPECTED.into());
            }
            into.cast::<GUID>().write_unaligned(PIN_CATEGORY_CAPTURE);
        }
        Ok(())
    }
    fn QuerySupported(&self, set: *const GUID, which: u32) -> Result<u32> {
        // The set isn't known; the thing in it isn't known.
        const NO_SET: HRESULT = HRESULT(0x8007_0492_u32 as i32);
        const NO_ID: HRESULT = HRESULT(0x8007_0490_u32 as i32);
        // SAFETY: null or a class number.
        match unsafe { set.as_ref() } {
            Some(set) if *set == AMPROPSETID_Pin => {}
            _ => return Err(NO_SET.into()),
        }
        // It can be read.
        if which == AMPROPERTY_PIN_CATEGORY.0 as u32 { Ok(1) } else { Err(NO_ID.into()) }
    }
}

/// The camera's pins, one after another: there is one.
#[implement(IEnumPins)]
struct Pins {
    pin: ComObject<Pin>,
    at: AtomicUsize,
}

impl IEnumPins_Impl for Pins_Impl {
    fn Next(&self, count: u32, pins: *mut Option<IPin>, fetched: *mut u32) -> HRESULT {
        if pins.is_null() || (fetched.is_null() && count != 1) {
            return E_POINTER;
        }
        let given = count > 0 && self.at.swap(1, Ordering::SeqCst) == 0;
        // SAFETY: room for `count` pins, whatever was in it.
        unsafe {
            if given {
                pins.write(Some(self.pin.to_interface()));
            }
            if !fetched.is_null() {
                *fetched = u32::from(given);
            }
        }
        if u32::from(given) == count { S_OK } else { S_FALSE }
    }
    fn Skip(&self, count: u32) -> Result<()> {
        if count > 0 && self.at.swap(1, Ordering::SeqCst) + count as usize > 1 {
            return Err(windows::core::Error::from_hresult(S_FALSE));
        }
        Ok(())
    }
    fn Reset(&self) -> Result<()> {
        self.at.store(0, Ordering::SeqCst);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumPins> {
        Ok(Pins { pin: self.pin.clone(), at: AtomicUsize::new(self.at.load(Ordering::SeqCst)) }.into())
    }
}

/// The shapes a picture can come in, one after another.
#[implement(IEnumMediaTypes)]
struct Kinds {
    shapes: Vec<Shape>,
    at: AtomicUsize,
}

impl IEnumMediaTypes_Impl for Kinds_Impl {
    fn Next(&self, count: u32, kinds: *mut *mut AM_MEDIA_TYPE, fetched: *mut u32) -> HRESULT {
        if kinds.is_null() || (fetched.is_null() && count != 1) {
            return E_POINTER;
        }
        let mut gave = 0u32;
        while gave < count
            && let Some(shape) = self.shapes.get(self.at.load(Ordering::SeqCst)).copied()
            && let Ok(kind) = given(shape)
        {
            // SAFETY: room for `count` of them.
            unsafe { kinds.add(gave as usize).write(kind) };
            self.at.fetch_add(1, Ordering::SeqCst);
            gave += 1;
        }
        if !fetched.is_null() {
            // SAFETY: checked just above.
            unsafe { *fetched = gave };
        }
        if gave == count { S_OK } else { S_FALSE }
    }
    fn Skip(&self, count: u32) -> Result<()> {
        let at = self.at.load(Ordering::SeqCst).saturating_add(count as usize);
        self.at.store(at.min(self.shapes.len()), Ordering::SeqCst);
        if at > self.shapes.len() { Err(windows::core::Error::from_hresult(S_FALSE)) } else { Ok(()) }
    }
    fn Reset(&self) -> Result<()> {
        self.at.store(0, Ordering::SeqCst);
        Ok(())
    }
    fn Clone(&self) -> Result<IEnumMediaTypes> {
        Ok(Kinds { shapes: self.shapes.clone(), at: AtomicUsize::new(self.at.load(Ordering::SeqCst)) }.into())
    }
}

/// The camera, for whoever Windows 10 is asked to make one.
pub(crate) fn make() -> IUnknown {
    Camera::make().to_interface()
}

fn mapper() -> Result<IFilterMapper2> {
    // SAFETY: plain calls into Windows.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_FilterMapper2, None, CLSCTX_INPROC_SERVER)
    }
}

/// Puts Breakerbox Camera in the list programs pick a camera from. The
/// class must be registered. Needs Windows' permission.
pub fn list() -> std::result::Result<(), String> {
    let name = HSTRING::from(crate::shared::CAMERA_NAME);
    let kinds: Vec<REGPINTYPES> = [&MEDIASUBTYPE_NV12, &MEDIASUBTYPE_YUY2, &MEDIASUBTYPE_I420].map(|kind| REGPINTYPES { clsMajorType: &MEDIATYPE_Video, clsMinorType: kind }).into();
    let pins = REGFILTERPINS2 { dwFlags: REG_PINFLAG_B_OUTPUT.0 as u32, cInstances: 1, nMediaTypes: kinds.len() as u32, lpMediaType: kinds.as_ptr(), nMediums: 0, lpMedium: std::ptr::null(), clsPinCategory: &PIN_CATEGORY_CAPTURE };
    let told = REGFILTER2 { dwVersion: 2, dwMerit: MERIT_DO_NOT_USE.0 as u32, Anonymous: REGFILTER2_0 { Anonymous2: REGFILTER2_0_1 { cPins2: 1, rgPins2: &pins } } };
    // SAFETY: everything pointed at lives through the call.
    unsafe { mapper().and_then(|mapper| mapper.RegisterFilter(&GUID::from_u128(SHOW_ID), PCWSTR(name.as_ptr()), None, &CLSID_VideoInputDeviceCategory, PCWSTR::null(), &told)) }.map_err(|err| format!("Windows wouldn't add the camera: {}", err.message()))
}

/// Takes it out of that list. Needs Windows' permission.
pub fn unlist() -> std::result::Result<(), String> {
    // SAFETY: plain calls into Windows.
    unsafe { mapper().and_then(|mapper| mapper.UnregisterFilter(&CLSID_VideoInputDeviceCategory, PCWSTR::null(), &GUID::from_u128(SHOW_ID))) }.map_err(|err| format!("Windows wouldn't take the camera away: {}", err.message()))
}
