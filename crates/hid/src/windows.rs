//! The Windows side: the list of HID devices, and one opened device.

use crate::path_matches;
use breakerbox_link::{Transport, TransportError};
use std::collections::BTreeMap;
use std::sync::Mutex;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    GUID_DEVINTERFACE_HID, HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_VALUE_CAPS, HidD_FlushQueue, HidD_FreePreparsedData, HidD_GetAttributes, HidD_GetFeature, HidD_GetInputReport,
    HidD_GetManufacturerString, HidD_GetPreparsedData, HidD_GetProductString, HidD_SetFeature, HidP_Feature, HidP_GetCaps, HidP_GetSpecificValueCaps, HidP_GetUsageValue, HidP_GetUsages, HidP_GetValueCaps, HidP_Input, HidP_MaxUsageListLength,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_DEVICE_NOT_CONNECTED, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResultEx, OVERLAPPED};
use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenMutexW, ReleaseMutex, WaitForSingleObject};

/// How long the hub gets to take a message or give an answer.
const LIMIT_MS: u32 = 500;
/// How long to wait for a turn when another tool is at the device.
const TURN_MS: u32 = 2_000;
/// The lock that tools reading Corsair devices take turns through.
const SHARED_LOCK: &str = "Global\\CorsairLinkReadWriteGuardMutex";
/// The right to wait on a lock someone else made.
const SYNCHRONIZE: u32 = 0x0010_0000;
/// Windows' way of saying a device was understood (HidP_GetCaps).
const HIDP_STATUS_SUCCESS: i32 = 0x0011_0000;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The device path of one USB interface's HID device, from Windows' own
/// list of what is plugged in. Opens nothing and sends nothing.
pub fn find(vid: u16, pid: u16, interface: u8) -> Option<String> {
    paths(|path| path_matches(path, vid, pid, interface), true).into_iter().next()
}

/// The device paths of every HID device of this maker and product:
/// each interface and each of its parts has one of its own. Opens
/// nothing and sends nothing.
pub fn find_all(vid: u16, pid: u16) -> Vec<String> {
    let wanted = format!("vid_{vid:04x}&pid_{pid:04x}");
    paths(|path| path.to_lowercase().contains(&wanted), false)
}

/// The paths in Windows' list of present HID devices that `wanted` says
/// yes to; only the first when `first` is set.
fn paths(wanted: impl Fn(&str) -> bool, first: bool) -> Vec<String> {
    paths_of(&GUID_DEVINTERFACE_HID, wanted, first)
}

/// Whether a camera is plugged in or built in. From the same kind of
/// list: no camera is opened. A webcam a phone's app added with a driver of
/// its own counts; ones made of software alone (Breakerbox Camera is one) don't.
pub fn camera_plugged() -> bool {
    /// Windows' class for cameras (KSCATEGORY_VIDEO_CAMERA).
    const CAMERAS: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0xE5323777_F976_4F5B_9B55_B94699C46E44);
    let real = |path: &str| {
        !path.to_lowercase().contains("swd#")
    };
    !paths_of(&CAMERAS, real, true).is_empty()
}

