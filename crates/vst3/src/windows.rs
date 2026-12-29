//! Loading the plugin's file and calling into it.

use crate::{AudioBus, BusInfo, ClassInfo, ProcessData, ProcessSetup, ViewRect, FUNKNOWN, IAUDIO_PROCESSOR, ICOMPONENT, ICOMPONENT_HANDLER, ICONNECTION_POINT, IEDIT_CONTROLLER, IHOST_APPLICATION, IBSTREAM, IPARAMETER_CHANGES, IPARAM_VALUE_QUEUE, ParameterInfo};
use std::sync::{Arc, Mutex};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::{AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, IsWindowVisible, PeekMessageW, RegisterClassW, SetForegroundWindow, SetWindowPos, ShowWindow, SW_SHOW, SWP_NOZORDER, TranslateMessage, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, MSG, PM_REMOVE, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE, WNDCLASSW, WS_CAPTION, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_WITH_ALTERED_SEARCH_PATH};

type Ptr = *mut c_void;
const OK: i32 = 0;
const NO_INTERFACE: i32 = 0x8000_4002_u32 as i32;
const NOT_IMPLEMENTED: i32 = 0x8000_4001_u32 as i32;
/// Sound, as against notes.
const AUDIO: i32 = 0;
const INPUT: i32 = 0;
const OUTPUT: i32 = 1;
/// Left and right.
const STEREO: u64 = 0b11;

/// What every VST3 thing starts with.
#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(Ptr, *const [u8; 16], *mut Ptr) -> i32,
    add_ref: unsafe extern "system" fn(Ptr) -> u32,
    release: unsafe extern "system" fn(Ptr) -> u32,
}

#[repr(C)]
struct Factory {
    unknown: Unknown,
    info: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    count: unsafe extern "system" fn(Ptr) -> i32,
    class: unsafe extern "system" fn(Ptr, i32, *mut ClassInfo) -> i32,
    create: unsafe extern "system" fn(Ptr, *const [u8; 16], *const [u8; 16], *mut Ptr) -> i32,
}

#[repr(C)]
struct Component {
    unknown: Unknown,
    initialize: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    terminate: unsafe extern "system" fn(Ptr) -> i32,
    controller_class: unsafe extern "system" fn(Ptr, *mut [u8; 16]) -> i32,
    set_io_mode: unsafe extern "system" fn(Ptr, i32) -> i32,
    bus_count: unsafe extern "system" fn(Ptr, i32, i32) -> i32,
    bus_info: unsafe extern "system" fn(Ptr, i32, i32, i32, *mut BusInfo) -> i32,
    routing: unsafe extern "system" fn(Ptr, Ptr, Ptr) -> i32,
    activate_bus: unsafe extern "system" fn(Ptr, i32, i32, i32, u8) -> i32,
    set_active: unsafe extern "system" fn(Ptr, u8) -> i32,
    set_state: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    get_state: unsafe extern "system" fn(Ptr, Ptr) -> i32,
}

#[repr(C)]
struct Processor {
    unknown: Unknown,
    set_arrangements: unsafe extern "system" fn(Ptr, *mut u64, i32, *mut u64, i32) -> i32,
    arrangement: unsafe extern "system" fn(Ptr, i32, i32, *mut u64) -> i32,
    can_process: unsafe extern "system" fn(Ptr, i32) -> i32,
    latency: unsafe extern "system" fn(Ptr) -> u32,
    setup: unsafe extern "system" fn(Ptr, *mut ProcessSetup) -> i32,
    set_processing: unsafe extern "system" fn(Ptr, u8) -> i32,
    process: unsafe extern "system" fn(Ptr, *mut ProcessData) -> i32,
    tail: unsafe extern "system" fn(Ptr) -> u32,
}

#[repr(C)]
struct Controller {
    unknown: Unknown,
    initialize: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    terminate: unsafe extern "system" fn(Ptr) -> i32,
    set_component_state: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    set_state: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    get_state: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    parameter_count: unsafe extern "system" fn(Ptr) -> i32,
    parameter_info: unsafe extern "system" fn(Ptr, i32, Ptr) -> i32,
    string_by_value: unsafe extern "system" fn(Ptr, u32, f64, Ptr) -> i32,
    value_by_string: unsafe extern "system" fn(Ptr, u32, Ptr, *mut f64) -> i32,
    to_plain: unsafe extern "system" fn(Ptr, u32, f64) -> f64,
    to_normalized: unsafe extern "system" fn(Ptr, u32, f64) -> f64,
    get_normalized: unsafe extern "system" fn(Ptr, u32) -> f64,
    set_normalized: unsafe extern "system" fn(Ptr, u32, f64) -> i32,
    set_handler: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    create_view: unsafe extern "system" fn(Ptr, *const u8) -> Ptr,
}

#[repr(C)]
struct Connection {
    unknown: Unknown,
    connect: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    disconnect: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    notify: unsafe extern "system" fn(Ptr, Ptr) -> i32,
}