fn paths_of(class: &windows_sys::core::GUID, wanted: impl Fn(&str) -> bool, first: bool) -> Vec<String> {
    // SAFETY: asks for the list of present HID devices; the class id is a
    // constant and the other pointers may be null.
    let set = unsafe { SetupDiGetClassDevsW(class, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) };
    if set as isize == INVALID_HANDLE_VALUE as isize {
        return Vec::new();
    }
    let mut found = Vec::new();
    for index in 0.. {
        // SAFETY: an all-zero struct with its size set is what the call
        // fills in; `set` is the live list from above.
        let mut entry: SP_DEVICE_INTERFACE_DATA = unsafe { std::mem::zeroed() };
        entry.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
        if unsafe { SetupDiEnumDeviceInterfaces(set, std::ptr::null(), class, index, &mut entry) } == 0 {
            break;
        }
        // First how much room the path needs, then the path. The room is
        // made of u32s so the struct at its start sits where it should.
        let mut needed = 0u32;
        // SAFETY: with no buffer the call only reports the size needed.
        unsafe { SetupDiGetDeviceInterfaceDetailW(set, &entry, std::ptr::null_mut(), 0, &mut needed, std::ptr::null_mut()) };
        if needed < 8 {
            continue;
        }
        let mut room = vec![0u32; (needed as usize).div_ceil(4)];
        let detail = room.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        // SAFETY: `room` is at least `needed` bytes and outlives the call;
        // the struct's size field is set as Windows asks.
        let got = unsafe {
            (*detail).cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            SetupDiGetDeviceInterfaceDetailW(set, &entry, detail, needed, std::ptr::null_mut(), std::ptr::null_mut())
        };
        if got == 0 {
            continue;
        }
        // The path follows the four-byte size, as 16-bit characters up to
        // a zero.
        let bytes = room.len() * 4;
        // SAFETY: reads only inside `room`, from byte 4 to its end.
        let characters = unsafe { std::slice::from_raw_parts(room.as_ptr().cast::<u8>().add(4).cast::<u16>(), (bytes - 4) / 2) };
        let end = characters.iter().position(|&c| c == 0).unwrap_or(characters.len());
        let path = String::from_utf16_lossy(&characters[..end]);
        if wanted(&path) {
            found.push(path);
            if first {
                break;
            }
        }
    }
    // SAFETY: `set` came from SetupDiGetClassDevsW and isn't used again.
    unsafe { SetupDiDestroyDeviceInfoList(set) };
    found
}

/// One HID device of Windows' list, as Windows describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub path: String,
    pub vid: u16,
    pub pid: u16,
    /// What it says it is for.
    pub usage_page: u16,
    pub usage: u16,
    /// How long its reports are, each with its leading byte: in, out, feature.
    pub input: usize,
    pub output: usize,
    pub feature: usize,
    /// For a lit device of the standard kind: each of its feature
    /// reports' parts, by usage, and the report's number.
    pub parts: Vec<(u16, u8)>,
    /// The name it gives itself, and its maker's.
    pub name: String,
    pub maker: String,
}

/// Every HID device Windows has, with what it is. Each is opened without
/// the right to read or write, so nothing it does is disturbed and
/// nothing is sent to it but the question for its name, once: this list
/// is gone through every few seconds, and a device isn't bothered with the
/// same question again until it has been unplugged.
pub fn list() -> Vec<Listed> {
    static KNOWN: Mutex<BTreeMap<String, (Listed, u8)>> = Mutex::new(BTreeMap::new());
    let here = paths(|_| true, false);
    let mut known = KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    known.retain(|path, _| here.contains(path));
    here.into_iter()
        .filter_map(|path| {
            /// One that gives no name (it may only just be plugged in) is asked this often.
            const TRIES: u8 = 3;
            let asked = known.get(&path).map_or(0, |(_, asked)| *asked);
            if let Some((one, _)) = known.get(&path).filter(|(one, asked)| !one.name.is_empty() || *asked >= TRIES) {
                return Some(one.clone());
            }
            let one = described(&path)?;
            known.insert(path, (one.clone(), asked + 1));
            Some(one)
        })
        .collect()
}

fn described(path: &str) -> Option<Listed> {
    let wide_path = wide(path);
    // SAFETY: a zero-ended path; no rights asked for, no security attributes or template.
    let device = unsafe { CreateFileW(wide_path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut()) };
    if device == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: `device` is open until the end; every buffer is ours and passed with its size; the parsed data is freed.
    let described = unsafe {
        let mut ids: HIDD_ATTRIBUTES = std::mem::zeroed();
        ids.Size = std::mem::size_of::<HIDD_ATTRIBUTES>() as u32;
        let mut parsed = 0isize;
        if HidD_GetAttributes(device, &mut ids) == 0 || HidD_GetPreparsedData(device, &mut parsed) == 0 {
            None
        } else {
            let mut sizes: HIDP_CAPS = std::mem::zeroed();
            let understood = HidP_GetCaps(parsed, &mut sizes) == HIDP_STATUS_SUCCESS;
            let mut parts = Vec::new();
            if understood && sizes.UsagePage == 0x59 && sizes.NumberFeatureValueCaps > 0 {
                let mut count = sizes.NumberFeatureValueCaps;
                let mut values: Vec<HIDP_VALUE_CAPS> = vec![std::mem::zeroed(); usize::from(count)];
                if HidP_GetValueCaps(HidP_Feature, values.as_mut_ptr(), &mut count, parsed) == HIDP_STATUS_SUCCESS {
                    parts = values.iter().take(usize::from(count)).map(|value| (value.LinkUsage, value.ReportID)).collect();
                    parts.dedup();
                }
            }
            HidD_FreePreparsedData(parsed);
            let text = |ask: unsafe extern "system" fn(HANDLE, *mut core::ffi::c_void, u32) -> u8| {
                let mut text = [0u16; 126];
                let there = ask(device, text.as_mut_ptr().cast(), std::mem::size_of_val(&text) as u32) != 0;
                let end = text.iter().position(|&letter| letter == 0).unwrap_or(text.len());
                if there { String::from_utf16_lossy(&text[..end]) } else { String::new() }
            };
            understood.then(|| Listed {
                path: path.to_string(),
                vid: ids.VendorID,
                pid: ids.ProductID,
                usage_page: sizes.UsagePage,
                usage: sizes.Usage,
                input: sizes.InputReportByteLength.into(),
                output: sizes.OutputReportByteLength.into(),
                feature: sizes.FeatureReportByteLength.into(),
                parts,
                name: text(HidD_GetProductString),
                maker: text(HidD_GetManufacturerString),
            })
        }
    };
    // SAFETY: ours to close.
    unsafe { CloseHandle(device) };
    described
}

/// One opened HID device. Closing it changes nothing on the device.
pub struct HidDevice {
    device: HANDLE,
    /// Signalled by Windows when a write or a read has finished.
    done: HANDLE,
    /// The lock shared with other tools, when it could be had.
    turn: HANDLE,
    /// The sizes Windows gives for this device's messages, each with one
    /// byte in front that isn't part of the message.
    pub write_size: usize,
    pub read_size: usize,
    pub feature_size: usize,
}

// SAFETY: the handles are plain numbers that Windows lets any thread use;
// the device is used by one thread at a time (`&mut self`).
unsafe impl Send for HidDevice {}

impl HidDevice {
    /// Opens the device at a path from `find`. Sends it nothing.
    pub fn open(path: &str) -> Result<HidDevice, TransportError> {
        let device = HidDevice::open_any(path)?;
        if device.write_size < 2 || device.read_size < 2 {
            return Err(TransportError::Other("Windows couldn't say how this device's messages are laid out".to_string()));
        }
        Ok(device)
    }

    /// The same for a device that may be spoken to by feature reports alone.
    pub fn open_any(path: &str) -> Result<HidDevice, TransportError> {
        HidDevice::open_with(path, GENERIC_READ | GENERIC_WRITE)
    }

    /// For a keyboard's or mouse's own part, which Windows lets nobody
    /// else read or write: its feature reports can still be used.
    pub fn open_beside_windows(path: &str) -> Result<HidDevice, TransportError> {
        HidDevice::open_with(path, 0)
    }

    fn open_with(path: &str, rights: u32) -> Result<HidDevice, TransportError> {
        let wide_path = wide(path);
        // SAFETY: a zero-ended path; no security attributes or template.
        let device = unsafe {
            CreateFileW(
                wide_path.as_ptr(),
                rights,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                std::ptr::null_mut(),
            )
        };
        if device == INVALID_HANDLE_VALUE {
            return Err(last_error("open the device"));
        }
        // How long its messages are.
        let mut sizes: HIDP_CAPS = unsafe { std::mem::zeroed() };
        let mut parsed = 0isize;
        // SAFETY: `device` is open; the parsed data is freed right after.
        let understood = unsafe {
            if HidD_GetPreparsedData(device, &mut parsed) == 0 {
                false
            } else {
                let status = HidP_GetCaps(parsed, &mut sizes);
                HidD_FreePreparsedData(parsed);
                status == HIDP_STATUS_SUCCESS
            }
        };
        if !understood {
            // SAFETY: ours to close.
            unsafe { CloseHandle(device) };
            return Err(TransportError::Other("Windows couldn't say how this device's messages are laid out".to_string()));
        }
        // SAFETY: a manual-reset event nobody else can see.
        let done = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        let name = wide(SHARED_LOCK);
        // SAFETY: a zero-ended name. Made if nobody has made it, opened
        // if another tool made it in a way that doesn't let us make it.
        let turn = unsafe {
            let made = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
            if made.is_null() { OpenMutexW(SYNCHRONIZE, 0, name.as_ptr()) } else { made }
        };
        Ok(HidDevice {
            device,
            done,
            turn,
            write_size: sizes.OutputReportByteLength as usize,
            read_size: sizes.InputReportByteLength as usize,
            feature_size: sizes.FeatureReportByteLength as usize,
        })
    }