#[repr(C)]
struct View {
    unknown: Unknown,
    supported: unsafe extern "system" fn(Ptr, *const u8) -> i32,
    attached: unsafe extern "system" fn(Ptr, Ptr, *const u8) -> i32,
    removed: unsafe extern "system" fn(Ptr) -> i32,
    on_wheel: unsafe extern "system" fn(Ptr, f32) -> i32,
    on_key_down: unsafe extern "system" fn(Ptr, u16, i16, i16) -> i32,
    on_key_up: unsafe extern "system" fn(Ptr, u16, i16, i16) -> i32,
    get_size: unsafe extern "system" fn(Ptr, *mut ViewRect) -> i32,
    on_size: unsafe extern "system" fn(Ptr, *mut ViewRect) -> i32,
    on_focus: unsafe extern "system" fn(Ptr, u8) -> i32,
    set_frame: unsafe extern "system" fn(Ptr, Ptr) -> i32,
    can_resize: unsafe extern "system" fn(Ptr) -> i32,
    check_size: unsafe extern "system" fn(Ptr, *mut ViewRect) -> i32,
}

/// What the plugin tells when a control on its screen is turned: which
/// one, and where to (0 to 1). Kept in a list for the sound half.
#[repr(C)]
struct Handler {
    calls: *const HandlerCalls,
    edits: Arc<Mutex<Vec<(u32, f64)>>>,
}

#[repr(C)]
struct HandlerCalls {
    unknown: Unknown,
    begin: unsafe extern "system" fn(Ptr, u32) -> i32,
    perform: unsafe extern "system" fn(Ptr, u32, f64) -> i32,
    end: unsafe extern "system" fn(Ptr, u32) -> i32,
    restart: unsafe extern "system" fn(Ptr, i32) -> i32,
}

// SAFETY: nothing in it ever changes.
unsafe impl Sync for HandlerCalls {}

unsafe extern "system" fn handler_query(handler: Ptr, wanted: *const [u8; 16], out: *mut Ptr) -> i32 {
    // SAFETY: as for the host's own.
    unsafe {
        if !out.is_null() && !wanted.is_null() && (*wanted == FUNKNOWN || *wanted == ICOMPONENT_HANDLER) {
            *out = handler;
            return OK;
        }
        if !out.is_null() {
            *out = std::ptr::null_mut();
        }
    }
    NO_INTERFACE
}

unsafe extern "system" fn handler_edit(_: Ptr, _: u32) -> i32 {
    OK
}

unsafe extern "system" fn handler_perform(handler: Ptr, control: u32, value: f64) -> i32 {
    // SAFETY: the plugin calls this with the handler it was given, which outlives the plugin's controls.
    let handler = unsafe { &*(handler as *const Handler) };
    handler.edits.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push((control, value));
    OK
}

unsafe extern "system" fn handler_restart(_: Ptr, _: i32) -> i32 {
    OK
}

static HANDLER_CALLS: HandlerCalls = HandlerCalls { unknown: Unknown { query: handler_query, add_ref: host_count, release: host_count }, begin: handler_edit, perform: handler_perform, end: handler_edit, restart: handler_restart };

/// One control's new place for a round of sound, as the sound half reads it.
#[repr(C)]
struct Queue {
    calls: *const QueueCalls,
    control: u32,
    value: f64,
}

#[repr(C)]
struct QueueCalls {
    unknown: Unknown,
    control: unsafe extern "system" fn(Ptr) -> u32,
    points: unsafe extern "system" fn(Ptr) -> i32,
    point: unsafe extern "system" fn(Ptr, i32, *mut i32, *mut f64) -> i32,
    add: unsafe extern "system" fn(Ptr, i32, f64, *mut i32) -> i32,
}

/// Every control turned since the last round.
#[repr(C)]
struct Changes {
    calls: *const ChangesCalls,
    queues: Vec<Queue>,
}

#[repr(C)]
struct ChangesCalls {
    unknown: Unknown,
    count: unsafe extern "system" fn(Ptr) -> i32,
    data: unsafe extern "system" fn(Ptr, i32) -> Ptr,
    add: unsafe extern "system" fn(Ptr, *const u32, *mut i32) -> Ptr,
}

// SAFETY: nothing in them ever changes.
unsafe impl Sync for QueueCalls {}
unsafe impl Sync for ChangesCalls {}

/// A `queryInterface` for a thing of Breakerbox's own that goes by one name.
unsafe fn own_query(thing: Ptr, wanted: *const [u8; 16], out: *mut Ptr, name: &[u8; 16]) -> i32 {
    // SAFETY: a name to read and a place to write, as VST3 says the caller must give.
    unsafe {
        if !out.is_null() && !wanted.is_null() && (*wanted == FUNKNOWN || *wanted == *name) {
            *out = thing;
            return OK;
        }
        if !out.is_null() {
            *out = std::ptr::null_mut();
        }
    }
    NO_INTERFACE
}

unsafe extern "system" fn queue_query(queue: Ptr, wanted: *const [u8; 16], out: *mut Ptr) -> i32 {
    // SAFETY: passed on.
    unsafe { own_query(queue, wanted, out, &IPARAM_VALUE_QUEUE) }
}

unsafe extern "system" fn queue_control(queue: Ptr) -> u32 {
    // SAFETY: the plugin calls with a queue it was handed for this round.
    unsafe { (*(queue as *const Queue)).control }
}