    /// Sends a feature report, its number first, padded to the size this device's have.
    pub fn set_feature(&mut self, report: &[u8]) -> Result<(), TransportError> {
        let mut out = vec![0u8; self.feature_size.max(report.len())];
        out[..report.len()].copy_from_slice(report);
        // SAFETY: `device` is open; the buffer is ours and passed with its size.
        if unsafe { HidD_SetFeature(self.device, out.as_ptr().cast(), out.len() as u32) } == 0 { Err(last_error("send to the device")) } else { Ok(()) }
    }

    /// Asks for feature report `number`: at least `size` bytes, its number first.
    pub fn get_feature(&mut self, number: u8, size: usize) -> Result<Vec<u8>, TransportError> {
        let mut report = vec![0u8; self.feature_size.max(size)];
        report[0] = number;
        // SAFETY: `device` is open; the buffer is ours and passed with its size.
        if unsafe { HidD_GetFeature(self.device, report.as_mut_ptr().cast(), report.len() as u32) } == 0 { Err(last_error("read from the device")) } else { Ok(report) }
    }

    /// Asks for what the device last said as report `number`, instead of waiting for it to speak.
    pub fn get_input(&mut self, number: u8, size: usize) -> Result<Vec<u8>, TransportError> {
        let mut report = vec![0u8; size];
        report[0] = number;
        // SAFETY: `device` is open; the buffer is ours and passed with its size.
        if unsafe { HidD_GetInputReport(self.device, report.as_mut_ptr().cast(), report.len() as u32) } == 0 { Err(last_error("read from the device")) } else { Ok(report) }
    }

    /// Sends one report as it is, its leading byte included, padded to
    /// the size this device's reports have.
    pub fn write_report(&mut self, report: &[u8]) -> Result<(), TransportError> {
        let mut out = vec![0u8; self.write_size];
        let fits = report.len().min(out.len());
        out[..fits].copy_from_slice(&report[..fits]);
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = self.done;
        // SAFETY: `out` and `overlapped` live until `finish` returns.
        let started = unsafe { WriteFile(self.device, out.as_ptr(), out.len() as u32, std::ptr::null_mut(), &mut overlapped) };
        self.finish(started, &mut overlapped, "send to the device").map(|_| ())
    }

    /// Forgets what it said and nobody read.
    pub fn flush(&mut self) {
        // SAFETY: `device` is open.
        unsafe { HidD_FlushQueue(self.device) };
    }

    /// The next report the device sends, its leading byte included.
    /// `NoAnswer` when none comes within the limit.
    pub fn read_report(&mut self) -> Result<Vec<u8>, TransportError> {
        let mut report = vec![0u8; self.read_size];
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = self.done;
        // SAFETY: `report` and `overlapped` live until `finish` returns.
        let started = unsafe { ReadFile(self.device, report.as_mut_ptr(), report.len() as u32, std::ptr::null_mut(), &mut overlapped) };
        let read = self.finish(started, &mut overlapped, "read from the device")?;
        report.truncate(read);
        Ok(report)
    }

    /// Waits for the write or read just started, up to the limit.
    fn finish(&mut self, started: i32, overlapped: &mut OVERLAPPED, doing: &str) -> Result<usize, TransportError> {
        // SAFETY: `overlapped` is the one the operation was started with
        // and lives until this returns; a timed-out operation is called
        // off and waited for before its buffer goes away.
        unsafe {
            if started == 0 && GetLastError() != ERROR_IO_PENDING {
                return Err(last_error(doing));
            }
            let mut moved = 0u32;
            if GetOverlappedResultEx(self.device, overlapped, &mut moved, LIMIT_MS, 0) != 0 {
                return Ok(moved as usize);
            }
            let why = GetLastError();
            CancelIoEx(self.device, overlapped);
            // One that finished in the very moment it was called off still counts: a
            // button let go just then would otherwise never be heard of.
            if GetOverlappedResultEx(self.device, overlapped, &mut moved, u32::MAX, 0) != 0 && moved > 0 {
                return Ok(moved as usize);
            }
            Err(if why == ERROR_DEVICE_NOT_CONNECTED { TransportError::Gone } else { TransportError::NoAnswer })
        }
    }
}

fn last_error(doing: &str) -> TransportError {
    // SAFETY: reads this thread's last error number.
    let code = unsafe { GetLastError() };
    if code == ERROR_DEVICE_NOT_CONNECTED {
        TransportError::Gone
    } else {
        TransportError::Other(format!("couldn't {doing} (Windows error {code})"))
    }
}

impl Transport for HidDevice {
    /// One message out, one answer back. The message is given with its
    /// leading byte; the answer comes back without it, as the hub's
    /// layout is written down.
    fn exchange(&mut self, packet: &[u8]) -> Result<Vec<u8>, TransportError> {
        let mut out = vec![0u8; self.write_size];
        let fits = packet.len().min(out.len());
        out[..fits].copy_from_slice(&packet[..fits]);
        // Anything the device said before now isn't an answer to this.
        // SAFETY: `device` is open.
        unsafe { HidD_FlushQueue(self.device) };

        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = self.done;
        // SAFETY: `out` and `overlapped` live until `finish` returns.
        let started = unsafe { WriteFile(self.device, out.as_ptr(), out.len() as u32, std::ptr::null_mut(), &mut overlapped) };
        self.finish(started, &mut overlapped, "send to the device")?;

        let mut answer = vec![0u8; self.read_size];
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = self.done;
        // SAFETY: `answer` and `overlapped` live until `finish` returns.
        let started = unsafe { ReadFile(self.device, answer.as_mut_ptr(), answer.len() as u32, std::ptr::null_mut(), &mut overlapped) };
        let read = self.finish(started, &mut overlapped, "read from the device")?;
        answer.truncate(read.max(1));
        Ok(answer.split_off(1))
    }

    fn lock(&mut self) -> Result<(), TransportError> {
        if self.turn.is_null() {
            // The lock couldn't be had at all: nobody to take turns with.
            return Ok(());
        }
        // SAFETY: `turn` is a live lock handle.
        match unsafe { WaitForSingleObject(self.turn, TURN_MS) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(()),
            _ => Err(TransportError::NoAnswer),
        }
    }

    fn unlock(&mut self) {
        if !self.turn.is_null() {
            // SAFETY: released by the thread that took it.
            unsafe { ReleaseMutex(self.turn) };
        }
    }
}

impl Drop for HidDevice {
    fn drop(&mut self) {
        // SAFETY: each handle is ours and isn't used again.
        unsafe {
            CloseHandle(self.device);
            if !self.done.is_null() {
                CloseHandle(self.done);
            }
            if !self.turn.is_null() {
                CloseHandle(self.turn);
            }
        }
    }
}

/// The numbers of the buttons held, and which way the arrows point.
pub type Pressed = (Vec<u16>, Option<u8>);

/// A plain game controller, joystick or switch box: which of its numbered
/// buttons are held, as Windows reads them out of what it sends.
pub struct Buttons {
    device: HidDevice,
    parsed: isize,
    /// The number its cross of arrows calls "up", where it has one.
    up: Option<i32>,
    most: u32,
}

// SAFETY: as for `HidDevice`; the parsed data is Windows' own copy, only read.
unsafe impl Send for Buttons {}

impl Buttons {
    pub fn open(path: &str) -> Result<Buttons, TransportError> {
        let device = HidDevice::open_any(path)?;
        let mut parsed = 0isize;
        // SAFETY: `device` is open; the parsed data is freed when this is dropped.
        let (up, most) = unsafe {
            if HidD_GetPreparsedData(device.device, &mut parsed) == 0 {
                return Err(last_error("read what the device has"));
            }
            let mut arrows: HIDP_VALUE_CAPS = std::mem::zeroed();
            let mut count = 1u16;
            let has = HidP_GetSpecificValueCaps(HidP_Input, 1, 0, 0x39, &mut arrows, &mut count, parsed) == HIDP_STATUS_SUCCESS && count > 0;
            (has.then_some(arrows.LogicalMin), HidP_MaxUsageListLength(HidP_Input, 9, parsed))
        };
        Ok(Buttons { device, parsed, up, most })
    }