unsafe extern "system" fn queue_points(_: Ptr) -> i32 {
    1
}

unsafe extern "system" fn queue_point(queue: Ptr, place: i32, offset: *mut i32, value: *mut f64) -> i32 {
    if place != 0 || offset.is_null() || value.is_null() {
        return 1;
    }
    // SAFETY: as above; the two places to write were checked.
    unsafe {
        *offset = 0;
        *value = (*(queue as *const Queue)).value;
    }
    OK
}

unsafe extern "system" fn queue_add(_: Ptr, _: i32, _: f64, _: *mut i32) -> i32 {
    // What goes in is Breakerbox's to say: the plugin adds nothing here.
    NOT_IMPLEMENTED
}

unsafe extern "system" fn changes_query(changes: Ptr, wanted: *const [u8; 16], out: *mut Ptr) -> i32 {
    // SAFETY: passed on.
    unsafe { own_query(changes, wanted, out, &IPARAMETER_CHANGES) }
}

unsafe extern "system" fn changes_count(changes: Ptr) -> i32 {
    // SAFETY: the plugin calls with the list it was handed for this round.
    unsafe { (*(changes as *const Changes)).queues.len() as i32 }
}

unsafe extern "system" fn changes_data(changes: Ptr, place: i32) -> Ptr {
    // SAFETY: as above.
    let changes = unsafe { &*(changes as *const Changes) };
    usize::try_from(place).ok().and_then(|place| changes.queues.get(place)).map_or(std::ptr::null_mut(), |queue| queue as *const Queue as Ptr)
}

unsafe extern "system" fn changes_add(_: Ptr, _: *const u32, _: *mut i32) -> Ptr {
    std::ptr::null_mut()
}

static QUEUE_CALLS: QueueCalls = QueueCalls { unknown: Unknown { query: queue_query, add_ref: host_count, release: host_count }, control: queue_control, points: queue_points, point: queue_point, add: queue_add };
static CHANGES_CALLS: ChangesCalls = ChangesCalls { unknown: Unknown { query: changes_query, add_ref: host_count, release: host_count }, count: changes_count, data: changes_data, add: changes_add };

/// Bytes a plugin writes its settings into, or reads them back from.
#[repr(C)]
struct Stream {
    calls: *const StreamCalls,
    bytes: Vec<u8>,
    at: usize,
}

#[repr(C)]
struct StreamCalls {
    unknown: Unknown,
    read: unsafe extern "system" fn(Ptr, Ptr, i32, *mut i32) -> i32,
    write: unsafe extern "system" fn(Ptr, Ptr, i32, *mut i32) -> i32,
    seek: unsafe extern "system" fn(Ptr, i64, i32, *mut i64) -> i32,
    tell: unsafe extern "system" fn(Ptr, *mut i64) -> i32,
}

// SAFETY: nothing in it ever changes.
unsafe impl Sync for StreamCalls {}

/// More than any plugin's settings should ever come to.
const STATE_MOST: usize = 16 * 1024 * 1024;

unsafe extern "system" fn stream_query(stream: Ptr, wanted: *const [u8; 16], out: *mut Ptr) -> i32 {
    // SAFETY: passed on.
    unsafe { own_query(stream, wanted, out, &IBSTREAM) }
}

unsafe extern "system" fn stream_read(stream: Ptr, into: Ptr, count: i32, done: *mut i32) -> i32 {
    // SAFETY: the plugin calls with the stream it was handed, and room for `count` bytes.
    unsafe {
        let stream = &mut *(stream as *mut Stream);
        let fits = usize::try_from(count).unwrap_or(0).min(stream.bytes.len().saturating_sub(stream.at));
        if fits > 0 && !into.is_null() {
            std::ptr::copy_nonoverlapping(stream.bytes.as_ptr().add(stream.at), into as *mut u8, fits);
            stream.at += fits;
        }
        if !done.is_null() {
            *done = fits as i32;
        }
    }
    OK
}

unsafe extern "system" fn stream_write(stream: Ptr, from: Ptr, count: i32, done: *mut i32) -> i32 {
    // SAFETY: as above, with `count` bytes to read.
    unsafe {
        let stream = &mut *(stream as *mut Stream);
        let count = usize::try_from(count).unwrap_or(0);
        let fits = if from.is_null() || stream.at + count > STATE_MOST { 0 } else { count };
        if fits > 0 {
            if stream.bytes.len() < stream.at + fits {
                stream.bytes.resize(stream.at + fits, 0);
            }
            std::ptr::copy_nonoverlapping(from as *const u8, stream.bytes.as_mut_ptr().add(stream.at), fits);
            stream.at += fits;
        }
        if !done.is_null() {
            *done = fits as i32;
        }
        if fits == count { OK } else { 1 }
    }
}

unsafe extern "system" fn stream_seek(stream: Ptr, to: i64, from: i32, now: *mut i64) -> i32 {
    // SAFETY: as above.
    unsafe {
        let stream = &mut *(stream as *mut Stream);
        // From the start, from here, or from the end.
        let base = match from {
            0 => 0,
            1 => stream.at as i64,
            2 => stream.bytes.len() as i64,
            _ => return 1,
        };
        stream.at = (base + to).clamp(0, stream.bytes.len() as i64) as usize;
        if !now.is_null() {
            *now = stream.at as i64;
        }
    }
    OK
}