    /// Whether it has anything to press.
    pub fn any(&self) -> bool {
        self.most > 0 || self.up.is_some()
    }

    /// The numbers of the buttons held, and which way the arrows point
    /// (0 is up, then clockwise), once it says something. `None` when it
    /// says nothing for half a second.
    pub fn held(&mut self) -> Result<Option<Pressed>, TransportError> {
        let mut report = match self.device.read_report() {
            Ok(report) => report,
            Err(TransportError::NoAnswer) => return Ok(None),
            Err(why) => return Err(why),
        };
        let mut numbers = vec![0u16; self.most as usize];
        let mut count = self.most;
        let mut way = 0u32;
        // SAFETY: the report and the lists are ours and passed with their lengths.
        unsafe {
            let long = report.len() as u32;
            if HidP_GetUsages(HidP_Input, 9, 0, numbers.as_mut_ptr(), &mut count, self.parsed, report.as_mut_ptr(), long) != HIDP_STATUS_SUCCESS {
                // A report of another sort (some have several).
                return Ok(None);
            }
            let pointed = self.up.is_some() && HidP_GetUsageValue(HidP_Input, 1, 0, 0x39, &mut way, self.parsed, report.as_ptr(), long) == HIDP_STATUS_SUCCESS;
            numbers.truncate(count as usize);
            let way = self.up.filter(|_| pointed).map(|up| way as i32 - up).filter(|way| (0..8).contains(way)).map(|way| way as u8);
            Ok(Some((numbers, way)))
        }
    }

    pub fn flush(&mut self) {
        self.device.flush();
    }
}

impl Drop for Buttons {
    fn drop(&mut self) {
        // SAFETY: from `HidD_GetPreparsedData`, freed once.
        unsafe { HidD_FreePreparsedData(self.parsed) };
    }
}

/// An Xbox controller (or anything Windows takes for one) in one of the
/// four places Windows has: the buttons held as Windows' bits, and the
/// two triggers. `None` when there is none.
pub fn xbox(place: u32) -> Option<(u16, u8, u8)> {
    use windows_sys::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
    // SAFETY: Windows fills in the struct it is given.
    unsafe {
        let mut state: XINPUT_STATE = std::mem::zeroed();
        (XInputGetState(place, &mut state) == 0).then_some((state.Gamepad.wButtons, state.Gamepad.bLeftTrigger, state.Gamepad.bRightTrigger))
    }
}

/// How full its batteries are, from 0 to 3. `None` on a cable.
pub fn xbox_battery(place: u32) -> Option<u8> {
    use windows_sys::Win32::UI::Input::XboxController::{BATTERY_DEVTYPE_GAMEPAD, BATTERY_TYPE_ALKALINE, BATTERY_TYPE_NIMH, XINPUT_BATTERY_INFORMATION, XInputGetBatteryInformation};
    // SAFETY: as above.
    unsafe {
        let mut battery: XINPUT_BATTERY_INFORMATION = std::mem::zeroed();
        (XInputGetBatteryInformation(place, BATTERY_DEVTYPE_GAMEPAD, &mut battery) == 0 && matches!(battery.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH)).then_some(battery.BatteryLevel)
    }
}

/// The paths of present devices that offer one kind of door (a device
/// interface class, by its id) and whose path has `inside` in it,
/// whatever the case. Nothing is opened.
pub fn doors(class: u128, inside: &str) -> Vec<String> {
    let class = windows_sys::core::GUID::from_u128(class);
    let inside = inside.to_ascii_lowercase();
    paths_of(&class, |path| path.to_ascii_lowercase().contains(&inside), false)
}

/// A driver's own door, held open by this program alone: it is told
/// things and asked things with numbered messages (DeviceIoControl), and
/// one of those messages can be left waiting for the driver's next word.
pub struct Door {
    handle: HANDLE,
    /// The message left waiting: its state, its event, and where the answer lands.
    waiting: Box<OVERLAPPED>,
    event: HANDLE,
    answer: Box<[u8; 0x200]>,
    pending: bool,
}

// SAFETY: the handles are this struct's own, and it is used by one thread at a time.
unsafe impl Send for Door {}