unsafe extern "system" fn stream_tell(stream: Ptr, now: *mut i64) -> i32 {
    if now.is_null() {
        return 1;
    }
    // SAFETY: as above; the place to write was checked.
    unsafe { *now = (*(stream as *const Stream)).at as i64 };
    OK
}

static STREAM_CALLS: StreamCalls = StreamCalls { unknown: Unknown { query: stream_query, add_ref: host_count, release: host_count }, read: stream_read, write: stream_write, seek: stream_seek, tell: stream_tell };

impl Stream {
    fn of(bytes: Vec<u8>) -> Stream {
        Stream { calls: &STREAM_CALLS, bytes, at: 0 }
    }
}

/// The window a plugin's screen is put in: closing it only hides it.
unsafe extern "system" fn window_proc(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
    // SAFETY: Windows' own calls, with what Windows handed over.
    unsafe {
        if message == WM_CLOSE {
            ShowWindow(window, SW_HIDE);
            return 0;
        }
        DefWindowProcW(window, message, wide, long)
    }
}

/// A plugin's controls half and its own screen, in a window of
/// Breakerbox's. Made, used and let go of on the thread that runs the
/// program's windows, and let go of before the `Plugin` it came from.
pub struct Controls {
    controller: Ptr,
    /// The sound half and the controls half as each other's listeners, where they were joined.
    joined: Option<(Ptr, Ptr)>,
    /// Whether the controls half is a thing of its own (and so started and stopped here).
    separate: bool,
    view: Ptr,
    window: HWND,
    handler: Box<Handler>,
    /// The screen's size, in dots.
    pub size: (i32, i32),
}

impl Controls {
    /// How many controls the plugin has.
    pub fn count(&self) -> i32 {
        // SAFETY: the controller is there for as long as `self` is.
        unsafe { (calls::<Controller>(self.controller).parameter_count)(self.controller) }
    }

    /// Each control: its number, its name, and where it starts (0 to 1).
    pub fn list(&self) -> Vec<(u32, String, f64)> {
        (0..self.count())
            .filter_map(|place| {
                // SAFETY: the plugin fills in a structure of the size and shape VST3 gives it.
                let info = unsafe {
                    let mut info: ParameterInfo = std::mem::zeroed();
                    ((calls::<Controller>(self.controller).parameter_info)(self.controller, place, &mut info as *mut ParameterInfo as Ptr) == OK).then_some(info)?
                };
                let end = info.title.iter().position(|letter| *letter == 0).unwrap_or(info.title.len());
                Some((info.id, String::from_utf16_lossy(&info.title[..end]), info.usual))
            })
            .collect()
    }