impl Door {
    /// Opens it for this program alone: anyone else who has it open, or wants it, is refused.
    pub fn open(path: &str) -> std::io::Result<Door> {
        let wide_path = wide(path);
        // SAFETY: a zero-ended path that outlives the call; the handle and the event are closed when this is dropped.
        unsafe {
            let handle = CreateFileW(wide_path.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, std::ptr::null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, std::ptr::null_mut());
            if handle == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error());
            }
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                let error = std::io::Error::last_os_error();
                CloseHandle(handle);
                return Err(error);
            }
            Ok(Door { handle, waiting: Box::new(std::mem::zeroed()), event, answer: Box::new([0; 0x200]), pending: false })
        }
    }

    /// One message and its answer, waited for up to two seconds. Says how many bytes came back.
    pub fn ask(&self, code: u32, told: &[u8], answer: &mut [u8]) -> std::io::Result<usize> {
        // SAFETY: the buffers outlive the call, which is waited for (or given up and waited out) before they are let go.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, std::ptr::null());
            if event.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            let mut state: OVERLAPPED = std::mem::zeroed();
            state.hEvent = event;
            let mut count = 0u32;
            let (told_at, answer_at) = (if told.is_empty() { std::ptr::null() } else { told.as_ptr().cast() }, if answer.is_empty() { std::ptr::null_mut() } else { answer.as_mut_ptr().cast() });
            let mut went = windows_sys::Win32::System::IO::DeviceIoControl(self.handle, code, told_at, told.len() as u32, answer_at, answer.len() as u32, std::ptr::null_mut(), &mut state) != 0;
            let mut error = std::io::Error::last_os_error();
            if !went && error.raw_os_error() == Some(ERROR_IO_PENDING as i32) {
                went = GetOverlappedResultEx(self.handle, &state, &mut count, 2_000, 0) != 0;
                if !went {
                    error = std::io::Error::last_os_error();
                    // Given up on: taken back, and waited out, so that nothing is written into the buffers later.
                    CancelIoEx(self.handle, &state);
                    GetOverlappedResultEx(self.handle, &state, &mut count, 2_000, 0);
                }
            } else if went {
                GetOverlappedResultEx(self.handle, &state, &mut count, 0, 0);
            }
            CloseHandle(event);
            if went { Ok(count as usize) } else { Err(error) }
        }
    }

    /// The driver's next word to a message left waiting (`code`), waited
    /// for up to `wait_ms`. `None` when nothing came in that time: the
    /// message stays waiting, so nothing said in between is lost.
    pub fn next(&mut self, code: u32, size: usize, wait_ms: u32) -> std::io::Result<Option<Vec<u8>>> {
        let size = size.min(self.answer.len());
        // SAFETY: the state and the answer's room are boxed, so they stay where they are while the message waits; both are let go only after it is taken back (see Drop).
        unsafe {
            if !self.pending {
                *self.waiting = std::mem::zeroed();
                self.waiting.hEvent = self.event;
                if windows_sys::Win32::System::IO::DeviceIoControl(self.handle, code, std::ptr::null(), 0, self.answer.as_mut_ptr().cast(), size as u32, std::ptr::null_mut(), &mut *self.waiting) == 0 {
                    let error = std::io::Error::last_os_error();
                    if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
                        return Err(error);
                    }
                }
                self.pending = true;
            }
            let mut count = 0u32;
            if GetOverlappedResultEx(self.handle, &*self.waiting, &mut count, wait_ms, 0) == 0 {
                let error = std::io::Error::last_os_error();
                // Still waiting (Windows says "incomplete" or "timed out"): not an error.
                return if matches!(error.raw_os_error(), Some(996 | 258)) { Ok(None) } else { Err(error) };
            }
            self.pending = false;
            Ok(Some(self.answer[..(count as usize).min(size)].to_vec()))
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        // SAFETY: the message left waiting is taken back and waited out before its room is freed; then both handles are closed.
        unsafe {
            if self.pending {
                let mut count = 0u32;
                CancelIoEx(self.handle, &*self.waiting);
                GetOverlappedResultEx(self.handle, &*self.waiting, &mut count, 2_000, 0);
            }
            CloseHandle(self.event);
            CloseHandle(self.handle);
        }
    }
}