    /// The controls turned on the plugin's screen since the last look: which, and where to (0 to 1).
    pub fn turned(&self) -> Vec<(u32, f64)> {
        std::mem::take(&mut *self.handler.edits.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    /// The controls half's own settings (how its screen is set out, where it keeps any).
    pub fn state(&self) -> Vec<u8> {
        let mut stream = Stream::of(Vec::new());
        // SAFETY: the stream lives through the call.
        unsafe { (calls::<Controller>(self.controller).get_state)(self.controller, &mut stream as *mut Stream as Ptr) };
        stream.bytes
    }

    /// Gives the controls half its own settings back.
    pub fn set_state(&self, bytes: &[u8]) {
        let mut stream = Stream::of(bytes.to_vec());
        // SAFETY: as above.
        unsafe { (calls::<Controller>(self.controller).set_state)(self.controller, &mut stream as *mut Stream as Ptr) };
    }

    /// Shows the controls half the sound half's settings, so its screen says what the sound is doing.
    pub fn follow(&self, sound_state: &[u8]) {
        let mut stream = Stream::of(sound_state.to_vec());
        // SAFETY: as above.
        unsafe { (calls::<Controller>(self.controller).set_component_state)(self.controller, &mut stream as *mut Stream as Ptr) };
    }

    /// Puts the window over every other, without taking the keyboard.
    pub fn raise(&self) {
        // SAFETY: the window is ours.
        unsafe { SetWindowPos(self.window, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    }

    /// Shows the window again at `at`, in front, after it was closed.
    pub fn show(&self, at: (i32, i32)) {
        // SAFETY: the window is ours.
        unsafe {
            SetWindowPos(self.window, std::ptr::null_mut(), at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
            ShowWindow(self.window, SW_SHOW);
            SetForegroundWindow(self.window);
        }
    }

    /// Whether the window is still showing (closing it hides it).
    pub fn showing(&self) -> bool {
        // SAFETY: the window is ours.
        unsafe { IsWindowVisible(self.window) != 0 }
    }

    /// Lets Windows hand this thread's windows what is waiting for them.
    /// Only for a thread with no window loop of its own (a test).
    pub fn pump() {
        // SAFETY: Windows' own message calls for this thread.
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

impl Drop for Controls {
    fn drop(&mut self) {
        // SAFETY: each thing is let go of once, in the reverse of the order it was made in, and only if it was made.
        unsafe {
            if !self.view.is_null() {
                let view = calls::<View>(self.view);
                (view.removed)(self.view);
                (view.unknown.release)(self.view);
            }
            if !self.window.is_null() {
                DestroyWindow(self.window);
            }
            if let Some((sound, controls)) = self.joined.take() {
                (calls::<Connection>(sound).disconnect)(sound, controls);
                (calls::<Connection>(controls).disconnect)(controls, sound);
                (calls::<Connection>(sound).unknown.release)(sound);
                (calls::<Connection>(controls).unknown.release)(controls);
            }
            if !self.controller.is_null() {
                let controller = calls::<Controller>(self.controller);
                (controller.set_handler)(self.controller, std::ptr::null_mut());
                if self.separate {
                    (controller.terminate)(self.controller);
                }
                (controller.unknown.release)(self.controller);
            }
        }
    }
}

/// The table of calls a VST3 thing's first word points at.
unsafe fn calls<T>(thing: Ptr) -> &'static T {
    // SAFETY: by VST3's own rule a thing is a pointer to a pointer to its table of calls, which lives as long as the plugin's file is loaded.
    unsafe { &**(thing as *const *const T) }
}

/// What Breakerbox is to the plugin: a host that has a name and makes
/// nothing for it. It lives for the whole run, so counting who holds it
/// isn't needed.
#[repr(C)]
struct Host {
    calls: *const HostCalls,
}

#[repr(C)]
struct HostCalls {
    unknown: Unknown,
    name: unsafe extern "system" fn(Ptr, *mut [u16; 128]) -> i32,
    create: unsafe extern "system" fn(Ptr, *const [u8; 16], *const [u8; 16], *mut Ptr) -> i32,
}

// SAFETY: nothing in it ever changes.
unsafe impl Sync for Host {}
unsafe impl Sync for HostCalls {}

unsafe extern "system" fn host_query(host: Ptr, wanted: *const [u8; 16], out: *mut Ptr) -> i32 {
    // SAFETY: the plugin hands over a name to read and a place to write, as VST3 says it must.
    unsafe {
        if !out.is_null() && !wanted.is_null() && (*wanted == FUNKNOWN || *wanted == IHOST_APPLICATION) {
            *out = host;
            return OK;
        }
        if !out.is_null() {
            *out = std::ptr::null_mut();
        }
    }
    NO_INTERFACE
}

unsafe extern "system" fn host_count(_: Ptr) -> u32 {
    1
}

unsafe extern "system" fn host_name(_: Ptr, name: *mut [u16; 128]) -> i32 {
    if name.is_null() {
        return NOT_IMPLEMENTED;
    }
    // SAFETY: the plugin gives room for 128 letters.
    let name = unsafe { &mut *name };
    name.fill(0);
    for (place, letter) in "Breakerbox Hub".encode_utf16().enumerate() {
        name[place] = letter;
    }
    OK
}

unsafe extern "system" fn host_create(_: Ptr, _: *const [u8; 16], _: *const [u8; 16], out: *mut Ptr) -> i32 {
    if !out.is_null() {
        // SAFETY: a place to write, as above.
        unsafe { *out = std::ptr::null_mut() };
    }
    NOT_IMPLEMENTED
}

static HOST_CALLS: HostCalls = HostCalls { unknown: Unknown { query: host_query, add_ref: host_count, release: host_count }, name: host_name, create: host_create };
static HOST: Host = Host { calls: &HOST_CALLS };

/// A plugin's sound half, loaded and ready for sound at one rate. Made,
/// used and let go of on one thread.
pub struct Plugin {
    library: HMODULE,
    factory: Ptr,
    component: Ptr,
    processor: Ptr,
    /// How many ways in and out it has; sound goes through the first of each.
    inputs: usize,
    outputs: usize,
    pub name: String,
    running: bool,
    /// The part sound goes through. It is taken away before the plugin is let go of.
    lent: Sound,
}

/// What it takes to run sound through a plugin.
struct Part {
    processor: Ptr,
    inputs: usize,
    outputs: usize,
    name: String,
    most_frames: usize,
    /// Rows for one round: left and right going in, and coming out.
    rows: [Vec<f32>; 4],
}

// SAFETY: VST3 has a plugin's sound worked on from a thread other than
// the one it was made on; a `Part` is only ever reached through
// `Sound`'s lock, by one thread at a time, and is taken away under that
// lock before the plugin is let go of.
unsafe impl Send for Part {}

/// A plugin's sound half, for the thread the sound is on. The plugin
/// itself stays on the thread that loaded it; once that lets go of the
/// plugin, sound given here comes back as it went in.
#[derive(Clone, Default)]
pub struct Sound(Arc<Mutex<Option<Part>>>);

impl Sound {
    /// Runs sound through the plugin where it lies (left, right, left,
    /// right), first telling it of controls that were turned.
    pub fn run_with(&self, sound: &mut [f32], turned: &[(u32, f64)]) -> Result<(), String> {
        match self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).as_mut() {
            Some(part) => part.run_with(sound, turned),
            None => Ok(()),
        }
    }
}

/// The file itself: a `.vst3` is either the file, or a folder with the
/// file inside it for each kind of PC.
fn file_of(path: &Path) -> PathBuf {
    if path.is_dir() {
        let name = path.file_name().map(PathBuf::from).unwrap_or_default();
        return path.join("Contents").join("x86_64-win").join(name);
    }
    path.to_path_buf()
}

fn text_of(bytes: &[u8]) -> String {
    String::from_utf8_lossy(&bytes[..bytes.iter().position(|byte| *byte == 0).unwrap_or(bytes.len())]).into_owned()
}

impl Plugin {
    /// Loads the first sound effect in the file and readies it for
    /// stereo sound at `rate`, at most `most_frames` at a time. `Err`
    /// says in plain words which step failed.
    pub fn load(path: &Path, rate: f64, most_frames: usize) -> Result<Plugin, String> {
        let file = file_of(path);
        let wide: Vec<u16> = file.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: the calls are VST3's, in the order its documents give;
        // each thing handed back is checked before it is used, and
        // whatever was made is let go of by `Drop` if a later step fails.
        unsafe {
            let library = LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH);
            if library.is_null() {
                return Err(format!("{} couldn't be loaded.", file.display()));
            }
            let mut plugin = Plugin { library, factory: std::ptr::null_mut(), component: std::ptr::null_mut(), processor: std::ptr::null_mut(), inputs: 0, outputs: 0, name: String::new(), running: false, lent: Sound::default() };
            if let Some(start) = GetProcAddress(library, c"InitDll".as_ptr().cast()) {
                let start: unsafe extern "system" fn() -> u8 = std::mem::transmute(start);
                start();
            }
            let get: unsafe extern "system" fn() -> Ptr = std::mem::transmute(GetProcAddress(library, c"GetPluginFactory".as_ptr().cast()).ok_or("The file isn't a VST3 plugin.")?);
            let factory = get();
            if factory.is_null() {
                return Err("The plugin gave no list of what it can make.".to_string());
            }
            let made = calls::<Factory>(factory);
            let mut found = None;
            for place in 0..(made.count)(factory) {
                let mut class: ClassInfo = std::mem::zeroed();
                if (made.class)(factory, place, &mut class) == OK && text_of(&class.category) == "Audio Module Class" {
                    found = Some(class);
                    break;
                }
            }
            plugin.factory = factory;
            let Some(class) = found else {
                return Err("The file has no sound effect in it.".to_string());
            };
            plugin.name = text_of(&class.name);
            let created = (made.create)(factory, &class.cid, &ICOMPONENT, &mut plugin.component);
            if created != OK || plugin.component.is_null() {
                plugin.component = std::ptr::null_mut();
                return Err(format!("{} couldn't be made ({created:#x}).", plugin.name));
            }
            let component = calls::<Component>(plugin.component);
            let host = &HOST as *const Host as Ptr;
            match (component.initialize)(plugin.component, host) {
                OK => {}
                wrong => return Err(format!("{} wouldn't start ({wrong:#x}).", plugin.name)),
            }
            if (component.unknown.query)(plugin.component, &IAUDIO_PROCESSOR, &mut plugin.processor) != OK || plugin.processor.is_null() {
                plugin.processor = std::ptr::null_mut();
                return Err(format!("{} takes no sound.", plugin.name));
            }
            let processor = calls::<Processor>(plugin.processor);
            plugin.inputs = (component.bus_count)(plugin.component, AUDIO, INPUT).max(0) as usize;
            plugin.outputs = (component.bus_count)(plugin.component, AUDIO, OUTPUT).max(0) as usize;
            if plugin.inputs == 0 || plugin.outputs == 0 {
                return Err(format!("{} has no way in or no way out for sound.", plugin.name));
            }
            // Stereo through the first way in and out; nothing through any other.
            let mut ins = vec![0u64; plugin.inputs];
            let mut outs = vec![0u64; plugin.outputs];
            (ins[0], outs[0]) = (STEREO, STEREO);
            (processor.set_arrangements)(plugin.processor, ins.as_mut_ptr(), ins.len() as i32, outs.as_mut_ptr(), outs.len() as i32);
            for (direction, count) in [(INPUT, plugin.inputs), (OUTPUT, plugin.outputs)] {
                let mut info: BusInfo = std::mem::zeroed();
                if (component.bus_info)(plugin.component, AUDIO, direction, 0, &mut info) != OK || info.channels != 2 {
                    return Err(format!("{} doesn't take stereo sound.", plugin.name));
                }
                for bus in 0..count {
                    (component.activate_bus)(plugin.component, AUDIO, direction, bus as i32, u8::from(bus == 0));
                }
            }
            let mut setup = ProcessSetup { mode: 0, sample_size: 0, most_frames: most_frames as i32, rate };
            match (processor.setup)(plugin.processor, &mut setup) {
                OK => {}
                wrong => return Err(format!("{} wouldn't take sound at this rate ({wrong:#x}).", plugin.name)),
            }
            match (component.set_active)(plugin.component, 1) {
                OK => {}
                wrong => return Err(format!("{} wouldn't switch on ({wrong:#x}).", plugin.name)),
            }
            // Some plugins answer "not implemented" here and work all the same.
            (processor.set_processing)(plugin.processor, 1);
            plugin.running = true;
            let part = Part { processor: plugin.processor, inputs: plugin.inputs, outputs: plugin.outputs, name: plugin.name.clone(), most_frames, rows: std::array::from_fn(|_| vec![0.0; most_frames]) };
            *plugin.lent.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(part);
            Ok(plugin)
        }
    }

    /// Makes the plugin's controls half, joins it to the sound half, and
    /// puts the plugin's own screen in a window at `at` (in dots, on the
    /// whole desktop). The window is shown without taking the keyboard.
    pub fn controls(&mut self, at: (i32, i32)) -> Result<Controls, String> {
        let mut controls = Controls { controller: std::ptr::null_mut(), joined: None, separate: false, view: std::ptr::null_mut(), window: std::ptr::null_mut(), handler: Box::new(Handler { calls: &HANDLER_CALLS, edits: Arc::default() }), size: (0, 0) };
        // SAFETY: VST3's calls in the order its documents give; whatever was made is let go of by `Controls`' own `Drop` if a later step fails.
        unsafe {
            let component = calls::<Component>(self.component);
            let mut class = [0u8; 16];
            let own = (component.controller_class)(self.component, &mut class) == OK && class != [0u8; 16];
            if own {
                let made = (calls::<Factory>(self.factory).create)(self.factory, &class, &IEDIT_CONTROLLER, &mut controls.controller);
                if made != OK || controls.controller.is_null() {
                    controls.controller = std::ptr::null_mut();
                    return Err(format!("{}'s controls couldn't be made ({made:#x}).", self.name));
                }
                controls.separate = true;
                match (calls::<Controller>(controls.controller).initialize)(controls.controller, &HOST as *const Host as Ptr) {
                    OK => {}
                    wrong => return Err(format!("{}'s controls wouldn't start ({wrong:#x}).", self.name)),
                }
            } else if (component.unknown.query)(self.component, &IEDIT_CONTROLLER, &mut controls.controller) != OK || controls.controller.is_null() {
                controls.controller = std::ptr::null_mut();
                return Err(format!("{} has no controls of its own.", self.name));
            }
            let controller = calls::<Controller>(controls.controller);
            // The controls start from what the sound half has.
            controls.follow(&self.state());
            (controller.set_handler)(controls.controller, &*controls.handler as *const Handler as Ptr);
            // The two halves as each other's listeners, where both can be.
            if controls.separate {
                let (mut sound, mut other) = (std::ptr::null_mut(), std::ptr::null_mut());
                let has_sound = (component.unknown.query)(self.component, &ICONNECTION_POINT, &mut sound) == OK && !sound.is_null();
                let has_other = (controller.unknown.query)(controls.controller, &ICONNECTION_POINT, &mut other) == OK && !other.is_null();
                if has_sound && has_other {
                    (calls::<Connection>(sound).connect)(sound, other);
                    (calls::<Connection>(other).connect)(other, sound);
                    controls.joined = Some((sound, other));
                } else {
                    if has_sound {
                        (calls::<Connection>(sound).unknown.release)(sound);
                    }
                    if has_other {
                        (calls::<Connection>(other).unknown.release)(other);
                    }
                }
            }
            controls.view = (controller.create_view)(controls.controller, c"editor".as_ptr().cast());
            if controls.view.is_null() {
                return Err(format!("{} has no screen of its own.", self.name));
            }
            let view = calls::<View>(controls.view);
            if (view.supported)(controls.view, c"HWND".as_ptr().cast()) != OK {
                return Err(format!("{}'s screen can't be shown in a Windows window.", self.name));
            }
            let mut size = ViewRect::default();
            (view.get_size)(controls.view, &mut size);
            controls.size = ((size.right - size.left).clamp(100, 4000), (size.bottom - size.top).clamp(60, 3000));
            let class_name: Vec<u16> = "BreakerboxPluginWindow".encode_utf16().chain(std::iter::once(0)).collect();
            let mut class: WNDCLASSW = std::mem::zeroed();
            class.lpfnWndProc = Some(window_proc);
            class.lpszClassName = class_name.as_ptr();
            // (Asked for again each time: Windows says no the second time, which is fine.)
            RegisterClassW(&class);
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let mut outer = RECT { left: 0, top: 0, right: controls.size.0, bottom: controls.size.1 };
            AdjustWindowRectEx(&mut outer, style, 0, 0);
            let title: Vec<u16> = self.name.encode_utf16().chain(std::iter::once(0)).collect();
            controls.window = CreateWindowExW(0, class_name.as_ptr(), title.as_ptr(), style, at.0, at.1, outer.right - outer.left, outer.bottom - outer.top, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            if controls.window.is_null() {
                return Err("A window for the plugin couldn't be made.".to_string());
            }
            match (view.attached)(controls.view, controls.window, c"HWND".as_ptr().cast()) {
                OK => {}
                wrong => return Err(format!("{}'s screen wouldn't open ({wrong:#x}).", self.name)),
            }
            ShowWindow(controls.window, SW_SHOWNOACTIVATE);
        }
        Ok(controls)
    }

    /// The sound half's settings, as the plugin writes them: kept, and given back with `set_state`.
    pub fn state(&self) -> Vec<u8> {
        let mut stream = Stream::of(Vec::new());
        // SAFETY: the stream lives through the call.
        unsafe { (calls::<Component>(self.component).get_state)(self.component, &mut stream as *mut Stream as Ptr) };
        stream.bytes
    }

    /// Gives the sound half settings it wrote before. False when it won't take them.
    pub fn set_state(&mut self, bytes: &[u8]) -> bool {
        let mut stream = Stream::of(bytes.to_vec());
        // SAFETY: as above.
        unsafe { (calls::<Component>(self.component).set_state)(self.component, &mut stream as *mut Stream as Ptr) == OK }
    }

    /// How many frames late the sound comes out.
    pub fn latency(&self) -> u32 {
        // SAFETY: the processor is there for as long as `self` is.
        unsafe { (calls::<Processor>(self.processor).latency)(self.processor) }
    }

    /// Runs sound through the plugin where it lies: left, right, left,
    /// right. More than the plugin was readied for is done in parts.
    pub fn run(&mut self, sound: &mut [f32]) -> Result<(), String> {
        self.run_with(sound, &[])
    }

    /// The same, first telling the sound half of controls that were
    /// turned: which, and where to (0 to 1). The last word on a control wins.
    pub fn run_with(&mut self, sound: &mut [f32], turned: &[(u32, f64)]) -> Result<(), String> {
        self.lent.run_with(sound, turned)
    }

    /// The sound half, for another thread to run sound through.
    pub fn sound(&self) -> Sound {
        self.lent.clone()
    }
}

impl Part {
    fn run_with(&mut self, sound: &mut [f32], turned: &[(u32, f64)]) -> Result<(), String> {
        let mut changes = Changes { calls: &CHANGES_CALLS, queues: Vec::new() };
        for (control, value) in turned {
            match changes.queues.iter_mut().find(|queue| queue.control == *control) {
                Some(queue) => queue.value = value.clamp(0.0, 1.0),
                None => changes.queues.push(Queue { calls: &QUEUE_CALLS, control: *control, value: value.clamp(0.0, 1.0) }),
            }
        }
        let mut told = changes.queues.is_empty();
        for part in sound.chunks_mut(self.most_frames * 2) {
            let frames = part.len() / 2;
            for frame in 0..frames {
                (self.rows[0][frame], self.rows[1][frame]) = (part[frame * 2], part[frame * 2 + 1]);
            }
            let [left_in, right_in, left_out, right_out] = &mut self.rows;
            let mut into = [left_in.as_mut_ptr(), right_in.as_mut_ptr()];
            let mut out_of = [left_out.as_mut_ptr(), right_out.as_mut_ptr()];
            let quiet = |count: usize| -> Vec<AudioBus> { (0..count).map(|_| AudioBus { channels: 0, silent: 0, buffers: std::ptr::null_mut() }).collect() };
            let (mut ins, mut outs) = (quiet(self.inputs), quiet(self.outputs));
            ins[0] = AudioBus { channels: 2, silent: 0, buffers: into.as_mut_ptr() };
            outs[0] = AudioBus { channels: 2, silent: 0, buffers: out_of.as_mut_ptr() };
            let mut data = ProcessData {
                mode: 0,
                sample_size: 0,
                frames: frames as i32,
                inputs_count: ins.len() as i32,
                outputs_count: outs.len() as i32,
                inputs: ins.as_mut_ptr(),
                outputs: outs.as_mut_ptr(),
                // Told once, with the first part of the sound.
                changes_in: if std::mem::replace(&mut told, true) { std::ptr::null_mut() } else { &mut changes as *mut Changes as Ptr },
                changes_out: std::ptr::null_mut(),
                events_in: std::ptr::null_mut(),
                events_out: std::ptr::null_mut(),
                context: std::ptr::null_mut(),
            };
            // SAFETY: every row is `most_frames` long and `frames` is no more; the lists live through the call.
            let done = unsafe { (calls::<Processor>(self.processor).process)(self.processor, &mut data) };
            if done != OK {
                return Err(format!("{} stopped working on the sound ({done:#x}).", self.name));
            }
            for frame in 0..frames {
                (part[frame * 2], part[frame * 2 + 1]) = (self.rows[2][frame], self.rows[3][frame]);
            }
        }
        Ok(())
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        // SAFETY: each thing is switched off and let go of once, in the
        // reverse of the order it was made in, and only if it was made.
        // First no more sound: this waits for a round that is under way.
        self.lent.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
        unsafe {
            if !self.processor.is_null() {
                let processor = calls::<Processor>(self.processor);
                if self.running {
                    (processor.set_processing)(self.processor, 0);
                }
                (processor.unknown.release)(self.processor);
            }
            if !self.component.is_null() {
                let component = calls::<Component>(self.component);
                if self.running {
                    (component.set_active)(self.component, 0);
                }
                (component.terminate)(self.component);
                (component.unknown.release)(self.component);
            }
            if !self.factory.is_null() {
                (calls::<Factory>(self.factory).unknown.release)(self.factory);
            }
            if let Some(stop) = GetProcAddress(self.library, c"ExitDll".as_ptr().cast()) {
                let stop: unsafe extern "system" fn() -> u8 = std::mem::transmute(stop);
                stop();
            }
            FreeLibrary(self.library);
        }
    }
}
